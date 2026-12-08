"""Drawings for phase 1 of docs/design/chip-cut-plan.md (ChIP-seq: peaks on one server).

Writes, beside this file:

- phase1-drawings.html: every phase 1 mockup at its real size, dark by
  default, light under [data-gx-theme=light]; open it with #<id>-light or
  #<id>-dark to see one drawing alone (how the PNGs are made);
- with --png, p1-<id>-light.png and p1-<id>-dark.png for each drawing (one
  and a quarter pixels to the point, so the page for Juanjose stays under
  Ghostex's size limit), made by a headless Chromium named in the
  CHROME environment variable, each run with a fresh profile folder under
  PROFILES, a mock keychain and the basic password store. Name drawing ids
  after --png to make only those.

Run it from anywhere with a plain interpreter: /usr/bin/python3 -I build_phase1.py

The window, the Guide, Welcome and the Signal tab come from build.py (the
plan's approved drawings), whose look is the built app's. The review, the
running page, the failures and the hand-over follow the built Bulk ATAC-seq
page (app/src/quick/guided/reads/pipeline/) with ChIP-seq's words. Every word
inside a mockup is one Sandhill would show. The data is made up, on the
human studies phase 1 is checked with: ENCODE's CTCF and H3K27me3 ChIP-seq in
K562 and GM12878, each with input DNA, single-end 36 and 51 bases (the ENCFF
names are placeholders in ENCODE's style), and MCF-7 cells for the short
reads. Gene positions are GRCh38's to a few hundred bases.
"""

import math
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
import build as b  # noqa: E402

ic, btn, cbx, chk, scard, fmt = b.ic, b.btn, b.cbx, b.chk, b.scard, b.fmt
for _n in ['step.failed', 'doc.download', 'history', 'disk', 'doc.log']:
    b.SYMS.setdefault(_n, b.system_icon(_n))

C0, C1, CG = b.C0, b.C1, b.CG

CSS = b.CSS + r'''
  /* ---- Phase 1's drawings add ---- */
  .sh { --err: #F87171; } [data-gx-theme=light] .sh { --err: #EF4444; }
  .sh .err { color: var(--err); }
  .btn.dis { opacity: .5; }
  .crop .guide { flex: none; }
  .crop .gin { padding: 8px 12px 12px; }
  .mk12 { display: inline-flex; flex: none; margin-top: 2px; }
  .spin { width: 10px; height: 10px; border-radius: 50%; border: 1.5px solid var(--ink8); border-top-color: var(--mu); display: inline-block; flex: none; margin: 3px 1px 0; }
  .stt .spin { margin: 0 1px; }
  .rbox { max-width: 560px; display: flex; flex-direction: column; gap: 6px; padding: 8px 12px; border: 1px solid var(--gedge); border-radius: 6px; background: var(--chrome); }
  .rhead { font-weight: 500; }
  .rsect { color: var(--mu); font-weight: 600; padding-top: 4px; }
  .brow.r { justify-content: flex-end; }
  .brow.top { align-items: flex-start; }
  .ln { max-width: 560px; }
  .wh { display: flex; flex-direction: column; gap: 4px; max-width: 520px; }
  .whl { display: flex; gap: 6px; align-items: flex-start; }
  .whl svg.ic { color: var(--mu); margin-top: 1px; }
  .top { display: flex; flex-direction: column; gap: 2px; max-width: 560px; }
  .top > span:first-child { font-weight: 600; }
  .fname { font-weight: 500; padding-top: 2px; }
  .cmd { padding: 8px; border-radius: 6px; background: var(--ink6); font: 11px/15px "SF Mono", ui-monospace, Menlo, monospace; white-space: pre-wrap; overflow-wrap: anywhere; }
  .makes { display: flex; flex-direction: column; gap: 8px; margin-top: 6px; }
  .makes > .h { font-size: 13px; font-weight: 600; }
  .makes > .g { font-weight: 600; }
  .makes .it { display: flex; gap: 6px; max-width: 520px; }
  .makes .it > i { width: 12px; flex: none; }
  .makes .it > span { display: flex; flex-direction: column; }
  .makes .it .mu { color: var(--mu); }
  .tbl.run { max-width: 820px; }
  .tbl tr.off td { color: var(--mu); }
  .tbl tr.off td > .nf, .tbl tr.off td > .cbx + * { opacity: .6; }
  .nf.w { border-color: var(--warn); }
  .nf .phd { color: var(--mu); }
  .gbgut .nm { max-width: 100%; }
  .gbgut .nm .nmt { overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .kbox { max-width: 640px; border: 1px solid var(--line); border-radius: 6px; }
  .krow { display: flex; align-items: flex-start; gap: 8px; min-height: 27px; padding: 8px 12px; }
  .krow + .krow { border-top: 1px solid var(--line); }
  .krow .t { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .krow .t .mu { color: var(--mu); }
  .krow svg.ic { color: var(--mu); margin-top: 1px; }
  .chd { font-size: 13px; font-weight: 600; margin-top: 6px; }
  .adv { color: var(--gmu); max-width: 560px; }
  .gbnote { padding: 8px 12px; border-top: 1px solid var(--line); color: var(--mu); font-size: 12px; }
  .gbfill { flex: 1; min-height: 0; }
  .wcol .pill.dis { opacity: 1; }
'''

# ---------------------------------------------------------------- shared bits

STEPS = ['Experiment design', 'Your reads', 'Find the peaks', 'Read quality', 'Your samples', 'Quality check', 'Nearby genes',
         'Find changed regions', 'Motifs', 'Pathways', 'Report']
LATER = dict(zip(b.RAIL_NAMES, b.RAIL_LATER))
READS = '/data/encode-chip'
PROJ = '/data/projects/encode-ctcf'
PROJ_K27 = '/data/projects/encode-h3k27me3'
REF = '/scratch/sandhill-references'


def rail(states, sums, motifs=True):
    """Phase 1's rail: the steps after Read quality faint, as Bulk ATAC-seq's were (Q382); no Motifs for a histone mark (Q981)."""
    names = [n for n in STEPS if motifs or n != 'Motifs']
    rows = []
    for i, nm in enumerate(names):
        st = states[i] if i < len(states) else ('' if i < 4 else 'skip')
        su = sums[i] if i < len(sums) and sums[i] else LATER[nm]
        rows.append((st, f'{i + 1} {nm}', su))
    return rows


def guide(wid, project, facts, chips, rows, main, notes, ft, h=b.H):
    ch = ''.join(f'<span class="gchip">{ic(icon, "s12 mu")}<span>{c}</span></span>' for icon, c in chips)
    nt = f'<div class="notes">{notes}</div>' if notes else ''
    body = (f'<div class="guide"><div class="ghead"><span class="facts">{facts}</span><span class="grow"></span>{ch}</div>'
            f'<div class="gbody"><div class="rail" style="width:232px">{b.rail(rows)}</div><div class="gmain"><div class="gscroll"><div class="gin">'
            f'<div class="step"><div class="main">{main}</div>{nt}</div></div></div><div class="gfoot">{ft}</div></div></div></div>')
    return b.window(wid, project, body, b.TABS_GUIDE, h)


def crop(cid, width, main, notes=None, ft=None):
    """The Guide's middle cut out of the window: the step and its footer."""
    nt = f'<div class="notes">{notes}</div>' if notes else ''
    fh = f'<div class="gfoot">{ft}</div>' if ft else ''
    return (f'<div class="sh win crop" id="{cid}-win" style="width:{width}px"><div class="guide"><div class="gin">'
            f'<div class="step"><div class="main">{main}</div>{nt}</div></div>{fh}</div></div>')


def mk(kind):
    if kind == 'ok':
        return f'<span class="ok mk12">{ic("step.done", "s12")}</span>'
    if kind == 'warn':
        return f'<span class="warn mk12">{ic("warning", "s12")}</span>'
    if kind == 'no':
        return f'<span class="err mk12">{ic("step.failed", "s12")}</span>'
    if kind == 'busy':
        return '<span class="spin"></span>'
    return '<span class="mk12" style="width:12px"></span>'


def line(kind, text):
    return f'<div class="ck">{mk(kind)}<span>{text}</span></div>'


def mu(text, cls='ln'):
    return f'<span class="mu {cls}">{text}</span>'


def title(t):
    return f'<div class="gtitle">{t}</div>'


def prose(t):
    return f'<div class="prose line1">{t}</div>'


def foot(kind, msg, buttons):
    mark = {'ok': f'<span class="ok">{ic("step.done")}</span>', 'warn': f'<span class="warn">{ic("warning")}</span>',
            'ring': '<i class="ring"></i>', 'busy': '<span class="spin" style="margin:0 1px"></span>', 'none': ''}[kind]
    return f'<span class="msg">{mark}<span>{msg}</span></span>' + ''.join(buttons)


def facts(samples, controls, server='lab-server'):
    return f'ChIP-seq · human · {samples} samples and {controls} controls · on {server}'


# ---------------------------------------------------------------- Start an Analysis in phase 1 (Q1006)


