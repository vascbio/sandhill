"""Drawings for phase 3 of docs/design/chip-cut-plan.md (CUT&RUN and CUT&Tag: peaks on one server).

Writes, beside this file:

- phase3-drawings.html: every phase 3 mockup at its real size, dark by
  default, light under [data-gx-theme=light]; open it with #<id>-light or
  #<id>-dark to see one drawing alone (how the PNGs are made);
- with --png, p3-<id>-light.png and p3-<id>-dark.png for each drawing (one
  and a quarter pixels to the point), made by a headless Chromium named in
  the CHROME environment variable, each run with a fresh profile folder
  under PROFILES, a mock keychain and the basic password store. Name drawing
  ids after --png to make only those.

Run it from anywhere with a plain interpreter: /usr/bin/python3 -I build_phase3.py

Only what differs from ChIP-seq as built in phases 1 and 2 is drawn. The
window, the Guide and the Signal tab come from build.py and build_phase1.py
(approved and built as drawn), so the look is the built app's. Every word
inside a mockup is one Sandhill would show. The data is made up, shaped
like the human studies phase 3 is checked with: the CUT&Tag tutorial's K562
H3K4me3 and H3K27me3 with their IgG (paired-end 2x25, 1.6 to 3.4 million
read pairs each) and the Henikoff lab's K562 CUT&RUN of CTCF with its IgG.
Gene positions are GRCh38's to a few hundred bases. Facts read in the pinned
nf-core/cutandrun (4dbdddb2) are said in the plan's "Phase 3's changed
screens" section.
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

ic, btn, cbx, scard = b.ic, b.btn, b.cbx, b.scard
line, mu, title, prose, foot, rail, guide, crop, top, err = p1.line, p1.mu, p1.title, p1.prose, p1.foot, p1.rail, p1.guide, p1.crop, p1.top, p1.err
C0, CG = b.C0, b.CG

CSS = p1.CSS + r'''
  /* ---- Phase 3's drawings add ---- */
  .sh.gbcrop { display: flex; flex-direction: column; }
  .sh.gbcrop .gb { flex: none; }
  .gbnote.two { display: flex; flex-direction: column; gap: 2px; }
  .fix { color: var(--warn); }
'''

REF = p1.REF
READS_T = '/data/k562-cuttag'
PROJ_T = '/data/projects/k562-h3k4me3'
READS_R = '/data/k562-cutrun'
PROJ_R = '/data/projects/k562-ctcf-cutrun'


def facts(method, samples, controls, server='lab-server'):
    return f'{method} · human · {samples} samples and {controls} controls · on {server}'


# ---------------------------------------------------------------- Your reads

def pe(name):
    return f'{name}_R1.fastq.gz, …R2…'


K4 = [dict(name='K562_K4me3_rep1', group='K562', rep=1, ab='H3K4me3', ctl='K562_IgG_rep1', reads='Paired', files=pe('K562_K4me3_rep1'), size='71 MB', guess=True),
      dict(name='K562_K4me3_rep2', group='K562', rep=2, ab='H3K4me3', ctl='K562_IgG_rep2', reads='Paired', files=pe('K562_K4me3_rep2'), size='86 MB', guess=True)]
K27 = [dict(name='K562_K27me3_rep1', group='K562', rep=1, ab='H3K27me3', ctl='K562_IgG_rep1', reads='Paired', files=pe('K562_K27me3_rep1'), size='136 MB', guess=True),
       dict(name='K562_K27me3_rep2', group='K562', rep=2, ab='H3K27me3', ctl='K562_IgG_rep2', reads='Paired', files=pe('K562_K27me3_rep2'), size='123 MB', guess=True)]
IGG = [dict(name='K562_IgG_rep1', kind='IgG', reads='Paired', files=pe('K562_IgG_rep1'), size='105 MB'),
       dict(name='K562_IgG_rep2', kind='IgG', reads='Paired', files=pe('K562_IgG_rep2'), size='90 MB')]
IGG_WORD = 'IgG: an antibody that binds nothing in particular. Not compared between groups.'
CUT_EXPL = ('Check that Sandhill found each sample’s files, its group, its antibody and its control. They are set here, before the peaks are found: '
            'nf-core/cutandrun finds each sample’s peaks against its control, and merges the peaks of one antibody.')
SPIKE_NONE = ('<div class="frow"><span>Spike-in</span><span class="pills"><span class="pill on">None</span><span class="pill"><i>E. coli</i>&nbsp;DNA</span></span>'
              '<span class="mu">Pick <i>E. coli</i> DNA if you added it to every tube, or if your own enzyme carries enough of it. It lets a change across the whole genome show.</span></div>')


def about(on, kinds):
    pills = ''.join(f'<span class="pill{" on" if k == on else ""}">{k} · {n}</span>' for k, n in kinds)
    return (f'<div class="frow"><span>This analysis is about</span><span class="pills">{pills}</span>'
            '<span class="mu">One antibody in an analysis: another analysis from this folder can be about the other.</span></div>')


def reads_cuttag():
    samples = K4 + [dict(r, off=True) for r in K27]
    main = (title('Your reads') + prose(CUT_EXPL) + f'<span class="mu line1">{b.LINKED}</span>'
            f'<div style="font-weight:600">2 samples and 2 controls, paired-end, 352 MB, in {READS_T}</div>'
            + b.ORGANISM + about('H3K4me3', [('H3K4me3', '2 samples'), ('H3K27me3', '2 samples')])
            + b.target_row('Histone mark, sharp', 'Guessed from “K4me3”: no Motifs step. SEACR finds sharp and wide peaks alike; this sets what Read quality expects.')
            + SPIKE_NONE
            + rtable(samples, IGG, guess=True))
    notes = ('<div class="checks">' + line('ok', 'Every sample and control has a read 1 and a read 2, 2×25 bases long.')
             + line('warn', 'The groups, the antibody and each sample’s control are guesses from the names. Check them, then Confirm.')
             + '<span class="adv">The 2 H3K27me3 samples are left out of this analysis.</span>'
             + '<span class="adv">One group, K562: Read quality and the Signal judge each sample. Find changed regions needs a second group.</span></div>'
             '<div class="scards" style="margin-top:8px">'
             + scard('Groups', '<span class="mu">K562: replicates 1 and 2.</span><span class="mu">Guessed from the names. Type in a row to change it.</span>')
             + scard('Controls', '<span class="mu">K562_IgG_rep1 is the control of K562_K4me3_rep1, and K562_IgG_rep2 of K562_K4me3_rep2.</span>'
                     '<span class="mu">SEACR keeps a sample’s peak only where its signal stands above its IgG’s.</span>' + btn('Confirm the Groups and Controls', 'pri'))
             + scard('Spike-in', '<span class="mu">None named: each sample is scaled by its own size, and nothing about <i>E. coli</i> is fetched.</span>')
             + p1.CHECKSUMS_NONE + '</div>')
    ft = foot('warn', 'Confirm the groups and controls to continue.', [btn('Continue', 'pri')])
    rows = rail(['skip', 'now'], ['Skipped: started from the reads', '2 samples and 2 controls, paired-end, 352 MB'], motifs=False)
    return guide('reads-cuttag', 'k562-h3k4me3', facts('CUT&amp;Tag', 2, 2), [('folder', 'k562-cuttag · 12 FASTQ files')], rows, main, notes, ft, h=820)


def reads_noigg():
    samples = [dict(name=f'K562_CTCF_rep{i}', group='K562', rep=i, ab='CTCF', ctl='None', reads='Paired', files=pe(f'K562_CTCF_rep{i}'), size=s)
               for i, s in [(1, '512 MB'), (2, '468 MB'), (3, '431 MB')]]
    for r in samples:
        r['ctl_none'] = True
    main = (title('Your reads') + '<div style="font-weight:600">3 samples, paired-end, 1.4 GB, in /data/k562-ctcf-cutrun</div>'
            + b.target_row('Transcription factor', 'Guessed from “CTCF”: the Motifs step applies, and Read quality expects short fragments.')
            + SPIKE_NONE + rtable_cut(samples, []))
    notes = ('<div class="checks">' + line('ok', 'Every sample has a read 1 and a read 2, 2×25 bases long.')
             + line('ok', 'Groups and controls confirmed: K562, replicates 1, 2 and 3.')
             + '<span class="adv">No control: peaks are the strongest 5% of regions, nf-core’s rule without one.</span></div>'
             '<div class="scards" style="margin-top:8px">'
             + scard('Controls', '<span class="mu">No IgG among these files.</span>'
                     '<span class="mu">With IgG, SEACR keeps a peak only where the sample’s signal stands above the IgG’s. Without, it keeps each sample’s strongest 5% of regions.</span>')
             + '</div>')
    ft = foot('ok', 'Ready to continue', [btn('Continue', 'pri')])
    return crop('reads-noigg', 1240, main, notes, ft)


def rtable(samples, controls, guess=False):
    """p1.rtable with a wider Sample column, for the tutorial's longer names with their Guess tag."""
    t = p1.rtable(samples, controls, IGG_WORD, guess=guess)
    cols = [58, 176, 66, 76, 100, 126, 54, None, 64, 26]
    cg = ''.join(f'<col style="width:{c}px">' if c else '<col>' for c in cols)
    return re.sub(r'<colgroup>.*?</colgroup>', f'<colgroup>{cg}</colgroup>', t, count=1)


