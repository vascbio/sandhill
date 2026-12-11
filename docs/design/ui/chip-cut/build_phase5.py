"""Drawings for phase 5 of docs/design/chip-cut-plan.md (Experiment design, and the rest).

Writes, beside this file:

- phase5-drawings.html: every phase 5 mockup at its real size, dark by
  default, light under [data-gx-theme=light]; open it with #<id>-light or
  #<id>-dark to see one drawing alone (how the PNGs are made);
- with --png, p5-<id>-light.png and p5-<id>-dark.png for each drawing (one
  and a quarter pixels to the point), made by a headless Chromium named in
  the CHROME environment variable, each run with a fresh profile folder
  under PROFILES, a mock keychain and the basic password store. Name drawing
  ids after --png to make only those.

Run it from anywhere with a plain interpreter: /usr/bin/python3 -I build_phase5.py

Drawn after Juanjose's answer Q1242 ("start now, drawings first"), only where
a screen differs from the approved ones. The window, the Guide, Welcome and
Your reads come from build.py, build_phase1.py and build_phase3.py (approved
and built as drawn); Experiment design's questions and suggestions are
drawn as Bulk RNA-seq's and Western blot's were built
(docs/design/ui/western-qpcr/build.py, phase 5), with the same styles. Every
word inside a mockup is one Sandhill would show. Every suggestion's reason
and source is one the plan's "Phase 5's changed screens" section quotes,
read on 2026-12-11. The data is made up, shaped like human studies: LNCaP
cells given Vehicle or R1881 (an androgen) for AR CUT&RUN, as GSE252993 is;
and frozen prostate tissue, normal and tumour, for H3K27me3 ChIP-seq.
"""

import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
import build as b  # noqa: E402
import build_phase1 as p1  # noqa: E402
import build_phase3 as p3  # noqa: E402

ic, btn, cbx, scard = b.ic, b.btn, b.cbx, b.scard
line, title, prose, foot, guide = p1.line, p1.title, p1.prose, p1.foot, p1.guide

CSS = p3.CSS + r'''
  /* ---- Phase 5: Experiment design's questions and suggestions, as built for Bulk RNA-seq
     (the same rules as docs/design/ui/western-qpcr/build.py's phase 5) ---- */
  .ghd { font-weight: 600; margin-top: 6px; }
  .qs { display: flex; flex-direction: column; gap: 2px; }
  .qrow { display: flex; align-items: center; gap: 8px; min-height: 27px; flex-wrap: wrap; }
  .qrow .lab { width: 118px; flex: none; }
  .qrow .mu { color: var(--gmu); }
  .tick { width: 14px; height: 14px; border-radius: 4px; border: .5px solid var(--hair); display: inline-flex; align-items: center; justify-content: center; }
  .tick.on { background: var(--acc); border-color: var(--acc); color: #fff; }
  .grp { display: grid; grid-template-columns: 120px 70px 1fr; gap: 0; font-size: 13px; border: .5px solid var(--hair); border-radius: 6px; overflow: hidden; min-width: 460px; }
  .grp span { padding: 3px 8px; border-top: 1px solid var(--line); }
  .grp span.hd { color: var(--mu); border-top: 0; }
  .grp span.ctl { color: var(--mu); }
  .sumline { font-weight: 600; max-width: 820px; }
  .sug { display: grid; grid-template-columns: 118px 1fr; gap: 6px 8px; max-width: 820px; }
  .sug > .k { padding-top: 5px; border-top: 1px solid var(--line); }
  .sug > .v { display: flex; flex-direction: column; gap: 1px; min-width: 0; padding-top: 5px; border-top: 1px solid var(--line); }
  .sug .v b { font-weight: 600; }
  .sug .v .why { color: var(--gmu); }
  .sug .v .src { display: flex; gap: 4px; flex-wrap: wrap; align-items: center; color: var(--mu); }
  .sug .v .src a { color: var(--acc); text-decoration: none; }
  .rot { font-size: 10px; line-height: 14px; font-weight: 600; padding: 0 5px; border-radius: 4px; border: .5px solid var(--hair); color: var(--mu); white-space: nowrap; }
  .new { font-size: 10px; line-height: 14px; font-weight: 600; padding: 0 5px; border-radius: 4px; background: var(--tint); color: var(--text); white-space: nowrap; margin-left: 6px; }
  .files { display: flex; flex-direction: column; gap: 3px; }
  .files .f { display: flex; gap: 8px; align-items: center; }
  .files .f .mu { color: var(--gmu); }
  .pill.dim { opacity: .45; }
  /* "Not decided yet": the three methods side by side for the answers given */
  .cmp { display: grid; grid-template-columns: 132px repeat(3, 1fr); border: .5px solid var(--hair); border-radius: 6px; overflow: hidden; max-width: 860px; font-size: 12px; }
  .cmp > span { padding: 5px 8px; border-top: 1px solid var(--line); border-left: 1px solid var(--line); line-height: 16px; }
  .cmp > span.h { border-top: 0; background: var(--ink6); font-weight: 600; }
  .cmp > span.k { border-left: 0; color: var(--mu); }
  .cmp > span.best { background: var(--ink3); }
  .cmp > span.h.best { background: var(--tint); }
  .cmp .w { color: var(--warn); }
  .cmp .ok { color: var(--ok, #34c759); }
  .cmp .mk { display: inline-flex; vertical-align: -2px; margin-right: 4px; }
  /* the sheet's text and samples.csv, as written */
  .sheettxt { font: 11.5px/1.45 ui-monospace, "SF Mono", Menlo, monospace; white-space: pre-wrap; padding: 8px 10px; border: .5px solid var(--hair); border-radius: 6px;
              background: var(--ink3); max-width: 860px; color: var(--text); }
  .btn.dis { opacity: .45; }
  /* Recent, as built (welcome/projects.rs): a row with its device and folder, the quiet words at its right */
  .recent { width: 664px; padding: 16px; background: var(--wbg); display: flex; flex-direction: column; gap: 12px; border-radius: 12px; }
  .recent .gt { font-size: 12px; font-weight: 600; color: var(--wmu); padding: 0 4px 4px; display: block; }
  .recent .box { border: .5px solid var(--hair); border-radius: 12px; overflow: hidden; }
  .recent .rrow { display: flex; align-items: center; gap: 8px; min-height: 27px; padding: 8px 12px; }
  .recent .rrow + .rrow { border-top: 1px solid var(--line); }
  .recent .rrow .t { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .recent .rrow .under { display: flex; gap: 6px; align-items: center; font-size: 12px; color: var(--wmu); }
  .recent .rrow .mono { font: 11.5px ui-monospace, "SF Mono", Menlo, monospace; }
  .recent .rrow .st { font-size: 12px; color: var(--wmu); white-space: nowrap; display: flex; gap: 6px; align-items: center; }
  .recent .rrow .st .old { text-decoration: line-through; opacity: .6; }
  .twocol { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
  .twocol .colh { font-size: 12px; font-weight: 600; color: var(--wmu); }
  /* a macOS notification: macOS draws it; only the words are Sandhill's */
  .macs { display: flex; flex-direction: column; gap: 8px; }
  .macn { width: 344px; display: flex; gap: 10px; align-items: flex-start; padding: 10px 12px; border-radius: 18px; background: rgba(46,46,48,.86); color: #fff;
          box-shadow: inset 0 0 0 .5px rgba(255,255,255,.14), 0 10px 30px rgba(0,0,0,.35); font: 13px/1.3 -apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui, sans-serif; }
  [data-gx-theme=light] .macn { background: rgba(246,246,246,.94); color: #000; box-shadow: inset 0 0 0 .5px rgba(0,0,0,.08), 0 10px 30px rgba(0,0,0,.16); }
  .macn .appic { width: 32px; height: 32px; flex: none; border-radius: 7px; background: linear-gradient(160deg, #3a6ea5, #1d3d66); display: flex; align-items: center;
                 justify-content: center; color: #fff; font-weight: 700; font-size: 15px; }
  .macn .t { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .macn .r1 { display: flex; gap: 8px; align-items: baseline; }
  .macn .r1 b { font-weight: 600; flex: 1; min-width: 0; }
  .macn .when { font-size: 12px; opacity: .55; flex: none; }
  .wnote { width: 664px; display: flex; flex-direction: column; gap: 14px; padding: 16px; }
'''