def method_later():
    body = ('<div class="h2b">Which method made the libraries?</div>'
            '<span style="color:var(--wmu)">It decides which nf-core pipeline finds the peaks, what the control is, and what Read quality checks.</span>'
            '<span class="pillrow"><span class="pill">ChIP-seq</span><span class="pill on">CUT&amp;RUN</span><span class="pill">CUT&amp;Tag</span></span>'
            '<span style="color:var(--wmu)">CUT&amp;RUN: in whole cells or nuclei, the antibody guides an enzyme that cuts the DNA on both sides of the protein. '
            'Its control is IgG. nf-core/cutandrun will find the peaks: it comes in a later version of Sandhill. For now, ChIP-seq can be analysed here.</span>'
            f'<div class="brow">{btn("Back")}{btn("Continue", "pri dis")}</div>')
    return b.wel_window('method-later', body, 470)


def method_hidden():
    body = ('<div class="h2b">What kind of data?</div>' + b.OLD_KINDS +
            b.choice('ChIP-seq', 'Where a protein or a histone mark sits on the DNA, with input DNA as the control: nf-core/chipseq finds the peaks on a server, and the steps after it are in R.', True) +
            b.IMAGES_KIND + f'<div class="brow">{btn("Back")}</div>')
    return b.wel_window('method-hidden', body, 600)


# ---------------------------------------------------------------- Your reads

def F(code):
    return f'ENCFF{code}.fastq.gz'


CTCF = [
    dict(name='K562_CTCF_1', group='K562', rep=1, ab='CTCF', ctl='K562_input_1', reads='Single', files=F('201CTA'), size='0.70 GB'),
    dict(name='K562_CTCF_2', group='K562', rep=2, ab='CTCF', ctl='K562_input_2', reads='Single', files=F('202CTB'), size='0.85 GB'),
    dict(name='GM12878_CTCF_1', group='GM12878', rep=1, ab='CTCF', ctl='GM12878_input_1', reads='Single', files=F('203CTC'), size='0.92 GB'),
    dict(name='GM12878_CTCF_2', group='GM12878', rep=2, ab='CTCF', ctl='GM12878_input_2', reads='Single', files=F('204CTD'), size='0.94 GB'),
]
K27 = [
    dict(name='K562_K27me3_1', group='K562', rep=1, ab='H3K27me3', ctl='K562_input_1', reads='Single', files=F('211KMA'), size='0.70 GB'),
    dict(name='K562_K27me3_2', group='K562', rep=2, ab='H3K27me3', ctl='K562_input_2', reads='Single', files=F('212KMB'), size='1.21 GB'),
    dict(name='K562_K27me3_3', group='K562', rep=3, ab='H3K27me3', ctl='K562_input_3', reads='Single', files=F('213KMC'), size='3.40 GB'),
    dict(name='GM12878_K27me3_1', group='GM12878', rep=1, ab='H3K27me3', ctl='GM12878_input_1', reads='Single', files=F('214KMD'), size='1.40 GB'),
    dict(name='GM12878_K27me3_2', group='GM12878', rep=2, ab='H3K27me3', ctl='GM12878_input_2', reads='Single', files=F('215KME'), size='0.49 GB'),
]
INPUTS = [
    dict(name='K562_input_1', kind='Input DNA', reads='Single', files=F('221INA'), size='1.00 GB'),
    dict(name='K562_input_2', kind='Input DNA', reads='Single', files=F('222INB'), size='0.76 GB'),
    dict(name='K562_input_3', kind='Input DNA', reads='Paired', files=F('223INC') + ', ' + F('224IND'), size='0.77 GB'),
    dict(name='GM12878_input_1', kind='Input DNA', reads='Single', files=F('225INE'), size='0.48 GB'),
    dict(name='GM12878_input_2', kind='Input DNA', reads='Single', files=F('226INF'), size='0.45 GB'),
]
INPUT_WORD = 'Input DNA: what the antibody’s signal is measured against. Not compared between groups.'


def nf(v, cls='', dd=False, warn=False):
    w = ' w' if warn else ''
    return f'<span class="nf {cls}{w}{" dd" if dd else ""}">{v}{ic("chevron.down", "s12") if dd else ""}</span>'


def rtable(samples, controls, control_word=INPUT_WORD, guess=False):
    tag = '<span class="tagg">Guess</span>' if guess else ''
    body = ''
    for r in samples:
        off = r.get('off')
        ab_warn = r.get('ab') is None
        ab = nf('<span class="phd">Type it</span>', warn=True) if ab_warn else nf(r['ab'])
        if r.get('ctl') is None:
            ctl = nf('<span class="phd">Choose…</span>', dd=True, warn=True)
        else:
            ctl = nf(r['ctl'], dd=True)
        grp = nf(r['group'], warn=r.get('gwarn', False))
        body += (f'<tr class="{"off" if off else ""}"><td>{cbx(not off)}</td><td>{r["name"]}{tag if r.get("guess", guess) else ""}</td><td>{grp}</td>'
                 f'<td>{nf(r["rep"], "n")}</td><td>{ab}</td><td>{ctl}</td><td>{r["reads"]}</td><td class="mu">{r["files"]}</td>'
                 f'<td class="r">{r["size"]}</td><td>{ic("more")}</td></tr>')
    if controls:
        body += f'<tr class="subh"><td colspan="10">Controls<span>{control_word}</span></td></tr>'
        for r in controls:
            off = r.get('off')
            body += (f'<tr class="{"off" if off else ""}"><td>{cbx(not off)}</td><td>{r["name"]}{tag if guess else ""}</td><td class="mu">–</td><td class="mu">–</td>'
                     f'<td>{nf(r["kind"], dd=True)}</td><td class="mu">–</td><td>{r["reads"]}</td><td class="mu">{r["files"]}</td>'
                     f'<td class="r">{r["size"]}</td><td>{ic("more")}</td></tr>')
    cols = [58, 148, 84, 78, 100, 150, 60, None, 70, 26]
    cg = ''.join(f'<col style="width:{c}px">' if c else '<col>' for c in cols)
    head = (f'<th><span class="stt">{cbx()}Use</span></th><th>Sample</th><th>Group</th><th>Replicate</th><th>Antibody</th><th>Control</th>'
            '<th>Reads</th><th>Files</th><th class="r">Size</th><th></th>')
    return f'<div class="tbl"><table><colgroup>{cg}</colgroup><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>'


def about(on):
    kinds = [('CTCF', '4 samples'), ('H3K27me3', '5 samples')]
    pills = ''.join(f'<span class="pill{" on" if k == on else ""}">{k} · {n}</span>' for k, n in kinds)
    return (f'<div class="frow"><span>This analysis is about</span><span class="pills">{pills}</span>'
            '<span class="mu">One antibody in an analysis: another analysis from this folder can be about the other.</span></div>')


READS_EXPL = ('Check that Sandhill found each sample’s files, its group, its antibody and its control. They are set here, before the peaks are found: '
              'nf-core/chipseq finds each sample’s peaks against its control, and merges the peaks of one antibody.')
SHEET_CARD = scard('Sample sheet', '<span>encode-chip.csv</span><span class="mu">Sandhill’s sample sheet with antibody and control columns: '
                   'each file’s sample, group, replicate, antibody and control are used as written.</span>' + btn('Choose Another…'))
CHECKSUMS_NONE = scard('Checksums', '<span class="mu">None found beside the reads. A facility’s MD5 list there would be compared before the pipeline starts.</span>')
CHIPS = [('folder', 'encode-chip · 15 FASTQ files'), ('table', 'encode-chip.csv')]


def reads_ctcf():
    samples = CTCF + [dict(r, off=True) for r in K27]
    controls = [dict(r, off=r['name'] == 'K562_input_3') for r in INPUTS]
    main = (title('Your reads') + prose(READS_EXPL) + f'<span class="mu line1">{b.LINKED}</span>'
            f'<div style="font-weight:600">4 samples and 4 controls, single-end, 6.1 GB, in {READS}</div>'
            + b.ORGANISM + about('CTCF')
            + b.target_row('Transcription factor', 'Guessed from “CTCF”: sharp peaks, and the Motifs step applies.')
            + rtable(samples, controls))
    notes = ('<div class="checks">' + line('ok', 'Every sample and control has its reads: single-end, 36 or 51 bases long.')
             + line('ok', 'encode-chip.csv names each file’s sample, group, antibody and control: used as written.')
             + f'<span class="adv">The 5 H3K27me3 samples are left out of this analysis. K562_input_3 is no CTCF sample’s control, so it is left out too.</span></div>'
             '<div class="scards" style="margin-top:8px">'
             + scard('Groups', '<span class="mu">K562: replicates 1 and 2.<br>GM12878: replicates 1 and 2.</span><span class="mu">From encode-chip.csv. Type in a row to change it.</span>')
             + scard('Controls', '<span class="mu">K562_input_1 and K562_input_2 are the controls of K562’s samples, replicate by replicate; '
                     'GM12878_input_1 and GM12878_input_2 of GM12878’s.</span><span class="mu">Every sample needs a control: nf-core/chipseq finds no peaks without one.</span>')
             + SHEET_CARD + CHECKSUMS_NONE + '</div>')
    ft = foot('ok', 'Ready to continue', [btn('Continue', 'pri')])
    rows = rail(['skip', 'now'], ['Skipped: started from the reads', '4 samples and 4 controls, single-end, 6.1 GB'])
    return guide('reads-ctcf', 'encode-ctcf', facts(4, 4), CHIPS, rows, main, notes, ft, h=930)