def rtable_cut(samples, controls):
    """A muted None where a CUT&RUN sample has no control."""
    t = rtable(samples, controls)
    none = p1.nf('None', dd=True)
    return t.replace(none, none.replace('class="nf ', 'class="nf mu '))


def reads_single():
    names = [('HeLa_DMSO_K27me3_1', 'DMSO', 1), ('HeLa_DMSO_K27me3_2', 'DMSO', 2), ('HeLa_EZH2i_K27me3_1', 'EZH2i', 1), ('HeLa_EZH2i_K27me3_2', 'EZH2i', 2)]
    samples = [dict(name=n, group=g, rep=r, ab='H3K27me3', ctl='HeLa_IgG', reads='Single', files=n + '_S1_R1_001.fastq.gz', size=s)
               for (n, g, r), s in zip(names, ['1.1 GB', '0.9 GB', '1.2 GB', '1.0 GB'])]
    controls = [dict(name='HeLa_IgG', kind='IgG', reads='Single', files='HeLa_IgG_S5_R1_001.fastq.gz', size='0.6 GB')]
    main = (title('Your reads') + '<div style="font-weight:600">4 samples and 1 control, single-end, 4.8 GB, in /data/hela-ezh2i-cutrun</div>'
            + b.target_row('Histone mark, broad', 'Guessed from “H3K27me3”: no Motifs step.')
            + rtable(samples, controls))
    notes = ('<div class="checks">'
             + line('no', 'nf-core/cutandrun takes paired-end reads only: “This pipeline does not support single-end reads.” '
                    'Every file here is a read 1 with no read 2.')
             + '<span class="adv">If the read 2 files are elsewhere, put them beside these and choose the folder again.</span></div>')
    ft = foot('warn', 'CUT&amp;RUN needs paired-end reads.', [btn('Continue', 'pri dis')])
    return crop('reads-single', 1240, main, notes, ft)


# ---------------------------------------------------------------- Find the peaks: the review

PEAKS_EXPL = ('nf-core/cutandrun 3.3.0dev with nf-core’s defaults: Trim Galore trims each sample’s and each control’s reads, Bowtie2 aligns them '
              'to the human genome, and SEACR finds each sample’s peaks against its IgG. Reads in the CUT&amp;RUN suspect list and reads placed in '
              'several places are left out first; duplicates are left out of the IgG only, as nf-core does. Your FASTQ files are only read, never changed.')


def will_happen():
    lines = [('device.linux', 'On lab-server, at low priority, with 16 of its 32 cores. You can close Sandhill or this Mac: the pipeline goes on.'),
             ('doc.download', 'First, once on lab-server: the pipeline and the images of its tools Bulk ATAC-seq didn’t already fetch, asked before anything installs or downloads.'),
             ('history', 'Then about 1 to 3 hours building the human Bowtie2 index, once, and about 30 to 50 minutes for the 2 samples and 2 controls.')]
    return '<div class="wh">' + ''.join(f'<div class="whl">{ic(i, "s12")}<span>{t}</span></div>' for i, t in lines) + '</div>'


def makes():
    def it(n, d):
        return f'<div class="it"><i></i><span><b>{n}</b><span class="mu">{d}</span></span></div>'
    return ('<div class="makes"><span class="h">What this step makes</span><span class="g">Tables</span>'
            + it('Peak counts', 'One row per merged peak, named by its place (chr1:10001-10500), and a column of whole numbers per sample, counted by Sandhill '
                 'once nf-core has ended; controls have none. The table Your samples will open.')
            + it('Library sizes', 'Each sample’s usable fragments, used to normalise.')
            + '<span class="g">Files</span>'
            + it('Peaks', 'Each sample’s peaks from SEACR, found against its IgG, and H3K4me3’s merged peaks. SEACR gives no summit: the middle of each '
                 'peak’s strongest stretch stands in.')
            + it('Tracks', 'Coverage per sample and per control, scaled to 1 million fragments, for the Signal tab.')
            + it('Alignments', 'A filtered BAM file per sample and per control, with its index. Sandhill counts the fragments in the peaks from them.')
            + it('Reports', 'nf-core’s MultiQC page.') + '</div>')