# ---------------------------------------------------------------- shared bits

STEPS = p1.STEPS
LATER = dict(p1.LATER)
LATER['Your reads'] = 'waiting for the reads from the facility'
DESIGN_LATER = 'before sequencing: method, control and reads'


def rail_plan(states, sums, motifs=True):
    """The rail of a plan: Experiment design open, Your reads waiting for the reads, the later steps as before."""
    names = [n for n in STEPS if motifs or n != 'Motifs']
    rows = []
    for i, nm in enumerate(names):
        st = states[i] if i < len(states) else ''
        su = sums[i] if i < len(sums) and sums[i] else (DESIGN_LATER if nm == 'Experiment design' else LATER.get(nm, ''))
        rows.append((st, f'{i + 1} {nm}', su))
    return rows


def pills(items, on, dim=()):
    return '<span class="pills">' + ''.join(
        f'<span class="pill{" on" if i == on else ""}{" dim" if t in dim else ""}">{t}</span>' for i, t in enumerate(items)) + '</span>'


def qrow(lab, inner, note=''):
    return f'<div class="qrow"><span class="lab">{lab}</span>{inner}' + (f'<span class="mu">{note}</span>' if note else '') + '</div>'


def tick(on, text):
    return f'<span class="tick{" on" if on else ""}">{ic("check", "s12") if on else ""}</span><span>{text}</span>'


def groups_table(rows, controls_line):
    cells = ''.join(f'<span>{g}</span><span>{n}</span><span class="mu">{names}</span>' for g, n, names in rows)
    if controls_line:
        cells += f'<span class="ctl">{controls_line[0]}</span><span class="ctl">{controls_line[1]}</span><span class="ctl">{controls_line[2]}</span>'
    return f'<div class="grp"><span class="hd">Group</span><span class="hd">Samples</span><span class="hd">Names for the tubes</span>{cells}</div>'


def sug(k, v, why, srcs=(), rot=False):
    links = ' · '.join(f'<a>{s}</a>' for s in srcs)
    src = (f'<span class="src">{links}{" " if links else ""}{"<span class=rot>rule of thumb</span>" if rot else ""}</span>' if (srcs or rot) else '')
    return f'<span class="k">{k}</span><span class="v"><b>{v}</b><span class="why">{why}</span>{src}</span>'