def reads_k27():
    samples = K27 + [dict(r, off=True) for r in CTCF]
    main = (title('Your reads') + prose(READS_EXPL) + f'<span class="mu line1">{b.LINKED}</span>'
            f'<div style="font-weight:600">5 samples and 5 controls, single-end and one paired-end control, 10.7 GB, in {READS}</div>'
            + b.ORGANISM + about('H3K27me3')
            + b.target_row('Histone mark, broad', 'Guessed from “H3K27me3”: wide peaks, and no Motifs step.')
            + rtable(samples, INPUTS))
    notes = ('<div class="checks">' + line('ok', 'Every sample and control has its reads: single-end, 36 or 51 bases long; K562_input_3 is paired-end, 2×36.')
             + line('ok', 'encode-chip.csv names each file’s sample, group, antibody and control: used as written.')
             + '<span class="adv">The 4 CTCF samples are left out of this analysis.</span>'
             + '<span class="adv">For a wide mark ENCODE asks for 45 million usable reads per sample. Read quality says how many each one has.</span></div>'
             '<div class="scards" style="margin-top:8px">'
             + scard('Groups', '<span class="mu">K562: replicates 1, 2 and 3.<br>GM12878: replicates 1 and 2.</span><span class="mu">From encode-chip.csv. Type in a row to change it.</span>')
             + scard('Controls', '<span class="mu">K562_input_1, K562_input_2 and K562_input_3 are the controls of K562’s samples, replicate by replicate; '
                     'GM12878_input_1 and GM12878_input_2 of GM12878’s.</span><span class="mu">Every sample needs a control: nf-core/chipseq finds no peaks without one.</span>')
             + SHEET_CARD + CHECKSUMS_NONE + '</div>')
    ft = foot('ok', 'Ready to continue', [btn('Continue', 'pri')])
    return crop('reads-k27', 1280, main, notes, ft)


def reads_nothing():
    files = [('ENCFF201CTA', 'Single', '0.70 GB'), ('ENCFF202CTB', 'Single', '0.85 GB'), ('ENCFF221INA', 'Single', '1.00 GB'),
             ('ENCFF222INB', 'Single', '0.76 GB')]
    samples = [dict(name=n, group=n, rep=1, ab=None, ctl=None, reads=r, files=n + '.fastq.gz', size=s, guess=True) for n, r, s in files]
    main = (title('Your reads') + prose(READS_EXPL)
            + '<div style="font-weight:600">4 samples, single-end, 3.3 GB, in /data/encode-k562-ctcf</div>'
            + b.ORGANISM
            + '<div class="frow"><span>The antibody is against a</span><span class="pills"><span class="pill">Transcription factor</span>'
              '<span class="pill">Histone mark, sharp</span><span class="pill">Histone mark, broad</span></span><span class="mu">Type each sample’s antibody first.</span></div>'
            + rtable(samples, [], guess=True))
    notes = ('<div class="checks">'
             + line('warn', 'The file names say nothing about groups, antibodies or controls. Type them in each row, or choose a sample sheet that names them.')
             + line('warn', 'Every sample needs a control: nf-core/chipseq finds no peaks without one. Pick Input DNA in a file’s Antibody menu to make it a control.')
             + '</div><div class="scards" style="margin-top:8px">'
             + scard('Sample sheet', '<span class="mu">None found beside the reads. A sheet can name each file’s sample, group, replicate, antibody and control.</span>' + btn('Choose a Sample Sheet…'))
             + '</div>')
    ft = foot('warn', 'Give each sample its antibody and control to continue.', [btn('Continue', 'pri dis')])
    return crop('reads-nothing', 1240, main, notes, ft)


def reads_short():
    names = [('MCF7_Veh_ER_1', 'Vehicle', 1, 'MCF7_Veh_input', '0.9 GB'), ('MCF7_Veh_ER_2', 'Vehicle', 2, 'MCF7_Veh_input', '1.0 GB'),
             ('MCF7_E2_ER_1', 'E2', 1, 'MCF7_E2_input', '1.1 GB'), ('MCF7_E2_ER_2', 'E2', 2, 'MCF7_E2_input', '0.6 GB')]
    samples = [dict(name=n, group=g, rep=r, ab='ER', ctl=c, reads='Single', files=n + '_S1_R1_001.fastq.gz', size=s, off=n == 'MCF7_E2_ER_2')
               for n, g, r, c, s in names]
    controls = [dict(name='MCF7_Veh_input', kind='Input DNA', reads='Single', files='MCF7_Veh_input_S5_R1_001.fastq.gz', size='1.2 GB'),
                dict(name='MCF7_E2_input', kind='Input DNA', reads='Single', files='MCF7_E2_input_S6_R1_001.fastq.gz', size='1.1 GB')]
    main = (title('Your reads') + '<div style="font-weight:600">4 samples and 2 controls, single-end, 5.9 GB, in /data/mcf7-er-chip</div>'
            + b.target_row('Transcription factor', 'Guessed from “ER”: sharp peaks, and the Motifs step applies.')
            + rtable(samples, controls))
    notes = ('<div class="checks">'
             + line('warn', 'MCF7_E2_ER_2’s reads are 25 bases long. BWA can’t place reads shorter than about 30 bases, so none of them would be left: '
                    'it is unticked. Tick it to keep it anyway.')
             + line('ok', 'The other samples and the controls have reads of 50 bases.') + '</div>')
    ft = foot('ok', 'Ready to continue', [btn('Continue', 'pri')])
    return crop('reads-short', 1240, main, notes, ft)


# ---------------------------------------------------------------- Find the peaks: the review

PEAKS_EXPL = ('nf-core/chipseq 2.2.0dev with nf-core’s defaults and sharp peaks: Trim Galore trims each sample’s and each control’s reads, BWA aligns them '
              'to the human genome, and MACS3 finds each sample’s peaks against its control. Reads in problem regions, duplicates and reads placed in '
              'several places are left out first. Your FASTQ files are only read, never changed.')


def will_happen():
    lines = [('device.linux', 'On lab-server, at low priority, with 16 of its 32 cores. You can close Sandhill or this Mac: the pipeline goes on.'),
             ('doc.download', 'First, once on lab-server: the pipeline and the images of its tools Bulk ATAC-seq didn’t already fetch, asked before anything installs or downloads.'),
             ('history', 'Then about 1½ to 2½ hours for the 4 samples and 4 controls. The BWA index Bulk ATAC-seq built is used, so nothing is built.')]
    return '<div class="wh">' + ''.join(f'<div class="whl">{ic(i, "s12")}<span>{t}</span></div>' for i, t in lines) + '</div>'


def makes():
    def it(n, d):
        return f'<div class="it"><i></i><span><b>{n}</b><span class="mu">{d}</span></span></div>'
    return ('<div class="makes"><span class="h">What this step makes</span><span class="g">Tables</span>'
            + it('Peak counts', 'One row per merged peak, named by its place (chr1:10001-10500), and a column of whole numbers per sample; controls have none. The table Your samples will open.')
            + it('Library sizes', 'Each sample’s usable reads, used to normalise.')
            + '<span class="g">Files</span>'
            + it('Peaks', 'Each sample’s sharp peaks, found against its control, with their summits; and CTCF’s merged peaks.')
            + it('Tracks', 'Coverage per sample and per control, scaled to 1 million mapped reads, for the Signal tab.')
            + it('Alignments', 'A filtered BAM file per sample and per control, with its index.')
            + it('Reports', 'nf-core’s MultiQC page.') + '</div>')


FILES = [
    ('samplesheet.csv',
     'sample,fastq_1,fastq_2,replicate,antibody,control,control_replicate\n'
     f'K562,{READS}/ENCFF201CTA.fastq.gz,,1,CTCF,K562_input,1\n'
     f'K562,{READS}/ENCFF202CTB.fastq.gz,,2,CTCF,K562_input,2\n'
     f'GM12878,{READS}/ENCFF203CTC.fastq.gz,,1,CTCF,GM12878_input,1\n'
     f'GM12878,{READS}/ENCFF204CTD.fastq.gz,,2,CTCF,GM12878_input,2\n'
     f'K562_input,{READS}/ENCFF221INA.fastq.gz,,1,,,\n'
     f'K562_input,{READS}/ENCFF222INB.fastq.gz,,2,,,\n'
     f'GM12878_input,{READS}/ENCFF225INE.fastq.gz,,1,,,\n'
     f'GM12878_input,{READS}/ENCFF226INF.fastq.gz,,2,,,',
     'A control is a row with no antibody and no control. Sandhill keeps the map from these names back to yours.'),
    ('params.yaml',
     '# nf-core/chipseq 2.2.0dev parameters, written by Sandhill. nf-core\'s defaults apply to everything else.\n'
     f'input: "{PROJ}/pipeline/samplesheet.csv"\n'
     f'outdir: "{PROJ}/results/pipeline"\n'
     f'fasta: "{REF}/human-50/sources/GRCh38.primary_assembly.genome.fa.gz"\n'
     f'gtf: "{REF}/human-50/chipseq/genes.on_assembly.gtf.gz"\n'
     f'blacklist: "{REF}/human-50/chipseq/ENCFF356LFX.on_assembly.bed.gz"\n'
     f'bwa_index: "{REF}/human-50/bwa-0.7.19-atacseq-2.2.0dev/index"\n'
     'macs_gsize: 2708135512\n'
     'narrow_peak: true\n'
     'save_reference: true\n'
     'multiqc_title: "encode-ctcf"', None),
]