SUSPECTS = line('ok', 'The CUT&amp;RUN suspect list for hg38 (Nordin and others, 2023): 1,049 places where negative controls keep giving peaks, '
                'the whole mitochondrial chromosome among them. Shipped with Sandhill; it and the annotation are cut to the genome’s own sequences.')
MITO = ('<span class="ln">Mitochondrial chromosome: chrM, named for nf-core. Read quality counts its fragments; the suspect list then leaves them out of '
        'the peaks and tracks.</span>')
HUMAN = line('ok', f'Human, GENCODE 50 (GRCh38.p14): the genome and the annotation are ready, in {REF}.')


def review():
    L = ['<span class="rhead">Find peaks in 2 samples against 2 controls with nf-core/cutandrun on lab-server, after setting up what it needs.</span>',
         '<span class="rsect">lab-server</span>',
         line('ok', 'Intel/AMD Linux, 32 cores: uses 16, at low priority.'),
         line('ok', '128 GB of memory: the pipeline may use 120 GB.'),
         line('ok', '2.1 TB free on /data, where the analysis is: the work folder and the results need about 15 GB.'),
         line('ok', '1.6 TB free on /scratch, the reference folder: the Bowtie2 index needs about 4 GB, the tools’ images about 2.4 GB, '
              'and Apptainer about 5 GB more while it converts them, the first time.'),
         line('ok', 'Apptainer 1.4.5 runs each tool in its container, as you.'),
         '<span class="rsect">Nextflow</span>', line('ok', 'sandhill-nextflow: ready (Nextflow 26.10.7, Java 21).'),
         '<span class="rsect">Pipeline</span>',
         '<span class="ln">nf-core/cutandrun 3.3.0dev at commit 4dbdddb, with nf-core’s defaults: from GitHub with its plugin, kept in ~/.sandhill/nextflow.</span>',
         mu(f'The tools’ images, 21 sealed bundles fetched by Nextflow the first time each tool runs: about 2.4 GB, kept in {REF}/images. 3 of them are there already, from Bulk ATAC-seq.'),
         '<span class="rsect">Samples and controls</span>',
         '<span class="ln">H3K4me3, a sharp histone mark. SEACR finds each sample’s peaks against its IgG, with nf-core’s stringent setting:</span>',
         mu('K562_K4me3_rep1 against K562_IgG_rep1 · K562_K4me3_rep2 against K562_IgG_rep2.'),
         mu('SEACR compares each sample with half its IgG’s signal, nf-core’s default when samples are scaled by their own size.'),
         '<span class="rsect">Scaling</span>',
         '<span class="ln">No spike-in was named in Your reads: each sample and control is scaled by its own size, per million fragments. '
         'Nothing about <i>E. coli</i> is fetched.</span>',
         '<span class="rsect">Reference</span>', HUMAN, SUSPECTS,
         '<span class="ln">Bowtie2 index: none on lab-server yet. This run builds it, about 4 GB in 1 to 3 hours, and Sandhill keeps it for later CUT&amp;RUN and CUT&amp;Tag runs.</span>',
         MITO,
         '<span class="rsect">Work folder</span>',
         f'<div class="brow nowrap"><span class="grow">{PROJ_T}/work <span class="mu">· 2.1 TB free</span></span>{btn("Change…")}</div>',
         mu('Nextflow’s working files: about 9 GB here. They stay until you delete them, so Continue Finding Peaks can reuse finished steps.'),
         '<span class="rsect">In all</span>',
         mu('About 2.4 GB to download · 2.1 TB free · about 1½ to 4 hours, most of it the Bowtie2 index, once'),
         mu('Downloads come from GitHub, Nextflow’s plugin registry, and the image registries at Seqera and Quay. Nothing here needs an administrator’s password.'),
         mu('Sizes and times are first estimates until a run on lab-server measures them.'),
         f'<div class="brow nowrap"><span class="grow mu">The files: samplesheet.csv, params.yaml, sandhill.config and run-pipeline.sh, which runs the pipeline without Sandhill too.</span>'
         f'{btn("Show the Files")}</div>',
         f'<div class="brow r">{btn("Cancel")}{btn("Set Up and Find Peaks", "pri")}</div>']
    main = title('Find the peaks') + prose(PEAKS_EXPL) + will_happen() + '<div class="rbox">' + ''.join(L) + '</div>' + makes()
    ft = foot('none', 'Run this step to continue.', [btn('Change…'), btn('Set Up and Find Peaks', 'pri')])
    return crop('review', 860, main, None, ft)


FILES = [
    ('samplesheet.csv',
     'group,replicate,fastq_1,fastq_2,control\n'
     + ''.join(f'K562,{i},{READS_R}/K562_CTCF_rep{i}_R1.fastq.gz,{READS_R}/K562_CTCF_rep{i}_R2.fastq.gz,K562_IgG_rep{i}\n' for i in (1, 2, 3))
     + '\n'.join(f'K562_IgG_rep{i},1,{READS_R}/K562_IgG_rep{i}_R1.fastq.gz,{READS_R}/K562_IgG_rep{i}_R2.fastq.gz,' for i in (1, 2, 3)),
     'Each IgG is a group of its own, so each sample is compared with the control Your reads names for it. Sandhill keeps the map from these names back to yours.'),
    ('params.yaml',
     '# nf-core/cutandrun 3.3.0dev parameters, written by Sandhill. nf-core\'s defaults apply to everything else.\n'
     f'input: "{PROJ_R}/pipeline/samplesheet.csv"\n'
     f'outdir: "{PROJ_R}/results/pipeline"\n'
     f'fasta: "{REF}/human-50/sources/GRCh38.primary_assembly.genome.fa.gz"\n'
     f'gtf: "{REF}/human-50/cutandrun/genes.on_assembly.gtf.gz"\n'
     f'blacklist: "{REF}/human-50/cutandrun/cutrun-suspects-hg38.on_assembly.bed"\n'
     f'bowtie2: "{REF}/human-50/bowtie2-2.4.4/index"\n'
     'mito_name: "chrM"\n'
     'peakcaller: "seacr"\n'
     'consensus_peak_mode: "all"\n'
     'normalisation_mode: "Spikein"\n'
     f'spikein_fasta: "{REF}/spike-in/ecoli-k12-mg1655/GCF_000005845.2_ASM584v2_genomic.fna.gz"\n'
     f'spikein_bowtie2: "{REF}/spike-in/ecoli-k12-mg1655/bowtie2-2.4.4/index"\n'
     'dump_scale_factors: true\n'
     'igenomes_ignore: true\n'
     'save_reference: true\n'
     'multiqc_title: "k562-ctcf-cutrun"',
     'Without a spike-in: normalisation_mode: "CPM", and no spikein_ lines. Without IgG: use_control: false.'),
]