def notes_col(count, checks, look, cards=''):
    head = 'No warnings' if count == 0 else f'{count} warning{"s" if count > 1 else ""}'
    out = f'<div class="checks"><b>{head}</b>{checks}</div>'
    if cards:
        out += f'<div class="scards" style="margin-top:8px">{cards}</div>'
    out += f'<div class="look" style="margin-top:8px"><b>What to look at</b><span>{look}</span></div>'
    return out


ADVICE = scard('Advice, not orders', '<span class="mu">Your lab’s own way and your facility’s come first: change any answer and the suggestions follow. '
               'Every rule names its source, with the day it was checked.</span>')
DESIGN_PROSE = ('Before sequencing: say what you will map and in what samples, and Sandhill suggests the method, the control, the cells and the reads, '
                'each suggestion with its reason and source. It writes the sheet for the sequencing facility and the sample list that Your reads reads back.')
METHODS = ['ChIP-seq', 'CUT&amp;RUN', 'CUT&amp;Tag', 'Not decided yet']
TARGETS = ['Transcription factor', 'Histone mark, sharp', 'Histone mark, broad']
CELLS = ['1 million or more', '100,000 to 1 million', '5,000 to 100,000', 'Under 5,000', 'Not counted yet']
WHOLE = ['No, or only at some places', 'Yes, or I don’t know']

# The LNCaP AR CUT&RUN plan (made up, shaped like GSE252993).
AR_PROJECT = 'LNCaP AR CUT&amp;RUN'
AR_GROUPS = [('Vehicle', 3, 'Veh_1, Veh_2, Veh_3'), ('R1881', 3, 'R1881_1, R1881_2, R1881_3')]
AR_CONTROLS = ('IgG', '2', 'Veh_IgG, R1881_IgG: one for each group')
AR_FACTS = 'CUT&amp;RUN · human · 6 samples and 2 controls planned · on lab-server'
AR_SUMMARY = ('CUT&amp;RUN · 500,000 cells a tube · an IgG for each group · <i>E. coli</i> DNA, about 1% of the reads · '
              '3 to 8 million reads a library · paired-end · 3 per group')
AR_RAIL = 'CUT&amp;RUN · IgG · <i>E. coli</i> · 3 per group'


def ar_questions():
    return ('<div class="ghd">The method and the antibody</div><div class="qs">'
            + qrow('Method', pills(METHODS, 1))
            + qrow('Antibody against', '<span class="nf" style="min-width:96px">AR</span>')
            + qrow('', pills(TARGETS, 0), 'Guessed from “AR”: the Motifs step applies.')
            + qrow('Control', pills(['IgG', 'Input DNA'], 0), 'SEACR finds each sample’s peaks against its IgG.')
            + '</div><div class="ghd">Your samples</div><div class="qs">'
            + qrow('Samples', pills(['Cells', 'Tissue'], 0))
            + qrow('Kept as', pills(['Fresh', 'Frozen', 'Fixed'], 0))
            + qrow('Cells per sample', pills(CELLS, 1))
            + qrow('Organism', pills(['Human', 'Mouse', 'Other…'], 0))
            + qrow('Across the genome', pills(WHOLE, 1), 'Could the treatment change how much AR binds everywhere at once?')
            + '<div class="qrow" style="align-items:flex-start"><span class="lab" style="padding-top:4px">Groups</span>'
            + groups_table(AR_GROUPS, AR_CONTROLS) + '</div>'
            + qrow('Collected', pills(['All at once', 'In batches'], 0))
            + '</div>')


def ar_suggestions(extra_sheet=False):
    out = ('<div class="ghd">What Sandhill suggests</div>'
           f'<div class="sumline">{AR_SUMMARY}</div><div class="sug">'
           + sug('Cells', '500,000 live cells a tube, counted just before; it works down to 5,000',
                 'EpiCypher starts every CUT&amp;RUN from 500,000 cells; the Henikoff lab profiled a transcription factor from about 1,000.',
                 ['EpiCypher 2022', 'Meers 2019'])
           + sug('Control', 'An IgG for each group, made with its samples; not a tube with no antibody',
                 'SEACR keeps a peak only where a sample stands above its IgG. Without an antibody, a little loose enzyme cuts the most open DNA.',
                 ['Henikoff lab protocol'], rot=True)
           + sug('Spike-in', '<i>E. coli</i> DNA in every tube, about 1% of the reads: 0.5 to 1 ng for 500,000 cells, the same number of cells in every tube',
                 'Then a change in AR’s binding across the whole genome shows. Scaling by it assumes every tube held as many cells, and many bought enzymes '
                 'carry too little <i>E. coli</i> DNA of their own.', ['EpiCypher’s spike-in guide', 'nf-core/cutandrun'])
           + sug('Reads', '3 to 8 million reads a library, the IgG too: ask for 8 million read pairs',
                 'CUT&amp;RUN’s background is low, about a tenth of ChIP-seq’s reads; duplicates and the spike-in take a share.',
                 ['EpiCypher’s sequencing metrics', 'Skene 2017'], rot=True)
           + sug('Read length', 'Paired-end; 2×25 is enough, 2×50 is common',
                 'nf-core/cutandrun reads paired-end files only, and the fragment sizes are Read quality’s main check.', ['nf-core/cutandrun'], rot=True)
           + sug('Replicates', '3 per group, as planned', 'ENCODE asks for at least two; three is the least for a test of changed regions.',
                 ['ENCODE', 'Conesa 2016'])
           + sug('Batches', 'Process all 8 together, every library in each sequencing lane', 'Otherwise a batch’s effect can’t be told from the groups’.',
                 ['Auer 2010', 'Conesa 2016'])
           + sug('Antibody', 'One shown to work in CUT&amp;RUN: note its maker, catalogue number and lot',
                 'One that works in immunofluorescence is likely to work, though fixing for it lowers CUT&amp;RUN’s yield; journals ask for the lot.',
                 ['Henikoff lab protocol', 'ENCODE'])
           + '</div>')
    if not extra_sheet:
        out += ('<div class="ghd">Before sequencing</div><div class="files">'
                '<div class="f"><span>Count the live cells just before, the same number for every tube, and add the <i>E. coli</i> DNA from one dilution to all 8.</span></div>'
                '</div>')
    return out