def review(show_files=False):
    L = ['<span class="rhead">Find peaks in 4 samples against 4 controls with nf-core/chipseq on lab-server, after setting up what it needs.</span>',
         '<span class="rsect">lab-server</span>',
         line('ok', 'Intel/AMD Linux, 32 cores: uses 16, at low priority.'),
         line('ok', '128 GB of memory: the pipeline may use 120 GB; BWA needs about 6 GB for the human genome.'),
         line('ok', '2.1 TB free on /data, where the analysis is: the work folder and the results need about 70 GB.'),
         line('ok', '1.6 TB free on /scratch, the reference folder: the tools’ images need about 5.6 GB, and Apptainer about 10 GB more while it converts them, the first time.'),
         line('ok', 'Apptainer 1.4.5 runs each tool in its container, as you.'),
         '<span class="rsect">Nextflow</span>', line('ok', 'sandhill-nextflow: ready (Nextflow 26.10.7, Java 21).'),
         '<span class="rsect">Pipeline</span>',
         '<span class="ln">nf-core/chipseq 2.2.0dev at commit fa365ec, with nf-core’s defaults and sharp peaks: from GitHub with its plugin, kept in ~/.sandhill/nextflow.</span>',
         mu(f'The tools’ images, 18 sealed bundles fetched by Nextflow the first time each tool runs: about 5.6 GB, kept in {REF}/images. The other 6 are there already, from Bulk ATAC-seq.'),
         '<span class="rsect">Samples and controls</span>',
         '<span class="ln">CTCF, a transcription factor: sharp peaks, MACS3’s narrow peaks. Each sample’s peaks are found against its control:</span>',
         mu('K562_CTCF_1 against K562_input_1 · K562_CTCF_2 against K562_input_2 · GM12878_CTCF_1 against GM12878_input_1 · GM12878_CTCF_2 against GM12878_input_2.'),
         '<span class="rsect">Reference</span>',
         line('ok', f'Human, GENCODE 50 (GRCh38.p14): the genome and the annotation are ready, in {REF}.'),
         line('ok', 'ENCODE’s GRCh38 problem regions (ENCFF356LFX), shipped with Sandhill; it and the annotation are cut to the genome’s own sequences.'),
         line('ok', 'BWA index: kept (5.4 GB, built 2026-12-06 by gm12878-k562’s Bulk ATAC-seq run). ChIP-seq uses the same one.'),
         '<span class="ln">Effective genome size: 2,708,135,512, deepTools’ value for 50-base reads, the nearest to the shortest reads here (36 bases).</span>',
         '<span class="rsect">Work folder</span>',
         f'<div class="brow nowrap"><span class="grow">{PROJ}/work <span class="mu">· 2.1 TB free</span></span>{btn("Change…")}</div>',
         mu('Nextflow’s working files, about 5 times the reads: 31 GB here. They stay until you delete them, so Continue Finding Peaks can reuse finished steps.'),
         '<span class="rsect">In all</span>',
         mu('About 5.6 GB to download · 2.1 TB free · about 1½ to 2½ hours'),
         mu('Downloads come from GitHub, Nextflow’s plugin registry, and the image registries at Seqera and Quay. Nothing here needs an administrator’s password.'),
         mu('Sizes, times and the server line (8 cores, 32 GB) are first estimates until a run on lab-server measures them.'),
         f'<div class="brow nowrap"><span class="grow mu">The files: samplesheet.csv, params.yaml, sandhill.config and run-pipeline.sh, which runs the pipeline without Sandhill too.</span>'
         f'{btn("Hide the Files" if show_files else "Show the Files")}</div>']
    if show_files:
        for name, text, note in FILES:
            L.append(f'<span class="fname">{name}</span><div class="cmd">{text}</div>' + (mu(note) if note else ''))
        L.append(mu('And sandhill.config, the limits file, and run-pipeline.sh, with the pinned commit fa365ecb, as for Bulk ATAC-seq.'))
    L.append(f'<div class="brow r">{btn("Cancel")}{btn("Set Up and Find Peaks", "pri")}</div>')
    return '<div class="rbox">' + ''.join(L) + '</div>'


def before():
    main = title('Find the peaks') + prose(PEAKS_EXPL) + will_happen() + review() + makes()
    ft = foot('none', 'Run this step to continue.', [btn('Change…'), btn('Set Up and Find Peaks', 'pri')])
    return crop('review', 860, main, None, ft)


def files_shown():
    r = review(True)
    start = r.find('<span class="rsect">In all</span>')
    main = title('Find the peaks') + '<div class="rbox">' + r[start:]
    return crop('files', 860, main)


# ---------------------------------------------------------------- Find the peaks: running, failures, done


def state_cell(s):
    if s == 'Done':
        return f'<span class="stt">{mk("ok")}Done</span>'
    if s in ('Waiting', 'Stopped'):
        return f'<span class="mu">{s}</span>'
    if s.startswith('Failed'):
        return f'<span class="stt">{mk("no")}{s}</span>'
    return f'<span class="stt"><span class="spin"></span>{s}</span>'


RUN_S = [('K562_CTCF_1', 'K562', 'K562_input_1', '19.7 M', '15.9 M', '52,310'), ('K562_CTCF_2', 'K562', 'K562_input_2', '16.4 M', '14.1 M', '49,877'),
         ('GM12878_CTCF_1', 'GM12878', 'GM12878_input_1', '17.9 M', '15.2 M', '44,120'), ('GM12878_CTCF_2', 'GM12878', 'GM12878_input_2', '29.9 M', '21.8 M', '46,905')]
RUN_C = [('K562_input_1', '27.6 M', '22.9 M'), ('K562_input_2', '20.9 M', '17.3 M'), ('GM12878_input_1', '10.7 M', '9.1 M'), ('GM12878_input_2', '10.0 M', '8.6 M')]


def run_table(states, cstates, study):
    rows = ''
    for (n, g, c, reads, use, peaks), s in zip(RUN_S, states):
        done = s == 'Done'
        rows += (f'<tr><td>{n}</td><td>{g}</td><td>{c}</td><td>{state_cell(s)}</td><td class="r">{"" if s == "Waiting" else reads}</td>'
                 f'<td class="r">{use if done or s in ("Finding peaks", "Measuring quality") else ""}</td><td class="r">{peaks if done else ""}</td></tr>')
    rows += '<tr class="subh"><td colspan="7">Controls<span>Aligned and filtered like the samples; no peaks of their own.</span></td></tr>'
    for (n, reads, use), s in zip(RUN_C, cstates):
        rows += (f'<tr><td>{n}</td><td class="mu">–</td><td class="mu">–</td><td>{state_cell(s)}</td><td class="r">{"" if s == "Waiting" else reads}</td>'
                 f'<td class="r">{use if s in ("Done", "Measuring quality") else ""}</td><td class="r mu">–</td></tr>')
    rows += '<tr class="subh"><td colspan="3">The study</td><td colspan="4">State</td></tr>'
    for name, s in zip(['Merging the peaks and counting', 'Comparing the samples', 'Making the report'], study):
        rows += f'<tr><td colspan="3">{name}</td><td colspan="4">{state_cell(s)}</td></tr>'
    cols = [150, 82, 132, 150, 80, 100, 72]
    cg = ''.join(f'<col style="width:{c}px">' for c in cols)
    head = ('<th>Sample</th><th>Group</th><th>Control</th><th>State</th><th class="r">Reads</th><th class="r">Usable reads</th><th class="r">Peaks</th>')
    return f'<div class="tbl run"><table><colgroup>{cg}</colgroup><thead><tr>{head}</tr></thead><tbody>{rows}</tbody></table></div>'


def top(t, sub=None):
    return f'<div class="top"><span>{t}</span>' + (f'<span class="mu">{sub}</span>' if sub else '') + '</div>'


BWA_SHARED = line('ok', 'Human reference GENCODE 50: the BWA index Bulk ATAC-seq built on 6 December, kept for later runs. Nothing was built.')


def running():
    main = (title('Find the peaks') + prose(PEAKS_EXPL)
            + top('2 of 4 samples and 3 of 4 controls done · 1 finding peaks · 1 filtering · 1 aligning · 58m so far · about 40m left') + BWA_SHARED
            + run_table(['Done', 'Done', 'Finding peaks', 'Filtering'], ['Done', 'Done', 'Done', 'Aligning'], ['Waiting', 'Waiting', 'Waiting']))
    ft = foot('busy', 'Finding peaks: 2 of 4 samples done', [btn('Show Log'), btn('Stop')])
    return crop('running', 860, main, None, ft)


def work_row(gb):
    return (f'<div class="brow nowrap" style="max-width:560px"><span class="grow mu">The work folder keeps the finished steps: {gb} GB in {PROJ}/work.</span>'
            f'{btn(f"Delete the Work Folder ({gb} GB)…")}</div>')


def err(t):
    return f'<span class="err ln">{t}</span>'