def review_spike():
    L = ['<span class="rsect">Samples and controls</span>',
         '<span class="ln">CTCF, a transcription factor. SEACR finds each sample’s peaks against its IgG, with nf-core’s stringent setting:</span>',
         mu('K562_CTCF_rep1 against K562_IgG_rep1 · K562_CTCF_rep2 against K562_IgG_rep2 · K562_CTCF_rep3 against K562_IgG_rep3.'),
         '<span class="rsect">Spike-in</span>',
         '<span class="ln"><i>E. coli</i> DNA, named in Your reads: each sample and control is scaled by its reads from the <i>E. coli</i> genome, '
         'nf-core’s default, so a change across the whole genome shows.</span>',
         '<span class="ln"><i>E. coli</i> K-12 MG1655’s genome, NCBI’s RefSeq GCF_000005845.2 (4.6 million bases): fetched once, 1.3 MB, and checked against '
         f'the checksum Sandhill ships; its Bowtie2 index is built in under a minute. Both are kept in {REF}/spike-in.</span>',
         mu('Its reads are only counted: nothing about <i>E. coli</i> is analysed, or shown beyond a number for each sample.'),
         '<span class="rsect">Reference</span>', HUMAN, SUSPECTS,
         line('ok', 'Bowtie2 index: kept (3.9 GB, built 2026-12-09 by k562-h3k4me3’s CUT&amp;Tag run). Nothing to build.'),
         MITO,
         '<span class="rsect">In all</span>',
         mu('About 1.3 MB to download · 2.1 TB free · about 40 minutes to 1 hour'),
         f'<div class="brow nowrap"><span class="grow mu">The files: samplesheet.csv, params.yaml, sandhill.config and run-pipeline.sh, which runs the pipeline without Sandhill too.</span>'
         f'{btn("Hide the Files")}</div>']
    for name, text, note in FILES:
        L.append(f'<span class="fname">{name}</span><div class="cmd">{text}</div>' + mu(note))
    L.append(f'<div class="brow r">{btn("Cancel")}{btn("Set Up and Find Peaks", "pri")}</div>')
    main = title('Find the peaks') + '<div class="rbox">' + ''.join(L) + '</div>'
    return crop('review-spike', 860, main)


# ---------------------------------------------------------------- Find the peaks: running, failures, done

RUN_S = [('K562_K4me3_rep1', 'K562', 'K562_IgG_rep1', '1.58 M', '1.21 M', '13,906'), ('K562_K4me3_rep2', 'K562', 'K562_IgG_rep2', '1.89 M', '1.46 M', '15,212')]
RUN_C = [('K562_IgG_rep1', '2.32 M', '0.52 M'), ('K562_IgG_rep2', '1.98 M', '0.31 M')]


def run_table(study):
    rows = ''
    for (n, g, c, reads, use, peaks) in RUN_S:
        rows += (f'<tr><td>{n}</td><td>{g}</td><td>{c}</td><td>{p1.state_cell("Done")}</td><td class="r">{reads}</td>'
                 f'<td class="r">{use}</td><td class="r">{peaks}</td></tr>')
    rows += '<tr class="subh"><td colspan="7">Controls<span>Aligned and filtered like the samples, their duplicates left out; no peaks of their own.</span></td></tr>'
    for (n, reads, use) in RUN_C:
        rows += (f'<tr><td>{n}</td><td class="mu">–</td><td class="mu">–</td><td>{p1.state_cell("Done")}</td><td class="r">{reads}</td>'
                 f'<td class="r">{use}</td><td class="r mu">–</td></tr>')
    rows += '<tr class="subh"><td colspan="3">The study</td><td colspan="4">State</td></tr>'
    for name, s in study:
        rows += f'<tr><td colspan="3">{name}</td><td colspan="4">{p1.state_cell(s)}</td></tr>'
    cols = [150, 82, 132, 150, 84, 120, 72]
    cg = ''.join(f'<col style="width:{c}px">' for c in cols)
    head = '<th>Sample</th><th>Group</th><th>Control</th><th>State</th><th class="r">Read pairs</th><th class="r">Usable fragments</th><th class="r">Peaks</th>'
    return f'<div class="tbl run"><table><colgroup>{cg}</colgroup><thead><tr>{head}</tr></thead><tbody>{rows}</tbody></table></div>'


BOWTIE_BUILT = line('ok', 'Human reference GENCODE 50: this run built the Bowtie2 index in 1h 34m. It is kept for later CUT&amp;RUN and CUT&amp;Tag runs.')


def running():
    study = [('Merging the peaks', 'Done'), ('Comparing the samples', 'Done'), ('Making the report', 'Done'),
             ('Counting the fragments in the peaks <span class="mu">· Sandhill, after nf-core</span>', 'Counting')]
    main = (title('Find the peaks') + prose(PEAKS_EXPL)
            + top('2 of 2 samples and 2 of 2 controls done · nf-core/cutandrun ended after 2h 31m · counting the fragments in the peaks · 2h 32m so far') + BOWTIE_BUILT
            + run_table(study))
    ft = foot('busy', 'Counting the fragments in the peaks: nf-core has ended.', [btn('Show Log'), btn('Stop')])
    return crop('running', 860, main, None, ft)


def failures():
    cards = [
        ('fail-seacr',
         top('The pipeline stopped. 1 of 2 samples is done.')
         + err('No fragment of K562_K4me3_rep2 was left after aligning and filtering, so SEACR had nothing to find peaks in. nf-core/cutandrun stops the whole run when that happens.')
         + mu('Its reads may not be from human cells, or may be only adapters. Look at the step’s log, or leave this sample out and Continue Finding Peaks: the finished steps are kept.')
         + f'<div class="brow">{btn("Leave Out a Sample…")}{btn("Show the Step’s Log")}</div>' + work_row(6),
         foot('warn', 'No fragment of K562_K4me3_rep2 was left for SEACR.', [btn('Show Log')])),
        ('fail-count',
         top('nf-core/cutandrun ended: peaks in 2 of 2 samples. Counting the fragments in them stopped.')
         + err('featureCounts couldn’t write the counts: /data is full.')
         + mu('Make some room on /data, then Count Again: only the count runs again, in about a minute. nf-core’s peaks, tracks and alignments are kept.')
         + f'<div class="brow">{btn("Show the Step’s Log")}</div>' + work_row(6),
         foot('warn', 'Counting the fragments in the peaks stopped: /data is full.', [btn('Show Log'), btn('Count Again', 'pri')])),
    ]
    return '<div style="display:flex;flex-direction:column;gap:16px;width:max-content">' + ''.join(crop(cid, 760, body, None, ft) for cid, body, ft in cards) + '</div>'