def design_cutrun():
    main = title('Experiment design') + prose(DESIGN_PROSE) + ar_questions() + ar_suggestions()
    checks = (line('ok', 'Each group has its IgG, and every sample a control: nf-core/cutandrun compares each with it.')
              + line('ok', 'Paired-end and one antibody: what nf-core/cutandrun and this Guide take.'))
    notes = notes_col(0, checks, 'the spike-in line: it is the one thing that can’t be added after sequencing. Without it, samples are compared by their own '
                      'size, and a change across the whole genome doesn’t show.', ADVICE)
    ft = foot('ring', 'Make the sheet for the sequencing facility, and the sample list Your reads reads back.', [btn('Make the Sheet', 'pri')])
    rows = rail_plan(['now'], [AR_RAIL])
    return guide('design-cutrun', AR_PROJECT, AR_FACTS, [], rows, main, notes, ft, h=1380)


# The H3K27me3 ChIP-seq plan (made up): frozen prostate, normal and tumour, two batches.
K27_PROJECT = 'Prostate H3K27me3 ChIP'
K27_FACTS = 'ChIP-seq · human · 6 samples and 4 controls planned · on lab-server'
K27_SUMMARY = ('ChIP-seq · an Input DNA for each group in each batch · 45 million usable fragments: about 60 million reads · single-end 50 or longer · '
               '3 per group, in 2 batches')


def design_chip_broad():
    qs = ('<div class="ghd">The method and the antibody</div><div class="qs">'
          + qrow('Method', pills(METHODS, 0))
          + qrow('Antibody against', '<span class="nf" style="min-width:96px">H3K27me3</span>')
          + qrow('', pills(TARGETS, 2), 'Guessed from “H3K27me3”: no Motifs step.')
          + qrow('Control', pills(['Input DNA'], 0), 'ChIP-seq’s control: Sandhill needs one for every sample.')
          + '</div><div class="ghd">Your samples</div><div class="qs">'
          + qrow('Samples', pills(['Cells', 'Tissue'], 1))
          + qrow('Kept as', pills(['Fresh', 'Frozen', 'Fixed'], 1))
          + qrow('Cells per sample', pills(CELLS, 0))
          + qrow('Organism', pills(['Human', 'Mouse', 'Other…'], 0))
          + qrow('Across the genome', pills(WHOLE, 0))
          + '<div class="qrow" style="align-items:flex-start"><span class="lab" style="padding-top:4px">Groups</span>'
          + groups_table([('Normal', 3, 'N_1, N_2, N_3'), ('Tumour', 3, 'T_1, T_2, T_3')],
                         ('Input DNA', '4', 'N_input_b1, T_input_b1, N_input_b2, T_input_b2')) + '</div>'
          + qrow('Collected', pills(['All at once', 'In batches'], 1), 'Batch 1: N_1, T_1, N_2, T_2. Batch 2: N_3, T_3.')
          + '</div>')
    sugs = ('<div class="ghd">What Sandhill suggests</div>'
            f'<div class="sumline">{K27_SUMMARY}</div><div class="sug">'
            + sug('Cells', 'The chromatin of 1 to 10 million cells a sample', 'ChIP-seq needs about that many; fewer is where CUT&amp;RUN and CUT&amp;Tag help.',
                  ['Abbasova 2025'])
            + sug('Control', 'An Input DNA for each group in each batch, from the same fixed and sheared chromatin',
                  'ENCODE makes a control for every cell type and treatment, and for every batch of sheared chromatin when it can. Sandhill needs one for '
                  'every sample: each Input serves its group’s samples of that batch.', ['Landt 2012', 'ENCODE'])
            + sug('Reads', 'At least 45 million usable fragments a sample: ask for about 60 million reads; each Input at least as many as its deepest sample',
                  'ENCODE’s standard for a wide mark; duplicates and reads placed at several places take a share. A shallow control hides background the '
                  'sample shows.', ['ENCODE', 'Landt 2012'], rot=True)
            + sug('Read length', 'Single-end 50 or longer, or paired-end; the Inputs the same as the samples',
                  'ENCODE: “a minimum of 50 base pairs”, and controls with matching run type and read length. Paired-end also gives the fragment sizes.',
                  ['ENCODE'])
            + sug('Replicates', '3 per group, as planned; a wide mark’s peaks are kept where 2 replicates of a group agree',
                  'ENCODE asks for at least two; three is the least for a test of changed regions.', ['ENCODE', 'Conesa 2016'])
            + sug('Batches', 'Normal and tumour in each batch, each with its Input, written in the sample sheet', 'Otherwise a batch’s effect can’t be told '
                  'from the groups’.', ['Landt 2012', 'Auer 2010'])
            + sug('Antibody', 'One characterised for ChIP-seq: note its maker, catalogue number and lot', 'ENCODE: “Antibodies must be characterized”.',
                  ['ENCODE', 'Landt 2012'])
            + '</div>'
            '<div class="ghd">Before sequencing</div><div class="files">'
            '<div class="f"><span>Fix and shear each batch’s chromatin together, the same way for every sample, and set its Input aside before the antibody.</span></div>'
            '</div>')
    main = title('Experiment design') + prose(DESIGN_PROSE) + qs + sugs
    checks = (line('ok', 'Every sample has an Input DNA from its own group and batch.')
              + line('ok', 'Normal and tumour are in both batches.')
              + '<span class="adv">Motifs isn’t a step for a histone mark: Sandhill finds motifs only for a transcription factor.</span>')
    notes = notes_col(0, checks, 'the reads line: a wide mark needs more than twice a factor’s reads, and each Input as many as its deepest sample.', ADVICE)
    ft = foot('ring', 'Make the sheet for the sequencing facility, and the sample list Your reads reads back.', [btn('Make the Sheet', 'pri')])
    rows = rail_plan(['now'], ['ChIP-seq · Input DNA · 60M reads · 3 per group'], motifs=False)
    return guide('design-chip-broad', K27_PROJECT, K27_FACTS, [], rows, main, notes, ft, h=1330)