def failures():
    cards = [
        ('fail-model',
         top('The pipeline stopped. 3 of 4 samples are done.')
         + err('MACS3 couldn’t find enough clear peaks in GM12878_CTCF_2 to measure its fragment length. Its antibody may have pulled down little.')
         + mu('Continue with 200 Bases tells MACS3 that this sample’s fragments are 200 bases long, nf-core’s length for its tracks, and finds its peaks again; '
              'the other samples and the finished steps are kept. Or leave the sample out.')
         + f'<div class="brow">{btn("Leave Out a Sample…")}{btn("Show the Step’s Log")}</div>' + work_row(27),
         foot('warn', 'MACS3 couldn’t measure GM12878_CTCF_2’s fragment length.', [btn('Show Log'), btn('Continue with 200 Bases', 'pri')])),
        ('fail-nopeaks',
         top('The pipeline stopped. 3 of 4 samples are done.')
         + err('No peaks were found in K562_CTCF_2 against its control, K562_input_2. Its antibody may have pulled down little.')
         + mu('Look at Read quality or leave this sample out and Continue Finding Peaks.')
         + f'<div class="brow">{btn("Leave Out a Sample…")}{btn("Show the Step’s Log")}</div>' + work_row(29),
         foot('warn', 'No peaks were found in K562_CTCF_2.', [btn('Show Log')])),
        ('fail-control',
         top('The pipeline stopped. 2 of 4 samples are done.')
         + err('ENCFF222INB.fastq.gz, the reads of K562_input_2, ends in the middle of a read. It was probably not copied completely.')
         + mu('K562_CTCF_2 needs it as its control. Replace the file and Continue Finding Peaks, or choose another control for K562_CTCF_2 in Your reads.')
         + f'<div class="brow">{btn("Choose Another Control…")}{btn("Show the Step’s Log")}</div>' + work_row(18),
         foot('warn', 'K562_input_2’s reads end in the middle of a read.', [btn('Show Log'), btn('Continue Finding Peaks', 'pri')])),
        ('fail-short',
         top('The pipeline stopped. 3 of 4 samples are done.')
         + err('No reads of MCF7_E2_ER_2 were left after aligning: its reads are 25 bases long, and BWA can’t place reads shorter than about 30 bases.')
         + mu('Leave this sample out and Continue Finding Peaks.')
         + f'<div class="brow">{btn("Leave Out a Sample…")}{btn("Show the Step’s Log")}</div>',
         foot('warn', 'No reads of MCF7_E2_ER_2 were left after aligning.', [btn('Show Log')])),
    ]
    return '<div style="display:flex;flex-direction:column;gap:16px;width:max-content">' + ''.join(crop(cid, 760, body, None, ft) for cid, body, ft in cards) + '</div>'


def done():
    res = ('<span>Found peaks in 4 of 4 samples in 2h 04m: 44,120 to 52,310 peaks each against their controls, and 61,488 merged CTCF peaks, counted in every sample.</span>'
           '<div class="tiles"><div class="tile"><b>4</b><span>Samples</span></div><div class="tile"><b>4</b><span>Controls</span></div>'
           '<div class="tile"><b>61,488</b><span>Peaks</span></div><div class="tile"><b>2h 04m</b><span>Time</span></div></div>'
           f'<div class="brow" style="max-width:560px">{ic("table")}<span class="grow">Peak counts</span>{btn("Open Table")}</div>')

    def krow(icon, t, d, button=''):
        return f'<div class="krow">{ic(icon)}<span class="t"><span>{t}</span><span class="mu">{d}</span></span>{button}</div>'
    kept = ('<div class="chd">Files the run kept</div><div class="kbox">'
            + krow('folder', 'Alignments', 'A filtered BAM file per sample and per control, with its index, in results/pipeline/bwa. The peaks, tracks and counts don’t need them.', btn('Delete the Alignments (5.9 GB)…'))
            + krow('signal', 'Tracks and peaks', 'Each sample’s and each control’s track, and each sample’s sharp peaks, in results/pipeline/bwa: 0.9 GB, for the Signal tab.')
            + krow('folder', 'Genome copy', 'nf-core’s copy of the genome, in results/pipeline/genome: 3.1 GB. Motifs will read sequences from it.')
            + krow('folder', 'Work folder', f'Nextflow’s working files, in {PROJ}/work. The peaks and counts don’t need them; only Continue Finding Peaks would.', btn('Delete the Work Folder (31 GB)…'))
            + '</div>')
    notes = ('<div class="checks">' + line('ok', 'The peak counts are featureCounts’ whole numbers, one column per sample in your names. Controls have no column.')
             + line('ok', f'BWA index: the one Bulk ATAC-seq built, kept in {REF}. Nothing was built.')
             + line('ok', 'Each peak is named by its place, such as chr1:10001-10500, so the names stay the same if the pipeline runs again.') + '</div>'
             '<div class="look" style="margin-top:8px"><b>What to look at</b><span>Read quality, the next step: how good each sample’s library is, by ENCODE’s marks.</span></div>')
    main = title('Find the peaks') + res
    ft = foot('ok', 'Ready to continue', [btn('Continue', 'pri')])
    body = crop('done', 1240, main, notes, ft)
    # The kept files sit under the two columns, as in the built page.
    return body.replace('</div></div></div><div class="gfoot">', f'</div></div>{kept}</div><div class="gfoot">', 1)


# ---------------------------------------------------------------- Read quality


def fingerprint(samples, leg):
    x0, y0, x1, y1 = 60, 14, 466, 268
    out = [b.axes(x0, y0, x1, y1, 'Genome, from the emptiest places to the fullest', 'Share of the sample’s reads'),
           b.xticks(x0, x1, y1, [(0, '0'), (.25, '25%'), (.5, '50%'), (.75, '75%'), (1, '100%')]),
           b.yticks(x0, y0, y1, [(0, '0'), (.5, '50%'), (1, '100%')]),
           f'<line x1="{x0}" y1="{y1}" x2="{x1}" y2="{y0}" stroke="#bbb" stroke-width=".8" stroke-dasharray="3 3"/>']
    for _name, col, bend, dash in samples:
        pts = [(x0 + (i / 100) * (x1 - x0), y1 - (i / 100) ** bend * (y1 - y0)) for i in range(101)]
        out.append(b.polyline(pts, col, 1.6, dash))
    out.append(b.legend(leg))
    return b.fig_frame(''.join(out))


def crosscor(samples, read_len, frag, leg, width=46):
    x0, y0, x1, y1 = 60, 14, 466, 268
    out = [b.axes(x0, y0, x1, y1, 'Shift between the two strands (bases)', 'Cross-correlation'),
           b.xticks(x0, x1, y1, [(0, '0'), (100, '100'), (200, '200'), (300, '300'), (400, '400')])]
    for _name, col, height, phantom, dash in samples:
        pts = []
        for sft in range(0, 401, 4):
            v = .30 + height * math.exp(-.5 * ((sft - frag) / width) ** 2) + phantom * math.exp(-.5 * ((sft - read_len) / 7) ** 2) - .00018 * sft
            pts.append((x0 + sft / 400 * (x1 - x0), y1 - v * (y1 - y0)))
        out.append(b.polyline(pts, col, 1.6, dash))
    for x_bp, lab, anchor, dx in [(frag, 'fragment length', 'start', 4), (read_len, 'read length', 'end', -4)]:
        x = x0 + x_bp / 400 * (x1 - x0)
        out.append(f'<line x1="{x:.0f}" x2="{x:.0f}" y1="{y0}" y2="{y1}" stroke="#999" stroke-width=".7" stroke-dasharray="2 3"/>'
                   f'<text x="{x + dx:.0f}" y="{y0 + 13}" font-size="10.5" fill="#444" text-anchor="{anchor}">{lab}</text>')
    out.append(b.legend(leg))
    return b.fig_frame(''.join(out))


def bars(names, values, colours, ylab, ymax, ticks, lines, leg):
    x0, y0, x1, y1 = 60, 14, 466, 258
    out = [b.axes(x0, y0, x1, y1, '', ylab), b.yticks(x0, y0, y1, ticks)]
    bw = (x1 - x0 - 12) / len(names)
    for i, (nm, v, c) in enumerate(zip(names, values, colours)):
        x = x0 + 8 + i * bw
        hh = min(v, ymax) / ymax * (y1 - y0)
        out.append(f'<rect x="{x:.1f}" y="{y1 - hh:.1f}" width="{bw - 8:.1f}" height="{hh:.1f}" fill="{c}" fill-opacity=".9"/>')
        out.append(f'<text font-size="10" fill="#333" text-anchor="end" transform="translate({x + bw / 2:.1f},{y1 + 10}) rotate(-38)">{nm}</text>')
    for v, lab in lines:
        y = y1 - v / ymax * (y1 - y0)
        out.append(f'<line x1="{x0}" x2="{x1}" y1="{y:.1f}" y2="{y:.1f}" stroke="#444" stroke-width=".8" stroke-dasharray="4 3"/>'
                   f'<rect x="{x1 - 7 * len(lab) - 9:.0f}" y="{y - 15:.1f}" width="{7 * len(lab) + 6}" height="13" fill="#fff" fill-opacity=".85"/>'
                   f'<text x="{x1 - 6}" y="{y - 4:.1f}" font-size="10.5" fill="#444" text-anchor="end">{lab}</text>')
    out.append(b.legend(leg))
    return b.fig_frame(''.join(out))


def qtable(head, rows, widths, sub, crow):
    return b.qtable(head, rows, widths, sub, crow)


SINGLE = 'Every sample is single-end: fragment sizes can’t be measured, and nf-core stretches each read to 200 bases for the tracks.'