def work_row(gb):
    return (f'<div class="brow nowrap" style="max-width:560px"><span class="grow mu">The work folder keeps the finished steps: {gb} GB in {PROJ_T}/work.</span>'
            f'{btn(f"Delete the Work Folder ({gb} GB)…")}</div>')


def done():
    res = ('<span>Found peaks in 2 of 2 samples in 2h 33m, the Bowtie2 index included: 13,906 and 15,212 peaks against their IgG, and 17,840 merged '
           'H3K4me3 peaks. Sandhill counted the fragments in them in every sample.</span>'
           '<div class="tiles"><div class="tile"><b>2</b><span>Samples</span></div><div class="tile"><b>2</b><span>Controls</span></div>'
           '<div class="tile"><b>17,840</b><span>Peaks</span></div><div class="tile"><b>2h 33m</b><span>Time</span></div></div>'
           f'<div class="brow" style="max-width:560px">{ic("table")}<span class="grow">Peak counts</span>{btn("Open Table")}</div>')

    def krow(icon, t, d, button=''):
        return f'<div class="krow">{ic(icon)}<span class="t"><span>{t}</span><span class="mu">{d}</span></span>{button}</div>'
    kept = ('<div class="chd">Files the run kept</div><div class="kbox">'
            + krow('folder', 'Alignments', 'A filtered BAM file per sample and per control, with its index, in results/pipeline/02_alignment. '
                   'Sandhill counted the peaks from them: once they are deleted, the counts can’t be made again without a new run.', btn('Delete the Alignments (412 MB)…'))
            + krow('signal', 'Tracks and peaks', 'Each sample’s and each control’s track, and each sample’s peaks, in results/pipeline/03_peak_calling: 186 MB, for the Signal tab.')
            + krow('folder', 'Genome copy', 'nf-core’s copy of the genome, in results/pipeline/00_genome: 3.1 GB.')
            + krow('folder', 'Work folder', f'Nextflow’s working files, in {PROJ_T}/work. The peaks and counts don’t need them; only Continue Finding Peaks would.', btn('Delete the Work Folder (9 GB)…'))
            + '</div>')
    notes = ('<div class="checks">'
             + line('ok', 'The peak counts are Sandhill’s: featureCounts, in the image nf-core/chipseq uses, counted each sample’s fragments in the merged peaks '
                    'with nf-core/chipseq’s settings, one column per sample in your names. Controls have no column.')
             + line('ok', 'SEACR gives no summit: each peak’s summit is the middle of its strongest stretch.')
             + line('ok', f'Bowtie2 index: built by this run in 1h 34m and kept in {REF}, for later CUT&amp;RUN and CUT&amp;Tag runs.')
             + line('ok', 'Each peak is named by its place, such as chr1:10001-10500, so the names stay the same if the pipeline runs again.') + '</div>'
             '<div class="look" style="margin-top:8px"><b>What to look at</b><span>Read quality, the next step: how good each library is, '
             'by the advice of the method’s authors and nf-core.</span></div>')
    main = title('Find the peaks') + res
    ft = foot('ok', 'Ready to continue', [btn('Continue', 'pri')])
    body = crop('done', 1240, main, notes, ft)
    return body.replace('</div></div></div><div class="gfoot">', f'</div></div>{kept}</div><div class="gfoot">', 1)


# ---------------------------------------------------------------- Read quality


def quality_body(sentence, tiles, figs, table, method_notes):
    tl = ''.join('<div class="tile"><b' + (' class="warn"' if w else '') + f'>{v}</b><span>{lab}</span></div>' for v, lab, w in tiles)
    grid = ''.join(b.cell(svg, name, 418) for svg, name in figs)
    reports = (f'<div class="brow">{btn("Open MultiQC’s Report")}<span class="mu">Every tool’s measurements and figures, in the Viewer.</span></div>'
               f'<div class="brow">{btn("Show the Signal")}<span class="mu">Each group’s signal along the genome, with its IgG in grey, in a tab beside the Guide.</span></div>')
    method = '<div class="mlist">' + ''.join(f'<span>{n}</span>' for n in method_notes) + '</div>'
    return (title('Read quality') + prose('How good each library is, before its peaks are trusted: enough fragments, of the sizes the method makes, '
                                          'and signal that stands out of the control’s.')
            + f'<span class="line1">{sentence}</span><div class="tiles">{tl}</div><div class="grid" style="max-width:860px">{grid}</div>'
            + table + reports + method)


def quality_notes(checks, advis, look, extra=''):
    return ('<div class="checks">' + checks + extra + ''.join(f'<span class="adv">{a}</span>' for a in advis) + '</div>'
            f'<div class="look" style="margin-top:8px"><b>What to look at</b><span>{look}</span></div>')