def design_undecided():
    qs = ('<div class="ghd">The method and the antibody</div><div class="qs">'
          + qrow('Method', pills(METHODS, 3))
          + qrow('Antibody against', '<span class="nf" style="min-width:96px">AR</span>')
          + qrow('', pills(TARGETS, 0), 'Guessed from “AR”: the Motifs step applies.')
          + '</div><div class="ghd">Your samples</div><div class="qs">'
          + qrow('Samples', pills(['Cells', 'Tissue'], 0))
          + qrow('Kept as', pills(['Fresh', 'Frozen', 'Fixed'], 0))
          + qrow('Cells per sample', pills(CELLS, 2), 'Sorted from patients’ biopsies.')
          + qrow('Organism', pills(['Human', 'Mouse', 'Other…'], 0))
          + qrow('Across the genome', pills(WHOLE, 0))
          + '<div class="qrow" style="align-items:flex-start"><span class="lab" style="padding-top:4px">Groups</span>'
          + groups_table([('Before', 3, 'P1_pre, P2_pre, P3_pre'), ('On drug', 3, 'P1_on, P2_on, P3_on')], None) + '</div>'
          + qrow('Collected', pills(['All at once', 'In batches'], 0))
          + '</div>')

    def cell(text, cls='', mark=None):
        mk = ''
        if mark == 'ok':
            mk = f'<span class="mk ok">{ic("step.done", "s12")}</span>'
        elif mark == 'warn':
            mk = f'<span class="mk w">{ic("warning", "s12")}</span>'
        return f'<span class="{cls}">{mk}{text}</span>'
    rows = [
        ('Cells', [('About 1 to 10 million a sample: more than these samples hold', 'warn'),
                   ('500,000 is the usual start; it works down to 5,000', 'ok'),
                   ('100,000 nuclei is the usual start; H3K27me3 was shown down to 60 cells', 'ok')]),
        ('This antibody', [('Works for a transcription factor', 'ok'),
                           ('Works for every target class EpiCypher tested, factors too', 'ok'),
                           ('Its high-salt washes can strip a factor from the DNA', 'warn')]),
        ('Control', [('Input DNA for every sample', None), ('IgG, one for each group', None), ('IgG, one for each group', None)]),
        ('Reads a library', [('20 million usable fragments: about 30 million reads', None), ('3 to 8 million reads', None), ('5 to 8 million read pairs', None)]),
        ('Read layout', [('Single-end 50 or longer, or paired-end', None), ('Paired-end only', None), ('Paired-end only', None)]),
        ('Pipeline', [('nf-core/chipseq, MACS3', None), ('nf-core/cutandrun, SEACR', None), ('nf-core/cutandrun, SEACR', None)]),
    ]
    grid = '<span class="h k"></span>' + ''.join(f'<span class="h{" best" if i == 1 else ""}">{m}{" · suggested" if i == 1 else ""}</span>'
                                                  for i, m in enumerate(['ChIP-seq', 'CUT&amp;RUN', 'CUT&amp;Tag']))
    for k, vals in rows:
        grid += f'<span class="k">{k}</span>' + ''.join(cell(t, 'best' if i == 1 else '', mark) for i, (t, mark) in enumerate(vals))
    cmp_ = (f'<div class="ghd">The three methods, for these answers</div>'
            '<div class="sumline">CUT&amp;RUN fits these answers best: 5,000 to 100,000 cells, and a transcription factor.</div>'
            f'<div class="cmp">{grid}</div>'
            '<div class="sug" style="margin-top:4px">'
            + sug('Why CUT&amp;RUN', 'Few cells, and a factor that high salt can strip',
                  'ChIP-seq needs about 1 to 10 million cells. CUT&amp;Tag washes with high salt so its enzyme leaves open DNA alone, which can strip a '
                  'transcription factor; CUT&amp;RUN is “likely to be superior for mapping TF binding”.', ['Abbasova 2025', 'EpiCypher 2022'])
            + '</div>'
            '<span class="mu" style="color:var(--gmu)">Pick a method above for its full suggestions and the sheet. The rest of your answers stay.</span>')
    main = title('Experiment design') + prose(DESIGN_PROSE) + qs + cmp_
    checks = '<span class="adv">The sheet waits for a method: each asks the facility for different reads.</span>'
    notes = notes_col(0, checks, 'the cells row first: it decides most. Then what the antibody is against: high salt suits a histone mark, not always a factor.',
                      ADVICE)
    ft = foot('ring', 'Choose a method to make the sheet.', [btn('Make the Sheet', 'pri dis')])
    rows_ = rail_plan(['now'], ['Method not decided: CUT&amp;RUN suggested'])
    return guide('design-undecided', 'Biopsy AR', 'ChIP-seq, CUT&amp;RUN or CUT&amp;Tag · human · 6 samples planned · on lab-server', [], rows_,
                 main, notes, ft, h=1110)