def quality(wid, project, fct, rows, sentence, tiles, figs, table, checks, advis, look, leave_out, h, single=SINGLE):
    tl = ''.join('<div class="tile"><b' + (' class="warn"' if w else '') + f'>{v}</b><span>{lab}</span></div>' for v, lab, w in tiles)
    grid = ''.join(b.cell(svg, name, 418) for svg, name in figs)
    reports = (f'<div class="brow">{btn("Open MultiQC’s Report")}<span class="mu">Every tool’s measurements and figures, in the Viewer.</span></div>'
               f'<div class="brow">{btn("Show the Signal")}<span class="mu">Each group’s signal along the genome, with its controls in grey, in a tab beside the Guide.</span></div>')
    single = mu(single, 'line1')
    method = ('<div class="mlist">'
              '<span>NSC and RSC come from the strand cross-correlation: ENCODE’s guidelines flag NSC under 1.05 and RSC under 0.8.</span>'
              '<span>Not duplicates stands in for ENCODE’s library complexity (NRF): above 0.9 is ideal, 0.8 to 0.9 compliant, 0.5 to 0.8 acceptable.</span>'
              '<span>Reads in peaks counts each read once across the antibody’s merged peaks.</span></div>')
    main = (title('Read quality') + prose('How good each library is, before its peaks are trusted: enough reads, few copies, and signal that stands out of the control’s.')
            + f'<span class="line1">{sentence}</span><div class="tiles">{tl}</div><div class="grid" style="max-width:860px">{grid}</div>'
            + single + table + reports + method)
    notes = ('<div class="checks">' + checks + ''.join(f'<span class="adv">{a}</span>' for a in advis)
             + (f'<div class="brow">{btn("Leave Out a Sample…")}</div>' if leave_out else '') + '</div>'
             f'<div class="look" style="margin-top:8px"><b>What to look at</b><span>{look}</span></div>')
    ft = foot('ok', 'Read quality is the last step for now.', [])
    return guide(wid, project, fct, [], rows, main, notes, ft, h)


def quality_ctcf():
    names = ['K562_CTCF_1', 'K562_CTCF_2', 'GM12878_CTCF_1', 'GM12878_CTCF_2', 'K562_input_1', 'K562_input_2', 'GM12878_input_1', 'GM12878_input_2']
    cols = [C0, C0, C1, C1, CG, CG, CG, CG]
    leg = [('K562', C0), ('GM12878', C1), ('Input DNA', CG)]
    figs = [
        (fingerprint([('K562_input_1', CG, 1.30, None), ('GM12878_input_1', CG, 1.36, '5 3'), ('K562_CTCF_1', C0, 3.2, None), ('K562_CTCF_2', C0, 3.6, '5 3'),
                      ('GM12878_CTCF_1', C1, 2.8, None), ('GM12878_CTCF_2', C1, 2.4, '5 3')], leg), 'Fingerprint'),
        (crosscor([('K562_input_1', CG, .02, .16, None), ('K562_CTCF_1', C0, .40, .14, None), ('K562_CTCF_2', C0, .46, .10, '5 3'),
                   ('GM12878_CTCF_1', C1, .34, .12, None), ('GM12878_CTCF_2', C1, .27, .15, '5 3')], 36, 215, leg), 'Strand cross-correlation'),
        (bars(names[:4], [18.4, 21.2, 15.6, 12.9], cols[:4], 'Reads in peaks (%)', 25, [(0, '0'), (5, '5'), (10, '10'), (15, '15'), (20, '20'), (25, '25')],
              [(1, '1%')], leg[:2]), 'Reads in peaks'),
        (bars(names, [15.9, 14.1, 15.2, 21.8, 22.9, 17.3, 9.1, 8.6], cols, 'Usable reads (millions)', 25, [(0, '0'), (5, '5'), (10, '10'), (15, '15'), (20, '20'), (25, '25')],
              [(20, '20 million (ENCODE)'), (10, '10 million')], leg), 'Usable reads'),
    ]
    head = ['Sample', 'Reads', 'Read length', 'Aligned', 'Usable reads', 'Not duplicates', 'Reads in peaks', 'NSC', 'RSC', 'Peaks']
    dot = b.dot
    rows = [[dot(C0) + 'K562_CTCF_1', '19.7 M', '36', '96.8%', '15.9 M', '0.88', '18.4%', '2.41', '1.62', '52,310'],
            [dot(C0) + 'K562_CTCF_2', '16.4 M', '51', '97.9%', '14.1 M', '0.91', '21.2%', '2.86', '1.71', '49,877'],
            [dot(C1) + 'GM12878_CTCF_1', '17.9 M', '51', '98.1%', '15.2 M', '0.92', '15.6%', '1.98', '1.44', '44,120'],
            [dot(C1) + 'GM12878_CTCF_2', '29.9 M', '36', '96.5%', '21.8 M', '0.79', '12.9%', '1.74', '1.21', '46,905']]
    crow = [[dot(CG) + 'K562_input_1', '27.6 M', '36', '97.2%', '22.9 M', '0.93', ('–', 'mu'), '1.02', '0.34', ('–', 'mu')],
            [dot(CG) + 'K562_input_2', '20.9 M', '36', '97.0%', '17.3 M', '0.94', ('–', 'mu'), '1.01', '0.29', ('–', 'mu')],
            [dot(CG) + 'GM12878_input_1', '10.7 M', '51', '98.0%', '9.1 M', '0.95', ('–', 'mu'), '1.01', '0.41', ('–', 'mu')],
            [dot(CG) + 'GM12878_input_2', '10.0 M', '51', '97.8%', '8.6 M', '0.95', ('–', 'mu'), '1.02', '0.38', ('–', 'mu')]]
    table = qtable(head, rows, [None, 76, 88, 66, 96, 104, 108, 48, 48, 62], 'Input DNA has no peaks of its own; its numbers show the background.', crow)
    checks = (line('ok', 'Every sample has 10 million usable reads or more, and more than 1% of its reads in peaks.')
              + line('ok', 'Every sample’s NSC and RSC are above ENCODE’s lines, 1.05 and 0.8: its reads pile up on both sides of CTCF’s places.')
              + line('ok', 'Every sample has peaks within a third of the study’s median.'))
    advis = ['K562_CTCF_1, K562_CTCF_2 and GM12878_CTCF_1 have 14.1 to 15.9 million usable reads: under ENCODE’s 20 million for a transcription factor, what ENCODE calls low read depth.',
             'GM12878_CTCF_2’s not duplicates, 0.79, is in ENCODE’s acceptable band (0.5 to 0.8).',
             'K562_CTCF_1 and GM12878_CTCF_2 have 36-base reads, under ENCODE’s 50: fewer of them place in only one spot.',
             'Both GM12878 controls have fewer usable reads (9.1 and 8.6 million) than the samples they serve.',
             'The controls’ NSC near 1 and RSC of 0.29 to 0.41 are as input DNA should be: it has no protein for reads to pile up around.']
    look = ('in the fingerprint, an antibody’s line should bend away from its control’s: the more it bends, the more of its reads sit in few places. '
            'In the cross-correlation, the hill at the fragment length should stand above the one at the read length. '
            'CTCF sits on much the same places in every cell line, so K562 and GM12878 should look alike.')
    rows_rail = rail(['skip', 'ok', 'ok', 'on'], ['Skipped: started from the reads', '4 samples and 4 controls, single-end, 6.1 GB', 'Peaks in 4 of 4 samples in 2h 04m', 'No warnings'])
    return quality('quality-ctcf', 'encode-ctcf', facts(4, 4), rows_rail,
                   '4 samples and 4 controls, 10.0 to 29.9 million reads each; 14.1 to 21.8 million usable in the samples; 12.9 to 21.2% of reads in peaks.',
                   [('15.6 M', 'Median usable reads', False), ('17.0%', 'Median reads in peaks', False), ('0', 'Warnings', False)],
                   figs, table, checks, advis, look, False, 1400)