def quality_cuttag():
    names = ['K562_K4me3_rep1', 'K562_K4me3_rep2', 'K562_IgG_rep1', 'K562_IgG_rep2']
    cols = [C0, C0, CG, CG]
    leg = [('K562', C0), ('IgG', CG)]
    frag = b.fig_fragments([(CG, .55, .36, .10, None), (CG, .58, .33, .09, '5 3'), (C0, .08, .96, .30, None), (C0, .10, .92, .27, '5 3')], True, leg)
    figs = [(frag, 'Fragment sizes'),
            (p1.bars(names, [6, 8, 72, 81], cols, 'Duplicates (%)', 100, [(0, '0'), (25, '25'), (50, '50'), (75, '75'), (100, '100')], [], leg), 'Duplicates'),
            (p1.bars(names[:2], [38, 41], cols[:2], 'Fragments in peaks (%)', 50, [(0, '0'), (10, '10'), (20, '20'), (30, '30'), (40, '40'), (50, '50')],
                     [(20, '20%')], leg[:1]), 'Fragments in peaks'),
            (p1.bars(names, [1.21, 1.46, 0.52, 0.31], cols, 'Usable fragments (millions)', 4, [(0, '0'), (1, '1'), (2, '2'), (3, '3'), (4, '4')],
                     [(3, '3 million'), (1, '1 million')], leg), 'Usable fragments')]
    head = ['Sample', 'Read pairs', 'Read length', 'Aligned', 'chrM', 'Duplicates', 'Usable fragments', 'In peaks', 'Peaks']
    dot = b.dot
    rows = [[dot(C0) + 'K562_K4me3_rep1', '1.58 M', '2×25', '97.1%', '0.4%', '6%', '1.21 M', '38%', '13,906'],
            [dot(C0) + 'K562_K4me3_rep2', '1.89 M', '2×25', '96.6%', '0.5%', '8%', '1.46 M', '41%', '15,212']]
    crow = [[dot(CG) + 'K562_IgG_rep1', '2.32 M', '2×25', '88.7%', '2.1%', '72%', '0.52 M', ('–', 'mu'), ('–', 'mu')],
            [dot(CG) + 'K562_IgG_rep2', '1.98 M', '2×25', '86.2%', '1.8%', '81%', '0.31 M', ('–', 'mu'), ('–', 'mu')]]
    table = b.qtable(head, rows, [None, 84, 88, 70, 60, 86, 128, 72, 70], 'IgG has no peaks of its own; its numbers show the background.', crow)
    main = quality_body('2 samples and 2 controls, 1.58 to 2.32 million read pairs each; 1.21 and 1.46 million usable fragments in the samples; '
                        '38 and 41% of fragments in peaks.',
                        [('1.34 M', 'Median usable fragments', False), ('40%', 'Median fragments in peaks', False), ('0', 'Warnings', False)], figs, table,
                        ['CUT&amp;Tag has no ENCODE standard. The marks here come from the method’s authors, the makers of the kits and nf-core, and are advice, not pass lines.',
                         'Duplicates are kept in the samples, as nf-core does by default: the enzyme often cuts the same place in different cells.',
                         'chrM is the share of aligned fragments on the mitochondrial chromosome, counted before the suspect list, which covers the whole chromosome, leaves them out.',
                         'Fragments in peaks counts each fragment once across H3K4me3’s merged peaks, from Sandhill’s count.'])
    checks = (line('ok', 'Every library has more than 80% of its fragments aligned to the human genome.')
              + line('ok', 'Every sample has 1 million usable fragments or more.')
              + line('ok', 'Both samples show one and two nucleosomes in their fragment sizes, with Tn5’s ripple every 10 bases.')
              + line('ok', 'The two samples have about as many peaks: 13,906 and 15,212.'))
    advis = ['K562_K4me3_rep1 and K562_K4me3_rep2 have 1.58 and 1.89 million read pairs, and 1.21 and 1.46 million usable fragments: under the 3 million '
             'the method’s authors find enough for most marks. For an abundant mark like H3K4me3, 1 million can be enough.',
             'The IgG’s duplicates, 72 and 81%, are high, as expected of a control with little DNA; nf-core leaves them out of the IgG only.',
             'No spike-in was named in Your reads, so samples are compared by their own size.']
    look = ('in the fragment sizes, a histone mark shows hills near 180 and 360 bases, one and two nucleosomes, with a ripple every 10 bases from the way Tn5 cuts. '
            'IgG should look different: few fragments, mostly short, and many of them duplicates. Two replicates should have about as many peaks as each other.')
    notes = quality_notes(checks, advis, look)
    ft = foot('ok', 'Read quality is the last step for now.', [])
    rows = rail(['skip', 'ok', 'ok', 'on'], ['Skipped: started from the reads', '2 samples and 2 controls, paired-end, 352 MB', 'Peaks in 2 of 2 samples in 2h 33m',
                                             'No warnings'], motifs=False)
    return guide('quality-cuttag', 'k562-h3k4me3', facts('CUT&amp;Tag', 2, 2), [], rows, main, notes, ft, h=1330)


def spike_bars(names, values, colours, leg):
    """The spike-in share, with EpiCypher's 0.2 to 5% band and nf-core's 1,000 reads said in the warning."""
    return p1.bars(names, values, colours, 'Reads from the spike-in (%)', 5, [(0, '0'), (1, '1'), (2, '2'), (3, '3'), (4, '4'), (5, '5')],
                   [(0.2, '0.2%')], leg)