SHEET_TXT = '''Sequencing request: LNCaP AR CUT&amp;RUN
11 December 2026, from Sandhill’s Experiment design

The libraries   8 CUT&amp;RUN libraries from human LNCaP cells, fresh, 500,000 cells a tube:
                6 with an antibody to AR (a transcription factor): Vehicle 3, R1881 3;
                2 IgG controls, one for each group.
                E. coli spike-in DNA added to every tube, about 1% of the reads.
Sequencing      Paired-end, 2×50 or longer (2×25 is enough); 8 million read pairs a library.
Send back       Gzipped FASTQ files, read 1 and read 2, named by sample as below;
                their MD5 checksums; your quality report.

Sample      Group     Replicate  Antibody  Control     Batch  DNA (ng/µl)
Veh_1       Vehicle   1          AR        Veh_IgG     1
…
R1881_IgG   –         –          IgG       –           1

Sandhill’s suggestions from your answers, checked against published sources on
11 December 2026. Your facility’s own advice comes first: please tell us if your
usual settings differ.'''

CSV_ROWS = [('Veh_1', 'Vehicle', '1', 'AR', 'Veh_IgG', '1'), ('Veh_2', 'Vehicle', '2', 'AR', 'Veh_IgG', '1'), ('Veh_3', 'Vehicle', '3', 'AR', 'Veh_IgG', '1'),
            ('R1881_1', 'R1881', '1', 'AR', 'R1881_IgG', '1'), ('R1881_2', 'R1881', '2', 'AR', 'R1881_IgG', '1'),
            ('R1881_3', 'R1881', '3', 'AR', 'R1881_IgG', '1'), ('Veh_IgG', '', '', 'IgG', '', '1'), ('R1881_IgG', '', '', 'IgG', '', '1')]


def design_sheet():
    head = ''.join(f'<th>{h}</th>' for h in ['sample', 'group', 'replicate', 'antibody', 'control', 'batch'])
    body = ''.join('<tr>' + ''.join(f'<td class="{"mu" if v == "" else ""}">{v or "–"}</td>' for v in r) + '</tr>' for r in CSV_ROWS)
    csv = f'<div class="tbl" style="max-width:620px"><table><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>'
    sheet = ('<div class="ghd">The sheet <span class="new">written</span></div>'
             '<div class="files">'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/sequencing-request.pdf</b><span class="mu">one page for the facility, made with Quarto</span></div>'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/sequencing-request.txt</b><span class="mu">the same, to paste into an email or the facility’s form</span></div>'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/samples.csv</b><span class="mu">each library’s sample, group, replicate, antibody, control and batch: '
             'what Your reads reads back</span></div>'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/design.md</b><span class="mu">each answer and suggestion with its reason and source</span></div></div>'
             f'<div class="sheettxt">{SHEET_TXT}</div>'
             '<div class="ghd">design/samples.csv</div>' + csv
             + '<span class="mu" style="color:var(--gmu)">An IgG’s row names IgG as its antibody, as Your reads’ own sheet does; the method and what AR is against '
             'are kept in the analysis, not in the list.</span>')
    sugs = ('<div class="ghd">What Sandhill suggests</div>'
            f'<div class="sumline">{AR_SUMMARY}</div><div class="sug">'
            + sug('Spike-in', '<i>E. coli</i> DNA in every tube, about 1% of the reads: 0.5 to 1 ng for 500,000 cells, the same number of cells in every tube',
                  'Then a change in AR’s binding across the whole genome shows.', ['EpiCypher’s spike-in guide', 'nf-core/cutandrun'])
            + '<span class="k mu" style="color:var(--gmu)">…</span><span class="v mu" style="color:var(--gmu)">and the other 7, as before</span>'
            + '</div>')
    main = title('Experiment design') + prose(DESIGN_PROSE) + sugs + sheet
    checks = (line('ok', 'Each group has its IgG, and every sample a control: nf-core/cutandrun compares each with it.')
              + line('ok', 'Paired-end and one antibody: what nf-core/cutandrun and this Guide take.')
              + line('ok', 'The sheet is written; change an answer and Make the Sheet Again.'))
    cards = (ADVICE + scard('When the reads come', '<span class="mu">Your reads asks where they are. It fills in each library’s group, replicate, antibody '
                            'and control from this list, and says where the reads and the plan differ.</span>'))
    notes = notes_col(0, checks, 'the sample names: the facility usually puts them in the file names, which is how Your reads matches each file to its row.',
                      cards)
    ft = foot('ok', 'The sheet is written. Send it with the samples; Your reads asks for the reads when they come.',
              [btn('Make the Sheet Again'), btn('Continue', 'pri')])
    rows = rail_plan(['now'], [AR_RAIL + '; sheet written'])
    return guide('design-sheet', AR_PROJECT, AR_FACTS, [], rows, main, notes, ft, h=1240)