def quality_k27():
    names = ['K562_K27me3_1', 'K562_K27me3_2', 'K562_K27me3_3', 'GM12878_K27me3_1', 'GM12878_K27me3_2', 'K562_input_1', 'K562_input_2', 'K562_input_3',
             'GM12878_input_1', 'GM12878_input_2']
    cols = [C0, C0, C0, C1, C1, CG, CG, CG, CG, CG]
    leg = [('K562', C0), ('GM12878', C1), ('Input DNA', CG)]
    figs = [
        (fingerprint([('K562_input_1', CG, 1.30, None), ('GM12878_input_1', CG, 1.34, '5 3'), ('K562_K27me3_1', C0, 1.75, None), ('K562_K27me3_3', C0, 1.95, '5 3'),
                      ('GM12878_K27me3_1', C1, 2.15, None), ('GM12878_K27me3_2', C1, 1.6, '5 3')], leg), 'Fingerprint'),
        (crosscor([('K562_input_1', CG, .02, .16, None), ('K562_K27me3_1', C0, .05, .15, None), ('K562_K27me3_3', C0, .07, .13, '5 3'),
                   ('GM12878_K27me3_1', C1, .08, .12, None), ('GM12878_K27me3_2', C1, .04, .16, '5 3')], 36, 190, leg, width=90), 'Strand cross-correlation'),
        (bars(names[:5], [21.4, 24.9, 27.3, 33.1, 29.4], cols[:5], 'Reads in peaks (%)', 40, [(0, '0'), (10, '10'), (20, '20'), (30, '30'), (40, '40')],
              [(1, '1%')], leg[:2]), 'Reads in peaks'),
        (bars(names, [14.2, 19.8, 61.5, 23.6, 8.1, 22.9, 17.3, 12.9, 9.1, 8.6], cols, 'Usable reads (millions)', 70,
              [(0, '0'), (10, '10'), (20, '20'), (30, '30'), (40, '40'), (50, '50'), (60, '60'), (70, '70')],
              [(45, '45 million (ENCODE)'), (20, '20 million')], leg), 'Usable reads'),
    ]
    head = ['Sample', 'Reads', 'Read length', 'Aligned', 'Usable reads', 'Not duplicates', 'Reads in peaks', 'NSC', 'RSC', 'Peaks']
    dot = b.dot
    rows = [[dot(C0) + 'K562_K27me3_1', '19.3 M', '36', '95.1%', ('14.2 M', 'w'), '0.86', '21.4%', '1.04', '0.62', '31,204'],
            [dot(C0) + 'K562_K27me3_2', '24.7 M', '51', '97.6%', ('19.8 M', 'w'), '0.83', '24.9%', '1.05', '0.71', '34,882'],
            [dot(C0) + 'K562_K27me3_3', '93.3 M', '36', '96.0%', '61.5 M', '0.62', '27.3%', '1.06', '0.88', '41,377'],
            [dot(C1) + 'GM12878_K27me3_1', '28.8 M', '51', '97.9%', '23.6 M', '0.88', '33.1%', '1.07', '0.93', '22,615'],
            [dot(C1) + 'GM12878_K27me3_2', '10.3 M', '51', '97.7%', ('8.1 M', 'w'), '0.90', '29.4%', '1.03', '0.55', ('9,904', 'w')]]
    crow = [[dot(CG) + 'K562_input_1', '27.6 M', '36', '97.2%', '22.9 M', '0.93', ('–', 'mu'), '1.02', '0.34', ('–', 'mu')],
            [dot(CG) + 'K562_input_2', '20.9 M', '36', '97.0%', '17.3 M', '0.94', ('–', 'mu'), '1.01', '0.29', ('–', 'mu')],
            [dot(CG) + 'K562_input_3', '15.5 M', '2×36', '96.4%', '12.9 M', '0.92', ('–', 'mu'), '1.01', '0.31', ('–', 'mu')],
            [dot(CG) + 'GM12878_input_1', '10.7 M', '51', '98.0%', '9.1 M', '0.95', ('–', 'mu'), '1.01', '0.41', ('–', 'mu')],
            [dot(CG) + 'GM12878_input_2', '10.0 M', '51', '97.8%', '8.6 M', '0.95', ('–', 'mu'), '1.02', '0.38', ('–', 'mu')]]
    table = qtable(head, rows, [None, 86, 88, 66, 96, 104, 108, 48, 48, 62], 'Input DNA has no peaks of its own; its numbers show the background.', crow)
    checks = (line('warn', 'K562_K27me3_1, K562_K27me3_2 and GM12878_K27me3_2 have fewer than 20 million usable reads (14.2, 19.8 and 8.1 million), '
                   'ENCODE’s earlier line for a wide mark; today it asks for 45 million.')
              + line('warn', 'GM12878_K27me3_2 has 9,904 peaks, under a third of the study’s median (31,204).')
              + line('ok', 'Every sample has more than 1% of its reads in peaks.'))
    advis = ['Only K562_K27me3_3 reaches ENCODE’s 45 million usable reads for a wide mark; GM12878_K27me3_1 has 23.6 million.',
             'NSC and RSC are low in every sample. For a wide mark that is expected: its reads spread over whole genes instead of piling up around one place.',
             'The controls’ NSC near 1 and RSC of 0.29 to 0.41 are as input DNA should be: it has no protein for reads to pile up around.',
             'K562_K27me3_3’s not duplicates, 0.62, is in ENCODE’s acceptable band (0.5 to 0.8).',
             'K562_input_3 has fewer usable reads than K562_K27me3_3, which it serves; so do both GM12878 controls.']
    look = ('in the fingerprint, a wide mark bends away from its control less than a transcription factor does, but it should still bend. '
            'The cross-correlation of a wide mark is nearly flat; that is no fault. '
            'Two replicates of one cell line should have peaks of about the same number.')
    rows_rail = rail(['skip', 'ok', 'ok', 'onwarn'], ['Skipped: started from the reads', '5 samples and 5 controls, 10.7 GB', 'Peaks in 5 of 5 samples in 3h 21m',
                                                     '2 warnings: K562_K27me3_1, K562_K27me3_2, GM12878_K27me3_2'], motifs=False)
    return quality('quality-k27', 'encode-h3k27me3', facts(5, 5), rows_rail,
                   '5 samples and 5 controls, 10.0 to 93.3 million reads each; 8.1 to 61.5 million usable in the samples; 21.4 to 33.1% of reads in peaks.',
                   [('19.8 M', 'Median usable reads', False), ('27.3%', 'Median reads in peaks', False), ('2', 'Warnings', True)],
                   figs, table, checks, advis, look, True, 1475,
                   single='Every sample is single-end, and K562_input_3 is paired-end: the samples’ fragment sizes can’t be measured, and nf-core stretches '
                   'each single-end read to 200 bases for the tracks.')


# ---------------------------------------------------------------- the Signal tab in phase 1

HOXA = [  # name, start, end, strand, exons, lane (GRCh38, to a few hundred bases)
    ('HOXA3', 27106184, 27152583, '-', [(27106184, 27107300, 0), (27107300, 27107900, 1), (27119400, 27120100, 1), (27151900, 27152583, 0)], 1),
    ('HOXA4', 27128507, 27130780, '-', [(27128507, 27129300, 0), (27129300, 27129700, 1), (27130300, 27130780, 1)], 0),
    ('HOXA5', 27141052, 27143668, '-', [(27141052, 27141700, 0), (27141700, 27142100, 1), (27143000, 27143668, 1)], 0),
    ('HOXA6', 27145396, 27150603, '-', [(27145396, 27146100, 0), (27146100, 27146500, 1), (27149900, 27150603, 1)], 0),
    ('HOXA7', 27153716, 27156675, '-', [(27153716, 27154500, 0), (27154500, 27154900, 1), (27156000, 27156675, 1)], 0),
    ('HOXA9', 27162438, 27165537, '-', [(27162438, 27163300, 0), (27163300, 27163700, 1), (27164700, 27165537, 1)], 0),
    ('HOXA10', 27170605, 27180261, '-', [(27170605, 27171500, 0), (27171500, 27172000, 1), (27179300, 27180261, 1)], 0),
    ('HOXA11', 27181157, 27185232, '-', [(27181157, 27182000, 0), (27182000, 27182500, 1), (27184400, 27185232, 1)], 0),
    ('HOXA13', 27193503, 27200265, '-', [(27193503, 27194600, 0), (27194600, 27195100, 1), (27199300, 27200265, 1)], 0),
]
# CTCF: (place, width, heights for K562, GM12878, K562's input, GM12878's input)
CTCF_PEAKS = [
    (27124600, 180, (14, 15, 0, 0)), (27135900, 170, (11, 1.6, 0, 0)), (27144450, 160, (34, 31, 0, 0)), (27151100, 170, (3.2, 24, 0, 0)),
    (27158700, 160, (26, 29, 0, 0)), (27167600, 170, (18, 17, 0, 0)), (27174300, 420, (4.6, 4.9, 4.4, 4.8)), (27186700, 170, (29, 11, 0, 0)),
    (27201200, 170, (22, 24, 0, 0)),
]
CTCF_REGIONS = [(p - 260, p + 260) for p, _, h in CTCF_PEAKS if h[2] == 0]
# H3K27me3: wide domains, many overlapping hills
K27_PEAKS = []
_rnd = random.Random(7)
for _x in range(27116000, 27214001, 2000):
    _r = 0.45 + 0.9 * _rnd.random()
    _k = (0.12 if 27157000 < _x < 27183000 else 1.0) * _r
    _g = (1.9 if 27123000 < _x < 27204000 else 0.25) * (0.55 + 0.7 * _rnd.random())
    K27_PEAKS.append((_x, 1700, (_k, _g, 0, 0)))
K27_REGIONS = [(27120400, 27139200), (27141000, 27183700), (27186900, 27209600)]


def track_row(name, colour, vals, w, h, ymax, sub=None, thin=False, opacity=1.0):
    if len(name) > 13:  # the gutter shortens a long name in its middle, keeping the replicate
        name = name[:10] + '…' + name[-2:]
    nm = f'<span class="nm{" thin" if thin else ""}"><i class="dot" style="background:{colour}"></i><span class="nmt">{name}</span></span>'
    su = f'<span class="su">{sub}</span>' if sub else ''
    return (f'<div class="gbrow"><div class="gbgut">{nm}{su}<span class="sc t">{ymax}</span><span class="sc b">0</span></div>'
            f'<div class="gbplot"><svg width="{w}" height="{h}">{b.area(vals, w, h, ymax, colour, opacity)}</svg></div></div>')