def quality_cutrun():
    names = [f'K562_CTCF_rep{i}' for i in (1, 2, 3)] + [f'K562_IgG_rep{i}' for i in (1, 2, 3)]
    cols = [C0] * 3 + [CG] * 3
    leg = [('K562', C0), ('IgG', CG)]
    frag = b.fig_fragments([(CG, .40, .42, .15, None), (C0, .94, .38, .07, None), (C0, .90, .42, .08, '5 3'), (C0, .96, .36, .07, '2 2')], False, leg)
    figs = [(frag, 'Fragment sizes'),
            (p1.bars(names, [9, 11, 8, 34, 38, 31], cols, 'Duplicates (%)', 40, [(0, '0'), (10, '10'), (20, '20'), (30, '30'), (40, '40')], [(20, '20%')], leg), 'Duplicates'),
            (p1.bars(names[:3], [18.2, 16.9, 15.1], cols[:3], 'Fragments in peaks (%)', 20, [(0, '0'), (5, '5'), (10, '10'), (15, '15'), (20, '20')], [], leg[:1]),
             'Fragments in peaks'),
            (spike_bars(names, [0.62, 0.71, 0.02, 2.9, 3.4, 3.1], cols, leg), 'Spike-in share')]
    head = ['Sample', 'Read pairs', 'Aligned', 'chrM', 'Duplicates', 'Usable fragments', 'Under 120 bases', 'In peaks', 'Spike-in reads', 'Peaks']
    dot = b.dot
    rows = [[dot(C0) + 'K562_CTCF_rep1', '5.1 M', '95.2%', '1.9%', '9%', '4.2 M', '61%', '18.2%', '31,600 · 0.62%', '28,415'],
            [dot(C0) + 'K562_CTCF_rep2', '4.6 M', '94.8%', '2.4%', '11%', '3.8 M', '58%', '16.9%', '32,700 · 0.71%', '26,902'],
            [dot(C0) + 'K562_CTCF_rep3', '4.2 M', '95.6%', '1.6%', '8%', '3.5 M', '63%', '15.1%', ('640 · 0.02%', 'w'), '24,177']]
    crow = [[dot(CG) + 'K562_IgG_rep1', '3.9 M', '91.3%', '3.8%', '34%', '2.3 M', '41%', ('–', 'mu'), '113,100 · 2.9%', ('–', 'mu')],
            [dot(CG) + 'K562_IgG_rep2', '3.3 M', '90.8%', '4.1%', '38%', '1.8 M', '39%', ('–', 'mu'), '112,200 · 3.4%', ('–', 'mu')],
            [dot(CG) + 'K562_IgG_rep3', '3.6 M', '91.0%', '3.5%', '31%', '2.2 M', '42%', ('–', 'mu'), '111,600 · 3.1%', ('–', 'mu')]]
    table = b.qtable(head, rows, [None, 84, 66, 56, 90, 128, 124, 72, 118, 62], 'IgG has no peaks of its own; its numbers show the background.', crow)
    main = quality_body('3 samples and 3 controls, 3.3 to 5.1 million read pairs each; 3.5 to 4.2 million usable fragments in the samples; '
                        '15.1 to 18.2% of fragments in peaks.',
                        [('3.8 M', 'Median usable fragments', False), ('16.9%', 'Median fragments in peaks', False), ('1', 'Warnings', True)], figs, table,
                        ['CUT&amp;RUN has no ENCODE standard. The marks here come from the method’s authors, the makers of the kits and nf-core, and are advice, not pass lines.',
                         'Spike-in reads are each library’s fragments aligned to the <i>E. coli</i> genome, named in Your reads; the share is of all its read pairs. '
                         'Its reads are only counted, never analysed.',
                         'chrM is the share of aligned fragments on the mitochondrial chromosome, counted before the suspect list, which covers the whole chromosome, leaves them out.'])
    checks = (line('warn', 'K562_CTCF_rep3 has 640 reads from the spike-in, under nf-core’s 1,000: too few to scale by. '
                   'Scaled by them, its track would be about 50 times the others’, and so would the signal its peaks are found and compared by.')
              + f'<div class="brow" style="margin-left:18px">{btn("Find the Peaks Again by Sample Size")}</div>'
              + '<span class="adv" style="margin-left:18px">Scales every sample by its own size instead, reusing the finished alignments: about 20 minutes. '
                'The spike-in reads stay in this table.</span>'
              + line('ok', 'Every library has more than 80% of its fragments aligned to the human genome.')
              + line('ok', 'Every sample has 3 million usable fragments or more.')
              + line('ok', 'More than half of each sample’s fragments are under 120 bases: the size a transcription factor protects.')
              + line('ok', 'Duplicates are under 20% in every sample.'))
    advis = ['K562_CTCF_rep1 and K562_CTCF_rep2 have 0.62 and 0.71% of their reads from the spike-in, within the 0.2 to 5% the makers of the kits advise. '
             'The IgG’s 2.9 to 3.4% is higher, as it should be.',
             'The IgG’s duplicates, 31 to 38%, are high, as expected of a control with little DNA; nf-core leaves them out of the IgG only.']
    look = ('in the fragment sizes, a transcription factor leaves mostly short fragments, under 120 bases; IgG should look like neither. '
            'The spike-in share tells how much DNA the antibody brought down: a sample with less of the protein on its DNA has a larger share. '
            'A sample with almost none had little <i>E. coli</i> DNA in its tube, and its share says nothing.')
    notes = quality_notes(checks, advis, look)
    ft = foot('warn', '1 warning: K562_CTCF_rep3’s spike-in reads. Read quality is the last step for now.', [])
    return crop('quality-cutrun', 1440, main, notes, ft)


# ---------------------------------------------------------------- the Signal: the IgG's size (the question)

CHR12 = [  # name, start, end, strand, exons, lane (GRCh38, to a few hundred bases)
    ('NCAPD2', 6493134, 6531955, '+', [(6493134, 6493600, 0), (6493600, 6493800, 1), (6505000, 6505300, 1), (6518000, 6518300, 1), (6531200, 6531955, 0)], 0),
    ('GAPDH', 6534512, 6538374, '+', [(6534512, 6534600, 0), (6534600, 6534700, 1), (6535900, 6536100, 1), (6537100, 6537400, 1), (6538000, 6538374, 0)], 0),
    ('IFFO1', 6538264, 6556083, '-', [(6538264, 6539200, 0), (6539200, 6539500, 1), (6546000, 6546300, 1), (6555600, 6556083, 0)], 1),
    ('NOP2', 6556914, 6568739, '-', [(6556914, 6557600, 0), (6557600, 6557900, 1), (6563000, 6563300, 1), (6568300, 6568739, 0)], 0),
    ('CHD4', 6570083, 6614524, '-', [(6570083, 6570800, 0), (6570800, 6571100, 1), (6575000, 6575300, 1)], 1),
]
# H3K4me3 at the genes' starts; one place where the IgG is as high as the samples: background.
K4_PEAKS = [(6493300, 520, (14, .2)), (6534700, 560, (30, .3)), (6556000, 480, (8, .1)), (6568700, 520, (17, .2)), (6547200, 700, (9.0, 9.4))]
K4_REGIONS = [(6492500, 6494300), (6533800, 6535700), (6555300, 6556800), (6567900, 6569600)]