# ---------------------------------------------------------------- Your reads, opened from the plan

def ar_rows():
    def pe(n):
        return p3.pe(n)
    samples = []
    for g, short, sizes in (('Vehicle', 'Veh', ['612 MB', '588 MB', '640 MB']), ('R1881', 'R1881', ['655 MB', '603 MB', '627 MB'])):
        for i, s in enumerate(sizes, 1):
            samples.append(dict(name=f'{short}_{i}', group=g, rep=i, ab='AR', ctl=f'{short}_IgG', reads='Paired', files=pe(f'{short}_{i}'), size=s))
    controls = [dict(name='Veh_IgG', kind='IgG', reads='Paired', files=pe('Veh_IgG'), size='402 MB'),
                dict(name='R1881_IgG', kind='IgG', reads='Paired', files=pe('R1881_IgG'), size='418 MB')]
    return samples, controls


def reads_from_plan():
    samples, controls = ar_rows()
    spike = ('<div class="frow"><span>Spike-in</span><span class="pills"><span class="pill">None</span><span class="pill on"><i>E. coli</i>&nbsp;DNA</span></span>'
             '<span class="mu">From Experiment design: added to every tube.</span></div>')
    main = (title('Your reads') + prose(p3.CUT_EXPL) + f'<span class="mu line1">{b.LINKED}</span>'
            '<div style="font-weight:600">6 samples and 2 controls, paired-end, 4.5 GB, in /data/lncap-ar-cutrun</div>'
            + b.ORGANISM
            + b.target_row('Transcription factor', 'From Experiment design: the Motifs step applies, and Read quality expects short fragments.')
            + spike
            + p1.rtable(samples, controls, p3.IGG_WORD))
    notes = ('<div class="checks">' + line('ok', 'Every sample and control has a read 1 and a read 2, 2×42 bases long.')
             + line('ok', 'Groups, replicates, AR and each sample’s IgG from Experiment design’s list: the names match, so nothing is guessed.')
             + '<span class="adv">Planned 2×50 or longer; these reads are 2×42. They are used as they are.</span>'
             + '<span class="adv">Planned 8 libraries; all 8 arrived.</span></div>'
             '<div class="scards" style="margin-top:8px">'
             + scard('Sample sheet', '<span>design/samples.csv</span><span class="mu">From Experiment design: each file’s group, replicate, antibody and control '
                     'are used as planned.</span>' + btn('Choose Another…'))
             + scard('Controls', '<span class="mu">Veh_IgG is the control of Veh_1, Veh_2 and Veh_3; R1881_IgG of R1881_1, R1881_2 and R1881_3.</span>'
                     '<span class="mu">SEACR keeps a sample’s peak only where its signal stands above its IgG’s.</span>')
             + p1.CHECKSUMS_NONE + '</div>')
    ft = foot('ok', 'Ready to continue', [btn('Continue', 'pri')])
    rows = rail_plan(['ok', 'now'], [AR_RAIL + '; sheet written', '6 samples and 2 controls, paired-end, 4.5 GB'])
    return guide('reads-from-plan', AR_PROJECT, 'CUT&amp;RUN · human · 6 samples and 2 controls · on lab-server',
                 [('folder', 'lncap-ar-cutrun · 16 FASTQ files')], rows, main, notes, ft, h=860)


# ---------------------------------------------------------------- Start an Analysis: An experiment I'm planning

def plan_start():
    pr = '<span class="pillrow"><span class="pill on">Sequencing</span><span class="pill">Blots and qPCR</span></span>'
    body = ('<div class="h2b">What will you plan?</div>' + pr
            + b.choice('Bulk RNA-seq', 'Genes across samples: mRNA, all RNA or small RNA.')
            + b.choice('Bulk ATAC-seq', 'Open chromatin across samples. Its peaks are found on a server, so the analysis continues there.')
            + b.choice('ChIP-seq, CUT&amp;RUN or CUT&amp;Tag', 'Where a protein or a histone mark sits on the DNA: Sandhill helps choose the method, the control '
                       'and the reads. Its peaks are found on a server, so the analysis continues there.', True)
            + '<div class="wln" style="margin-top:4px">Planning for single-cell RNA-seq and microscope images comes later.</div>'
            + f'<div class="brow">{btn("Back")}</div>')
    return b.wel_window('plan-start', body, 600)


# ---------------------------------------------------------------- Recent, and the notification