def signal_tab(wid, project, kind):
    tw = b.W - 151
    v = b.View('chr7', 27120000, 27210000, tw)
    place, size = v.label()
    n = int(v.w // 2)
    every = kind == 'k27'
    peaks = K27_PEAKS if every else CTCF_PEAKS
    reps = {'K562': 3 if every else 2, 'GM12878': 2}
    floor = .35 if every else .55
    groups = [('K562', 'var(--g0)', 0), ('GM12878', 'var(--g1)', 1)]
    vals = {}
    for g, _col, gi in groups:
        vals[g] = b.signal(n, v.start, v.end, peaks, gi, 41 + gi, floor_h=floor)
        for r in range(reps[g]):
            vals[f'{g}_{r}'] = b.signal(n, v.start, v.end, peaks, gi, 400 + 10 * gi + r, [1.1, .9, 1.0][r], floor_h=floor)
            vals[f'{g}_in_{r}'] = b.signal(n, v.start, v.end, peaks, 2 + gi, 500 + 10 * gi + r, floor_h=1.4 if not every else .9)
        vals[f'{g}_in'] = b.signal(n, v.start, v.end, peaks, 2 + gi, 600 + gi, floor_h=1.2 if not every else .8)
    sample_keys = [k for k in vals if '_in' not in k]
    ymax = b.nice_max(max(max(vals[k]) for k in sample_keys) * 1.04)
    rows = [b.plain_row(v.chrom, b.ruler(v, 10000))]
    mark = 'K27me3' if every else 'CTCF'
    for g, col, gi in groups:
        if every:
            rows.append(track_row(g, col, vals[g], v.w, 76, ymax, sub=f'{reps[g]} samples together'))
            for r in range(reps[g]):
                rows.append(track_row(f'{g}_{mark}_{r + 1}', col, vals[f'{g}_{r}'], v.w, 50, ymax, thin=True, opacity=.72))
            for r in range(reps[g]):
                rows.append(track_row(f'{g}_input_{r + 1}', 'var(--ctl)', vals[f'{g}_in_{r}'], v.w, 40, ymax, thin=True))
        else:
            rows.append(track_row(g, col, vals[g], v.w, 226, ymax, sub=f'{reps[g]} samples together'))
            rows.append(track_row(f'{g} input', 'var(--ctl)', vals[f'{g}_in'], v.w, 82, ymax, sub=f'{reps[g]} controls together', thin=True))
    rows += [b.plain_row('Peaks', b.bars(v, K27_REGIONS if every else CTCF_REGIONS, 22, 'reg')),
             b.plain_row('Genes', b.genes(v, HOXA, 72), sub='GENCODE 50')]
    bp = 27144450 if not every else 27149000
    x = 151 + v.x(bp)
    if every:
        tip = ('<span><i style="background:var(--g0)"></i>K562 2.1</span><span><i style="background:var(--g1)"></i>GM12878 3.4</span>'
               '<span><i style="background:var(--ctl)"></i>K562 input 0.3</span><span><i style="background:var(--ctl)"></i>GM12878 input 0.3</span>')
    else:
        tip = ('<span><i style="background:var(--g0)"></i>K562 33.8</span><span><i style="background:var(--g1)"></i>GM12878 30.5</span>'
               '<span><i style="background:var(--ctl)"></i>K562 input 0.4</span><span><i style="background:var(--ctl)"></i>GM12878 input 0.5</span>')
    over = f'<div class="gbcur" style="left:{x:.1f}px"></div>'
    over += f'<div class="gbtip" style="left:{x + 10:.1f}px;top:{90 if every else 150}px"><span>{v.chrom}:{fmt(bp)}</span>{tip}</div>'
    bar = f'''<div class="gbbar"><span class="gbfield">{ic("search")}<span>HOXA</span></span><span class="gbpos">{place}</span><span class="mu">{size}</span>
      <span class="ib sq txt">−</span><span class="ib sq txt">+</span><span class="grow"></span>
      <span class="gbseg"><span class="{'on' if not every else ''}">Groups</span><span class="{'on' if every else ''}">Every sample</span></span>
      <span class="btn h23">Save as Figure…</span><span class="ib sq">{ic('more')}</span></div>'''
    note = ('<div class="gbnote">Find changed regions comes to ChIP-seq in a later version of Sandhill. '
            'Then the peaks it finds gained and lost are listed here.</div>')
    footer = '<div class="gbfoot"><span class="grow"></span><span>Signal per million reads · GRCh38 · on lab-server</span></div>'
    body = f'<div class="gb">{bar}<div class="gbtracks">{"".join(rows)}{over}</div><div class="gbfill"></div>{note}{footer}</div>'
    return b.window(wid, project, body, b.TABS_SIGNAL)


# ---------------------------------------------------------------- the file


def drawings():
    return [
        ('method-later', 'Phase 1’s method page: CUT&amp;RUN and CUT&amp;Tag shown, for later', method_later(),
         'Q1006, choice A: the row and the method page as approved. Picking CUT&amp;RUN or CUT&amp;Tag says it comes later, and Continue is off.'),
        ('method-hidden', 'Phase 1’s list: a ChIP-seq row until CUT&amp;RUN and CUT&amp;Tag are built', method_hidden(),
         'Q1006, choice B: the row reads ChIP-seq and goes straight to the reads; it becomes “ChIP-seq, CUT&amp;RUN or CUT&amp;Tag” with the method page in phase 3.'),
        ('reads-ctcf', 'Your reads: ENCODE’s downloads with a sample sheet, two antibodies, CTCF chosen', reads_ctcf(),
         'The folder holds CTCF and H3K27me3 for both cell lines and their input DNA. The sheet names everything; “This analysis is about” picks CTCF, '
         'so the H3K27me3 samples and the input no CTCF sample uses are unticked. The ENCFF names are placeholders in ENCODE’s style.'),
        ('reads-k27', 'Your reads: the same folder, H3K27me3 chosen', reads_k27(),
         'A wide histone mark: wide peaks, and no Motifs step (the rail drops it, as Read quality’s drawing shows). K562’s third input DNA is paired-end and serves the third replicate.'),
        ('reads-nothing', 'Your reads: file names that say nothing', reads_nothing(),
         'ENCODE’s downloads without a sheet: nothing to guess the group, antibody or control from. Continue waits until each sample has a control.'),
        ('reads-short', 'Your reads: reads shorter than 30 bases', reads_short(),
         'Q1007, choice A: a sample whose reads are 25 bases long is unticked, with the reason. Ticking it keeps it, and the line stays.'),
        ('review', 'Find the peaks: the review', before(),
         'The first ChIP-seq on lab-server after a Bulk ATAC-seq: the pipeline and 18 of its 24 images are new; the BWA index is ATAC-seq’s. '
         'New lines: Apptainer’s working room on the reference folder’s disk (Q1009, choice A), the samples and their controls, sharp peaks, and the shortest reads choosing the genome size.'),
        ('files', 'Show the Files: the sheet with the controls, and the settings', files_shown(),
         'nf-core/chipseq’s seven-column sheet, with each sample’s control and the controls as rows of their own; params.yaml with sharp peaks, '
         'the problem regions cut to the genome and ATAC-seq’s BWA index.'),
        ('running', 'While it runs: a row for each sample and each control', running(),
         'Controls are aligned and filtered but find no peaks; the study’s rows have no group tracks, which nf-core/chipseq doesn’t make.'),
        ('failures', 'When it stops: four new failures', failures(),
         'MACS3 can’t measure a weak single-end sample’s fragment length (Q1008, choice A); no peaks against the control; a control’s file damaged; '
         'every read lost because the reads were too short for BWA.'),
        ('done', 'When it ends', done(),
         'Peaks in every sample against its control, the merged CTCF peaks counted in every sample. Controls have tracks and alignments but no column of counts.'),
        ('quality-ctcf', 'Read quality: ENCODE’s CTCF, a transcription factor', quality_ctcf(),
         'No warnings; notes for the low depth, the 36-base reads and the shallow GM12878 inputs; the inputs’ low RSC said to be right. '
         'Phase 1 ends here: the steps after it are faint.'),
        ('quality-k27', 'Read quality: ENCODE’s H3K27me3, a wide mark', quality_k27(),
         'Under ENCODE’s 45 million usable reads, said without being asked; low NSC and RSC are only a note for a wide mark; the inputs’ low RSC said to be right.'),
        ('signal-ctcf', 'The Signal tab in phase 1: CTCF, Groups', signal_tab('signal-ctcf', 'encode-ctcf', 'ctcf'),
         'HOXA, typed. Each cell line’s two input DNA samples drawn together in grey under it, on the same scale. Near HOXA10 the inputs have a hill too: '
         'background, so no peak there. No changed regions yet.'),
        ('signal-k27', 'The Signal tab in phase 1: H3K27me3, Every sample', signal_tab('signal-k27', 'encode-h3k27me3', 'k27'),
         'Wide peaks over the HOXA cluster; each sample under its cell line, then that line’s controls, each its own grey track.'),
    ]


def write_drawings():
    figs = ''.join(b.figure(fid, t, inner, cap) for fid, t, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in b.SYMS.items())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ChIP-seq phase 1: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for phase 1 of docs/design/chip-cut-plan.md. Not a Live page.
     Each mockup is at its real size, Interface size 14, Glass off: dark on
     .sh, light under [data-gx-theme=light]. Open with #<id>-light or
     #<id>-dark to see one drawing alone (how the PNGs beside it are made).
     The data is made up, on human studies; build_phase1.py makes this file. -->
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
            out = os.path.join(HERE, f'p1-{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        write_pngs([a for a in sys.argv[1:] if not a.startswith('--')])