def signal_igg(cid, half):
    width = 1120
    tw = width - 151
    v = b.View('chr12', 6488000, 6578000, tw)
    place, size = v.label()
    n = int(v.w // 2)
    sample = b.signal(n, v.start, v.end, K4_PEAKS, 0, 61, floor_h=.5)
    igg = b.signal(n, v.start, v.end, K4_PEAKS, 1, 62, floor_h=2.2)
    if half:
        igg = [x / 2 for x in igg]
    ymax = b.nice_max(max(sample) * 1.04)
    sub = '2 together, at half' if half else '2 controls together'
    rows = [b.plain_row(v.chrom, b.ruler(v, 10000)),
            p1.track_row('K562', 'var(--g0)', sample, v.w, 210, ymax, sub='2 samples together'),
            p1.track_row('K562 IgG', 'var(--ctl)', igg, v.w, 82, ymax, sub=sub, thin=True),
            b.plain_row('Peaks', b.bars(v, K4_REGIONS, 22, 'reg')),
            b.plain_row('Genes', b.genes(v, CHR12, 72), sub='GENCODE 50')]
    bp = 6547200
    x = 151 + v.x(bp)
    tip = ('<span><i style="background:var(--g0)"></i>K562 9.1</span>'
           f'<span><i style="background:var(--ctl)"></i>K562 IgG {"4.8" if half else "9.6"}</span>')
    over = f'<div class="gbcur" style="left:{x:.1f}px"></div><div class="gbtip" style="left:{x + 10:.1f}px;top:150px"><span>{v.chrom}:{b.fmt(bp)}</span>{tip}</div>'
    bar = f'''<div class="gbbar"><span class="gbfield">{ic("search")}<span>GAPDH</span></span><span class="gbpos">{place}</span><span class="mu">{size}</span>
      <span class="ib sq txt">−</span><span class="ib sq txt">+</span><span class="grow"></span>
      <span class="gbseg"><span class="on">Groups</span><span>Every sample</span></span>
      <span class="btn h23">Save as Figure…</span><span class="ib sq">{ic('more')}</span></div>'''
    if half:
        said = ('The IgG is drawn as nf-core made it, at half its own size: what SEACR compared each sample with. '
                'Its real background is twice as high as the grey shows.')
    else:
        said = ('SEACR compared each sample with half its IgG’s signal, nf-core’s default when samples are scaled by their own size. '
                'The IgG is drawn here at its own size, on the samples’ scale.')
    note = (f'<div class="gbnote two"><span>{said}</span>'
            '<span>Find changed regions comes to CUT&amp;RUN and CUT&amp;Tag in a later version of Sandhill.</span></div>')
    footer = '<div class="gbfoot"><span class="grow"></span><span>Signal per million fragments · GRCh38 · on lab-server</span></div>'
    return (f'<div class="sh win gbcrop" id="{cid}-win" style="width:{width}px"><div class="gb">{bar}<div class="gbtracks">{"".join(rows)}{over}</div>'
            f'{note}{footer}</div></div>')


# ---------------------------------------------------------------- the file


def drawings():
    return [
        ('reads-cuttag', 'Your reads for CUT&amp;Tag: the tutorial’s folder, two marks and their IgG, H3K4me3 chosen', reads_cuttag(),
         'The CUT&amp;Tag tutorial’s K562 libraries, renamed: H3K4me3 and H3K27me3, each with two replicates, and two IgG. The control is IgG; the reads are '
         '2×25, which Bowtie2 places (the 30-base line is BWA’s, for ChIP-seq only). The Spike-in row starts on None. One group, so a line says what that leaves out.'),
        ('reads-noigg', 'Your reads: CUT&amp;RUN without IgG', reads_noigg(),
         'The Henikoff lab’s K562 CUT&amp;RUN of CTCF without its IgG. The study runs, with nf-core’s rule said: each sample’s strongest 5% of regions.'),
        ('reads-single', 'Your reads: single-end reads, refused', reads_single(),
         'nf-core/cutandrun takes paired-end reads only, in its own words. When only some files are single-end, those are unticked with the same reason, as reads '
         'too short for BWA are in ChIP-seq (Q1007).'),
        ('review', 'Find the peaks: the review, the first CUT&amp;RUN or CUT&amp;Tag on lab-server', review(),
         'nf-core/cutandrun’s pin and its 21 images (3 from Bulk ATAC-seq), the Bowtie2 index built by this run and then kept, the CUT&amp;RUN suspect list, '
         'chrM named, own size, and SEACR’s halved IgG said (choice A of the IgG question). No effective genome size: SEACR doesn’t use one.'),
        ('review-spike', 'The review with <i>E. coli</i> DNA named, and Show the Files', review_spike(),
         'K562 CUT&amp;RUN of CTCF with its three IgG and the spike-in. The <i>E. coli</i> genome is fetched once, from NCBI, with the checksum Sandhill ships; the Bowtie2 '
         'index is the one the first run kept. Each IgG is written as a group of its own, so each sample gets the IgG Your reads names.'),
        ('running', 'While it runs: Sandhill’s count after nf-core', running(),
         'nf-core/cutandrun has ended; Sandhill’s own step counts the fragments in the merged peaks. Preseq’s steps, which nf-core lets fail, '
         'don’t mark a sample Failed. While the index builds, its line says so: “Building the human Bowtie2 index, once: about 1 to 3 hours.”'),
        ('failures', 'When it stops: two new failures', failures(),
         'A sample with nothing left after filtering stops nf-core/cutandrun at SEACR (its issue 303); Sandhill’s count fails and is offered again alone.'),
        ('done', 'When it ends', done(),
         'SEACR’s peaks, Sandhill’s count, the stand-in summits and the Bowtie2 index kept. The alignments’ row says the counts need them.'),
        ('quality-cuttag', 'Read quality for CUT&amp;Tag: H3K4me3, no spike-in', quality_cuttag(),
         'The tutorial’s H3K4me3: the nucleosome pattern with Tn5’s ripple, duplicates shown without a mark, fragments in peaks from Sandhill’s count, and the '
         'mitochondrial share counted before the suspect list removes it. Notes, no warnings, for libraries under 3 million fragments.'),
        ('quality-cutrun', 'Read quality for CUT&amp;RUN: CTCF with <i>E. coli</i> DNA, one sample with too few spike-in reads', quality_cutrun(),
         'A transcription factor’s short fragments and the share under 120 bases; the spike-in share in place of usable fragments; one sample under nf-core’s '
         '1,000 spike-in reads, warned about with Find the Peaks Again by Sample Size.'),
        ('signal-own', 'The Signal for CUT&amp;Tag: the IgG at its own size', signal_igg('signal-own', False),
         'Choice A of the IgG question: SEACR compares each sample with half its IgG, nf-core’s default, but the Signal draws the IgG at its own size and says so. '
         'At the cursor the samples’ hill is no higher than the IgG’s: background, and no peak there.'),
        ('signal-half', 'The Signal for CUT&amp;Tag: the IgG at half, as nf-core made it', signal_igg('signal-half', True),
         'Choice B: the IgG as nf-core’s track has it, at half its size. The same background hill now looks twice as high in the samples as in the IgG.'),
    ]


def write_drawings():
    figs = ''.join(b.figure(fid, t, inner, cap) for fid, t, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in b.SYMS.items())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>CUT&amp;RUN and CUT&amp;Tag phase 3: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for phase 3 of docs/design/chip-cut-plan.md. Not a Live page.
     Each mockup is at its real size, Interface size 14, Glass off: dark on
     .sh, light under [data-gx-theme=light]. Open with #<id>-light or
     #<id>-dark to see one drawing alone (how the PNGs beside it are made).
     The data is made up, on human studies; build_phase3.py makes this file. -->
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
    out = os.path.join(HERE, 'phase3-drawings.html')
    open(out, 'w', encoding='utf-8').write(doc)
    print('wrote', out, len(doc))


def write_pngs(only=None):
    chrome = os.environ.get('CHROME')
    profiles = os.environ.get('PROFILES')
    if not chrome or not profiles:
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)')
    url = 'file://' + os.path.join(HERE, 'phase3-drawings.html')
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
            out = os.path.join(HERE, f'p3-{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        write_pngs([a for a in sys.argv[1:] if not a.startswith('--')])