def recent_notify():
    def row(name, dev, icon, path, word):
        return (f'<div class="rrow">{ic("folder", "l16")}<div class="t"><span>{name}</span><span class="under">{ic(icon, "s12")}<span>{dev}</span>'
                f'<span class="mono">{path}</span></span></div><span class="st">{word}</span></div>')

    def macn(t, body):
        return (f'<div class="macn"><span class="appic">S</span><div class="t"><div class="r1"><b>{t}</b><span class="when">now</span></div>'
                f'<span>{body}</span></div></div>')
    path = '/data/projects/LNCaP AR CUT&amp;RUN'
    today = row(AR_PROJECT, 'lab-server', 'device.linux', path, 'Finding peaks: 5 of 8 samples')
    drawn = row(AR_PROJECT, 'lab-server', 'device.linux', path, 'Finding peaks: 3 of 6 samples')
    rec = ('<div class="recent" style="width:auto;padding:0"><span class="gt">Today: the 2 IgG count as samples</span>'
           f'<div class="box">{today}</div><span class="gt" style="margin-top:6px">Phase 5: the samples alone, as the peaks are theirs</span>'
           f'<div class="box">{drawn}</div></div>')
    notes = ('<div class="twocol">'
             '<div class="macs"><span class="colh">Today</span>'
             + macn('LNCaP AR CUT&amp;RUN: peaks ready, 8 samples', 'Found the peaks with the full pipeline on lab-server in 2h 56m.')
             + macn('LNCaP AR CUT&amp;RUN: the pipeline stopped', 'The disk holding the analysis is full. 5 of 8 samples are done.')
             + '</div><div class="macs"><span class="colh">Phase 5</span>'
             + macn('LNCaP AR CUT&amp;RUN: peaks ready, 6 samples and 2 controls', 'Found AR’s peaks with nf-core/cutandrun on lab-server in 2h 56m.')
             + macn('LNCaP AR CUT&amp;RUN: the pipeline stopped', 'The disk holding the analysis is full. 3 of 6 samples and both controls are done.')
             + '</div></div>')
    body = (f'<div class="sh wel wnote" id="recent-notify-win" style="width:760px;background:var(--wbg)">'
            '<div class="h2b">Recent’s words at a row’s right</div>' + rec
            + '<div class="h2b" style="margin-top:6px">The macOS notification when the run ends or stops</div>' + notes + '</div>')
    return body


# ---------------------------------------------------------------- the list

def drawings():
    return [
        ('plan-start', 'Start an Analysis: An experiment I’m planning, with the third row', plan_start(),
         'What will you plan? Sequencing gains “ChIP-seq, CUT&amp;RUN or CUT&amp;Tag”, which goes straight to Name and place: the method is Experiment '
         'design’s first question, with “Not decided yet” (choice A of the first question). The plan is kept on a connected server first, as ATAC-seq’s is.'),
        ('design-cutrun', 'Experiment design: AR CUT&amp;RUN in LNCaP cells, with a spike-in', design_cutrun(),
         'A transcription factor in fresh cells, Vehicle and R1881, and a treatment that can change AR’s binding everywhere, so the <i>E. coli</i> spike-in is '
         'suggested. The control is IgG, with Input DNA offered (choice A of the control question). Every reason and source is the plan’s table’s.'),
        ('design-chip-broad', 'Experiment design: H3K27me3 ChIP-seq in frozen tissue, in two batches', design_chip_broad(),
         'A wide mark: 45 million usable fragments, an Input DNA for each group in each batch, at least as deep as its deepest sample, and the 2-replicate rule '
         'Sandhill keeps for wide marks (Q1167). No Motifs step, so the rail has ten steps.'),
        ('design-undecided', 'Experiment design: the method not decided yet', design_undecided(),
         'A transcription factor from 5,000 to 100,000 sorted cells: the three methods side by side for these answers, CUT&amp;RUN named as the best fit '
         'with its reason, and Make the Sheet off until a method is picked (choice A of the second question).'),
        ('design-sheet', 'Experiment design: the sheet and samples.csv, written', design_sheet(),
         'Make the Sheet writes the request for the facility (PDF and text), samples.csv in Your reads’ own sheet kind (sample, group, replicate, antibody, '
         'control, batch) and design.md. The method and the target stay in the analysis’s record.'),
        ('reads-from-plan', 'Your reads when the reads come: filled in from the plan', reads_from_plan(),
         'The facility named the files as planned, so each library’s group, replicate, AR and IgG come from samples.csv and nothing is a guess; the spike-in '
         'and the target come from the answers. Where the reads and the plan differ, a line says so and the reads win.'),
        ('recent-notify', 'Recent and the notification: samples and controls counted apart', recent_notify(),
         'Today’s words count the controls as samples. Phase 5’s count the samples alone in Recent, the samples and the controls apart in the '
         'notification, and say whose peaks and which pipeline (choice A of the words question). “Peaks ready” and “Stopped: no space left” stay.'),
    ]


def write_drawings():
    figs = ''.join(b.figure(fid, t, inner, cap) for fid, t, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in b.SYMS.items())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ChIP-seq, CUT&amp;RUN and CUT&amp;Tag phase 5: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for phase 5 of docs/design/chip-cut-plan.md. Not a Live page.
     Each mockup is at its real size, Interface size 14, Glass off: dark on
     .sh, light under [data-gx-theme=light]. Open with #<id>-light or
     #<id>-dark to see one drawing alone (how the PNGs beside it are made).
     The data is made up, on human studies; build_phase5.py makes this file. -->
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
    out = os.path.join(HERE, 'phase5-drawings.html')
    open(out, 'w', encoding='utf-8').write(doc)
    print('wrote', out, len(doc))


def write_pngs(only=None):
    chrome = os.environ.get('CHROME')
    profiles = os.environ.get('PROFILES')
    if not chrome or not profiles:
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)')
    url = 'file://' + os.path.join(HERE, 'phase5-drawings.html')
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
            out = os.path.join(HERE, f'p5-{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        only = [a for a in sys.argv[1:] if not a.startswith('--')]
        write_pngs(only)
