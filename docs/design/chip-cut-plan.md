# ChIP-seq, CUT&RUN and CUT&Tag from FASTQ files

Juanjose asked on 2026-12-08 whether ChIP-seq, CUT&Tag and CUT&RUN had been
planned, then said "写一下计划" (write the plan). The
[Bulk ATAC-seq plan](atacseq-plan.md) left them as "later plans" and
compared them in its section 9, so that ATAC-seq's parts were built to be
shared. This is that plan. **Status: approved by Juanjose on 2026-12-08**
(Q973–Q987, every recommendation; his answers are at the end). Phase 0
was built and tried on 2026-12-08: see "Phase 0" at the end.


Drawings, light and dark, in [`ui/chip-cut/`](ui/chip-cut/):
`drawings.html` (every mockup at its real size; `build.py` makes it), a
picture of each as `-light.png` and `-dark.png`, and the page for
Juanjose, [`chip-cut-page.html`](ui/chip-cut/chip-cut-page.html). The
data in the mockups is made up, on human studies (LNCaP and K562 cells).

**Read** marks what was read on 2026-12-08, on the web, in nf-core's code
or in Sandhill's code (section 17). **Measured** marks numbers from the
ATAC-seq runs on the lab server. Sizes and times not marked are
**estimates** until a phase measures them.

## Why

A cell's DNA is wrapped around proteins, and other proteins sit on it at
particular places: transcription factors, which switch genes on and off,
and histones, the spools the DNA is wound on, which carry chemical marks
that say whether a stretch is active or silent. Three methods ask the same
question, "where on the DNA is this protein or this mark?", each with an
antibody that recognises it:

- **ChIP-seq.** The proteins are fixed to the DNA, the DNA is broken into
  pieces, and the antibody pulls down the pieces that carry the protein.
  It needs a million cells or more and has the most background.
- **CUT&RUN.** In whole cells or nuclei, the antibody guides an enzyme
  (MNase) that cuts the DNA on both sides of the protein; the small
  pieces float out and are sequenced. Far fewer cells and reads.
- **CUT&Tag.** The same idea with another enzyme (Tn5, the one ATAC-seq
  uses), which cuts and pastes the sequencing adapters in one go.

All three end as ATAC-seq does: reads piled up in peaks. So the second
half of the work, from peaks to changed regions, nearby genes, motifs,
pathways, the Signal tab and the report, is the Bulk ATAC-seq Guide that
is already built. The first half differs: another nf-core pipeline, a
**control** sample to measure the background, an **antibody** to name,
peaks that are sharp or wide depending on what the antibody is against,
and each method's own signs of a good library.

**A few words used below.**
- **Antibody, target.** The antibody recognises one protein or one
  histone mark: its target. `H3K27me3` is a mark; `CTCF` and `AR` (the
  androgen receptor) are transcription factors.
- **Control.** A sample that shows the background. For ChIP-seq it is
  **input DNA**: the same broken-up DNA with no antibody. For CUT&RUN and
  CUT&Tag it is **IgG**: an antibody that recognises nothing in the cell.
- **Sharp and wide peaks.** A transcription factor sits on a few dozen
  bases, so its peaks are sharp ("narrow"). Some histone marks (H3K4me3,
  H3K27ac) are sharp too; others (H3K27me3, H3K36me3) cover whole genes
  and give wide ("broad") peaks.
- **FRiP:** the fraction of reads in peaks, as in ATAC-seq.
- **Fingerprint.** A curve that shows how unevenly a sample's reads are
  spread over the genome. An antibody sample should be more uneven than
  its control.
- **Strand cross-correlation.** Reads from the two DNA strands pile up on
  either side of a real binding place, one fragment length apart. How
  clearly they do is a measure of signal that needs no peaks. Its two
  numbers are called NSC and RSC.
- **Spike-in.** A small, known amount of foreign DNA in every sample. Its
  reads say how much DNA the antibody brought down, which library size
  alone cannot.
- **SEACR:** a peak finder written for CUT&RUN, where the background is
  almost empty. **MACS** is the peak finder ATAC-seq and ChIP-seq use.
- A **peak**, **consensus regions**, a **problem-region list**, a
  **bigWig track** and a **motif** are as in the ATAC-seq plan.

## What exists today that this builds on

Read in the code on 2026-12-08, not assumed. The ATAC-seq plan said it
would build "a runner that carries any pinned nf-core pipeline". What was
built carries exactly two.

**Shared as built, usable unchanged.**
- **The runner's core** (`crates/daemon/src/quick/reads/pipeline/`): the
  job that outlives quitting, Stop and Continue with `-resume`, the disk
  watch, reading Nextflow's log and trace, the limits file, the run
  script, finding Apptainer, Singularity or Docker, the images' cache,
  the review's shape, the work folder's row and Delete.
- **The reference** (`reads/reference/`): GENCODE's checked downloads,
  the release lock, the annotation filtered to the genome's own
  sequences, ENCODE's problem-region list and gene starts, the effective
  genome sizes by read length, Download on This Mac and Send.
- **The R steps** (`assets/quick/quick.R`): Find changed regions (DESeq2
  with library sizes), the Quality check on region counts, Nearby genes
  (ChIPseeker), Motifs by bin and against the genome (monaLisa with
  JASPAR 2024) and Pathways on nearest genes. They read
  `results/peaks/regions.bed` (eight columns, the summit in the last two),
  `region_counts.tsv` and `library_sizes.tsv`. A pipeline whose hand-over
  writes those three files gets all of them.
- **The Signal tab** (`crates/daemon/src/signal/`, `app/src/panes/signal/`):
  the bigWig reader, the gene file, the list of changed regions, the
  drawing, the scale.
- **The report, the slides, the scripts and the figure options.**

**Shared in idea, but each needs a place for a third and fourth pipeline.**
- **Which pipeline** is a two-way switch, `Assay { Rna, Atac }`
  (`pipeline/mod.rs`), and beside it the code asks "is this ATAC-seq?" in
  many places: 16 files of the daemon, and the app compares the
  pipeline's name with the text `nf-core/atacseq` in 43 places of one
  file (`app/src/quick/guided/reads/pipeline/view.rs`). Two more
  pipelines would turn each of those into a four-way choice.
- **The pin** (`assets/quick/nf-core-atacseq.json`) must carry RNA-seq's
  `star_version` and `salmon_version`, empty, or it doesn't load.
- **The kept BWA index** is named after the pipeline and kept only for
  the same commit (`bwa-0.7.19-atacseq-2.2.0dev`, `index.rs`). As built,
  ChIP-seq would build its own copy of the same index: 38 minutes and
  5.4 GB again (**measured**, ATAC-seq phase 1).
- **Kept BWA indexes aren't listed in Sandhill's Files:** the list and
  Remove read STAR's receipts only (`index.rs`, `storage.rs`). The
  ATAC-seq plan left that row for later; it is still missing.
- **The hand-over** (`atac_outputs.rs`) has nf-core/atacseq's folder and
  file names written in, `narrow_peak` among them.
- **The words** "opened", "closed" and "open regions" are written into
  `quick.R`, the report, the app's steps and the Signal's filter.
- **A track has no kind.** `SignalTrackInfo` holds a path, a group and a
  sample. A control's track sent as it is would be drawn as a coloured
  sample and averaged into its group's mean (`app/src/panes/signal/mod.rs`).
- **The sample sheet** is written in three places (`files.rs`,
  `reads/mod.rs`, `find.rs`), each with ATAC-seq's four columns.

**ATAC-seq's alone, needing a counterpart for each method.** Read
quality as a whole (ataqv, TSS enrichment, the mitochondrial share,
their marks and four figures), the progress rows' table of nf-core's step
names, Experiment design's questions and rules, the stand-in Nextflow's
scenario for the checks.

**Not there at all.** Anything about a control or an antibody: not in
Your reads, the sample sheet, the hand-over, the tracks or the Signal.
A second genome beside the organism's. Counting fragments in regions
outside nf-core. The Signal's Save as Figure and Copy the Tracks to This
Mac (the genome browser plan's phases 3 and 4) are not built yet.

## The short answer

1. **One Guide for the three methods, with the method chosen up front.**
   Start an Analysis gets one row, "ChIP-seq, CUT&RUN or CUT&Tag", then
   asks which method made the libraries. The steps and their names are
   the Bulk ATAC-seq Guide's eleven (question 1).
2. **The peaks come from two nf-core pipelines, on servers, through the
   runner:** nf-core/chipseq for ChIP-seq, nf-core/cutandrun for CUT&RUN
   and CUT&Tag. Before either is added, the runner is given the shape the
   ATAC-seq plan promised: one description per pipeline, so a pipeline is
   added in one place.
3. **Both are pinned at one tested commit of their development version,**
   as Juanjose chose for nf-core/atacseq. Their newest releases are from
   2024 and were written before Nextflow's stricter syntax checker, which
   Sandhill's Nextflow uses. nf-core/chipseq 2.2.0 is about to be
   released; the pin moves to it when it is (question 3).
4. **ChIP-seq first, then CUT&RUN and CUT&Tag** (question 2).
   nf-core/chipseq is nf-core/atacseq's sibling: the same aligner, the
   same kept index, the same kind of results. It brings the control and
   the antibody, which the other two need as well.
5. **Your reads gains Antibody and Control,** and asks what the antibody
   is against: a transcription factor, a sharp histone mark or a wide
   one. That one answer sets sharp or wide peaks, how many reads are
   enough, and whether the Motifs step applies. It is guessed from the
   antibody's name and confirmed (question 5).
6. **One antibody in one analysis,** in these phases. A study with three
   antibodies is three analyses from the same folder (question 6).
7. **Spike-in: samples are compared by their own size unless the person
   says the libraries carry an *E. coli* spike-in.** Then, and only
   then, nf-core's own spike-in way is used, and the *E. coli* genome is
   fetched to count those reads. *E. coli* is another species, so this
   needs Juanjose's word under the human-and-mouse rule (question 4, and
   section 5).
8. **Read quality is each method's own:** for ChIP-seq, ENCODE's
   standards (usable reads, library complexity, reads in peaks, the
   strand cross-correlation, the fingerprint against the control); for
   CUT&RUN and CUT&Tag, the measures their authors use (fragment sizes,
   duplicates, fragments in peaks, the spike-in share), said as advice
   because no ENCODE standard exists for them.
9. **The Guide after the peaks is ATAC-seq's,** with three changes: it
   says "gained" and "lost" where ATAC-seq says "opened" and "closed";
   Motifs is left out for histone marks; and for CUT&RUN and CUT&Tag
   Sandhill counts the fragments in the merged peaks itself, because
   nf-core/cutandrun makes no count table (section 10).
10. **The Signal tab draws each control as a grey track** under its
    group, on the same scale, in Groups and in Every sample.
11. **Experiment design gains the three methods,** with a question that
    helps choose between them, in the last phase.
12. **Six phases,** the first with no screen and the last for
    Experiment design. Each of the four between ends with Juanjose
    opening public human data on the lab server, with the gates written
    in section 14.

## 1. One Guide or three

**What differs between the three methods, and what doesn't.**

| | ChIP-seq | CUT&RUN | CUT&Tag |
|---|---|---|---|
| nf-core pipeline | chipseq | cutandrun | cutandrun |
| Control | input DNA; every sample needs one | IgG; advised, not required | IgG; advised, not required |
| Reads | single-end or paired-end | paired-end only | paired-end only |
| Aligner and kept index | BWA, shared with ATAC-seq | Bowtie2 | Bowtie2 |
| Peak finder | MACS3 | SEACR (or MACS2) | SEACR (or MACS2) |
| Spike-in genome | none | *E. coli*, when the libraries carry one | *E. coli*, when the libraries carry one |
| Count table for comparing groups | nf-core makes it | Sandhill makes it | Sandhill makes it |
| Read quality | ENCODE's ChIP-seq standards | the authors' advice | the authors' advice; duplicates and Tn5's pattern read differently |
| Experiment design's advice | cells, fixing, input DNA, 20 to 45 million reads | cells or nuclei, IgG, a few million read pairs | the same, fewer cells still |
| Steps of the Guide, and their names | the same eleven | the same | the same |
| Your samples to Report | the same | the same | the same |

CUT&RUN and CUT&Tag share everything Sandhill runs; they differ in what
Read quality expects and in Experiment design's advice. ChIP-seq differs
from them in the pipeline and its results, and shares the Guide.

**The choices.**

- **A (recommended): one Guide, one row in Start an Analysis named for
  all three, then "Which method made the libraries?"** (drawing
  `start-one`). The row reads "ChIP-seq, CUT&RUN or CUT&Tag", so each
  name is there to be found. The page after it has three pills and one
  line saying what the method changes. The Guide's header then says
  the method ("CUT&Tag · human · 4 samples and 1 control").
  - Why: "What kind of data?" already has four rows (Bulk RNA-seq,
    Single-cell RNA-seq, Bulk ATAC-seq, Immunofluorescence images).
    Three more make seven, more than Welcome's window shows without
    scrolling (drawing `start-three`), and the three new lines would say
    nearly the same thing. In Experiment design the same row lets a
    person who hasn't chosen a method yet be helped to choose one.
  - Costs: one more page, one more click.
- **B: three rows,** one for each method. No extra page. Costs: seven
  rows, and a planner must know the method before any advice.
- **C: two rows,** "ChIP-seq" and "CUT&RUN or CUT&Tag", following the
  two pipelines. Costs: the split is Sandhill's plumbing, not something
  the person at the bench thinks in; six rows.

Not offered: the name "Bulk chromatin". Nobody at the bench says it, and
Bulk ATAC-seq is chromatin too.

**In the code,** whichever is chosen: the three methods are one family
with one set of steps, a method (ChIP-seq, CUT&RUN, CUT&Tag) and a
target kind (section 7) in the analysis's record. Bulk ATAC-seq stays
its own kind; folding it into the family is not in this plan.

## 2. Where it runs

**On a connected server only, the one holding the reads,** as for Bulk
ATAC-seq and the full RNA-seq pipeline: Intel or AMD Linux, Apptainer,
Singularity or Docker already there, an ordinary account. This Mac isn't
offered (settled for nf-core pipelines). The Guide after the peaks runs
in the analysis's R; the Signal tab reads the tracks from the server.

**The server lines** (all **estimates**; phases 1 and 3 measure them):

| | ChIP-seq | CUT&RUN and CUT&Tag |
|---|---|---|
| Cores, least and comfortable | 8 and 16, ATAC-seq's line | 8 and 16 |
| Memory, least and comfortable | 32 GB and 64 GB, ATAC-seq's line | 16 GB and 32 GB |
| What sets the memory | Picard's duplicate marking peaked at 28 to 29 GB in ATAC-seq (**measured**); the same step, on fewer reads | Bowtie2's index is about 3.2 GB in memory (**read**, ATAC-seq plan); libraries are a tenth the size |
| Free disk for a typical study | about 150 GB for 6 samples and 2 controls of 30 million reads | about 40 GB for 8 samples and 2 controls of 8 million read pairs |
| Time for that study on a server like the lab's | 3 to 5 hours with the index kept | 1 to 2 hours with the index kept |

How the ChIP-seq numbers were scaled: the ATAC-seq run on the lab server
(four samples of 35 to 42 million 2×100 read pairs) took 4 h 12 min and
238 GB (**measured**). A ChIP-seq sample of 30 million 76-base reads has
about a third of the bases of one of those. nf-core's own step sizes ask
for up to 12 cores and 72 GB, capped by Sandhill's limits file at what
the server has, as today.

As for ATAC-seq, a server under the least line gets a yellow warning and
may still start (question 383's answer), until a measured run sets the
line.

## 3. Getting the peaks for ChIP-seq: nf-core/chipseq

### The pipeline and its release

nf-core/chipseq is the community's ChIP-seq pipeline, under the MIT
licence (**read**). Its steps, from its README (**read**): FastQC; Trim
Galore; alignment with BWA (the default), Bowtie2, Chromap or STAR;
Picard to merge a sample's lanes and runs and mark duplicates; filters
(problem regions, duplicates, reads placed at several places, more than 4
mismatches, pairs that don't fit); Picard's metrics; bigWig tracks
"scaled to 1 million mapped reads"; deepTools' profile at genes and its
fingerprint of each sample against its control; phantompeakqualtools'
strand cross-correlation with NSC and RSC; MACS3 peaks, each sample
against its control; HOMER's annotation; consensus regions for each
antibody with BEDTools and their counts with featureCounts; DESeq2's PCA
and clustering; an IGV session; MultiQC.

**Releases** (**read**, GitHub): 2.1.0 on 2024-10-07, 2.0.0 on
2022-10-03, 1.2.2 on 2021-04-22.

**Its development version is a release candidate.** On 2026-12-04 the
version on the `dev` branch became "2.2.0" and a pull request to release
it was opened (number 553, "pipeline_release/2.2.0"); it was still open
on 2026-12-08, with nf-core's own check complaining about one config
line (**read**). The newest commit is `fa365ecb`, of 2026-12-04. Against
2.1.0 it has (**read**, its changelog and code):
- code that passes Nextflow's stricter checker (0 errors in nf-core's
  own table of pipelines, **read**); 2.1.0 has constructs the checker
  refuses, in its config and its main workflow (**read** in its code;
  not tried);
- the plugin `nf-schema` 2.7.3 in place of the archived `nf-validation`;
- Nextflow 25.10.4 or later asked for; Sandhill has 26.10.7;
- a fix for single-end studies: 2.1.0 passes featureCounts its
  paired-end switch for single-end reads, and the counting step fails
  (issue 451). Most ChIP-seq is single-end;
- fixes for two antibodies on one sample name, and for one sample
  against several controls (issues 440, 467, 510);
- MACS3 3.0.4, BWA 0.7.19 (the version ATAC-seq's pin has), samtools
  1.24, deepTools 3.5.6;
- the merged alignments' suffix written `.mLb.` everywhere, and the
  counts file named `.featureCounts.tsv`, as in ATAC-seq's pin.

**Recommended (question 3): pin `fa365ecb`, or 2.2.0 itself if it is out
when building starts,** after the startup check below passes. It is the
answer Juanjose gave for nf-core/atacseq (answer 2 of that plan), and
here the development version is days from a release.

**The startup check, before anything is built** (phase 0): the pinned
commit's own stub run on Sandhill's Nextflow 26.10.7 with Sandhill's
sheet, parameters and limits, on nf-core's small human test files, as
was done for nf-core/atacseq on 2026-11-29. It also checks one thing
read in the code and not tried: 35 of the pipeline's 52 steps choose
their image by asking whether the container system is called
"singularity", so under Apptainer they may ask for a Docker address
(**read**). ATAC-seq's pin runs under Apptainer on the lab server; the
check says whether this one does.

### What it makes

Under `results/pipeline/`, with BWA and narrow peaks (**read**, the
development version's own record of its outputs):

| What | Where | Used by Sandhill for |
|---|---|---|
| Filtered alignments per sample and control | `bwa/merged_library/*.mLb.clN.sorted.bam` | kept; usable reads |
| Alignment numbers, duplicates, insert sizes | `bwa/merged_library/samtools_stats/`, `picard_metrics/` | Read quality |
| Tracks for every sample and every control, "scaled to 1 million mapped reads" | `bwa/merged_library/bigwig/*.bigWig` | the Signal tab |
| Each sample's peaks, with summits when narrow | `bwa/merged_library/macs3/narrow_peak/*_peaks.narrowPeak`, `*_summits.bed` (`broad_peak/*_peaks.broadPeak` when wide) | Read quality, the hand-over |
| Consensus regions for the antibody, and their counts | `…/consensus/<antibody>/<antibody>.consensus_peaks.bed`, `.featureCounts.tsv`, `.summary` | the hand-over, reads in peaks |
| Strand cross-correlation | `bwa/merged_library/phantompeakqualtools/*.spp.out` (its ninth and tenth columns are NSC and RSC) | Read quality |
| Fingerprint, one for each sample with its control | `bwa/merged_library/deepTools/plotFingerprint/*.plotFingerprint.raw.txt`, `.qcmetrics.txt` | Read quality's figure |
| MultiQC | `multiqc/narrow_peak/multiqc_report.html` | the Viewer |
| A copy of the genome | `genome/` | Motifs |

**What it doesn't make:** one track for each group (nf-core/atacseq
merges a group's replicates; nf-core/chipseq doesn't), so the Signal
shows each group as the mean of its samples, which it already does for an
ATAC-seq run continued without group tracks. No track of a sample with
its control taken away. No table of changed regions; that is the Guide's
work, as for ATAC-seq.

### Its settings

**Recommended: nf-core's defaults, with the peaks sharp or wide by what
the antibody is against** (section 7). nf-core's default is wide peaks
for everything ("MACS3 is run by default with the `--broad` flag",
**read**); `narrow_peak` switches to sharp ones for the whole run. So a
transcription factor or a sharp mark gets `narrow_peak: true`, and a wide
mark nf-core's default. This is the one setting Sandhill chooses, and the
methods say which.

**The files Sandhill writes,** shown behind Show the Files and runnable
without Sandhill, as for ATAC-seq:
- `samplesheet.csv` in nf-core/chipseq's seven columns (section 7);
- `params.yaml`: `input`, `outdir`, `fasta`, `gtf` (filtered to the
  genome's sequences), `blacklist`, `macs_gsize`, `narrow_peak` when
  sharp, `save_reference`, the kept `bwa_index` when present, and
  `multiqc_title`;
- `sandhill.config`, the limits file; `run-pipeline.sh` with the pinned
  commit.

**The effective genome size is always passed,** from the same table by
read length as ATAC-seq (the plan's section 2). Without it or a read
length "the pipeline stops with an error" (**read**).

**No mitochondrial filter and no `mito_name`:** nf-core/chipseq has
neither (**read**).

### Three things in it, and what Sandhill does about them

- **Reads in peaks counted once for every peak a read touches.** The
  command is the one in nf-core/atacseq, line for line (**read**), with
  the fault the ATAC-seq plan describes. Sandhill takes the share from
  featureCounts' summary on the antibody's consensus regions, as it does
  for ATAC-seq.
- **MACS3 works out the fragment length itself, and can fail on a weak
  single-end sample:** "needs at least 100 paired peaks at + and - strand
  to build the model, but can only find 0" (**read**, issue 524, open).
  nf-core never passes a fragment length to MACS3. Sandhill reads this
  failure and says it plainly (section 8).
- **The fingerprint's numbers are thin.** nf-core runs deepTools'
  fingerprint without the switch that adds its comparison numbers, so
  the file has each sample's curve and three simple numbers, no measure
  of how far a sample is from its control (**read**, nf-core's command
  and deepTools' code). Read quality draws the curves and judges by eye,
  with words (section 9); it gives the fingerprint no pass mark.

### A study without input DNA

nf-core/chipseq finds no peaks for a sample that names no control: such
a row is taken for a control itself (**read**, its code). Its
maintainers' advice for such a study is to run nf-core/atacseq instead
(**read**, issue 457). **Recommended (question 12): Sandhill asks for a
control for every ChIP-seq sample and says why;** a study with none
can't start as ChIP-seq in these phases. One control may serve several samples; one
sample can't have two controls (**read**, its sheet checker).

## 4. Getting the peaks for CUT&RUN and CUT&Tag: nf-core/cutandrun

### The pipeline and its release

nf-core/cutandrun is "a best-practice bioinformatic analysis pipeline for
CUT&RUN and CUT&Tag experimental protocols" (**read**, its usage page),
under the MIT licence. One pipeline serves both methods; it has no switch
between them. Its steps, from its README (**read**): FastQC; Trim Galore;
"Alignment to both target and spike-in genomes" with Bowtie2; a filter on
alignment quality; Picard's duplicate marking; bedGraph and bigWig
tracks; peaks with SEACR or MACS2; consensus peaks; deepTools' PCA,
fingerprint and correlation; peak counts, how well replicates' peaks
agree, and FRiP; fragment sizes; heatmaps; an IGV session; MultiQC.

**Releases** (**read**, GitHub): 3.2.2 on 2024-02-01, 3.2.1 on
2023-10-25, 3.2 on 2023-08-31. Its development version, "3.3.0dev", is
being worked on now: its newest commit, `4dbdddb2`, is from 2026-12-08,
the day this was written. It asks for Nextflow 25.10.4 or later and uses
`nf-schema` 2.7.3 on nf-core's current template (**read**), as
nf-core/chipseq's does. No release is announced.

**3.2.2 doesn't start on Sandhill's Nextflow.** Its users report that it
fails on Nextflow 25.10 and later, its own test included, and runs only
on 24 and 25.04 (**read**, issues 301, 309 and 318; not tried here).
Sandhill's `sandhill-nextflow` holds 26.10.7.

**Recommended (question 3): pin one tested commit of 3.3.0dev,** after
the same startup check. Three things about it:
- "Spike-in reads are now aligned with the same Bowtie2 pairing flags as
  target reads, which changes spike-in scale factors" (**read**, its
  changelog). 3.2.2 threw away every spike-in fragment shorter than twice
  the read length, which with long reads biased the scaling between
  groups (issue 323). The pin's commit and that line go into the methods.
- On Nextflow 26.04 and later, a yes-or-no setting typed on the command
  line is read wrongly; given in a settings file it is read right
  (**read**, issue 326, tested by its reporter on 26.10.7). Sandhill
  always writes a settings file (`params.yaml`).
- Its tools are older than the other two pipelines': Bowtie2 2.4.4,
  SEACR 1.3, MACS2 2.2.7.1, deepTools 3.5.1 (**read**).

### What differs from nf-core/atacseq and nf-core/chipseq

- **Paired-end reads only:** "This pipeline does not support single-end
  reads" (**read**). Your reads refuses a single-end CUT&RUN or CUT&Tag
  study with that sentence.
- **Its sample sheet** is `group,replicate,fastq_1,fastq_2,control`:
  `control` names the control's group. "If there are an equal number of
  replicates assigned to the samples from the control group … the IgG
  controls will automatically be assigned to the same replicate number.
  If there is a mismatch then the first replicate of the control group
  will be assigned to all" (**read**).
- **The control is optional.** With IgG, SEACR calls no peak where the
  IgG is as high as the sample. Without (`use_control: false`), "SEACR
  calls enriched regions in target data by selecting the top 5% of
  regions" (**read**).
- **Duplicates are removed from the controls only,** by default: in the
  samples "such duplicates are generally valid", while controls "have
  relatively high duplication rates due to non-specific interactions"
  (**read**). Sandhill keeps that default.
- **Tracks are scaled in one of five ways** (`normalisation_mode`:
  Spikein, the default, or RPKM, CPM, BPM, None; **read**). Section 5.
- **Consensus peaks are merged for each group** by default, or across
  every sample with `consensus_peak_mode: all` (**read**). With one
  antibody in an analysis (section 7), "all" is the antibody's merged
  peaks, which is what the Guide needs. Sandhill sets it.
- **No count table.** Nothing counts the fragments in the consensus
  peaks: no featureCounts, no DESeq2, no annotation of the peaks
  (**read**, its code, both versions). Section 10 says how Sandhill
  counts them.
- **No FRiP at its defaults.** The step that computes it gets nothing to
  work on when duplicates are removed from the controls only, which is
  the default (**read** in its code, and its users say so in issue 291;
  not tried). Sandhill takes the share from its own count, as it does
  for the other pipelines.
- **SEACR's peaks have no summit.** Each line is a region, its total
  signal, its highest signal and the stretch where the signal is highest
  (**read**, SEACR's README). Sandhill takes the middle of that stretch
  as the summit, for Motifs.
- **Its results are laid out differently:** `02_alignment/bowtie2/target/markdup/`
  for the alignments, `03_peak_calling/03_bed_to_bigwig/` for the tracks,
  `03_peak_calling/04_called_peaks/` for each sample's peaks and
  `04_reporting/` for the reports (**read**). The hand-over for this
  pipeline is its own reader.

### Its settings

**Recommended: nf-core's defaults, with three things set.**
- `consensus_peak_mode: all`, above.
- `normalisation_mode`: `CPM`, each sample's own size, unless the person
  names a spike-in (section 5). nf-core's default is `Spikein`.
- `peakcaller: seacr`, nf-core's default, with the IgG control when there
  is one (question 7). SEACR was written for these methods: with a
  background this empty, "any spurious background read" can be "called as
  a peak" by a ChIP-seq peak finder (**read**, Meers and others 2019).
  nf-core's advice is to switch to MACS2 only "if you are having trouble
  calling peaks in SEACR" (**read**). SEACR finds sharp and wide peaks
  without being told which, so the target kind doesn't change the peak
  finding here; it still sets what Read quality expects and whether
  Motifs applies.
- `mito_name: chrM`, which nf-core/cutandrun asks for with a genome of
  one's own (**read**); mitochondrial reads are kept, its default.

**The files Sandhill writes:** `samplesheet.csv` in nf-core/cutandrun's
five columns; `params.yaml` with `input`, `outdir`, `fasta`, `gtf`
(filtered), `blacklist` (always named: nf-core/cutandrun doesn't pick one
by itself, **read**, its pull request 288), the kept `bowtie2` index when
present, `save_reference`, `igenomes_ignore`, the settings above and
`multiqc_title`; and, when a spike-in is named, `spikein_fasta`,
`spikein_bowtie2` (both, always: given only the first, nf-core can take
another genome's index, issue 313) and `dump_scale_factors`; the limits
file and the run script, as for the others.

**Two known faults Sandhill steps around.** A sample with no alignments
at all stops the whole run at SEACR (issue 303, open): Your reads' check
of each file and Leave Out a Sample… cover it. And SEACR and MACS2 can
disagree wildly on the same sample (issue 292, open, "199 against
594,947" peaks): one more reason to offer one peak finder and say which.

## 5. Spike-in

### Why it matters

Comparing two samples by their own size assumes the antibody brought down
about as much DNA in both. That fails exactly where it is most
interesting: a drug that removes a histone mark from the whole genome
leaves a sample with a fraction of the signal, and scaling each sample
to a million reads blows the little that is left back up to look like
the untreated one. The textbook case: "inhibition of the
methyltransferase EZH2 reduces global levels of histone H3 lysine 27
trimethylation (H3K27me3). However, standard ChIP-seq normalization and
analysis methods fail to detect a decrease" (**read**, Egan and others
2016). A
spike-in is a ruler for that: a fixed amount of foreign DNA in every
tube. If a sample has four times the share of spike-in reads, the
antibody brought down a quarter of the DNA.

### What nf-core/cutandrun does

- **Its default is the *E. coli* spike-in.** "Traditionally, DNA from E.
  coli is carried along with bacterially-produced enzymes that are used
  in CUT&RUN and CUT&Tag experiments … Since a constant amount of protein
  is added to the reactions and brings along a fixed amount of E. coli
  DNA, E. coli reads can be used to normalize epitope abundance"
  (**read**, its usage page). Each sample's track is multiplied by
  10,000 divided by its reads aligned to *E. coli* (**read**, its code:
  `normalisation_c / bt2_total_aligned`).
- **Its own page warns against relying on it.** "Many commercially
  available kits now have very low levels of E. coli DNA in them, which
  therefore requires users to spike-in their own DNA for normalisation
  which is not always done. Secondly the normalisation approach is
  dependant on the cell count between samples being constant, which in
  our experience is quite difficult to achieve especially in tissue
  samples" (**read**). And: "If you see very low spike-in levels for all
  samples … spike-in normalisation cannot be used and normalisation must
  be switched to read count" (**read**, its output page).
- **How many reads are enough,** in its words: samples "have usually <
  1% spike-in alignment (but still with > 1000 reads to reach above noise
  thresholds) while IgG should have the most … (2-5%)" (**read**).
- **A sample with no *E. coli* reads at all is scaled by 1,** not
  refused (**read**, its code: the divisor falls back to the constant).
  Beside samples scaled by 5 or 50, that is a wrong track with no
  warning.
- **With any other mode, the spike-in genome isn't used.** The code sets
  up the spike-in genome and its index only when the mode is `Spikein`
  (**read**, `prepare_genome.nf`), and its changelog for 3.1 says
  "Spike-in genome processes and checks no longer run when the
  normalisation mode is set to something other than `SpikeIn`"
  (**read**). So nf-core/cutandrun can run with the human genome alone;
  phase 0's startup check confirms it.
- **The makers of the enzymes say the same.** EpiCypher, for CUT&RUN:
  normalising "was originally performed with carryover E. coli DNA from
  MNase preparation … however pure preps of enzyme require post hoc DNA
  spike-in", and it advises adding its *E. coli* DNA "to all CUT&RUN
  reactions", aiming for about 1% of the reads (0.2 to 5%). For CUT&Tag
  its enzyme "is highly purified … so residual E. coli DNA cannot be used
  for sequencing normalization", and it doesn't advise adding any
  (**read**, its pages). So the *E. coli* spike-in is sound where the DNA
  was added on purpose, or where a lab's own enzyme carries it; with a
  bought CUT&Tag enzyme there is usually nothing to count.
- **For the read-count modes,** its advice: "we recommend using CPM with
  a bin size of 1 as a default" (**read**).

### The rule this meets

"Focus on human and mouse; other species and own files stay as options,
never tested" (Juanjose, 2026-11-28, `docs/decisions/window.md`). *E.
coli* is another species. The rule was written about the organism a
person studies. A spike-in genome is never studied: its reads are only
counted, and they come inside human samples. Whether that falls under
the rule is Juanjose's to say.

### The choices (question 4)

- **A (recommended): each sample's own size by default, and the *E.
  coli* spike-in as a choice in Your reads, with Juanjose's word.**
  - Your reads for CUT&RUN and CUT&Tag gets one row: **Spike-in: None ·
    *E. coli* DNA**, starting on None. Its line: "Pick *E. coli* DNA if
    you added it to every tube, or if your own enzyme carries enough of
    it. It lets a change across the whole genome show."
  - On None, nf-core runs with `CPM`. No *E. coli* file is fetched or
    used. The Guide says, in Find changed regions, that samples were
    compared by their own size and what that can hide.
  - On *E. coli* DNA, nf-core runs its own default. Sandhill fetches the
    *E. coli* K-12 MG1655 genome once (about 4.6 million bases, 1.4 MB;
    **estimate**), asked first in the review with its source and
    checksum, and keeps it with its small Bowtie2 index beside the
    references. Read quality shows each sample's spike-in reads and
    share, and warns when any sample has fewer than 1,000 (nf-core's
    line) or none, offering **Find the Peaks Again by Sample Size**,
    which reuses the finished alignments. The tracks, the peaks and Find
    changed regions then all use the spike-in, and the report says so.
  - *What Juanjose's word covers:* the *E. coli* genome is fetched and
    aligned to, only when a person picks it, only to count reads. Nothing
    about *E. coli* is analysed, annotated or shown beyond a number per
    sample. The checks run on human samples only: the *E. coli* reads are
    inside them.
  - Costs: one more thing to ask; a person who didn't know their enzyme
    carried *E. coli* DNA never sees it.
- **B: each sample's own size only. No *E. coli* anywhere.** The rule
  holds without a ruling. Costs: a change across the whole genome can't
  be seen in Sandhill; the methods say Sandhill left nf-core's default.
- **C: nf-core's default as it is, the spike-in always.** Costs: the *E.
  coli* genome for every analysis, and silently wrong tracks whenever a
  kit carries little *E. coli* DNA, which nf-core itself says is now
  common.
- **D: always count the *E. coli* reads, decide afterwards.** Sandhill
  would align every sample to *E. coli* in a step of its own, run nf-core
  with `CPM`, show the spike-in share in Read quality always, and offer
  the spike-in as a switch in Find changed regions and the Signal.
  Gives: an unexpected whole-genome change gets noticed. Costs: the *E.
  coli* genome for every analysis; a step of Sandhill's own to write and
  keep; peaks found one way and compared another.

**Not offered, and why.**
- **Other spike-in genomes.** nf-core/cutandrun can use yeast or fruit
  fly DNA instead (`spikein_genome`, **read**), and one maker's CUT&Tag
  kit advises fruit fly nuclei (**read**, Cell Signaling Technology's
  page). Two more species; left for a later ruling if a lab of
  Juanjose's needs one.
- **A spike-in for ChIP-seq.** The known way adds chromatin of another
  species, "usually from Drosophila melanogaster" (**read**, DiffBind's
  guide; Egan and others 2016; Orlando and others 2014).
  nf-core/chipseq has no spike-in support (**read**, its issue 321,
  open). Left out; Experiment design says so
  when a whole-genome change is expected.
- **Reads in peaks** as the size of a sample, DESeq2's own way: already a
  choice under Change… in Find changed regions, for studies expected to
  change only a little. It hides a whole-genome change even more.
- **Counting on background windows** (csaw). DiffBind's guide calls it
  "the 'safest' method" when there is no spike-in (**read**). It was left
  out of the ATAC-seq plan for needing the alignments in R, and the same
  holds. It is the first thing to add if own size proves too blunt.

### In Find changed regions

- **Own size:** DESeq2's size factors come from each sample's usable
  fragments, as for ATAC-seq (DiffBind's default).
- **Spike-in:** they come from each sample's *E. coli* reads instead,
  as DiffBind does when "spike-in reads [are] included in the
  experiment" and counted (**read**, its guide). The hand-over
  writes them into `library_sizes.tsv` in a second column, so the R step
  needs no new mechanism, and the step's sentence says which was used.

## 6. The reference

| | ChIP-seq | CUT&RUN and CUT&Tag |
|---|---|---|
| Genome and annotation | GENCODE 50 (human), M39 (mouse), as today | the same |
| Annotation passed to nf-core | filtered to the genome's own sequences, as for ATAC-seq | the same |
| Aligner's index | BWA's, **the one ATAC-seq built** (below) | Bowtie2's: built by the first run, then kept (about 4 GB, 1 to 3 hours; **estimate**) |
| Problem regions | ENCODE's GRCh38 list, ENCFF356LFX, already shipped; excluderanges' GRCm39 list for mouse | the CUT&RUN suspect list, the one nf-core/cutandrun bundles (question 8) |
| Effective genome size | deepTools' table by read length, as for ATAC-seq | not needed by SEACR |
| Gene starts | not used by nf-core/chipseq | not used |
| Mitochondrial chromosome | no setting | `chrM`, named; its reads are kept |
| Spike-in genome | none | *E. coli* K-12 MG1655, only when chosen (section 5) |

**One BWA index for ATAC-seq and ChIP-seq.** BWA's index depends on the
genome and on BWA, not on the pipeline that asked for it. The pins of
nf-core/atacseq and of nf-core/chipseq's development version both have
BWA 0.7.19 (**read**). Today the kept index is named after the pipeline
and reused only for the same commit (`index.rs`). Recommended: name it
after the genome's release and BWA's version alone, and let any pipeline
whose BWA has the same version use it. A server that has run ATAC-seq
then starts ChIP-seq with no index to build. The index ATAC-seq already
built is found under its old name and kept.

**Bowtie2's index** is kept the same way, under its own name, with the
same lock, lease and receipt.

**Both indexes get their row in Sandhill's Files,** with Remove asked in
the row. The ATAC-seq plan left BWA's row for later, and it is still
missing (section "What exists today").

**Problem regions for CUT&RUN and CUT&Tag** (question 8). Since its
release 3.2, nf-core/cutandrun bundles "more accurate CUT&RUN specific
regions rather than the old ChIP-Seq ENCODE blacklist" (**read**, its
changelog): the CUT&RUN suspect list of Nordin and others (Genome Biology
2023, CC BY 4.0), made from the places where 20 human negative controls
kept giving peaks. For hg38 it has 1,049 regions, under 0.2% of the
genome, the whole mitochondrial chromosome among them (**read**, the
paper and the file). nf-core's own tests use it.
- **Recommended: that list, shipped inside Sandhill with its credit,** as
  ENCODE's two files are. The pipeline was written and is tested with it,
  and SEACR "is particularly sensitive to spurious signal" (**read**, the
  paper). Sandhill ships its own checked copy of the `chr`-named hg38
  file, because the pipeline's second copy of it has places one base off
  (**read**, its pull request 288). It was made from CUT&RUN controls
  only; the same list is used for CUT&Tag, as nf-core does.
- ENCODE's list, as for ATAC-seq and ChIP-seq. Gives: one list for every
  method. Costs: it was made from ChIP-seq inputs, and the pipeline's
  authors left it for a reason.
- For mouse the paper has an mm39 list; it ships as it is and Juanjose
  tests mouse himself.

## 7. Your reads: the antibody, the control, and what the antibody is against

Drawings: `reads-chip` and `reads-cut`.

Your reads keeps what ATAC-seq's has (the files found, pairs and lanes,
Group and Replicate guessed from the names and confirmed before the run,
the organism, checksums) and adds three things.

**1. Antibody.** A column of the sample table: what each sample's
antibody recognises (`AR`, `H3K27me3`). nf-core/chipseq needs it: "The
`antibody` column is required to separate the downstream consensus peak
merging for different antibodies" (**read**). It is guessed from the
names and typed over when wrong.

**2. Control.** A second part of the table lists the controls, under a
line saying what a control is. Each sample's Control cell names its
control, from a menu of them.
- A file is taken for a control when its name has `input`, `IgG`,
  `control`, `ctrl` or `WCE` in it; its kind (Input DNA, IgG) shows in
  its Antibody cell and can be changed.
- A sample's control is guessed: the control that shares the sample's
  group in its name; with one control, every sample gets it.
- **ChIP-seq:** every sample needs a control (section 3). One control may
  serve several samples. Continue waits until each has one.
- **CUT&RUN and CUT&Tag:** a study without IgG runs, with a line: "No
  control: peaks are the strongest 5% of regions, nf-core's rule without
  one." nf-core pairs samples and controls by replicate number
  (section 4), so the Controls card says which sample got which.
- Controls aren't compared between groups: they leave Your samples and
  the steps after it, and come back as grey tracks in the Signal.

**3. What the antibody is against.** One row of pills over the table:
**Transcription factor · Histone mark, sharp · Histone mark, broad.**
- It is guessed from the antibody's name by ENCODE's lists (**read**,
  its histone ChIP-seq page): H3K27me3, H3K36me3, H3K4me1, H3K79me2,
  H3K79me3, H3K9me1, H3K9me2 and H4K20me1 are wide; H3K27ac, H3K4me2,
  H3K4me3, H3K9ac and H2A.Z are sharp; H3K9me3 is wide and a case of its
  own, in repeats. A name that isn't a histone mark is a transcription
  factor. The guess is marked and confirmed with the
  groups.
- What it sets:

| | Transcription factor | Histone mark, sharp | Histone mark, broad |
|---|---|---|---|
| ChIP-seq peaks (MACS3) | sharp | sharp | wide, nf-core's default |
| CUT&RUN and CUT&Tag peaks (SEACR) | the same for all three | | |
| Reads that are enough (Read quality) | fewest | middle | most |
| Fragment sizes expected (CUT&RUN, CUT&Tag) | short, under 120 bases | one and two nucleosomes | one and two nucleosomes |
| Motifs step | yes | no (question 9) | no |

**One antibody in one analysis** (recommended, question 6).
nf-core/chipseq sets sharp or wide peaks for a whole run, and both
pipelines merge peaks for one antibody at a time. The Guide after the
peaks works on one table of regions. So an analysis is about one
antibody:
- when the folder holds several, Your reads asks "This analysis is
  about:" with a pill for each antibody found; the other antibodies'
  samples are unticked, and the chosen one's controls stay;
- another antibody is another analysis from the same folder. The reads
  are linked, never copied, and the index and the images are kept, so it
  costs only the run itself; the controls are aligned again, and the
  review says so.
- Several antibodies in one run, with the Guide's later steps asked for
  each, is a later plan.

**Sample sheets.** Sandhill's own kind gains `antibody` and `control`
columns after `group` and `replicate`. An nf-core/chipseq or
nf-core/cutandrun sheet is used as written. Experiment design's
`samples.csv` (section 12) fills the same columns, so nothing is guessed
when the names match the plan.

**What Sandhill writes for nf-core,** keeping the map from the person's
names to nf-core's and back, as for ATAC-seq:
- ChIP-seq: `sample,fastq_1,fastq_2,replicate,antibody,control,control_replicate`.
  `sample` is the group; a control is a sample with no antibody and no
  control (**read**, its usage page).
- CUT&RUN and CUT&Tag: `group,replicate,fastq_1,fastq_2,control`.

**Reads.**
- ChIP-seq takes single-end and paired-end. Single-end reads are
  stretched to 200 bases for the tracks (nf-core's `fragment_size`,
  **read**), and one line says the fragment sizes can't be measured.
- CUT&RUN and CUT&Tag: paired-end only (section 4).
- The read length sets the effective genome size for ChIP-seq, as for
  ATAC-seq.

## 8. While it runs, and when it fails

The full pipeline's page, with each pipeline's own table from its step
names to the page's rows, as for ATAC-seq:
- **a row for each sample and each control:** Waiting, Checking the
  reads, Trimming, Aligning, Filtering, Measuring quality, Finding peaks
  (samples only), Done or Failed;
- **the study's rows:** Merging the peaks and counting (for CUT&RUN and
  CUT&Tag the counting is Sandhill's own step after nf-core ends,
  section 10), Comparing the samples, Making the report;
- **setting-up lines** while they matter: the pipeline, the tools'
  images, the reference, the index ("Using the BWA index built on 6
  December" when ATAC-seq left one).

Stop, Continue Finding Peaks, the disk watch, Recent and the
notification are the full pipeline's.

**Failures that are new:**

| What happened | What Sandhill says and offers |
|---|---|
| ChIP-seq: MACS3 can't work out the fragment length of a weak single-end sample (issue 524) | "MACS3 couldn't find enough clear peaks in Veh_AR_2 to measure its fragment length. Its antibody may have pulled down little." Leave Out a Sample…, or Continue with 200 Bases, which passes MACS3 a set fragment length |
| No peaks in a sample | As for ATAC-seq: the sample named, Read quality, Leave Out a Sample… |
| A control is missing or unreadable | The control named; the samples that need it listed; Choose Another Control… in Your reads |
| CUT&RUN, CUT&Tag with a spike-in: a sample has no *E. coli* reads | Found by Read quality, not a failure of the run: Find the Peaks Again by Sample Size (section 5) |
| CUT&RUN, CUT&Tag: Sandhill's counting step fails | The step's log; Count Again. nf-core's results are kept |

## 9. When it ends: the hand-over and Read quality

The hand-over writes the three files of section 10 and links nf-core's
peaks, tracks, alignments and MultiQC page. Read quality then judges
each library, with the look of ATAC-seq's step: a sentence, tiles, four
figures, the table with its marks, What to look at, Open MultiQC's
Report and Show the Signal. Controls have their own rows under the
samples, with a dash where a measure has no meaning for them. Only a
failed check is a warning; a middle band is a plain note (question 778's
answer). Every mark below is a proposal Juanjose reads before its phase
ships.

### ChIP-seq, by ENCODE's standards

Drawing: `quality-chip`.

| Measure | From | Pass mark | Where the mark comes from |
|---|---|---|---|
| Reads | Trim Galore's reports | shown | — |
| Alignment rate | samtools flagstat | as ATAC-seq: a warning under 80% | ENCODE's ATAC-seq line, kept for one rule across methods; BWA places almost every read |
| Usable reads (fragments for pairs), after nf-core's filters | flagstat of the filtered alignments | Transcription factor or sharp mark: 20 million; a note from 10 to 20, a warning under 10. Wide mark: 45 million; a note from 20 to 45, a warning under 20 | ENCODE: "Each replicate should have 20 million usable fragments", "low read depth: 10 million to 20 million"; "For broad-peak histone experiments, each replicate should have 45 million usable fragments" (**read**); the 20 million line for wide marks is ENCODE's earlier standard (**read**) |
| Not duplicates (a stand-in for library complexity) | Picard's duplicate metrics on the merged library | above 0.8 fine (ideal above 0.9); a note from 0.5 to 0.8; a warning under 0.5 | ENCODE's ChIP-seq bands for NRF: under 0.5 concerning, 0.5 to 0.8 acceptable, 0.8 to 0.9 compliant, above 0.9 ideal (**read**, its terms page); "Preferred values are as follows: NRF>0.9, PBC1>0.9, and PBC2>10" (**read**). As for ATAC-seq, nf-core doesn't compute NRF itself, and the step says this is a stand-in |
| Reads in peaks (FRiP) | featureCounts' summary on the antibody's consensus regions | a warning under 1% | "The ENCODE Consortium scrutinizes experiments in which the FRiP falls below 1%", with its caution that "a FRiP below the threshold does not automatically mean failure" (**read**, Landt and others). ENCODE today gives FRiP no threshold (**read**) |
| Strand cross-correlation: NSC and RSC | phantompeakqualtools' `spp.out` | a warning when NSC is under 1.05 and RSC under 0.8; a note when one of them is | "We repeat replicates with NSC values <1.05 and RSC values <0.8" (**read**, Landt and others). For a wide mark, a note at most: "broad-source data sets are expected to have flatter cross-correlation profiles … even when they are of very high quality" (**read**) |
| Fingerprint | deepTools' curves, each sample beside its control | no mark; the figure and What to look at | nf-core's run of it gives no number that compares the two (section 3) |
| Peaks per sample | MACS3 | a warning under a third of the study's median | the Quality check's rule, as for ATAC-seq |
| The control | the control's own usable reads | a note when a control has fewer usable reads than a sample it serves | ENCODE: "a corresponding input control experiment with matching run type, read length, and replicate structure" (**read**); the depth rule is proposed |
| Read length | the first reads | a note under 50 bases | ENCODE: "a minimum of 50 base pairs" (**read**) |
| Replicates agreeing | the Quality check's PCA and correlation | its rules | ENCODE uses IDR, which nf-core doesn't compute |

**Figures:** the fingerprint (each sample's curve with its control's in
grey), the strand cross-correlation, reads in peaks, and usable reads
with the controls in grey.

**What a control's row shows:** reads, alignment, usable reads, not
duplicates, NSC and RSC. An input DNA's NSC near 1 and low RSC are
right: it "lacks this pattern" (**read**, Landt and others). The row
says so, so that a low number there isn't taken for a fault.

### CUT&RUN and CUT&Tag, by their authors' advice

Drawings: `quality-cutrun` and `quality-cuttag`.

ENCODE has no standard for either. The marks are advice from the people
who made the methods, the makers of the kits, and nf-core, said as
advice: Read quality's notes line says "no ENCODE standard", and every
mark here is a note unless it says warning.

| Measure | From | Mark | Where it comes from |
|---|---|---|---|
| Read pairs | Trim Galore's reports | a note under 3 million | "Libraries should be sequenced to a depth of 3-8 million total reads" (**read**, EpiCypher); "~5 million paired-end reads … for abundant chromatin features" (**read**, the CUT&Tag tutorial) |
| Alignment rate | Bowtie2's log | a warning under 80% | "The majority of reads (>80%) should align uniquely to the species genome" (**read**, EpiCypher) |
| Duplicates | Picard, on each sample | a note above 20% for CUT&RUN; shown, with no mark, for CUT&Tag | CUT&RUN: "Sequence duplication levels should be low (<20% of total sequence reads)" (**read**, EpiCypher). CUT&Tag: "even the apparent 'duplicate' fragments are likely to be true fragments. Thus, we do not recommend removing the duplicates" (**read**, the tutorial). A control's are expected high (**read**, nf-core) |
| Usable fragments | the kept alignments, after the quality filter | a warning under 1 million; a note from 1 to 3 million | proposed, from: "as few as 1 million mapped fragments can give robust profiles for a histone modification in the human genome" (**read**, the tutorial); "typically 3 million paired-end reads suffice for nucleosome modifications" (**read**, Kaya-Okur and others 2019); nf-core: "for an abundant epitope like H3K27me3, we recommend no fewer than 5M aligned reads" (**read**) |
| Fragment sizes | nf-core's fragment lengths; for controls, counted the same way by Sandhill | Histone mark: a hill at one nucleosome and one at two. Transcription factor: the share under 120 bases, shown | nf-core: "predominantly results in fragments that are nucleosomal lengths (~180 bp), or multiples of that length"; for CUT&Tag, "a 10-bp sawtooth periodicity, which is typical of successful CUT&Tag experiments" (**read**). The 120-base line is the first CUT&RUN paper's: "As we expect TF complexes to be smaller than ~100 bp, and nucleosomes are ~150 bp, we mapped ≤120 bp and ≥150 bp fragments separately" (**read**, Skene and Henikoff 2017) |
| Fragments in peaks | Sandhill's count on the merged peaks | shown; a note under 20% for a histone mark | nf-core: "Generally FRiP scores > 0.3 are considered to be reasonable" (**read**), counted its own way; Sandhill's count differs, so its line is lower and proposed. No mark for transcription factors |
| Spike-in reads and share, when named | Bowtie2's log for the spike-in | a warning under 1,000 reads in any sample; a note outside 0.2 to 5% | nf-core: "> 1000 reads to reach above noise thresholds"; EpiCypher: "~1% (0.2-5%) of total sequencing reads"; "the IgG negative control typically has a high percentage" (**read**) |
| Peaks per sample | SEACR | a warning under a third of the study's median; a note when two replicates differ more than 3-fold | the Quality check's rule; nf-core: "it is important to see consistency between peak counts of biological replicates" (**read**); 3-fold is proposed |
| Replicates agreeing | the Quality check's PCA and correlation | its rules | — |

**Figures:** fragment sizes (each sample, the controls in grey);
duplicates; fragments in peaks; and usable fragments, or the spike-in
share when one was named.

**What differs between the two methods here:** how duplicates are read
(above), and the fragment sizes' fine pattern: only Tn5 leaves the
10-base ripple, so its absence is said for CUT&Tag and never for
CUT&RUN.

**What is kept, and cleaning.** As for ATAC-seq: the filtered alignments
listed with their size and Delete the Alignments… asked in their row;
Delete the Work Folder; nf-core's copy of the genome kept while Motifs
needs it. For CUT&RUN and CUT&Tag the counting step needs the
alignments, so deleting them says that the counts can't be made again
without a new run.

## 10. The Guide after the peaks

In R only, as Bulk ATAC-seq's (answer 13 of that plan).

### What every method hands over

The same three files ATAC-seq hands over, so the R steps need no new
reader:
- `results/peaks/regions.bed`: the antibody's merged peaks, each named by
  its place, with its summit (MACS3's for sharp ChIP-seq peaks; the
  middle of SEACR's strongest stretch for CUT&RUN and CUT&Tag; the middle
  of the region for wide ChIP-seq peaks, which have none);
- `results/peaks/region_counts.tsv`: a column for each sample in the
  person's names, whole numbers. Controls have no column;
- `results/peaks/library_sizes.tsv`: each sample's usable reads or
  fragments, and its spike-in reads when a spike-in was named.

**ChIP-seq:** nf-core makes the consensus regions and counts them with
featureCounts, as for ATAC-seq; the hand-over reads the antibody's
`consensus_peaks` files.

**CUT&RUN and CUT&Tag: Sandhill counts** (question 11).
nf-core/cutandrun stops at the merged peaks. After it ends, Sandhill
runs featureCounts once, over every sample's kept alignments and the
merged peaks, with the settings
nf-core/chipseq uses for its own count (**read**: `-F SAF -O
--fracOverlap 0.2`, and `-p` for pairs), in the featureCounts image
nf-core/chipseq's pin names. So the three methods' count tables are made
the same way, by a tool reviewers know, and the numbers in the report
can be made again from the files and one command, which the methods
give. It runs as Read quality's TSS number does for ATAC-seq today: one
command in a pinned image, read-only on the results (`tss.rs`).
- Time and memory: nf-core/atacseq's featureCounts took 21 seconds and
  235 MB on four samples of 23 million fragments (**measured**). These
  libraries are a fifth of that.
- Why not in R: the alignments would have to be read by the analysis's
  R, which the ATAC-seq plan avoided (its question 6).
- Why not nf-core's own peak counts: there are none.

### The steps

| Step | What changes from ATAC-seq |
|---|---|
| **Your samples** | Groups come from Your reads; only Levels… is left, as for ATAC-seq. Controls aren't listed. |
| **Quality check** | The same, on the region counts. Library sizes are usable reads (ChIP-seq) or usable fragments, the part in peaks drawn inside each bar. |
| **Nearby genes** | The same (ChIPseeker, the kept gene table). For a wide mark, "Where" matters less than "which gene": a region that covers a gene is said to cover it. |
| **Find changed regions** | DESeq2 as for ATAC-seq: own size by default, Reads in regions under Change…, the spike-in when one was named (section 5); the MA plot first; an adjusted p below 0.05 and more than 2-fold. It says **gained** and **lost**, not opened and closed. |
| **Motifs** | Only when the antibody is against a transcription factor. Then both parts run as for ATAC-seq: motifs by bin, and motifs in the peaks against the genome. For a ChIP-seq of CTCF, CTCF's own motif should come first against the genome; that is a gate (section 14). For histone marks the step is left out of the rail (question 9). |
| **Pathways** | The same: the genes nearest to gained regions and to lost regions, apart. |
| **Report** | The methods paragraph names the method, the pipeline and its commit, the peak finder and whether peaks were sharp or wide, the control of each sample, the problem-region list, the spike-in or own size, and Read quality's numbers. The slides and scripts follow, as built. |

**The words** (question 10). ATAC-seq's "open regions", "opened" and
"closed" are about DNA being open. Here the regions are where the
protein or the mark is. Proposed:
- the regions are **peaks** ("205 peaks near KLK3"; the Signal's row is
  named Peaks);
- a region with more signal in the second group is **gained**, with less
  **lost** ("9,412 gained · 388 lost"); DiffBind's own words;
- the steps keep their names: Find the peaks, Find changed regions.
The words live in one place for each kind, so ATAC-seq keeps its own.

**Packages:** nothing new. The step's R packages are the Bulk ATAC-seq
set (DESeq2, ChIPseeker, txdbmaker, monaLisa, TFBSTools, JASPAR2024,
rtracklayer), installed on request as today.

## 11. Seeing the signal: the control as a grey track

Drawings: `signal` and `signal-samples`.

The Signal tab is the one built for ATAC-seq (the
[genome browser plan](done/genome-browser-plan.md), whose section 9 foresaw
this: "the control (input DNA or IgG) as a grey track under its
sample"). What is added:

- **A track knows whether it is a control.** The daemon's list of tracks
  gains that one fact, and which samples a control serves.
- **Groups** (the first view): each group's track in its colour, as
  today, and under it its control, thinner and grey, named as in Your
  reads with "Control: input DNA" or "Control: IgG" under the name. When
  every group has the same control, it is drawn once, under the last
  group.
- **Every sample:** each sample under its group, then the group's
  control.
- **One scale for all, the controls too.** That is the point of showing
  them: a real peak stands far above the grey; a hill the control has as
  well is background. The scale is fitted to the samples, as today.
- **A control is never part of a group's mean,** and has no colour of
  its own in the project's colours: it is always the same grey, in Light
  and in Dark.
- **The pointer's label** reads the control too ("Vehicle 0.6 · R1881 9.4
  · Input DNA 0.3").
- **Peaks** in place of Open regions; **Changed regions** with gained in
  the project's red and an arrow up, lost in its blue and an arrow down;
  the list under the tracks with All | Gained | Lost.
- **A group's track is the mean of its samples** for all three methods:
  neither pipeline makes one track for each group. The tab already does
  this for an ATAC-seq run without group tracks.

**What the heights mean.**
- ChIP-seq: every track, controls too, is "scaled to 1 million mapped
  reads" by nf-core (**read**). The footer says "Signal per million
  reads", as today.
- CUT&RUN and CUT&Tag by own size: per million reads too. nf-core halves
  the control's track in this mode (`igg_scale_factor` 0.5, used when it
  finds peaks; **read**), so the Signal doubles it back and draws every
  track per million.
- With a spike-in: the tracks are nf-core's, scaled by the spike-in. The
  footer says "Signal scaled by the *E. coli* spike-in", and equal
  heights then mean equal amounts of DNA brought down, which is what a
  spike-in is for.

**Save as Figure** and **Copy the Tracks to This Mac** are the genome
browser plan's phases 3 and 4, not built yet. When they are, the figure
draws the controls grey as the tab does, and the copied folder holds the
controls' tracks. If these phases come first, both are built with the
control from the start.

## 12. Experiment design

The step built for Bulk RNA-seq and Bulk ATAC-seq
([its plan](done/experiment-design-plan.md)) gains the three methods:
"What will you sequence?" gets the same row, "ChIP-seq, CUT&RUN or
CUT&Tag", and the page asks its questions, suggests, and writes the
facility's sheet, `samples.csv` and `design.md`, as today. Each
suggestion keeps its reason, its source, and the **rule of thumb** mark
when the number isn't one a source states. The rules go into
`design-rules.json` with the sentence each was checked against, as the
others are; the sources below are the ones read for this plan, and the
rest are read when the phase is built.

### The questions (eight)

| # | Question | Choices | What it changes |
|---|---|---|---|
| 1 | **Method** | ChIP-seq · CUT&RUN · CUT&Tag · Not decided yet | everything below; "Not decided yet" shows the three side by side for the answers given, and the sheet waits for a choice |
| 2 | **The antibody is against a** | Transcription factor · Histone mark, sharp · Histone mark, broad; and its name | reads per sample; sharp or wide peaks later; whether Motifs applies |
| 3 | **Samples** | Cells · Tissue; **Kept as:** Fresh · Frozen (ChIP-seq also: Fixed) | fixing, nuclei, which method fits |
| 4 | **Cells per sample** | 1 million or more · 100,000 to 1 million · 5,000 to 100,000 · Under 5,000 · Not counted yet | which method fits; extra reads |
| 5 | **Organism** | as for RNA-seq | the reference |
| 6 | **Could the treatment change the mark or protein across the whole genome?** | No, or only at some places · Yes, or I don't know | the spike-in suggestion |
| 7 | **Groups and replicates** | the groups table | the sample sheet's group and replicate |
| 8 | **Collected** | All at once · In batches | as for RNA-seq |

### The suggestions

| Setting | When | Suggest | Why | Source |
|---|---|---|---|---|
| Method | Not decided, under 1 million cells | CUT&RUN or CUT&Tag | ChIP-seq needs "approximately 1-10 million cells as input"; CUT&Tag was shown on "60–500,000 cells" | Abbasova and others 2025; Kaya-Okur and others 2019 |
| Method | Not decided, a transcription factor | CUT&RUN before CUT&Tag | CUT&Tag was shown first on histone marks; factors are harder with it | **rule of thumb**; sources read when built |
| Method | Not decided, fixed or archived tissue | ChIP-seq | the other two work on unfixed cells or nuclei | **rule of thumb**; sources read when built |
| Control | ChIP-seq | Input DNA for every group and treatment, made in the same batch, sequenced like the samples | ENCODE: "Each ChIP-seq experiment should have a corresponding input control experiment with matching run type, read length, and replicate structure"; "Control experiments need to be performed for each cell line, developmental stage and different condition/treatment". Sandhill's ChIP-seq needs one for every sample | ENCODE's ChIP-seq standards and guideline |
| Control | CUT&RUN, CUT&Tag | An IgG sample with every batch; not a tube with no antibody | "we recommend the use of a non-specific rabbit IgG antibody … We do not recommend a no-antibody control"; SEACR leaves out places where the IgG is as high as the sample | the CUT&RUN protocol on protocols.io; nf-core/cutandrun's pages |
| Reads | ChIP-seq, transcription factor or sharp mark | 20 million usable reads per sample; ask for about 30 million | ENCODE's standard; duplicates and reads placed at several places take a share | ENCODE; the 30 million is a **rule of thumb** |
| Reads | ChIP-seq, wide mark | 45 million usable reads per sample; ask for about 60 million | ENCODE's standard for wide marks | ENCODE; the 60 million is a **rule of thumb** |
| Reads | ChIP-seq, the control | at least as many as the samples it serves | a shallow control hides background the sample shows | **rule of thumb** |
| Reads | CUT&RUN, CUT&Tag | 3 to 8 million read pairs per sample; more for a rare protein | "Libraries should be sequenced to a depth of 3-8 million total reads"; "typically 3 million paired-end reads suffice for nucleosome modifications"; "~5 million paired-end reads … for abundant chromatin features" | EpiCypher; Kaya-Okur and others 2019; the CUT&Tag tutorial |
| Layout | ChIP-seq | Single-end 50 or longer is enough; paired-end gives the fragment sizes | ENCODE: "a minimum of 50 base pairs … Sequencing may be paired- or single-ended" | ENCODE |
| Layout | CUT&RUN, CUT&Tag | Paired-end, 2×50 or longer | nf-core/cutandrun "does not support single-end reads"; the fragment sizes are the method's main check | nf-core/cutandrun |
| Replicates | Always | At least 2, and 3 or more per group to find changed regions | ENCODE: "Experiments should have two or more biological replicates"; three is the minimum for a test | ENCODE; the RNA-seq rule's source |
| Spike-in | CUT&RUN, question 6 is Yes | Add *E. coli* spike-in DNA to every tube, aiming for about 1% of the reads, and the same number of cells in every tube | "The major goal is for E. coli DNA to comprise ~1% (0.2-5%) of total sequencing reads"; the scaling "is dependant on the cell count between samples being constant" | EpiCypher; nf-core/cutandrun |
| Spike-in | CUT&Tag, question 6 is Yes | Ask the enzyme's maker: a bought enzyme often carries too little *E. coli* DNA to count | "highly purified and depleted of contaminating nucleic acids, so residual E. coli DNA cannot be used for sequencing normalization" | EpiCypher |
| Spike-in | ChIP-seq, question 6 is Yes | The known way adds chromatin of another species; Sandhill can't use it yet, so the comparison would be by each sample's own size | "standard ChIP-seq normalization and analysis methods fail to detect a decrease upon EZH2 inhibitor treatment"; nf-core/chipseq has no spike-in support | Egan and others 2016; nf-core/chipseq's issue 321 |
| Batches | In batches | every group, and a control, in each batch | as for RNA-seq | the RNA-seq rule's source |
| Antibody | Always | One that has been shown to work for this method; say which in the sheet | "Antibodies must be characterized according to standards set by the ENCODE Consortium"; the antibody is the commonest reason a library fails | ENCODE; the second half is a **rule of thumb** |

Phase 5 read these sources again on 2026-12-11 and corrected this
table: see "Phase 5's changed screens" below, whose table replaces it.

**What the step never does** stays as written: it names no kit to buy,
never says a design is wrong, and asks no AI.

**The sheet** for the facility gains the method, the antibody, each
sample's control and the spike-in. `samples.csv` gains `antibody` and
`control`, which Your reads then reads (section 7), so nothing is
guessed from names.

**Kinds Sandhill can't analyse** get the advice and one plain line, as
today: a ChIP-seq spike-in; two antibodies compared with each other.

**Work It Out** (samples per group) is offered as for ATAC-seq, with its
line that it is rougher still for regions.

## 13. The screens

Drawn in [`ui/chip-cut/drawings.html`](ui/chip-cut/drawings.html), each
in Light and Dark. Only what differs from Bulk ATAC-seq is drawn; a
screen not listed here is ATAC-seq's with the method's name and words.

| Drawing | What it shows |
|---|---|
| `start-one` | Start an Analysis with one row for the three methods, then "Which method made the libraries?" (choice A of question 1) |
| `start-three` | The same page with a row for each method (choice B) |
| `reads-chip` | Your reads for ChIP-seq: the Antibody and Control columns, the controls under the samples, what the antibody is against, the Controls card |
| `reads-cut` | Your reads for CUT&Tag: IgG as the control, paired reads, the Spike-in row with *E. coli* DNA picked |
| `quality-chip` | Read quality for ChIP-seq: the fingerprint, the strand cross-correlation, reads in peaks and usable reads; the table with NSC and RSC; one warning |
| `quality-cutrun` | Read quality for CUT&RUN, a transcription factor, no spike-in named: fragment sizes, duplicates, fragments in peaks, usable fragments |
| `quality-cuttag` | Read quality for CUT&Tag, a wide mark, with a spike-in: Tn5's pattern in the fragment sizes, the spike-in share, duplicates |
| `signal` | The Signal tab with each group's control as a grey track, Peaks, and Changed regions saying gained and lost |
| `signal-samples` | The same with Every sample |

The Read quality drawings are taller than a window, so the whole step
shows; in the app the step scrolls. The screens for the review, the
progress rows, the failures and Experiment design are drawn with their
own questions before the phase that builds them, as ATAC-seq's were
(questions 382 to 387, 788 to 792).

**Changed, not drawn:** the Guide's header ("ChIP-seq · human · 4
samples and 2 controls · on lab-server"); the rail's lines; the review
(the control of each sample, sharp or wide peaks, the index "kept from 6
December" or "built by this run, then kept", the spike-in genome when
named); Sandhill's Files (BWA's and Bowtie2's indexes, the suspect list,
the *E. coli* genome when fetched); Recent and the notification; the
report's methods.

## 14. How it is built, the phases, the studies, the gates and the checks

### How it is built

- **Daemon, first of all: one description for each pipeline.** Today's
  two-way switch and its scattered "is this ATAC-seq?" become one record
  per pipeline: its pin, its sheet writer, its settings, its table of
  step names, its server lines, its index, its hand-over and its Read
  quality. nf-core/rnaseq and nf-core/atacseq are moved onto it with no
  change in what they do; their own checks say so. The two new pipelines
  are then two more records.
- **Daemon, new:** `nf-core-chipseq.json` and `nf-core-cutandrun.json`
  (release, commit, plugin, images and their sizes); the two hand-overs;
  the readers for Read quality (phantompeakqualtools, the fingerprint's
  curves, Picard, flagstat, MACS3 and SEACR peaks, Bowtie2's logs,
  nf-core/cutandrun's fragment lengths and scale factors); the counting
  step; the suspect list with its notice; the *E. coli* genome's checked
  download; the index names; the indexes' rows in Sandhill's Files.
- **Proto** (`crates/proto`, `docs/protocol.md`): the kind, its method
  and target; the antibody and control of a sample; a track's role; the
  quality tables.
- **Record:** `analysis.json` names the method, the pipeline and its
  pin, the antibody, what it is against, each sample's control, the
  spike-in and the reference files used.
- **R** (`quick.R`): the words by kind; nothing else new.
- **App:** Start an Analysis's row and method page; Your reads' columns,
  the controls, the pills; the three Read quality pages; the Guide's
  words; the Signal's control rows; Experiment design's questions.

### Phases

Each of phases 1 to 4 ends with something Juanjose opens on real human
data on the lab server. Never mouse or another species.

**Phase 0. Will the two pipelines start? (small; no screen)**
- The pinned commits' own stub runs on Sandhill's Nextflow 26.10.7, with
  Sandhill's sheet, settings file and limits, on nf-core's small human
  test files (both pipelines' tests can run on human files: **read**).
- It answers, before anything is built: do both start under Apptainer;
  does nf-core/cutandrun run with the human genome alone when samples
  are compared by their own size; does its mitochondrial filter hold
  with a genome of one's own; where its scale factors are written; is
  its FRiP missing at the defaults.
- The runner's one-record-per-pipeline shape is built here, with RNA-seq
  and ATAC-seq moved onto it and their checks passing.
- **Stop and ask if** either pipeline can't start, or nf-core/cutandrun
  can't run without a spike-in genome. The findings go into this plan.

**Phase 1. ChIP-seq: peaks on one server (large).**
- Built: the kind and its method page; Your reads with the antibody,
  the controls and what the antibody is against; the review; the
  progress rows, Stop and Continue, the failures; the shared BWA index;
  the hand-over; Read quality for ChIP-seq; the Signal tab with the
  control's grey track. Screens drawn and approved first.
- *Juanjose opens:* ENCODE's CTCF ChIP-seq in K562 and GM12878 (sharp
  peaks), then ENCODE's H3K27me3 in the same two cell lines (wide
  peaks), each with Read quality beside ENCODE's own numbers.
- *Measured:* time, memory and disk for each step, as for ATAC-seq.

**Phase 2. ChIP-seq: the Guide (medium).**
- Built: Your samples to Report on the ChIP-seq hand-over; gained and
  lost; Motifs for transcription factors only; the changed regions in
  the Signal; the report's methods.
- *Juanjose opens:* the androgen receptor ChIP-seq of the LNCaP study
  whose ATAC-seq is already on the lab server, through to the motifs,
  the Signal and the report.

**Phase 3. CUT&RUN and CUT&Tag: peaks on one server (large).**
- Built: the second pipeline's record; paired-end only; IgG; the
  Spike-in row and, if question 4 allows, the *E. coli* genome; the kept
  Bowtie2 index; the suspect list; SEACR's hand-over; Sandhill's count;
  Read quality for the two methods. Screens drawn and approved first.
- *Juanjose opens:* the CUT&Tag tutorial's K562 data, H3K27me3 and then
  H3K4me3 with their IgG, beside the tutorial's own figures; and the
  Henikoff lab's K562 CUT&RUN of CTCF with its IgG.

**Phase 4. CUT&RUN and CUT&Tag: the Guide (medium).**
- Built: the steps after the peaks on this hand-over; the spike-in in
  Find changed regions and the Signal.
- *Juanjose opens:* the androgen receptor CUT&RUN of LNCaP cells, with
  and without androgen, through to the motifs, the Signal and the
  report.

**Phase 5. Experiment design, and the rest (medium).**
- Built: the three methods in Experiment design with its sheet; the
  rules with their sources read and dated; Recent's and the
  notification's words; anything the earlier phases' answers added.
- *Juanjose reads:* every suggestion beside its source, as for the
  first two kinds.

If question 2 is answered B, phases 3 and 4 come before 1 and 2, and the
control's grey track is built with phase 3.

### The studies

All human. ENCODE: "freely download, analyze and publish results …
without restrictions"; reads in SRA and ENA carry "no use restrictions
or licensing requirements" (**read**, ATAC-seq plan).

- **ENCODE's CTCF and H3K27me3 ChIP-seq in K562 and GM12878, the Broad
  Institute's** (**read**, ENCODE's records, 2026-12-08). One lab, two
  cell lines, a transcription factor and a wide mark, each with input
  DNA:

  | Experiment | What | Replicates | Reads | FASTQ |
  |---|---|---|---|---:|
  | ENCSR000AKO | CTCF, K562 | 2 | single-end, 36 and 51 bases; 19.7 and 16.4 million | 1.55 GB |
  | ENCSR000AKB | CTCF, GM12878 | 2 | single-end, 51 and 36 bases; 17.9 and 29.9 million | 1.86 GB |
  | ENCSR000AKQ | H3K27me3, K562 | 3 | single-end, 36 and 51 bases; 19.3 to 93.3 million | 5.31 GB |
  | ENCSR000AKD | H3K27me3, GM12878 | 2 | single-end, 51 bases; 28.8 and 10.3 million | 1.89 GB |
  | ENCSR000AKY | input DNA, K562 | 3 (the third paired-end) | 36 bases; 27.6, 20.9 and 15.5 million | 2.53 GB |
  | ENCSR000AKJ | input DNA, GM12878 | 2 | single-end, 51 bases; 10.7 and 10.0 million | 0.93 GB |

  14.1 GB in all. ENCODE publishes for each replicate its NRF, PBC1,
  PBC2, NSC and RSC, and for each experiment its reproducible peaks on
  GRCh38: for CTCF the conservative IDR peaks ENCFF769AUF (K562, 51,759
  peaks) and ENCFF017XLW (GM12878, 41,017); for H3K27me3 the replicated
  peaks ENCFF509EWI (K562, 97,162) and ENCFF807CVL (GM12878, 16,450).
  They are libraries of 2011: single-end, short, and under today's
  ENCODE depth for a wide mark, which Read quality should say. That is
  part of the check.
- **GSE262744: androgen receptor ChIP-seq in LNCaP cells, vehicle
  against 10 nM R1881 for 24 hours,** from the same study, paper and
  cells as the ATAC-seq of phase 2 of that plan (GSE247591; Safi and
  others, Nature Communications 2024). Two androgen receptor samples and
  two input DNA samples for each treatment, paired-end 2×38, 46.7 to
  75.2 million read pairs each, 25.3 GB of FASTQ in the eight runs
  (**read**, GEO's and ENA's records). The same series has four other
  doses and VCaP cells, not used (GEO's titles and file names disagree
  about the low doses; vehicle and 10 nM are plain). The paper's answer,
  with DiffBind: "10 nM R1881: 53,786 sites; 52,249 up and 1537 down",
  and "AREs, FOXA1 and HoxB13 binding sequences as the top enriched
  motifs" (**read**). Sandhill's own ATAC-seq of the same cells is there
  to compare with (55,400 regions opened).
- **GSE145187: the CUT&Tag tutorial's K562 data** (Kaya-Okur and others
  2020; **read**, the tutorial, GEO and ENA). H3K27me3 (SRX8754646,
  SRX7713678), H3K4me3 (SRX7713692, SRX7713696) and IgG (SRX8468909, and
  SRX5545346 of GSE124557): six libraries, paired-end 2×25, 1.6 to 3.4
  million read pairs each, 0.6 GB in all. nf-core/cutandrun's own tests
  use the same six (**read**). The tutorial shows its alignment rates,
  fragment sizes, peak counts and FRiP for exactly these files. ENCODE
  has ChIP-seq of H3K27me3 in K562 (above) and of H3K4me3 to compare
  with.
- **The Henikoff lab's K562 CUT&RUN on the 4DN portal** (**read**, its
  records): CTCF (set 4DNESMSEE62M, 3 replicates, 1.6 GB), H3K27me3
  (4DNESTTCK612, 5 replicates, 4.4 GB), H3K4me3 (4DNESV634K6K, 3
  replicates, 2.1 GB) and IgG (4DNESMJCIHO8, 3 replicates, 1.7 GB),
  paired-end 2×25, from the lab that made the method. Each replicate is
  several lane files; the read counts weren't read. The files are on
  4DN's public store; 4DN asks that its White Paper be cited and the lab
  acknowledged (**read**). No peaks or quality numbers are published
  with them, so they are compared with ENCODE's K562 ChIP-seq of the
  same targets. The method's paper says such libraries carry enough *E.
  coli* DNA to scale by (**read**, Meers and others 2019); whether these
  do isn't in their records, and phase 3 finds out.
- **GSE273809: androgen receptor CUT&RUN in LNCaP cells, with DHT (an
  androgen) against a month without hormone** (Cipolla and others,
  iScience 2025; **read**, GEO's and ENA's records). Two androgen
  receptor samples and two IgG for each, paired-end 2×100, 9.2 to 12.0
  million read pairs each, 8.9 GB in the eight runs. The same protein,
  the same cells and the same question as phase 2's ChIP-seq, by the
  other method. Its paper is about something else and gives no count of
  sites, so the expected direction (the receptor leaves the DNA without
  its hormone) is from the biology, and phase 2's own result is the
  thing to compare with.
- **In reserve, both human, both read in GEO's and ENA's records:**
  - GSE301553: CUT&Tag of the oestrogen receptor and of H3K27ac in
    breast cancer cells, vehicle against oestradiol against fulvestrant,
    two replicates each with IgG, 8.8 GB. Its paper's answer: "both E2
    and FULV promote ER recruitment to DNA, with E2 increasing …
    H3K27ac levels at ER binding sites" (**read**, its abstract). One of
    its IgG runs is nearly empty (100,955 read pairs), which makes it a
    test of Read quality as well.
  - GSE297899: CUT&Tag of H3K27me3 in prostate cancer cells, vehicle
    against an EZH2 inhibitor, two replicates each with IgG, 7.2 GB. The
    case section 5 opens with: the treated libraries came out a third
    the size, and no spike-in is mentioned. It can't be a gate, because
    comparing by own size is expected to miss the loss; it is the study
    to show what the Guide says about that.
- **Published, for scale:** a 2025 comparison of K562 CUT&Tag with
  ENCODE's ChIP-seq found "an average recall of 54% known ENCODE peaks"
  for H3K27ac and H3K27me3 (**read**, Abbasova and others). So the gates
  below ask how many of Sandhill's peaks ENCODE also has, and only
  record how many of ENCODE's peaks Sandhill found.

**What the lab server should need** (**estimates**, scaled from the
ATAC-seq run as section 2 says; phases 1 to 3 replace them with
measurements):

| Study | Free disk for work and results | Time | Notes |
|---|---:|---|---|
| ENCODE CTCF (4 samples, 4 controls; 5.8 GB) | about 70 GB | 1½ to 2½ hours | the BWA index is already there |
| ENCODE H3K27me3 (5 samples, 4 controls; 9.6 GB) | about 110 GB | 2 to 4 hours | |
| LNCaP androgen receptor (4 samples, 4 controls; 25.3 GB) | about 330 GB | 6 to 9 hours | 1.2 times the bases of the ATAC-seq run that took 4 h 12 min, in twice the libraries |
| CUT&Tag tutorial, one mark (2 samples, 2 controls; about 0.4 GB) | about 10 GB, and 4 GB for Bowtie2's index | under an hour, after 1 to 3 hours for the index, once | |
| K562 CUT&RUN, CTCF (3 samples, 3 controls; 3.3 GB) | about 40 GB | 1 to 2 hours | |
| LNCaP androgen receptor CUT&RUN (4 samples, 4 controls; 8.9 GB) | about 100 GB | 2 to 4 hours | |

The Guide's R steps: minutes each; Motifs as measured for ATAC-seq
(under 3 minutes on LNCaP).

### The gates

Written now, so the results can't move the line. Proposals until
Juanjose approves them. If one fails, building stops and the numbers go
to Juanjose.

*Like with like,* as for ATAC-seq: ENCODE aligns and calls peaks its own
way, so only numbers measured the same way get a pass line; the others
are recorded beside ENCODE's and written into this plan.

**Phase 1, on ENCODE's CTCF and H3K27me3.**
- Both runs finish for every sample and control, and each hand-over has
  its regions, counts and library sizes, with counts for the samples
  only.
- Each replicate's share of not-duplicates is within 0.1 of ENCODE's
  NRF.
- Each replicate's NSC and RSC fall on the same side of 1.05 and 0.8 as
  ENCODE's own. The values go beside ENCODE's; they are computed by the
  same tool on differently filtered reads, and ENCODE's own two analyses
  of one K562 replicate differ by 15% (NSC 3.30 and 2.86; **read**).
- CTCF: at least 90% of ENCODE's conservative IDR peaks for each cell
  line are overlapped by Sandhill's peaks for that cell line.
- H3K27me3: at least half of ENCODE's replicated peaks for each cell
  line are overlapped by Sandhill's wide peaks for that cell line. The
  line is low on purpose: wide peaks from shallow libraries break up
  differently in every pipeline. The share of bases in common is
  recorded.
- Read quality says, without being told, that these wide-mark libraries
  are under ENCODE's 45 million, and that an input DNA's low RSC is as
  it should be.
- Recorded, no line: reads in peaks beside ENCODE's FRiP; usable reads;
  peaks per sample.

**Phase 2, on LNCaP's androgen receptor.**
- More regions are gained than lost with R1881, and at least 10,000 are
  gained (adjusted p below 0.05 and more than 2-fold; the paper found
  52,249 up and 1,537 down with another method).
- Among the gained regions are ones nearest KLK3, TMPRSS2 and FKBP5.
- An androgen receptor motif (JASPAR's AR, or the near-identical GR and
  PR motifs) is first in the most-gained bin, and its row is among the
  first 5 of Motifs against the genome.
- In the Signal, at the 200 most gained regions, R1881's track is
  higher than Vehicle's and higher than its input DNA's, in at least
  95%.
- Recorded, no line: how many of the gained regions overlap a region
  the ATAC-seq analysis of the same cells found opened; Vehicle's Read
  quality, which should show little receptor on the DNA without its
  hormone. Juanjose judges the biology.

**Phase 3, on the CUT&Tag tutorial's data.**
- Both analyses finish, with nothing fetched for *E. coli* when no
  spike-in is named.
- Each library's alignment rate is above 80%, the tutorial's line, and
  H3K27me3's first replicate is within 3 points of the 95.81% the
  tutorial prints for that file (2,984,630 read pairs; **read**); and
  the fragment sizes show one and two nucleosomes for both marks.
- Sandhill's count agrees with a second count of the same fragments in
  the same regions made with bedtools from nf-core's fragment files:
  every sample's total within 1%.
- At least 60% of Sandhill's K562 H3K4me3 peaks overlap ENCODE's K562
  H3K4me3 ChIP-seq peaks (ENCFF885FQN), and fewer than 10% of them
  overlap its H3K27me3 peaks (ENCFF323WOT): the two marks sit in
  different places. How many of ENCODE's peaks Sandhill found is
  recorded.
- If question 4 is answered A: the run with *E. coli* DNA named
  finishes; each sample's spike-in reads equal Bowtie2's own count; and
  a sample given none is warned about, not scaled by 1.
- CUT&RUN, on K562's CTCF: the run finishes for the three samples and
  three IgG; more than half of each sample's fragments are under 120
  bases; at least 70% of Sandhill's merged peaks overlap ENCODE's K562
  CTCF ChIP-seq peaks (ENCFF769AUF); and CTCF's own motif is first in
  Motifs against the genome, run on these peaks as a check even though
  the study has one group.

**Phase 4, on LNCaP's androgen receptor by CUT&RUN.**
- More regions are lost than gained without hormone (DHT is the first
  group), and at least 2,000 change.
- Among the regions lost are ones nearest KLK3, TMPRSS2 and FKBP5.
- An androgen receptor motif (JASPAR's AR, GR or PR) is among the first
  5 in the bin that loses most.
- In the Signal, at the 200 most changed regions, the group the table
  says is higher is higher, and higher than its IgG, in at least 95%.
- Recorded, no line: how many of these regions phase 2's ChIP-seq also
  found gained with androgen. Juanjose judges the biology.

### Checks

Following `CLAUDE.md`: real tools where possible, skipped with a message
when missing, temporary folders from `tests/common`. Nothing in the
checks downloads a genome, containers or public reads.

- **The stand-in Nextflow** plays back each pinned pipeline's log lines,
  trace rows and output files: the page's states and rows, each failure,
  Stop and Continue, the maps of names, the hand-overs, Read quality's
  numbers. The moved RNA-seq and ATAC-seq scenarios pass unchanged.
- **The readers** on small real files saved from the phases' runs (an
  `spp.out`, a fingerprint's raw counts, a SEACR bed, a Bowtie2 log, a
  fragment-length file, a scale-factors file).
- **Property tests** (the project's rule for parsers and formats):
  SEACR's line and its strongest stretch; the two sheet writers (any
  set of samples, controls and names gives a sheet nf-core's own rules
  accept, and maps back to the same names); the guess of an antibody
  and a control from file names never pairs a sample with itself or
  with another sample; a track's role survives the trip to the app.
- **The tiny real Nextflow pipelines,** one named like each new
  pipeline's steps, checking limits and cached steps.
- **The pinned pipelines' own stub runs,** only when asked.
- **The counting step** with a real featureCounts where there is one:
  made-up alignments with known fragments in known regions.
- **The R steps** as today, with a made-up study that has a control,
  and the words checked for each kind.
- **App tests without a window:** the method page, Your reads' states,
  Read quality's three tables, the Signal's rows with a control.
- **Never in the checks:** a real genome, nf-core's containers, public
  reads, *E. coli*. Those are Juanjose's openings.

## 15. Settled decisions this touches

Written into the decision files, with the date, once approved.

- **`docs/decisions/window.md`, Start an Analysis:** a fifth row in "What
  kind of data?", ChIP-seq, CUT&RUN or CUT&Tag, then the method; from
  FASTQ files on a server; its Guide is Bulk ATAC-seq's eleven steps.
  "An experiment I'm planning" offers it once phase 5 is built.
- **`window.md`, Bulk ATAC-seq's paragraph** is the model for a new one:
  Your reads confirms the groups, the antibody, each sample's control and
  what the antibody is against before Find the peaks; one antibody in an
  analysis; every ChIP-seq sample needs a control; CUT&RUN and CUT&Tag
  are paired-end only; gained and lost; Motifs only for transcription
  factors.
- **`window.md`, "Focus on human and mouse":** if question 4 is answered
  A, one sentence is added: the *E. coli* K-12 genome may be fetched and
  aligned to as a spike-in for CUT&RUN and CUT&Tag, only when a person
  names it, only to count reads; checks still use human samples only.
  If B, nothing changes.
- **`window.md`, the Signal's paragraph, and
  `editor-and-kernels.md`, "Signal":** the Signal tab serves these
  analyses too; a control is a grey track under its group on the shared
  scale, never in a group's mean; Peaks, gained and lost.
- **`docs/decisions/devices.md`, FASTQ reference storage:** a release
  folder's BWA index is named for the genome and BWA's version and
  shared by ATAC-seq and ChIP-seq; it also holds Bowtie2's index and the
  CUT&RUN suspect list; the *E. coli* genome and its index sit beside
  the releases; the kept indexes get their rows in Sandhill's Files.
- **"The full pipeline… on servers only… Sandhill installs no container
  system":** unchanged; the two pipelines follow it.
- **`docs/decisions/licences.md`:** nf-core/chipseq and nf-core/cutandrun
  (both MIT), fetched by Nextflow at the person's request with their
  images; the CUT&RUN suspect list (CC BY 4.0, credited) shipped in
  Sandhill; the *E. coli* genome (NCBI's, public domain) fetched on
  request; featureCounts (subread, GPL-3) run from nf-core's image, not
  shipped. The Guide's R packages are ATAC-seq's.
- **`docs/decisions/agents.md`:** a conversation in one of these analyses
  gets Read quality's table and the changed regions as @ chips, as for
  ATAC-seq.
- **Unchanged:** inputs linked, never copied; quitting; folder trust; the
  free-space reserve; ARM Linux refused; R only; the figure options, the
  report, the slides and the scripts.

## 16. Risks, and what is left out

**Risks**
- **Two development pins.** Neither pinned commit is a release.
  nf-core/chipseq's is a release candidate; nf-core/cutandrun's has no
  release in sight and had 49 commits in the week this was written
  (**read**). Each pin is one commit that passed Sandhill's startup
  check and its phase's gate, and moves only after passing them again.
- **nf-core/cutandrun is the least tended of the three.** No release
  since February 2024, 52 open issues, its first author last answering
  in early 2025; other nf-core people are now bringing it up to date
  (**read**). Its tools are old (SEACR 1.3, MACS2). If it stalls again,
  Sandhill's pin still runs; the risk is fixes that never come.
- **Faults found by reading, not by running:** nf-core/cutandrun's FRiP
  missing at its defaults, a possible fault in its mitochondrial filter
  with a genome of one's own, both pipelines' images under Apptainer.
  Phase 0 tries each before anything is built.
- **Sandhill's own counting step** for CUT&RUN and CUT&Tag is code
  nf-core doesn't check. It is one command with nf-core/chipseq's
  settings; phase 3's gate compares its numbers with a second count made
  another way.
- **No standard to judge CUT&RUN and CUT&Tag by.** Read quality's marks
  for them are the authors' and makers' advice. They are said as advice,
  each with its source, and Juanjose reads them before phase 3 ships.
- **The spike-in can mislead** when a sample has few *E. coli* reads or
  the tubes held different numbers of cells. Hence own size by default,
  the 1,000-read line, and the way back.
- **The guesses in Your reads** (antibody, control, what the antibody is
  against) can be wrong, and a wrong control gives wrong peaks. Every
  guess is marked, and nothing runs until they are confirmed.
- **Wide marks are harder to compare.** Their peaks break up differently
  in each sample, so the merged regions can be ragged. The gate for the
  wide mark (section 14) is where this shows first.
- **The explanations and marks must be right:** Juanjose reads every step
  text, What to look at and warning before each phase ships.

**Left out**
- **Several antibodies in one analysis** (section 7), and comparing two
  antibodies' peaks.
- **ChIP-seq without input DNA** (section 3), and a spike-in for
  ChIP-seq (section 5).
- **MACS2 for CUT&RUN and CUT&Tag,** unless question 7 says otherwise.
- **Reproducible peak sets by IDR,** ENCODE's way: neither pipeline
  computes it (nf-core/chipseq's issue 87, open). ENCODE's IDR peaks are
  used in the gates, as something to compare with.
- **Greylists made from each study's own input DNA,** DiffBind's way of
  masking a study's own noisy places, such as "areas of high copy-number
  alterations in a cell line" (**read**, its guide). A natural later
  addition for cancer cell lines.
- **Other spike-in species,** and synthetic nucleosome spike-ins that
  check an antibody.
- **Super-enhancers, chromatin states** from several marks, **signal
  around genes as heatmaps** (nf-core/cutandrun makes some; they stay in
  its MultiQC page).
- **A Mac way, clusters, public FASTQ, Python:** as for ATAC-seq.
- **Single-cell CUT&Tag,** TIP-seq and other variants
  nf-core/cutandrun has switches for.
- **Folding Bulk ATAC-seq into the same family** of kinds.

## 17. What was read, and what wasn't

Read on 2026-12-08 through GitHub's, ENCODE's, GEO's, ENA's and Europe
PMC's interfaces and the web pages named; no browser was started.
Nothing was run: what the pipelines do is read from their code and
pages, and phase 0 tries it.

- **nf-core/chipseq:** the release list; at tag 2.1.0 and at the
  development commit `fa365ecb`: `nextflow.config`, `nextflow_schema.json`,
  `conf/base.config`, `conf/modules.config`, `conf/igenomes.config`,
  `docs/usage.md`, `docs/output.md`, the README, the changelog, the main
  workflow, the sheet checker, the FRiP, fingerprint, cross-correlation,
  MACS3 and consensus steps, and the development version's record of its
  test outputs; pull request 553; issues 87, 321, 440, 451, 457, 467,
  510 and 524; nf-core's table of pipelines checked against the stricter
  syntax; deepTools 3.5.6's fingerprint code; phantompeakqualtools'
  README.
- **nf-core/cutandrun:** the release list; at tag 3.2.2 and at the
  development commit `4dbdddb2`: the same files, and
  `prepare_genome.nf`, `prepare_peakcalling.nf`, `align_bowtie2.nf`, the
  FRiP step, the test profiles and their sheet; the changelog; issues
  255, 256, 291, 292, 301, 303, 309, 313, 318, 323 and 326; pull
  requests 288, 324 and 329; its bundled problem-region file.
- **Nextflow:** the strict-syntax page and the 26.10 notes.
- **ENCODE:** the transcription factor and histone ChIP-seq standards
  pages; the records of ENCSR000AKO, ENCSR000AKB, ENCSR000AKQ,
  ENCSR000AKD, ENCSR000AKY and ENCSR000AKJ with their quality numbers
  and peak files; the list of CTCF and H3K27me3 experiments in K562 and
  GM12878.
- **Landt and others,** "ChIP-seq guidelines and practices of the ENCODE
  and modENCODE consortia", Genome Research 2012, in full (Europe PMC).
- **CUT&RUN and CUT&Tag:** the CUT&Tag data-processing tutorial of Zheng,
  Ahmad and Henikoff; Meers, Bryson, Henikoff and Henikoff, eLife 2019
  (the *E. coli* carry-over); Meers, Tenenbaum and Henikoff, Epigenetics
  & Chromatin 2019 (SEACR) and SEACR's README; Nordin and others, Genome
  Biology 2023 (the suspect list); EpiCypher's pages on spike-in amounts,
  sequencing numbers and CUT&Tag's enzyme; Cell Signaling Technology's
  page on spike-ins for CUT&Tag.
- **The studies:** GEO's records of GSE247593, GSE247591, GSE247592,
  GSE262744, GSE145187, GSE124557, GSE126612, GSE104550, GSE273809,
  GSE301553 and GSE297899; ENA's run lists for them; the 4DN portal's
  records of the K562 CUT&RUN sets and its pages on downloading and on
  data use; the paper of GSE247593 (Safi and others 2024) on its
  androgen receptor ChIP-seq.
- **Also:** Skene and Henikoff, eLife 2017 (CUT&RUN); Kaya-Okur and
  others, Nature Communications 2019 (CUT&Tag); the CUT&RUN protocol's
  page on protocols.io; Abbasova and others, Nature Communications 2025
  (CUT&Tag against ENCODE); Egan and others, PLoS One 2016, and the
  abstract of Orlando and others, Cell Reports 2014 (spike-ins for
  ChIP-seq); DiffBind 3.24's guide; the csaw book's chapter on
  normalising; ENCODE's terms page (library complexity bands) and its
  2017 ChIP-seq guideline.
- **Sandhill's code:** the pipeline runner
  (`crates/daemon/src/quick/reads/pipeline/`), `atac_samples.rs`,
  `reference/atac.rs`, `signal.rs` and `signal/`, `quick.R`,
  `report_bulk.rs`, `design.rs` and `design-rules.json`,
  `crates/proto/src/{atac,guided,signal,pipeline,design}.rs`, the app's
  `quick/guided/reads/`, `atac_steps.rs`, `panes/signal/` and
  `welcome/start_analysis/`; `docs/decisions/` and the plans named at
  the top.

**Not read, or not settled:**
- Whether either pinned commit starts on Nextflow 26.10.7 under
  Apptainer with Sandhill's files; every "read in its code" above
  (phase 0).
- Any measured time, memory or disk for either pipeline.
- The image lists and sizes of both pins (written with the pins).
- The read counts of the 4DN CUT&RUN sets, and whether they carry *E.
  coli* reads.
- The full papers of GSE273809, GSE301553 and GSE297899 (their GEO
  records and, for the second, its abstract were read); the cell line
  of GSE301553.
- The CUT&Tag protocol's own step text on protocols.io, and the 2018
  and 2020 protocol papers, which aren't open.
- ENCODE's K562 H3K4me3 record beyond its peak file's accession.
- Juanjose's own or his colleagues' ChIP-seq, CUT&RUN or CUT&Tag data:
  what methods, kits and spike-ins they use would sharpen questions 2
  and 4.

## Questions for Juanjose

Each with the choices, what each costs, and the one recommended. They
were given the numbers Q973 to Q987 for the page; "question 4" in the
text above is Q976, and so on in order.

1. **(Q973) How do the three methods appear in Start an Analysis?**
   Drawings `start-one` and `start-three`.
   - **A (recommended): one row, "ChIP-seq, CUT&RUN or CUT&Tag", then a
     page asking which method made the libraries.** One Guide underneath.
     Costs: one more click. Gives: a short list (five rows, not seven),
     and in Experiment design a person who hasn't chosen a method can be
     helped to.
   - B: three rows, one for each method. Costs: seven rows, more than
     Welcome shows without scrolling; three lines that say nearly the
     same thing.
   - C: two rows, "ChIP-seq" and "CUT&RUN or CUT&Tag", after the two
     pipelines. Costs: a split that is Sandhill's plumbing.

2. **(Q974) Which method is built first?**
   - **A (recommended): ChIP-seq, then CUT&RUN and CUT&Tag.** Its
     pipeline is nf-core/atacseq's sibling, about to be released, and
     reuses the BWA index the lab server already has. It brings the
     control, the antibody and the grey track, which the other two need.
     Costs: CUT&RUN and CUT&Tag come second.
   - B: CUT&RUN and CUT&Tag first. Say so if that is what your lab and
     colleagues make now. Costs: the harder pipeline first (a Bowtie2
     index to build and keep, Sandhill's own counting, the spike-in
     ruling), on the less tended of the two pipelines.
   - C: only one of the two for now; the other waits for its own
     go-ahead.

3. **(Q975) Which version of each nf-core pipeline?**
   - **A (recommended): each one's development version, pinned at one
     commit that passed Sandhill's startup check; nf-core/chipseq moves
     to 2.2.0 when it is released.** As you chose for nf-core/atacseq.
     Costs: not releases; nf-core/cutandrun's has no release in sight.
   - B: wait for releases. nf-core/chipseq's is close; for
     nf-core/cutandrun nobody has named a date, so CUT&RUN and CUT&Tag
     would wait without one.
   - C: the 2024 releases with an older Nextflow kept beside the new one
     (nf-core/cutandrun 3.2.2 needs Nextflow 25.04 or older). Costs: two
     Nextflows in `sandhill-nextflow` to keep and repair; 3.2.2's
     spike-in fault; 2.1.0's fault with single-end ChIP-seq.

4. **(Q976) The spike-in for CUT&RUN and CUT&Tag, and *E. coli*.**
   Section 5 has the whole of it.
   - **A (recommended): each sample's own size by default; the *E. coli*
     spike-in as a choice in Your reads, with your word** that the *E.
     coli* genome may be fetched and aligned to, only then, only to count
     reads; checks stay on human samples. Costs: one more thing to ask;
     a person who didn't know their enzyme carried *E. coli* DNA never
     sees it.
   - B: each sample's own size only; no *E. coli* anywhere. Costs: a
     change across the whole genome (a mark removed by a drug) can't be
     seen in Sandhill.
   - C: nf-core's default, the spike-in always. Costs: *E. coli* for
     every analysis; silently wrong tracks when a kit carries little of
     it, which nf-core and the kits' makers say is now common.
   - D: always count the *E. coli* reads in a step of Sandhill's own,
     decide afterwards. Costs: *E. coli* for every analysis; more of
     Sandhill's own code; peaks found one way and compared another.

5. **(Q977) How does Sandhill know whether the peaks are sharp or wide?**
   Drawing `reads-chip`.
   - **A (recommended): Your reads asks what the antibody is against
     (transcription factor, sharp mark, wide mark), guessed from its name
     by ENCODE's lists and confirmed.** One answer sets the peaks, the
     reads that are enough, and Motifs. Costs: one more thing to confirm.
   - B: sharp peaks always, as ATAC-seq. Costs: a wide mark comes out as
     thousands of scraps.
   - C: nf-core/chipseq's default, wide peaks always. Costs: no summits,
     so Motifs works from the middle of each region; peaks unlike
     ENCODE's for transcription factors.

6. **(Q978) A study with several antibodies?**
   - **A (recommended): one antibody in one analysis; another antibody
     is another analysis from the same folder.** Costs: the controls are
     aligned once more for each; nothing compares two antibodies.
   - B: several antibodies in one run now, with the steps after the
     peaks asked for each. Costs: every later step, its record, the
     Signal and the report learn about "which antibody", roughly doubling
     phase 2; all antibodies of a ChIP-seq run must be sharp, or all
     wide.

7. **(Q979) Which peak finder for CUT&RUN and CUT&Tag?**
   - **A (recommended): SEACR, nf-core's default, with the IgG control
     when there is one.** Written for these methods; needs no sharp or
     wide setting. Costs: SEACR 1.3 is old, and it has no summit, so
     Motifs uses the middle of its strongest stretch.
   - B: MACS2, as ChIP-seq. Costs: made for a noisier background; finds
     false peaks in an empty one (the SEACR paper's own test); needs the
     sharp or wide setting.
   - C: both, SEACR's used and MACS2's kept beside. Costs: twice the
     peak finding, and two answers that can differ wildly with no way to
     say which is right.

8. **(Q980) Which problem-region list for CUT&RUN and CUT&Tag?**
   - **A (recommended): the CUT&RUN suspect list nf-core/cutandrun
     bundles and tests with,** shipped in Sandhill with its credit.
     Costs: a second list beside ENCODE's; made from CUT&RUN controls
     only.
   - B: ENCODE's list, as for ATAC-seq and ChIP-seq. Costs: made from
     ChIP-seq inputs; the pipeline's authors replaced it because it let
     false peaks through.

9. **(Q981) Motifs for histone marks?**
   - **A (recommended): left out of the rail when the antibody is against
     a histone mark,** with one line in Your reads saying so. A mark's
     peak says a nucleosome carries the mark, not which protein sits
     beside it.
   - B: offered for sharp marks (H3K27ac, H3K4me3), with a line of
     caution. Gives: the factors at active enhancers and promoters, which
     people do look for. Costs: the summit of a mark's peak is a
     nucleosome, not the gap where the factor sits, so results are
     weaker and need explaining.
   - C: offered for every mark.

10. **(Q982) The words.**
    - **A (recommended): "peaks" for the regions, "gained" and "lost"
      for the changes; the steps keep ATAC-seq's names.**
    - B: "more signal" and "less signal". Plainer, longer.
    - C: "opened" and "closed" everywhere, as ATAC-seq. Costs: wrong for
      a protein or a mark.

11. **(Q983) Who counts the fragments in the peaks for CUT&RUN and
    CUT&Tag?** nf-core/cutandrun makes no count table.
    - **A (recommended): Sandhill, after nf-core ends, with
      featureCounts in nf-core's own image and nf-core/chipseq's
      settings.** One command, written into the methods. Costs: a small
      step nf-core doesn't check; phase 3's gate checks it.
    - B: in R, in the Guide. Costs: the analysis's R reads every
      alignment file; a large package more.
    - C: no comparison of groups for these two methods until nf-core
      adds a count. Costs: the Guide stops at Read quality and the
      Signal.

12. **(Q984) A ChIP-seq study without input DNA?**
    - **A (recommended): not offered; Your reads says every ChIP-seq
      sample needs a control, and why.** nf-core/chipseq finds no peaks
      without one.
    - B: run such a study through nf-core/atacseq's pipeline, as
      nf-core's maintainers suggest. Costs: a second way through for
      ChIP-seq with different quality checks; peaks with nothing to
      measure the background against.

13. **(Q985) Which public human studies do you open?** Section 14.
    - **A (recommended): all six:** ENCODE's CTCF and its H3K27me3
      ChIP-seq (phase 1), the LNCaP androgen receptor ChIP-seq (phase
      2), the CUT&Tag tutorial's K562 data and the K562 CUT&RUN of CTCF
      (phase 3), and the LNCaP androgen receptor CUT&RUN (phase 4).
      About 52 GB in all. Costs: six downloads by hand.
    - B: one for each method only. Costs: wide marks, or a published
      motif answer, go unchecked.

14. **(Q986) Experiment design for the three methods?**
    - **A (recommended): in the last phase, with "Not decided yet" as a
      method,** so its advice can be checked against Guides that exist.
    - B: with each method's first phase. Costs: each phase grows; the
      "which method" advice is written before two of the three exist.
    - C: not in this plan.

15. **(Q987) Approve the plan?** Approve; approve phase 0's checks only
    and decide the rest on what they find; or change it (say what).

## Juanjose's answers (2026-12-08)

Asked on one page as Q973–Q987. He took every recommendation and approved
the plan:
1. (Q973) One row, "ChIP-seq, CUT&RUN or CUT&Tag", then a page asking which
   method made the libraries.
2. (Q974) ChIP-seq is built first.
3. (Q975) Each nf-core pipeline is pinned at one tested commit of its
   development version.
4. (Q976) Each library's own size by default; the *E. coli* spike-in only
   when the person chooses it in Your reads.
5. (Q977) Your reads asks what the antibody is against (transcription
   factor, sharp mark, wide mark).
6. (Q978) One antibody per analysis.
7. (Q979) SEACR finds the peaks for CUT&RUN and CUT&Tag.
8. (Q980) The CUT&RUN suspect list nf-core bundles.
9. (Q981) No Motifs step for histone marks.
10. (Q982) The words are peaks, gained and lost.
11. (Q983) Sandhill counts the fragments in the peaks, with featureCounts
    in nf-core's image.
12. (Q984) A ChIP-seq study without input DNA is not offered.
13. (Q985) All six public human studies are opened.
14. (Q986) Experiment design gets the three methods in the last phase.
15. (Q987) Approved, built in the phases of section 14, phase 0 first.

## Phase 0 (2026-12-08)

Built and tried on 2026-12-08. **Neither stop line was reached:** both
pinned commits start and finish under Apptainer on Sandhill's Nextflow
26.10.7, and nf-core/cutandrun runs with the human genome alone. Nothing
was worked around. The pins stay as section 3 and 4 name them:
nf-core/chipseq `fa365ecb` (2.2.0 is still unreleased; its pull request
553 is open) and nf-core/cutandrun `4dbdddb2`, both still the newest
commits on their development branch that evening.

### How it was tried

In one fresh temporary folder on the lab server, with its own Nextflow
home, work folders, images and Apptainer cache, deleted by its literal
path afterwards. Sandhill's four files were written by hand in the shape
`files.rs` writes them (sheet, `params.yaml`, the limits file at 16 cores
and 56 GB, and the run script with Sandhill's Nextflow and Java and
`NXF_SYNTAX_PARSER=v2`), run the way the worker runs them without Own
mode's sandbox. Human data only:
- **The reference:** GRCh38 chromosome 20 from nf-core/cutandrun's test
  files, with UCSC's chrM added (64.5 million bases; 63,960,825 not N,
  passed as `macs_gsize`), and the test files' chromosome 20 annotation.
- **nf-core/cutandrun:** the CUT&Tag tutorial's K562 H3K4me3 (2
  replicates) with its IgG (2), the full test libraries (2×25, 1.6 to 3.4
  million read pairs), the suspect list the pipeline bundles,
  `normalisation_mode: CPM`, `consensus_peak_mode: all`,
  `peakcaller: seacr`, `mito_name: chrM`, `igenomes_ignore: true`,
  `save_reference: true`, and `dump_scale_factors: true` to find the
  file. No spike-in setting and no *E. coli* file. Its own test profile
  was not used: it names the *E. coli* genome.
- **nf-core/chipseq:** its own test profile isn't human (yeast reads and
  genome, contrary to section 14's "both pipelines' tests can run on
  human files"), so it wasn't used. The first try used the same K562
  reads, single-end; every read was lost (below). The run that counts
  used the first 6 million reads of ENCODE's K562 CTCF replicates
  (ENCFF000BWM, 36 bases; ENCFF000BWR, 51 bases) with one input DNA
  (ENCFF994FIB, 36 bases) as both replicates' control, `narrow_peak:
  true`, ENCODE's problem regions (ENCFF356LFX) cut to chr20 and chrM,
  and `save_reference: true`.

### The answers

- **Do both start under Apptainer? Yes.** Each pulled its images and ran
  every step in them. nf-core/chipseq: 107 steps, none failed, in 6 min
  43 s from its first step to its last, with a fresh work folder (so the
  BWA index built again) but most images already pulled by the two
  earlier tries. nf-core/cutandrun: 177 steps, 6 min 25 s, pulling most
  of its images (its stub stopped after the first few) and building its
  Bowtie2 index; the 3 that failed were Preseq's, which the pipeline
  marks to be ignored. Section 3's worry is answered too: the steps that
  choose their image by asking for "singularity" get a Docker address
  under Apptainer, and Apptainer converts it. 37 of the 45 images came
  that way (below).
- **Does nf-core/cutandrun run with the human genome alone? Yes.** With
  `normalisation_mode: CPM` and `igenomes_ignore: true` no spike-in step
  was created (no step named for the spike-in in the trace), nothing about
  *E. coli* appears in Nextflow's log, and the target alignment, SEACR
  with IgG, the consensus peaks and the tracks all ran: 171 and 198 peaks
  on chr20, 202 consensus regions.
- **Does its mitochondrial filter hold with a genome of one's own? Yes,
  when `mito_name` is given, as section 4 sets it.** Three continuations
  of the same run, reusing its alignments:
  - `mito_name: chrM` and nf-core's default: no filter; the H3K4me3
    samples keep 9,250 and 15,146 chrM reads, the IgG 429,066 and 486,116.
  - `mito_name: chrM` with `remove_mitochondrial_reads: true`: the filter
    is `-e 'rname != "chrM"'` and every chrM read goes.
  - No `mito_name`: the run stops at the filter step with "Cannot get
    property 'mito_name' on null object". This is the fault read in its
    code: without the name it looks the genome up in iGenomes. Sandhill
    always writes `mito_name`.
  - **New:** with the bundled suspect list, the chrM reads go anyway,
    whatever the filter says. The list covers the whole mitochondrial
    chromosome and the filter keeps only reads outside the list
    (`samtools view -L`). So section 4's "mitochondrial reads are kept" is
    true of the filter, not of the results; Read quality for CUT&RUN and
    CUT&Tag should take the mitochondrial share from the alignment step's
    numbers, before the filter.
- **Where are its scale factors written? In the folder Nextflow was
  started from, not in the results.** The code writes them with Java's
  `new File('scale-factors.csv')`, so they land in the analysis's
  `pipeline/` folder beside the sheet Sandhill wrote: one line a sample,
  no header, `sample,group,factor`. With `CPM` they were 1 for the two
  H3K4me3 samples and 0.5 for the two IgG.
- **Is its FRiP missing at the defaults? Yes.** No FRiP step was created
  at all, and MultiQC has no FRiP section. Sandhill's own count (section
  10) gives the share, as planned. nf-core/chipseq's FRiP is there:
  14.5% and 17.7% for the two CTCF replicates on these 6 million reads.

### Also found

- **The IgG track is drawn at half its size.** nf-core/cutandrun scales
  every IgG track by `igg_scale_factor`, 0.5 by default, on top of CPM,
  and makes it from the alignments with duplicates removed (the samples
  keep theirs). SEACR compares each sample with that halved IgG. Section
  11 draws the control on the samples' scale, so phase 3 has to say how:
  pass `igg_scale_factor: 1` (which also changes what SEACR compares
  against) or show the factor beside the grey track. Phase 3's drawings
  ask Juanjose.
- **BWA drops reads shorter than about 30 bases.** nf-core/chipseq runs
  `bwa mem` with its default lowest score of 30, so 25-base reads can't
  align: in the first ChIP-seq try no read was left after alignment and
  filtering, and it stopped at the cross-correlation step. 36-base reads
  align (1 mismatch keeps a score of 31, 2 do not); the CTCF run put 9.3%
  of the 36-base and 9.9% of the 51-base reads left after trimming on
  chr20 and chrM. Phase 1's

  ENCODE libraries are 36 and 51 bases. nf-core's `bwa_min_score` would
  lower the line; Sandhill keeps nf-core's default, and Your reads could
  warn when reads are shorter than 30 bases.
- **nf-core/chipseq's problem-region step needs the list's chromosomes in
  the genome** ("Chromosome chr1 undefined"), where nf-core/cutandrun
  first cuts the list to the genome. Sandhill always passes the whole
  genome, so this only matters for a genome of one's own; phase 1 can
  cut the list to the genome's sequences as the annotation already is.
- **The single-end count works.** featureCounts counted the 36- and
  51-base CTCF reads in the consensus regions (16,618 and 32,423
  assigned), the fault 2.1.0 had (section 3).
- **Cross-correlation and fingerprint, on chr20 alone:** NSC 1.45 and
  1.60, RSC 0.78 and 0.91 for CTCF; the input DNA 1.03 and 0.07, as an
  input should be. The fingerprint's `qcmetrics.txt` has more than
  section 3 says: AUC, X-intercept, elbow point, their values for a
  synthetic ideal and a distance from that ideal (JS distance), for the
  sample and for its control, each on its own row. What it still lacks is
  a distance between the sample and its control.
- **A failure nf-core ignores is still a failure in the trace.** The 3
  Preseq steps are marked to be ignored, so nf-core/cutandrun carried on
  and ended well, but the trace calls them failed. Sandhill's rows take a
  failed step that wasn't tried again as its sample failing, so during a
  run a CUT&RUN sample would show Failed while the pipeline goes on (the
  hand-over sets the rows right at the end). Phase 3's step table has to
  leave ignored steps out of that.
- **Stub runs end early in both.** A step without a stand-in reads the

  empty chromosome sizes the stand-ins make and fails (bedtools: "no
  valid entries"), at genome preparation. So section 14's "pinned
  pipelines' own stub runs, only when asked" can't go further than that;
  the checks need the tiny real pipelines and, when asked, a small real
  run like this one.
- **The images.** nf-core/chipseq: 24 images, 6.91 GB (13 from Seqera's
  Docker address, 5 from quay.io, 6 Singularity images from Seqera).
  nf-core/cutandrun: 21 images, 2.36 GB (19 from quay.io, 2 Singularity).
  The two share none; nf-core/chipseq shares 6 with nf-core/atacseq's
  pin and nf-core/cutandrun 3, so a server that ran ATAC-seq already has
  those. The pins' JSON files list them in phases 1 and 3.
- **Apptainer's own cache: 15.2 GB.** Converting a Docker image leaves
  its layers in Apptainer's cache, which the run script puts in
  `${TMPDIR:-/tmp}` (Own mode keeps it in its private run folder in
  Sandhill's environment folder instead; not tried here). On the lab
  server `/tmp` is a 62 GB disk kept in memory, and the review doesn't
  count this room. It already applies to nf-core/atacseq's
  Docker-address images. Phase 1 should either count it in the review or
  keep that cache beside the images.


### Room and time on the lab server

| What | Measured |
|---|---:|
| The temporary folder at its peak, everything included | 31.8 GB |
| Apptainer's layer cache within it | 15.2 GB |
| Both pipelines' images | 9.70 GB |
| Reads (CUT&Tag tutorial and three ENCODE extracts) | 0.98 GB |
| nf-core/chipseq on 3 × 6 million reads, chr20, first step to last (most images already pulled) | 6 min 43 s |
| nf-core/cutandrun on 4 libraries, chr20, first step to last (most images pulled in the run) | 6 min 25 s |
| BWA index of chr20 and chrM | 28 s |
| Bowtie2 index of chr20 and chrM | 12 s |

These measure a chromosome, not a study; phases 1 and 3 measure whole
genomes.

### The runner, one record per pipeline

Section 14's first item. `crates/daemon/src/quick/reads/pipeline/nf_core.rs`
holds one `Pipeline` record for nf-core/rnaseq and one for
nf-core/atacseq: the pin, the sheet writer and what nf-core's checker
refuses, the settings in `params.yaml`, the step table and the steps that
end a sample, the study's rows, the index (its tool, folder, version,
receipt, build step, files, room and time, and its page lines), the
server lines and estimate, the job's title and the words, the hand-over
when the run ends and what a failed run still reads, and the alignments.
The old two-way switch is gone; the runner asks the record. Two kinds of
hand-over remain, counts and peaks, because they set the page's shape;
nf-core/chipseq and nf-core/cutandrun will be two more records of the
peaks kind. A golden test (`golden_tests.rs`, with
`tests/fixtures/pipeline/golden.txt`) recorded both pipelines' four
files, index names, titles, words, releases and step table before the
move, and passes unchanged after it. The app's 42 uses of one
`is_atac()` helper were left alone: they are about the screen, and the
third pipeline brings its screens in phase 1. `docs/design.md` has the
shape and why; no message changed, so `docs/protocol.md` didn't.

## Phase 1's screens (2026-12-08)

Drawn before building, as section 14 asks, in
[`ui/chip-cut/phase1-drawings.html`](ui/chip-cut/phase1-drawings.html)
(`build_phase1.py` makes it and the `p1-*.png` pictures, light and dark),
and asked on [`ui/chip-cut/phase1-page.html`](ui/chip-cut/phase1-page.html)
as Q1006–Q1012. The made-up data is shaped like phase 1's checks:
ENCODE's CTCF and H3K27me3 in K562 and GM12878, single-end 36 and 51
bases, each cell line with its input DNA, all in one folder with a
sample sheet. Only phase 1 is drawn: the steps after Read quality are
faint (ATAC-seq's Q382), Motifs leaves the rail for a histone mark
(Q981), and the Signal tab has no changed regions yet.

The questions, each with the recommendation drawn:
- **Q1006:** the method page in phase 1 shows CUT&RUN and CUT&Tag, which
  say they come later, with Continue off; or the row reads "ChIP-seq"
  until phase 3.
- **Q1007:** a sample whose reads are shorter than 30 bases is unticked
  in Your reads with the reason; or only warned about; or Continue waits.
- **Q1008:** Continue with 200 Bases, when MACS3 can't measure a weak
  single-end sample's fragment length, changes that sample only; or every
  sample.
- **Q1009:** Apptainer's working files while it converts images go on the
  reference folder's disk, counted there; or stay in `/tmp`, which on the
  lab server is memory (62 GB), while the limits file already lets the
  pipeline use all of a server's memory but 8 GB (`plan.rs`).
  Choice A changes the run script all three pipelines share, and
  Apptainer's cache on that disk is untried; phase 1 tries it first.
- **Q1010:** the fingerprint stays a figure with no number; or gains
  deepTools' distance from an ideal sample.
- **Q1011:** the kept BWA index gets its row in Sandhill's Files in phase
  1, now that ATAC-seq and ChIP-seq share it; or in phase 3. Not drawn:
  the page gives its words, the STAR index row's with BWA's facts.
- **Q1012:** build the screens as drawn.

Read in the pinned nf-core/chipseq (`fa365ecb`) while drawing:
- MACS3's arguments come from `ext.args` of `MACS3_CALLPEAK` in
  `conf/modules.config`; `fragment_size` only stretches single-end reads
  for the tracks. So a set fragment length (`--nomodel --extsize 200`) is
  passed through Sandhill's own `sandhill.config`, for one sample when
  Q1008 says so, with no change to nf-core.
- Its sheet checker refuses "Multiple replicates of a sample" that mix
  single-end and paired-end. K562's third input DNA is paired-end and the
  other two single-end, so Sandhill gives such a control a name of its
  own in nf-core's sheet and keeps the map back to the person's names.
- The review's effective genome size is picked for the shortest reads
  (deepTools' 50-base value for 36-base reads), but its sentence today
  names the measured length as if the table had it; phase 1 says "the
  nearest to the shortest reads here".

### Juanjose's answers on the phase 1 screens (2026-12-08)

Asked on `ui/chip-cut/phase1-page.html`; every recommendation, and the
screens approved as drawn:
- (Q1006) The method page shows CUT&RUN and CUT&Tag, each saying it comes
  in a later version, with Continue off.
- (Q1007) A sample whose reads are shorter than 30 bases is unticked in
  Your reads, with the reason; ticking it again keeps it, and the line
  stays.
- (Q1008) Continue with 200 Bases changes only the sample whose fragment
  length MACS3 couldn't measure.
- (Q1009) Apptainer's working files go on the reference folder's disk,
  beside the images, counted there; `/tmp` is no longer used. The run
  script is shared, so RNA-seq and ATAC-seq change too: their golden test
  keeps passing, and the change is tried on the lab server's disk.
- (Q1010) The fingerprint stays a figure, with no number.
- (Q1011) The kept BWA index gets its row in Sandhill's Files, with
  Remove asked in the row, in phase 1. (Section 6 says the ATAC-seq plan
  left that row for later; it was never added, so this adds it.)
- (Q1012) Build phase 1 as drawn.

## Phase 1 (2026-12-08)

Built as drawn and answered (Q1006–Q1012), after phase 0's runner:
- **The kind:** a ChIP-seq analysis is the Guide kind `chip-cut` with the
  method, the antibody and what it is against kept in its record. Start
  an Analysis has the method page; CUT&RUN and CUT&Tag say they come in
  a later version, with Continue off.
- **Your reads:** each file is a sample or a control, guessed from its
  name (input, IgG, control, ctrl or WCE make a control) or read from a
  sheet with antibody and control columns; each sample gets the control
  of its cell line and replicate, or the one control there is. Samples
  of another antibody, controls no sample uses, and reads shorter than
  30 bases are unticked, each with its reason (Q1007). "This analysis is
  about" picks the antibody when a folder holds several; "The antibody
  is against a" picks sharp or wide peaks and whether Motifs applies.
- **The review:** samples against their controls, sharp or wide peaks,
  the shared BWA index, the effective genome size "for N-base reads, the
  nearest to the shortest reads here", and Apptainer's room beside the
  images (Q1009).
- **The run:** a row per sample and per control, with each sample's
  control beside it; the four new failures (Q1008's Continue with 200
  Bases for the one sample MACS3 couldn't measure; no peaks against the
  control; a damaged control, with Choose Another Control…; no reads
  left after BWA); the hand-over of the merged peaks, counts for the
  samples only, and Read quality.
- **Read quality:** the fingerprint, the strand cross-correlation, reads
  in peaks and usable reads, controls grey; a table with NSC, RSC and
  not-duplicates and the controls under the samples; ENCODE's marks for a
  transcription factor or a wide mark. Read quality is the last step for
  now: the steps after it are faint.
- **The Signal:** each group's controls in grey under it, never in its
  mean; "Peaks" in place of open regions; the list says Find changed
  regions comes later.
- **Sandhill's Files:** the BWA index Bulk ATAC-seq and ChIP-seq share
  has its row, with Remove asked in the row (Q1011). ChIP-seq finds an
  index ATAC-seq kept under its earlier name and builds none.
- **Phase 0's suggestions:** reads shorter than 30 bases (BWA drops
  them) are unticked; ENCODE's problem regions and the annotation are
  cut to the genome's own sequences; Apptainer's cache and working files
  sit beside the images and are counted (`scratch_bytes`, 1.6 times the
  images not yet there). RNA-seq's and ATAC-seq's run script changed
  with it; the golden test was regenerated, and changed only in the
  scratch lines and the shared BWA index's name and folder.

Found while checking, and fixed:
- **Replicates numbered across antibodies.** A folder with K562's CTCF and
  H3K27me3 numbered K562's samples together, so CTCF's came out as
  replicates 2 and 3 and the sheet was refused. Each antibody is now
  numbered apart (an example test and a property test).
- **ChIP-seq's pages went to RNA-seq's.** Your reads, Find the peaks and
  Read quality chose their pages and loaded the sample table by Bulk
  ATAC-seq's kind alone; they now ask whether the kind finds peaks.
- **One read decided a library's length.** A trimmed first read could
  make a library look too short for BWA; the length is now the longest
  of the first 200 reads (an example test and a property test).
- **A reads folder named `_1` and `_2` by replicate** is read as the two
  ends of paired reads, as SRA names them: ENCODE's two CTCF replicates
  of different read lengths became one paired-end sample. The check
  renamed them `rep1` and `rep2`; see the open question below.

### The checks on ENCODE's CTCF and H3K27me3

Run by Sandhill's own background program on the lab server, from its
calls (find the reads, the guesses, make and confirm the analysis, the
review, start, the state, Read quality), in one fresh temporary folder
on the server's data disk with its own Sandhill home, deleted by its
literal path afterwards. The server's own Sandhill and reference folders
were only read: the human reference, the BWA index Bulk ATAC-seq kept
and the tools' images were copied into the test home first, and the
copied index's receipt was sealed again for its new files (the receipt
checks each file's place on disk, so a copy is otherwise not "kept";
ChIP-seq building an index of its own was not run). The six ENCODE
experiments' FASTQ files (14.9 GB) were downloaded into one reads
folder, named `rep1`, `rep2`… (see the question below), so one folder
holds both antibodies and their inputs: the CTCF analysis unticked the
five H3K27me3 samples and K562's third input, each with its reason, and
the H3K27me3 analysis the four CTCF samples.

**CTCF: Sandhill's peaks beside ENCODE's conservative IDR peaks.**

| Cell line | ENCODE's peaks | Overlapped by Sandhill's | Strongest quarter | Weakest quarter | Bases in common |
|---|---:|---:|---:|---:|---:|
| K562 (ENCFF769AUF) | 51,759 | 96.6% | 100% | 87.0% | 85.3% |
| GM12878 (ENCFF017XLW) | 41,017 | 81.3% | 99.9% | 34.3% | 65.0% |

K562 passes the line (90%); GM12878 does not. Its misses are ENCODE's
weakest peaks: Sandhill finds all but 11 of the strongest half and a
third of the weakest quarter. GM12878's libraries are the shallower ones after
nf-core's filters (5.6 and 13.6 million usable reads; ENCODE counted 7.5
and 15.6 million with its own), and ENCODE's IDR peaks come from both
replicates pooled at a looser threshold than MACS3's default for each
sample. Sandhill's peaks per sample: 33,069 and 26,095 (GM12878), 35,910
and 54,114 (K562).

**CTCF: Read quality beside ENCODE's own numbers** (ENCODE's 2020
analysis of the same files; Sandhill's from nf-core's filtered library,
ENCODE's from its own, so the usable reads differ by design).

| Replicate | Usable reads (Sandhill / ENCODE) | Not duplicates / NRF | NSC (Sandhill / ENCODE) | RSC (Sandhill / ENCODE) |
|---|---:|---:|---:|---:|
| GM12878_CTCF_rep1 | 5.6 M / 7.5 M | 0.90 / 0.85 | 2.20 / 2.42 | 2.99 / 2.65 |
| GM12878_CTCF_rep2 | 13.6 M / 15.6 M | 0.94 / 0.93 | 1.50 / 1.75 | 2.92 / 2.99 |
| K562_CTCF_rep1 | 3.2 M / 7.6 M | 0.88 / 0.82 | 2.55 / 3.30 | 4.30 / 3.99 |
| K562_CTCF_rep2 | 8.5 M / 9.2 M | 0.88 / 0.86 | 2.68 / 3.25 | 2.56 / 2.57 |
| GM12878 inputs | 5.0 and 4.9 M / 5.9 and 5.6 M | 0.99 / 0.99 | 1.01 | 0.45 and 0.39 |
| K562 inputs | 14.8 and 16.2 M / 16.5 and 16.0 M | 0.97 and 0.96 / 0.98 and 0.94 | 1.01 | 0.71 and 1.01 |

Every replicate's not-duplicates is within 0.1 of ENCODE's NRF, and every
sample's NSC and RSC fall on the same side of 1.05 and 0.8 as ENCODE's:
both lines are met. Read quality said, unasked: three samples under 10
million usable reads, a transcription factor's warning line; GM12878's
second under 20 million; five libraries under 80% aligned (56.6 to
79.9%; ENCODE's own rate for K562's first replicate was 63%: these are
2011 libraries); the 36- and 47-base reads; both GM12878 inputs
shallower than the samples they serve; and the inputs' low RSC as input
DNA should be. Reads in peaks: 15.2 to 33.4%.

**What the CTCF run showed in the app, and was fixed** (pictured with a
test copy of the app on the finished analysis, through Sandhill's check
aid):
- Read quality read longer file names than the pinned release writes,
  so NSC, RSC, not-duplicates and the fragment length were empty; the
  cross-correlation file separates its numbers by a space; the share
  aligned before filtering is only in MultiQC's data; MultiQC's report
  carries the title. A measurement saved without these is now measured
  again once.
- The four inputs were named missing from the counts.
- The run page said "Setting up: the tools' images" while every sample
  ran (Nextflow fetches each image when its step first runs); the
  prepared reference named gene starts; Your reads' cells wrapped.
- The Signal's genes and its changed-regions list refused a ChIP-seq
  analysis; long names ran into the scale and the bar charts' labels.

**Time, memory and room.** CTCF took 3 h 16 min, first step to the
hand-over, with H3K27me3 starting beside it for its last 2 hours (each
run held to 16 of the 32 cores). nf-core's deepTools profile figures
took most of it, though Sandhill uses none of them (its Read quality
uses only the fingerprint):

| nf-core step (CTCF) | Tasks | Wall time | Peak memory of one task |
|---|---:|---:|---:|
| DEEPTOOLS_COMPUTEMATRIX | 8 | 119 min | 16.2 GB |
| DEEPTOOLS_PLOTHEATMAP | 8 | 112 min | 48.1 GB |
| DEEPTOOLS_PLOTPROFILE | 8 | 106 min | 12.2 GB |
| DEEPTOOLS_PLOTFINGERPRINT | 4 | 92 min (waiting its turn) | 1.8 GB |
| HOMER_ANNOTATEPEAKS | 5 | 29 min | 17.5 GB |
| BWA_MEM | 9 | 20 min | 21.7 GB |
| PICARD_MARKDUPLICATES | 8 | 5 min | 18.2 GB |
| MACS3_CALLPEAK | 4 | 9 min | 0.9 GB |
| Every other step | | under 15 min each | under 12 GB |

The review estimated 1 h 41 min. BWA's alignment peaked at 21.7 GB with
nf-core's 12 threads, against the review's "about 6 GB" (ATAC-seq's
plan measured 7.4 to 7.9 GB with paired reads; the line is left as it
is until both are understood). The work folder held 55.9 GB for 5.8 GB
of reads (9.6 times; the review counts 5) and the results 35.5 GB (6.1
times; the review counts 1, plus 4 GB). Apptainer's scratch beside the
images (Q1009) peaked at 9.2 GB; its layer cache, 7.6 GB, stays there
after the images are made, though the review says "while it converts
them" (see the questions below). The images the run fetched matched the
pin's sizes but one, the converted bedtools image (57.2 MB, not 47.0),
now corrected.

**H3K27me3: Sandhill's wide peaks beside ENCODE's replicated peaks.**

| Cell line | ENCODE's peaks | Overlapped by Sandhill's | Strongest quarter | Weakest quarter | Bases in common |
|---|---:|---:|---:|---:|---:|
| K562 (ENCFF509EWI) | 41,570 | 64.4% | 83.4% | 51.6% | 41.3% |
| GM12878 (ENCFF807CVL) | 16,450 | 4.6% | 14.3% | 1.2% | 4.0% |

K562 passes the line (half); GM12878 fails it by far: its two replicates
gave 18 and 912 wide peaks at MACS3's default cut-off, from libraries
with almost no enrichment (NSC 1.01 and 1.02; ENCODE's own 1.02 and
1.03), where ENCODE calls looser, on pooled replicates (see the
questions below). K562's replicates gave 12,210, 107,252 and 2,064 wide
peaks; the merged H3K27me3 peaks, 116,695.

**H3K27me3: Read quality beside ENCODE's own numbers.**

| Replicate | Usable reads (Sandhill / ENCODE) | Not duplicates / NRF | NSC (Sandhill / ENCODE) | RSC (Sandhill / ENCODE) |
|---|---:|---:|---:|---:|
| GM12878_H3K27me3_rep1 | 8.3 M / 10.1 M | 0.98 / 0.98 | 1.01 / 1.02 | 1.19 / 0.97 |
| GM12878_H3K27me3_rep2 | 6.0 M / 6.3 M | 0.96 / 0.96 | 1.02 / 1.03 | 1.40 / 1.01 |
| K562_H3K27me3_rep1 | 7.7 M / 9.3 M | 0.96 / 0.95 | 1.02 / 1.02 | 1.49 / 1.14 |
| K562_H3K27me3_rep2 | 5.9 M / 7.0 M | 0.78 / 0.72 | 1.14 / 1.16 | 3.13 / 2.59 |
| K562_H3K27me3_rep3 | 67.1 M / 67.4 M | 0.97 / 0.92 | 1.01 / 1.02 | 0.99 / 0.71 |
| K562_input_rep3 (paired-end) | 20.9 M pairs / 23.3 M | 0.99 / 0.98 | 1.05 | 15.37 |

Not-duplicates is within 0.1 of ENCODE's NRF for every replicate. NSC
and RSC fall on ENCODE's side of the lines for four of the five; K562's
third replicate's RSC is 0.99 here and 0.71 at ENCODE, either side of
0.8 (Sandhill's on all 67 million reads, ENCODE's on a 15-million
subsample). Read quality said, unasked: four samples under 20 million
usable reads, "ENCODE's earlier line for a wide mark; today it asks for
45 million", with only K562's third reaching 45; GM12878's first
replicate's 18 peaks, under a third of the median; low NSC and RSC as
expected for a wide mark; the inputs' low RSC as input DNA should be.
K562's third input is paired-end with 25-base second reads (ENCODE
lists 36): its own name in nf-core's sheet (`K562_input_PE`) worked, it
kept 20.9 million read pairs after filtering, and its RSC of 15.37 is
now said as unusual (it was first counted among the "as input DNA
should be").

**Time, memory and room, H3K27me3.** 4 h 52 min first step to the
hand-over (the review estimated 3 h 21 min), the first 2 hours beside
CTCF's last. deepTools again took the most: its matrices 142 min, its
heatmaps 137 min at 48.2 GB each, its profiles 132 min; HOMER 161 min
waiting its turn; BWA 64 min, peaking at 22.8 GB (the review's "about
6 GB" again too low); Picard's duplicate marking 25.8 GB. The work
folder held 115.2 GB for 11.5 GB of reads (10.0 times) and the results
53.8 GB (4.7 times): within the counts set from CTCF (10 and 7).

**Peak room on the server.** The one temporary folder peaked at 302.2 GB
with both analyses' work folders kept: the reads 14.9 GB; the reference,
BWA index and images copied in 11.1 GB; ChIP-seq's prepared reference
files 0.2 GB and the new images 5.1 GB beside them; Apptainer's scratch
9.2 GB, still there at the end; CTCF 91.3 GB (work 55.9, results 35.5);
H3K27me3 169.0 GB (work 115.2, results 53.8).

### Questions from phase 1's checks (unnumbered until asked)

Each with a recommendation; none is built.
- **deepTools' profile figures.** nf-core/chipseq draws a profile and a
  heatmap of every sample over every gene by default; on CTCF they took
  about two of the run's three hours and up to 48 GB of memory each.
  Sandhill shows none of them (MultiQC does); Read quality needs only the
  fingerprint. Recommended: pass `skip_plot_profile: true`, a change to
  nf-core's defaults the review then names. Or keep them.
- **Apptainer's layer cache (Q1009).** Beside the images it keeps the
  layers it converted them from: 7.6 GB after CTCF and 9.2 GB after both
  runs, staying. Recommended:
  the run script removes the cache when Nextflow ends, as the images
  are what is kept; the review's line stays "while it converts them".
  Or keep it and count it in Sandhill's Files with Remove.
- **Files named `_1` and `_2` by replicate.** Sandhill reads `_1` and
  `_2` at a name's end as the two ends of paired reads, as SRA names
  them; two replicates named so become one paired-end sample, as
  ENCODE's CTCF did before its files were renamed `rep1` and `rep2`.
  Recommended: when the two "ends" differ in read length or in number of
  reads, say so in Your reads and offer to read them as two samples. Or
  leave it as it is.
- **BWA's memory line.** The review says BWA needs about 6 GB for the
  human genome; one single-end alignment with nf-core's 12 threads peaked
  at 21.7 GB here, ATAC-seq's paired ones at 7.4 to 7.9 GB. Recommended:
  measure once more on the H3K27me3 run's numbers and say the larger,
  "up to about 22 GB". Or leave it.
- **Wide marks with little signal.** On H3K27me3, MACS3's default
  cut-off for each sample found 18 and 912 wide peaks in GM12878, where
  ENCODE, calling looser on pooled replicates, has 16,450 (Sandhill's
  overlap 4.6%; K562's deeper libraries 64.4%). The pinned release takes
  `macs_pvalue` (ENCODE uses 0.01) in place of its q-value.
  Recommended: for a wide mark, pass `macs_pvalue: 0.01`, said in the
  review, and keep Read quality's warning on peaks under a third of the
  median. Or keep nf-core's default.

### Juanjose's answers on phase 1's results (2026-12-09)

Asked on the phase 1 results page; every recommendation taken:
- (Q1106) Phase 1 counts as passed, with these lines missed and why:
  - CTCF in GM12878: 81.3% of ENCODE's conservative peaks found, under
    the 90% line. The misses are ENCODE's weakest peaks (34% of its
    weakest quarter found, all but 11 of its strongest half). GM12878's
    libraries are the shallower after nf-core's filters (5.6 and 13.6
    million usable reads), and ENCODE's peaks come from both replicates
    pooled at a looser threshold than MACS3's default for each sample.
  - H3K27me3 in GM12878: 4.6% of ENCODE's replicated peaks, under the
    half line. Both libraries show almost no enrichment (NSC 1.01 and
    1.02; ENCODE's own 1.02 and 1.03), and MACS3's default cut-off found
    18 and 912 wide peaks. Once the looser cut-off (Q1110) is built,
    GM12878's H3K27me3 is run again with it alone, and how much it
    recovers is recorded here.
  - RSC on ENCODE's side of 0.8: every sample but K562's third H3K27me3
    replicate, 0.99 here and 0.71 at ENCODE. Sandhill's is measured on
    all its 67 million usable reads, ENCODE's on a 15-million subsample;
    both sit close to the line.
- (Q1107) nf-core's deepTools profile figures are skipped
  (`skip_plot_profile: true`); the fingerprint stays.
- (Q1108) Apptainer's leftover layers are cleared after each run.
- (Q1109) When two files named `_1` and `_2` have "ends" that differ in
  read length or in number of reads, Sandhill says so and offers to read
  them as two samples.
- (Q1110) A wide mark uses ENCODE's looser cut-off, `macs_pvalue: 0.01`,
  said in the review.
- (Q1111) The review's BWA memory line says "up to about 22 GB".
- (Q1112) Phase 2 starts now.

### GM12878's H3K27me3 again, at the looser cut-off (2026-12-09)

Run by Sandhill's own background program on the lab server with the
build of Q1107 to Q1111 (`macs_pvalue: 0.01`, no deepTools profiles), the
same four ENCODE files as phase 1, in one fresh test folder; 41 minutes.

| | Phase 1, MACS3's default | Now, p below 0.01 |
|---|---:|---:|
| Wide peaks, rep1 and rep2 | 18 and 912 | 434,262 and 303,227 |
| Merged peaks | | 631,376, covering 309 million bases (10% of the genome) |
| ENCODE's 16,450 replicated peaks overlapped | 4.6% | 99.8% (99.3% of their bases) |
| Sandhill's merged peaks that ENCODE's overlap | | 2.1% |
| Reads in peaks | | 33.8% and 32.4% |

The line (half of ENCODE's peaks) is now met, but by calling a tenth of
the genome: at p 0.01 these weakly enriched libraries (NSC 1.01 and
1.02) give hundreds of thousands of small peaks, and ENCODE's replicated
set is a small, strict part of them. Read quality said as before: fewer
than 20 million usable reads (8.3 and 6.0 million), alignment under 80%
for three of the four files, and the inputs' low RSC as input DNA should
be. See the question below.

Measured on the same run, for that question: nf-core's merged peaks
kept only where both replicates found one (its `min_reps_consensus: 2`,
ENCODE's idea of replicated peaks) are 90,003 peaks over 89 million
bases (3% of the genome); they still overlap 93.1% of ENCODE's peaks
(95.1% of their bases), and 13.4% of them are in ENCODE's list, against
2.1% for all 631,376.

Apptainer's leftover layers (Q1108) on the server: GM12878's run ended
while LNCaP's was still converting and running, said "Another run is
using Apptainer's cache beside the images; it clears it", and left the
8.3 GB in place for it.

## Phase 2 (2026-12-09)

Built on the answers above (Q1112), as the ATAC-seq Guide and the
approved drawings (`signal`, and the rail's words in `reads-ctcf`) show:

- **The steps after Read quality** are Bulk ATAC-seq's on ChIP-seq's
  hand-over: Your samples (the controls left out, they have no counts),
  Quality check, Nearby genes, Find changed regions, Motifs, Pathways and
  the Report with its slides and scripts. Read quality's footer has
  Continue; the faint "comes later" rows are gone.
- **The words** live in one table for each kind (`RegionWords`, read by
  the app, the daemon and R): peaks, gained and lost, usable reads and
  merged peaks for ChIP-seq; ATAC-seq keeps open regions, opened and
  closed, word for word. The requests carry `chip` only for ChIP-seq, so
  ATAC-seq's requests and figures stay as they were.
- **Motifs** only for a transcription factor: changing what the antibody
  is against in Your reads now reshapes the steps (before, a stale Motifs
  step stayed and the record could no longer be saved).
- **A wide mark's Nearby genes** also lists the genes each peak covers in
  whole or in part, with a tile and a line saying how many.
- **Find changed regions** says gained and lost in its tiles, figures and
  the Most changed regions table, with DESeq2 on each sample's usable
  reads (DiffBind's default) and no spike-in.
- **The Signal** lists the changed peaks with All, Gained and Lost, the
  footer "R1881 against Vehicle · N gained · N lost" as drawn. Its figures
  (Save as Figure and the step's own) keep the controls out of each
  group's mean, draw them grey under their group, and fit the scale to
  the samples, as the tab does.
- **The report's methods** for ChIP-seq: the method, nf-core/chipseq and
  its commit, sharp or wide peaks (the p-value cut-off of 0.01 for a wide
  mark), each sample's control, the problem-region list, own size with no
  spike-in, and Read quality's numbers for the samples; its citations add
  phantompeakqualtools and deepTools.

### How phase 2's lines on LNCaP are measured (written before the run ended)

All from Sandhill's own outputs, on GSE262744's vehicle and 10 nM R1881
androgen receptor ChIP-seq (two samples and two input DNA each, the
inputs' files named `_input_`, the samples' `_AR_`):
- **Gained and lost:** the Signal's counts (`signal_changed`), which are
  Find changed regions' table at its cut-offs: adjusted p below 0.05 and
  log2 fold change above 1, more than 2-fold (`QuickCutoffs`' default).
- **KLK3, TMPRSS2 and FKBP5:** the gained peaks' `nearest_gene` in that
  table.
- **The motif:** the most gained bin's first motif in Motifs' facts
  (`opened`, its most significant first), and the first five rows of
  Motifs against the genome (`genome.rows`); JASPAR's AR, or the near
  identical NR3C1 (GR), NR3C2 or PGR (PR), or a row named for them.
- **The Signal:** the 200 most gained peaks as the Signal lists them
  (Gained, biggest change first); for each, every track's mean over the
  peak (`signal_read`, one column); R1881 and Vehicle are each the mean
  of their two samples, as the tab draws a group, and R1881's input the
  mean of its two inputs. A peak counts when R1881 is above both.

### The check on LNCaP's androgen receptor (2026-12-09)

GSE262744's vehicle and 10 nM R1881 androgen receptor ChIP-seq, two
samples and two input DNA each, paired-end 2×38 (16 FASTQ files, 25.3
GB), run by Sandhill's own background program on the lab server in one
fresh test folder, then the Guide's steps in a test copy of the app, as
a person would (Vehicle set as the reference with Levels…).

| Line written before the run | Result | |
|---|---|---|
| More gained than lost with R1881, at least 10,000 gained (adjusted p below 0.05, more than 2-fold) | 77,388 gained, 363 lost, of 90,061 merged peaks (the paper, with DiffBind: 52,249 up and 1,537 down) | met |
| Gained peaks nearest KLK3, TMPRSS2 and FKBP5 | 2, 9 and 5 gained peaks nearest them (largest 15-, 9- and 103-fold) | met |
| An AR motif first in the most gained bin, and among the first 5 against the genome | Most gained bin: AR, NR3C2, NR3C1; against the genome, row 1 "NR3C2, AR, NR3C1 and 1 alike" (22.7 times the genome), then FOX (28 factors), FOXD2, NFI and HOX, as the paper's AREs, FOXA1 and HOXB13 | met |
| In the Signal, at the 200 most gained peaks, R1881 above Vehicle and above its input DNA in at least 95% | 200 of 200 | met |

Recorded, no line:
- 37,925 of the 77,388 gained peaks (49.0%) overlap one of the 55,400
  regions the ATAC-seq of the same cells found opened with R1881.
- Vehicle's Read quality shows little receptor on the DNA without its
  hormone: 2,725 and 2,079 peaks (a third of the study's median, said as
  a warning), 3.4% and 3.3% of reads in peaks, NSC 1.02 and 1.03; R1881's
  88,239 and 51,435 peaks, 26.2% and 13.6% in peaks.
- Read quality called all four inputs' RSC unusual (7.7 to 11.9), each
  in its own line; their NSC is 1.02 to 1.03, as input DNA should be.
- Pathways found 4 terms for genes near lost peaks and none for gained:
  77,388 gained peaks touch most genes, so the genes near them are
  nearly the background.
- Nothing ATAC-seq says was left in the report, the slides, the methods
  or the step texts (searched for open regions, opened, closed,
  accessibility, usable fragments and consensus regions); two leftovers
  the screens showed (Pathways' tables named Opened and Closed terms, the
  Signal's list counting regions) were fixed.

Time and room:
- The pipeline took 11 h 22 min; the review estimated 7 h 23 min. The
  server wasn't LNCaP's alone: GM12878's run shared its first 25 minutes,
  and another session's test job (a salmon index) ran during its last
  steps, so the time is somewhat longer than LNCaP alone would take. BWA
  ran one sample at a time, 32 to 48 minutes each (about 5 hours), and
  the orphan-read filter, the cross-correlation and the tracks about 5
  more; deepTools' profiles, now left out, took none.
- The test folder held 461 GB when the run ended (both analyses, the
  reads, the copied reference, index and images); it wasn't sampled during
  the run, and Nextflow's work folder only grows, so the end is close to
  its largest. The R steps took minutes each, Nearby genes' gene table
  under 4 minutes the first time.

### Questions from phase 2's checks (unnumbered until asked)

- **Wide marks at p 0.01 keep only peaks found in two replicates?**
  At the looser cut-off GM12878's H3K27me3 merged into 631,376 peaks over
  a tenth of the genome. nf-core's `min_reps_consensus: 2` (replicates of
  one group that must share a peak; **read**, nf-core's parameters) keeps
  90,003 of them, still 93.1% of ENCODE's peaks, with six times the share
  in ENCODE's list. Recommended: yes, for wide marks whose groups have two
  or more replicates, said in the review. Or keep every peak.
- **Find changed regions' advice for a factor the treatment brings to
  the DNA.** "Most peaks should sit on the zero line" is ATAC-seq's
  advice; with androgen the receptor binds tens of thousands of new
  places, and the lifted cloud is the result, not a fault of the
  normalising. Recommended: ChIP-seq's What to look at says so, and that
  Reads in regions would hide it. Or keep the advice as it is.
- **The time estimate.** LNCaP took 11 h 22 min against 7 h 23 min, on a
  server it shared for part of the run. Recommended: scale ChIP-seq's
  estimate by the measured steps of both runs (BWA one sample at a time,
  the orphan filter, the cross-correlation), counting the sharing. Or
  leave it as an estimate.
- **Unusual input RSC said once.** All four LNCaP inputs had RSC 7.7 to
  11.9 and each got its own line; the samples' RSC was 2.9 to 6.1. These
  are paired-end 2×38 libraries, and nf-core measures the cross-correlation
  on the filtered alignments with both mates; whether ENCODE's own lines
  assume read 1 only for paired-end libraries wasn't confirmed, so
  paired-end RSC may sit off ENCODE's scale. Recommended: one line naming
  the controls, saying that for paired-end reads RSC is a rough guide.
  Or one line each, as now.
- **Which group is the reference.** Your reads put the groups in name
  order, so R1881 came first and Find changed regions would have
  compared Vehicle with R1881, "gained" meaning more without hormone; the
  check set Vehicle first with Levels…. Recommended: guess the reference
  from its name (Vehicle, Control, DMSO, EtOH, untreated, mock, WT, or a
  time course's 0 h) and say the guess in Your samples. Or keep name
  order.
- **Files named `_1` and `_2` (Q1109) in the other Guides.** Built in
  ChIP-seq's Your reads only, while the reads finder is shared.
  Recommended: Bulk RNA-seq's and ATAC-seq's Your reads say it too. Or
  only ChIP-seq.

### Juanjose's answers on phase 2's checks (2026-12-09)

Every recommendation taken:
- (Q1167) A wide mark keeps only peaks found in two replicates of a
  group (`min_reps_consensus: 2`).
- (Q1168) Find changed regions' advice for ChIP-seq says that a whole
  cloud of peaks gaining can be the result itself, as with androgen.
- (Q1169) ChIP-seq's time estimate is recalculated from the measured
  runs.
- (Q1170) One note names all the inputs with an unusual RSC, saying RSC
  is only a rough guide for paired-end reads.
- (Q1171) The reference group is guessed from names like Vehicle,
  Control, DMSO or Mock; the person can still change it.
- (Q1172) The `_1`/`_2` warning comes to Bulk RNA-seq's and Bulk
  ATAC-seq's Your reads too.

Also asked: the Quality check's chart says usable fragments for
paired-end reads, as Read quality and the methods do.
Built after these answers: Find changed regions' normalising line also
says usable fragments for paired-end ChIP-seq (2026-12-09).

## Phase 3's changed screens (2026-12-09)

Drawn before building, as section 14 asks, in
[`ui/chip-cut/phase3-drawings.html`](ui/chip-cut/phase3-drawings.html)
(`build_phase3.py` makes it and the `p3-*.png` pictures, light and dark),
and asked on [`ui/chip-cut/phase3-page.html`](ui/chip-cut/phase3-page.html)
as Q1187–Q1189. Only what differs from ChIP-seq as built is drawn; the
method page and Sandhill's Files rows are given in words. The made-up
data is shaped like phase 3's checks: the CUT&Tag tutorial's K562
H3K4me3 and H3K27me3 with two IgG (2×25), and the Henikoff lab's K562
CUT&RUN of CTCF with three IgG, once without its IgG and once with *E.
coli* DNA named. The steps after Read quality are faint, as in phase 1.

The drawings: `reads-cuttag` (two marks and their IgG, H3K4me3 chosen,
Spike-in on None, one group said), `reads-noigg` (nf-core's 5% rule
said), `reads-single` (refused in nf-core's words), `review` (the pin
and its 21 images, the Bowtie2 index built by the first run, the
suspect list, chrM, own size, SEACR's halved IgG said), `review-spike`
(the *E. coli* genome fetched once, with Show the Files), `running`
(Sandhill's count as a row after nf-core), `failures` (SEACR stopped by
an empty sample, issue 303; Sandhill's count failing, with Count
Again), `done`, `quality-cuttag`, `quality-cutrun` (one sample under
1,000 spike-in reads, with Find the Peaks Again by Sample Size), and
`signal-own` and `signal-half` for Q1188.

The questions, each with the recommendation drawn:
- **Q1187:** Read quality's marks for CUT&RUN and CUT&Tag as section 9
  lists them, with one more column, chrM, shown without a mark; or the
  numbers and figures with no marks.
- **Q1188:** when samples are scaled by their own size, nf-core halves
  each IgG (`igg_scale_factor: 0.5`) before SEACR compares and in its
  tracks. A: keep it for the peaks, and draw the IgG at its own size in
  the Signal with a line saying SEACR compared half; B: draw the IgG as
  nf-core made it, at half, saying so under its name; C:
  `igg_scale_factor: 1`, so SEACR and the Signal both use the IgG's own
  size (stricter, fewer peaks, unlike nf-core's default).
- **Q1189:** build phase 3 as drawn.

Read in the pinned nf-core/cutandrun (`4dbdddb2`) and elsewhere while
drawing:
- **Each sample can keep its own control.** The sheet's `control` names
  a control group; a sample gets that group's replicate of the same
  number when the two groups have as many replicates, else its first
  (`processSamplesheet`). So Sandhill writes each control as a group of
  its own with one replicate, and every sample gets the control Your
  reads names, as in ChIP-seq. No question.
- **Without a control, `use_control: false` must be written:** its
  default is true, and a sheet naming no control group then stops the
  run.
- **The IgG is halved only in the read-count modes.** `prepare_peakcalling.nf`
  scales controls by `igg_scale_factor` when the mode is CPM, RPKM or
  BPM; with `Spikein` every library is scaled by its own spike-in reads,
  the IgG too. SEACR runs with `seacr_norm: non`, `stringent` and a 0.05
  threshold by default, so it compares the bedGraphs as they are.
- **The 30-base line (Q1007) is BWA's, and today it applies to every
  method** (`chip_samples.rs` unticks any sample under 30 bases). Both
  phase 3 studies are 2×25, which Bowtie2 places (phase 0 ran them), so
  phase 3 limits it to ChIP-seq. Single-end files in a CUT&RUN or
  CUT&Tag study are unticked with nf-core's sentence the same way; a
  study with none paired is refused.
- **chrM's reads don't stay.** Section 4 says mitochondrial reads are
  kept; phase 0 found the suspect list removes them all. The review says
  so, and Read quality counts them from the alignment before the filter.
- ***E. coli* K-12 MG1655** is NCBI's RefSeq GCF_000005845.2 (ASM584v2,
  NC_000913.3, 4,641,652 bases, its FASTA 1.3 MB; **read**, NCBI's
  assembly report and folder, 2026-12-09). nf-core's own default,
  `K12-MG1655`, is an iGenomes copy; Sandhill fetches NCBI's with a
  checksum it ships, and passes `spikein_fasta` and `spikein_bowtie2`
  together (issue 313).
- **The parameters Sandhill writes** are the pin's own names (`fasta`,
  `gtf`, `blacklist`, `bowtie2`, `mito_name`, `spikein_fasta`,
  `spikein_bowtie2`, `dump_scale_factors`; **read**, its schema).

### Juanjose's answers on the phase 3 screens (2026-12-09)

Asked on `ui/chip-cut/phase3-page.html`; every recommendation, and the
screens approved as drawn:
- (Q1187) Read quality's marks for CUT&RUN and CUT&Tag are used as
  section 9 lists them, with chrM shown without a mark.
- (Q1188) nf-core's halving of the IgG stays for finding the peaks; the
  Signal draws the IgG at its own size and says that SEACR compared
  half of it.
- (Q1189) Build phase 3 as drawn.

He made no remark on the choices made while drawing, so they stand:
each IgG written as a group of its own; single-end files in a CUT&RUN or
CUT&Tag study unticked with nf-core's sentence; *E. coli* from NCBI's
RefSeq with a checksum Sandhill ships; `use_control: false` without an
IgG. The 30-base line is limited to ChIP-seq.

## Phase 3 (2026-12-09)

Built: nf-core/cutandrun's record, pinned at `4dbdddb2`; CUT&RUN and
CUT&Tag open on the method page; Your reads with IgG, the Spike-in row,
paired-end only and 25-base reads kept; the Bowtie2 index kept as
`bowtie2-2.4.4`; the CUT&RUN suspect list shipped and cut to the genome;
the *E. coli* genome fetched from NCBI when named; SEACR's hand-over and
Sandhill's count; Read quality for both methods (Q1187); the IgG drawn at
its own size (Q1188).

Two things read in the pinned code while building changed the drawn
words a little:
- **nf-core builds the *E. coli* index in each run.** Given both its
  genome and its index, as section 4 planned, nf-core saves a built
  spike-in index into the same folder as the genome's (`00_genome/index/bowtie2`),
  so one can overwrite the other. Issue 313 (another genome's index taken
  for the spike-in's) doesn't apply with `igenomes_ignore: true`, which
  Sandhill always sets. So Sandhill passes the genome only, and its
  settings file stops nf-core saving the spike-in index; the review says
  the small index is made in each run, in under a minute.
- **Count Again continues the run.** Sandhill's count runs once
  nf-core has ended; Count Again continues the run with nf-core's finished
  steps reused, then counts again, rather than counting alone.
- **featureCounts counts pairs as fragments with `--countReadPairs`.**
  In subread 2.1.1, `-p` alone counts reads; nf-core/chipseq's settings
  were written for 2.0.1, where `-p` counted fragments.

### How phase 3's lines are measured (written before the runs end)

The data: the CUT&Tag tutorial's six K562 libraries from ENA, checked
against ENA's MD5 (H3K27me3 SRR12246717 and SRR11074240, H3K4me3
SRR11074254 and SRR11074258, IgG SRR11923224 and SRR8754611; 1.58 to 2.98
million read pairs); and the Henikoff lab's K562 CUT&RUN of CTCF
(4DNESMSEE62M) and its IgG (4DNESMJCIHO8) from 4DN's open-data copies,
three replicates of each in three lanes, 2×25, each file checked against
4DN's MD5. One analysis each for H3K4me3 and H3K27me3 (the first run
builds the Bowtie2 index), one for CTCF without a spike-in and one with
*E. coli* DNA named. Nothing is tuned to pass.

- **Both tutorial analyses finish, with nothing fetched for *E. coli*.**
  Read from each run's state and its reference folder.
  *Changed on 2026-12-09, before the runs ended:* the *E. coli* analysis
  was started beside them, so the shared reference folder holds its
  genome; the evidence is each tutorial run's own `params.yaml` (no
  `spikein_fasta`) and Nextflow log (no spike-in step).
- **Alignment above 80%, and H3K27me3's first replicate within 3 points of
  the tutorial's 95.81%.** Read quality's Aligned, which is Bowtie2's own
  overall alignment rate from its log.
- **The fragment sizes show one and two nucleosomes for both marks.** Read
  quality's check on nf-core's fragment lengths (hills between 140 and 250
  bases and between 280 and 450).
- **Sandhill's count against a second count, every sample within 1%.**
  The second count, with Python on the server: each fragment in nf-core's
  `<id>.frags.cut.bed` that overlaps a merged peak with at least a fifth
  of its length is counted once, against featureCounts' Assigned for the
  same sample.
  *Changed on 2026-12-09, before any count existed:* featureCounts'
  manual measures the fifth on the two reads' own aligned bases (`-p`
  counts the overlapping bases from both reads), not on the fragment's
  span, so the wording above checked a different rule (a fragment whose
  middle covers a peak and whose 25-base ends don't). The second count
  instead reads each sample's duplicate-marked alignments through
  samtools (nf-core's own image, already fetched) and counts a pair once
  when at least a fifth of its two reads' aligned bases fall in one merged
  peak; secondary and supplementary alignments are skipped, duplicates
  kept, a pair with one mate unmapped counted on its one read. The same
  1% holds. ENCODE's peaks are merged before the overlap search (they can
  overlap each other).
- **H3K4me3: at least 60% of Sandhill's merged peaks overlap ENCODE's K562
  H3K4me3 peaks (ENCFF885FQN), and under 10% its H3K27me3 peaks
  (ENCFF323WOT).** A merged peak overlapping any ENCODE peak by one base
  counts; how many of ENCODE's peaks Sandhill found is recorded.
- **With *E. coli* DNA named: the run finishes, each sample's spike-in
  reads equal Bowtie2's own count, and a sample with none is warned about,
  not scaled by 1.** Bowtie2's count is the concordant pairs in the
  spike-in log; whether these libraries carry *E. coli* DNA is recorded
  either way (section 14 says phase 3 finds out).
- **CUT&RUN of CTCF: the run finishes for the three samples and three
  IgG; more than half of each sample's fragments are under 120 bases; at
  least 70% of the merged peaks overlap ENCODE's K562 CTCF peaks
  (ENCFF769AUF).** CTCF's motif first in Motifs against the genome is
  phase 4's Guide and is recorded then.

### The checks on the lab server (2026-12-09 and 10)

Four analyses ran on the lab server in one test folder with Sandhill's
own home, the test program built from this branch: the CUT&Tag tutorial's
H3K4me3 (which built the Bowtie2 index) and H3K27me3, and the Henikoff
lab's CTCF CUT&RUN without a spike-in and with *E. coli* DNA named. They
overlapped one another, and other people's work, so the server ran at a
load of 20 to 60 on its 32 cores: the times below are slower than one run
alone would be.

**The CUT&Tag tutorial (K562, two replicates each, with two IgG).** Every
line passed.

| Line | Measured | Result |
|---|---|---|
| Both finish, nothing fetched for *E. coli* | H3K4me3 in 2 h 38 min, the Bowtie2 index included; H3K27me3 in 2 h 23 min, the index reused. Neither `params.yaml` has `spikein_fasta`; no spike-in step ran | Passed |
| Alignment above 80%; H3K27me3 rep 1 within 3 points of 95.81% | Bowtie2's overall rate: H3K27me3 97.07% and 98.17%, H3K4me3 95.80% and 95.07%, IgG 84.54% and 92.58%; H3K27me3 rep 1 1.3 points above | Passed |
| One- and two-nucleosome hills for both marks | Read quality's check passed for all four samples; the figure shows Tn5's 10-base ripple | Passed |
| Sandhill's count against a second count, within 1% | featureCounts' Assigned and the second count: H3K4me3 1,261,150 and 1,261,150, 1,114,953 and 1,114,953; H3K27me3 843,509 and 843,509, 380,807 and 380,806 | Passed |
| H3K4me3: at least 60% in ENCODE's H3K4me3, under 10% in its H3K27me3 | 7,761 of 7,769 merged peaks (99.9%) overlap ENCFF885FQN, which has 21,146 peaks, 9,146 of them touched (43.3%); 57 (0.7%) overlap ENCFF323WOT | Passed |

Read quality, as the Guide shows it: H3K4me3 1.37 and 1.52 million usable
fragments, 92% and 73% in peaks, 5,431 and 7,757 peaks; H3K27me3 2.48 and
2.24 million, 34% and 17% in peaks, 5,713 and 1,779 peaks (a note: more
than 3-fold apart, and 17% under the 20% expected of a histone mark).
The IgG have 0.19 and 0.98 million usable fragments, 86% and 34%
duplicates, 11% on chrM; the samples 0.04% to 0.4%. No warnings; the
notes say the samples are under the 3 million the method's authors find
enough for most marks.

**The Henikoff lab's CTCF CUT&RUN (K562, three replicates in three lanes
each, with three IgG, 2×25), without a spike-in.** One line failed.

| Line | Measured | Result |
|---|---|---|
| The run finishes for three samples and three IgG | Finished in 4 h 10 min, the kept Bowtie2 index reused; each replicate's three lanes joined | Passed |
| Alignment above 80% | 96.2%, 87.8% and 85.4%; IgG 92.0%, 86.4% and 85.2% | Passed |
| More than half of each sample's fragments under 120 bases | 23%, 13% and 17%: most fragments are one nucleosome long | **Failed** |
| Sandhill's count against a second count, within 1% | 2,579,223, 851,621 and 675,436, equal in both | Passed |
| At least 70% of the merged peaks in ENCODE's K562 CTCF peaks | 9,058 of 9,453 (95.8%) overlap ENCFF769AUF; 12,991 of its 51,759 peaks touched (25.1%) | Passed |

The failed line was a guess written before the run: these libraries
carry mostly nucleosome-sized fragments, as CUT&RUN digested longer
often does, and the Henikoff lab's own analyses keep the fragments up to
120 bases apart for a factor. The peaks are CTCF's all the same (95.8% in
ENCODE's). Read quality says it as a note for each sample (the share
under 120, "most are longer"), with no warning; whether Sandhill should
offer the short fragments alone for a factor is a question below.
Read quality otherwise: 7.49, 5.59 and 5.48 million usable fragments;
duplicates 23%, 51% and 50% (notes: over the kits' makers' 20%); 34%, 15%
and 12% of fragments in peaks; 9,094, 4,718 and 3,451 peaks; chrM 3.7% to
8.1%.

**The same CTCF CUT&RUN with *E. coli* DNA named.** The line passed;
these libraries carry almost no *E. coli* DNA.

| Line | Measured | Result |
|---|---|---|
| The run finishes | In 4 h 7 min, *E. coli* K-12's genome fetched and checked, nf-core building its small index | Passed |
| Each sample's spike-in reads equal Bowtie2's own count | Read quality 172, 592 and 996, the IgG 3,329, 860 and 1,011; the concordant pairs in each spike-in log are the same | Passed |
| A sample with none is warned about, not scaled by 1 | The four libraries under 1,000 have Read quality's warning, with Find the Peaks Again by Sample Size under it; nf-core scaled each by 10,000 divided by its count (the first sample by 58) | Passed |

So section 14's question has its answer for these libraries: 0.002% to
0.035% of their pairs are *E. coli*'s, too few to scale by. Scaled by
them, the samples' peaks differ more than 3-fold (25,350, 10,187 and
5,486, against 9,094, 4,718 and 3,451 by their own size), which is what
the warning is for.

**Measured on the way.** The human Bowtie2 index took 10 min 17 s on 16
cores, 4.19 GB, at most 6.3 GB of memory to build and 3.6 GB to align:
the review now says about a quarter of an hour and 6 GB, not the first
guess of 1 to 3 hours and BWA's 22 GB. SEACR took 14 to 21 s per sample;
nf-core's deepTools heat maps took about 25 minutes per sample and about an
hour for all samples together, and held SEACR back while they had the
run's cores (a question below).

**What the runs found, fixed the same day.** Read quality served
ChIP-seq's checks (ENCODE's 10 and 20 million) for CUT&RUN and CUT&Tag;
the run page said nf-core/chipseq, BWA and MACS3 once Sandhill was opened
again during a run; the review said BWA where Bowtie2 runs; Your reads
warned that 25-base reads are too short for BWA, and that a wide mark
needs ENCODE's 45 million; a done sample went back to measuring quality
while nf-core drew its heat maps (4 of 4 done became 3 of 4); the done
page named ChIP-seq's folder for the tracks; the Signal said "per million
reads"; Read quality cut the bar names, so both H3K27me3 replicates read
`K562_K27me3_rep`. The drawn "Genome copy" row is left out: nf-core/
cutandrun saves no copy of the genome's sequence in `00_genome`, only its
index (which Sandhill keeps among its references), the annotation and
small files.

### Questions from phase 3's checks (unnumbered until asked)

1. **nf-core/cutandrun's heat maps.** Its deepTools heat maps (each
   sample's around genes and peaks, then all samples around every gene)
   took about 25 minutes per sample and an hour for all, on a busy server,
   and held SEACR back while they had the run's cores; Sandhill shows none
   of them (MultiQC has them). ChIP-seq turned its profile figures off
   (Q1107). Recommendation: turn them off for CUT&RUN and CUT&Tag too
   (`skip_heatmaps: true`), saying so in the review, as an hour or more
   saved on every run. Or keep nf-core's defaults, as drawn.
2. **A factor's short fragments.** The Henikoff lab's CTCF libraries have
   13% to 23% of their fragments under 120 bases, and their peaks are
   CTCF's all the same (95.8% in ENCODE's). Read quality says it as a
   note. Recommendation: keep the note, and say in it that CUT&RUN often
   carries nucleosome-sized fragments around a factor, so the peaks are
   what to judge; no size selection in this phase. Or offer finding a
   factor's peaks from the fragments under 120 bases alone (nf-core has
   no setting for it; Sandhill would filter before SEACR).
3. **A spike-in with almost no reads.** These CUT&RUN libraries carry
   172 to 996 *E. coli* pairs, so Read quality warns and offers Find the
   Peaks Again by Sample Size. Recommendation: keep it as built. Or, with
   every sample under 1,000, also say before the run (in the review) that
   a library's *E. coli* share is only known afterwards.

### Juanjose's answers on phase 3's checks (2026-12-10)

Every recommendation.

- (Q1205) nf-core/cutandrun's heat maps are turned off
  (`skip_heatmaps: true`); the review says "with nf-core's defaults,
  without its heat maps".
- (Q1206) A factor's short-fragment share is a note only, one for the
  samples under half, ending "CUT&RUN often carries nucleosome-sized
  fragments around a factor, so the peaks are what to judge" (CUT&Tag
  says its own name).
- (Q1207) The thin spike-in's warning and Find the Peaks Again by Sample
  Size stay as built.

Also asked: Sandhill's Files names each pipeline and version its folders
hold; the run page's study row for Sandhill's count is no longer cut off;
CUT&RUN's and CUT&Tag's sizes and times are recalculated from the
measured runs, the heat maps off, and no longer called first estimates.

**Sizes and times recalculated from the measured runs (2026-12-10).**
The work folders measured 21.0 GB for the CUT&Tag tutorial's 0.41 GB of
reads, 58.3 GB for CTCF's 3.29 GB, and 62.3 GB with *E. coli* named:
about 13 times the reads and 16 GB more, the genome unpacked and prepared
in every run. The review now allows 14 times and 17 GB, and for the
results twice the reads and 1 GB (the alignments were 0.66 to 1.02 times
the reads). With the heat maps off, the runs would have taken about 35 to
55 minutes (H3K27me3, its peaks merged by 45 minutes) and one to three
hours (CTCF, three hours of its 4 h 10 min being heat maps), with up to
four runs sharing the server. The estimate is 40 minutes plus 1,700
seconds for each GB of reads on 14 cores, plus the Bowtie2 index once: 50
minutes and 2 hours for those runs on 16 cores. The review says the sizes
and times are measured, the server line (8 cores, 32 GB) still a first
estimate.

## Phase 4 (2026-12-10)

Started on Juanjose's word (Q1216). The steps after the peaks run on
nf-core/cutandrun's hand-over through ChIP-seq's phase 2, which needs the
same three files; what differs for CUT&RUN and CUT&Tag:

- **Built without a new screen.** The report's texts for Your samples,
  Quality check, Find changed regions and Read quality say fragments,
  IgG or none, Bowtie2 and SEACR, and what own size can hide (Q976), not
  ChIP-seq's ENCODE standards; the methods paragraph names
  nf-core/cutandrun and its commit, Bowtie2, the CUT&RUN suspect list,
  SEACR against each IgG or its strongest 5%, the scaling, Sandhill's
  count and Read quality's numbers; the Signal lists gained and lost
  peaks as for ChIP-seq, keeps the IgG's line in every state, and says
  "Signal scaled by the *E. coli* spike-in" (section 11).
- **Asked first: the one new screen,** Find changed regions' Normalise by
  with *E. coli* DNA named, and where it says what own size can hide.
  Page `docs/design/ui/chip-cut/phase4-page.html`.

### Questions on phase 4's screens (asked 2026-12-10)

1. **(Q1218) With *E. coli* DNA named, Find changed regions' Normalise
   by.**
   - **A (recommended): E. coli spike-in by default, beside Usable
     fragments and Reads in regions,** with a line saying why and what to
     do when Read quality warned of too few.
   - B: the spike-in only, no choice; Find the Peaks Again by Sample Size
     is the way to own size.
   - C: own size by default, the spike-in as a third choice.
2. **(Q1219) Without a spike-in, where Find changed regions says that
   own size can hide a change across the whole genome.**
   - **A (recommended): a line under Normalise by,** for CUT&RUN and
     CUT&Tag only.
   - B: in the report only (built).
   - C: in What to look at, once the step has run.

### How phase 4's lines on LNCaP's androgen receptor are measured (written before the run)

The data: GEO's GSE283232 (Nucleic Acids Research, 2026), AR CUT&RUN of
LNCaP cells after 30 minutes of 10 nM DHT (GSM8753297 to GSM8753299, runs
SRR32099148, SRR32099147, SRR32099146) and after 30 minutes of ethanol
(GSM8753333 to GSM8753335, SRR32099112, SRR32099111, SRR32099110),
three replicates each, 2×151, 17.1 to 20.6 million read pairs, from
ENA's copies checked against ENA's MD5. The series has no IgG (searched
GEO and the literature for an LNCaP AR CUT&RUN with both arms and IgG;
none found), so SEACR keeps each sample's strongest 5%, the route phase
3 couldn't reach. Groups are DHT and EtOH from the file names; "EtOH" is
not one of the names Sandhill reads as a control (Q1171), so DHT is the
first group, as the lines say. Nothing is tuned to pass.

- **The run finishes for the six samples, with no IgG.** Read from the
  run's state.
- **More regions are lost than gained without hormone (DHT is the first
  group), and at least 2,000 change.** Find changed regions' own
  numbers: an adjusted p below 0.05 and more than 2-fold, its defaults.
- **Among the regions lost are ones nearest KLK3, TMPRSS2 and FKBP5.**
  Find changed regions' table, by Nearby genes' nearest gene.
- **An androgen receptor motif (JASPAR's AR, NR3C1, NR3C2 or PGR) is
  among the first 5 in the bin that loses most.** Motifs' table for that
  bin, by adjusted p-value.
- **In the Signal, at the 200 most changed regions, the group the table
  says is higher is higher.** The tracks' means over each region, read
  from the bigWig files on the server, in at least 95% of the 200. The
  plan's "and higher than its IgG" can't be measured: there is no IgG.
- **The report renders**, its methods saying CUT&RUN, nf-core/cutandrun,
  SEACR without IgG, own size and Read quality's numbers.
- Recorded, no line: phase 2's ChIP-seq results were deleted at its end,
  so the overlap with its gained regions isn't measured.

### What the run on LNCaP's androgen receptor gave (2026-12-10)

Run on the lab server in 2 h 41 min (the Bowtie2 index built first);
Read quality: 13.7 to 16.8 million usable fragments, 96 to 98% aligned,
13 to 17% duplicates, 41% to 55% of fragments under 120 bases, 193,688
to 215,732 peaks each, 44% to 49% of fragments in peaks; 449,615 merged
peaks, 31% at promoters. Each line as written:

- **The run finishes for the six samples, with no IgG: passed.**
- **More lost than gained, at least 2,000 changed: failed.** No region
  passes; none reaches even an adjusted p of 0.1 (the smallest is 0.99998).
  The p-values sit below chance: 29 regions under 0.001 where about 450
  are expected.
- **KLK3, TMPRSS2 and FKBP5 among the lost; the AR motif in the top 5;
  the Signal at the 200 most changed: not measured.** There are no
  changed regions to measure them on, and Find changed regions stays
  unfinished (below), so Motifs and Pathways can't run.
- **The report renders: passed.** Report can be written without the
  later steps; its page, document and slides were made from the steps
  done, and its methods say CUT&RUN, nf-core/cutandrun 3.3.0dev, Bowtie2,
  "SEACR 1.3 kept each sample's strongest 5% of signal as its peaks,
  with no IgG", "compared by their own size (usable fragments)" and Read
  quality's numbers (13.7 to 16.8 million usable fragments, 44.4% to
  48.9% in peaks, 41.3% to 55.3% under 120 bases), with no MACS3, BWA or
  ENCODE's measures. Three slips seen there, fixed: its Read quality
  text spoke of IgG libraries there were none of; the methods said
  duplicates were "removed from the IgG only" with no IgG (now "kept");
  and the Report step's methods card named ChIP-seq's citations
  (nf-core/chipseq, BWA, MACS3, phantompeakqualtools) instead of
  nf-core/cutandrun, Bowtie2, SEACR and the suspect list.

Why: the six libraries carry no androgen receptor signal at the
receptor's best-known sites. nf-core's own tracks are flat background
(0.1 to 0.7 per million) across KLK3, its enhancer, TMPRSS2 and FKBP5
in all six samples, DHT included, and the region counts there match (the
KLK3 enhancer's region: 37, 60, 51 fragments with DHT, 59, 51, 67
without). The authors' own bigWig tracks on GEO (DHT and EtOH,
replicate 1) are just as flat, with the same shape, so it is the data,
not the processing. The samples' labels were checked against ENA's and
GEO's titles. The strongest regions are repeats near centromeres
(chr12:34.3M, KI270438.1), what an IgG looks like. Nothing was tuned.

Found by the run:
- **A Find changed regions with nothing changed can't finish.** When no
  region passes, its heat map and the changed regions' signal are
  skipped, and a skipped figure leaves the step unfinished with a red
  error and no Continue, in every bulk Guide (`run.rs`,
  `incomplete_bulk_step`). Asked as Q1228: finish the step with "0
  changed", the MA plot and volcano drawn and the skipped figures as a
  grey line, drawn first (recommended), or keep it as it is.
- Read quality passed libraries with no factor signal: without IgG,
  SEACR's strongest 5% always finds peaks, and 44% to 49% of fragments
  in peaks over about a quarter of the genome looks good.
- The study used EpiCypher's CUTANA kit, which adds *E. coli* DNA; it
  wasn't named in Your reads, so the spike-in's way (Q1218) ran in tests
  only, not on these reads.
- Asked as Q1227: run a second public set, GSE252993 (LNCaP, 16 hours
  of R1881 or vehicle after hormone starvation, AR CUT&RUN with Input
  controls, two replicates), whose own tracks show AR peaks with R1881
  at KLK3's enhancer, FKBP5 and TMPRSS2 (recommended), or report this
  run as it is. Nothing was installed into the test folder's R library:
  Motifs and Pathways never ran.

### How phase 4's second run, on GSE252993, is measured (written before the run)

Asked as Q1227 after the first set showed no AR signal; Juanjose chose to run it (2026-12-10). The data: GEO's
GSE252993 (the WDR77 study), AR CUT&RUN of LNCaP cells kept 80 hours in
charcoal-stripped serum, then 16 hours of 5 nM R1881 or ethanol, with
the non-targeting siRNA only: vehicle GSM8012129 and GSM8012141 (runs
SRR27496333, SRR27496321), R1881 GSM8012130 and GSM8012142
(SRR27496332, SRR27496320), each with its Input as its control
(SRR27496329, SRR27496317, SRR27496328, SRR27496316), from ENA's copies
checked against ENA's MD5. It was chosen because the authors' own
tracks show AR peaks with R1881 at KLK3's enhancer, FKBP5 and TMPRSS2
and none with vehicle: the antibody has to have worked before the Guide
can be tested. "Vehicle" is a name Sandhill reads as a control, so it
is the first group and R1881 the second. Two replicates a group.
Nothing is tuned to pass.

- **The run finishes for the four samples, each with its Input.**
- **More regions are gained than lost with R1881, and at least 2,000
  change.** Find changed regions' own numbers, its defaults.
- **Among the regions gained are ones nearest KLK3, TMPRSS2 and FKBP5.**
- **An androgen receptor motif (JASPAR's AR, NR3C1, NR3C2 or PGR) is
  among the first 5 in the bin that gains most.**
- **In the Signal, at the 200 most changed regions, the group the table
  says is higher is higher, and higher than its Input,** in at least 95%
  of the 200.
- **The report renders**, its methods saying CUT&RUN, nf-core/cutandrun,
  SEACR against half its Input's signal, own size and Read quality's
  numbers.

### What the second run, on GSE252993, gave (2026-12-10)

Run on the lab server in 2 h 42 min, reusing the first run's Bowtie2
index; each sample paired with its own Input, which Sandhill read as the
sample's IgG. Read quality: 11.2 to 13.7 million usable fragments, 90%
to 94% aligned, 12% to 14% duplicates, 38% to 49% under 120 bases; all
its checks passed. But SEACR found **9 to 33 peaks a sample** (0.1% of
fragments in peaks), 36 merged regions: a hotspot on chr12 (119.7 Mb),
repeats (KI270467.1, KI270438.1) and ZBTB16's promoter among them.

- **The run finishes for the four samples, each with its Input: passed.**
- **At least 2,000 change: failed.** There are only 36 regions to test.
- **The later lines: not measured.** Too few regions for KLK3, TMPRSS2,
  FKBP5, a motif or the Signal's 200.
- **The report: not run again** (the first run's passed).

Why: these Inputs are not IgG. The study used Cell Signaling's CUT&RUN
kit, whose control is an Input of the cells' DNA, and the authors called
peaks with MACS3, not SEACR. SEACR's control mode was made for IgG, a
sparse library with little signal; an Input covers the whole genome as
deeply as the sample, so SEACR's cut, set by the control's signal, rises
until only the strongest few places pass. Sandhill reads any library
named "input" as the CUT&RUN sample's IgG (`chip_samples.rs`,
`CONTROL_WORDS`) and passes it to SEACR. The authors' own tracks show AR
peaks with R1881 at KLK3's enhancer, FKBP5 and TMPRSS2, so the signal is
in the data. Read quality also passed samples with 9 to 33 peaks: its
only peak check compares the samples with each other.

Asked (2026-12-10):
- **Q1229:** with an Input for a control, find the peaks with MACS2
  against the Input (nf-core/cutandrun's other caller) and keep SEACR
  for IgG (recommended), or leave Inputs out of SEACR and take each
  sample's strongest 5%, or keep it as it is; the changed screens drawn
  first.
- **Q1230:** run GSE252993 again now with its Inputs unticked in Your
  reads (Sandhill's no-IgG way, about 2.5 hours; recommended), or wait
  for Q1229's way, or stop the check here.

**Q1229 answered (2026-12-10): A.** With an Input for a control, the
peaks are found with MACS2 against the Input, nf-core/cutandrun's other
caller; with an IgG, SEACR as now; the changed screens drawn first. From
the pinned pipeline (`4dbdddb2`): `peakcaller: macs2` with `use_control`
pairs each sample's alignments with its control's (`MACS2_CALLPEAK_IGG`;
the control's 0.5 scaling halves its track whatever the caller, and only
SEACR's peaks use it), q below 0.01 (`macs2_qvalue`),
narrow peaks unless `macs2_narrow_peak` is false (broad cutoff 0.1),
`macs_gsize` the genome's size; the caller is chosen for the whole
study, not per sample. **Q1230 answered: A**, run and recorded above.

Asked (2026-12-10), drawn in `ui/chip-cut/input-controls-page.html`; a
library named input (or WCE) becomes Input DNA in CUT&RUN and CUT&Tag
too, and Read quality, the Signal, Find changed regions and the methods
say Input DNA where they say IgG now:
- **Q1233:** Your reads with Inputs says in one line that MACS2 finds
  each sample's peaks against its Input DNA, unticking them as now for
  the no-control way (recommended), or adds a choice between the Input
  with MACS2 and without it.
- **Q1234:** IgG and Input DNA in one study: Your reads stops with a
  line asking to make the controls one kind (recommended), or any Input
  makes the whole study MACS2, the IgG too.
- **Q1235:** MACS2's peaks as the ChIP-seq Guide's, narrow for a
  transcription factor and broad for a histone mark (broad cutoff 0.1;
  recommended), or narrow for every antibody, nf-core/cutandrun's
  default.

**Answered (2026-12-10): all three A.**
- (Q1233) With Input controls, Your reads says in one line that MACS2
  finds each sample's peaks against its Input DNA.
- (Q1234) IgG and Input DNA in one study: Your reads stops and asks to
  make the controls one kind.
- (Q1235) MACS2's peaks as the ChIP-seq Guide's: narrow for a
  transcription factor, broad for a histone mark (broad cutoff 0.1).

From the pinned pipeline for the build: MACS2 2.2.7.1 runs with
`--keep-dup all -q 0.01` (`--broad --broad-cutoff 0.1` for broad), on
paired-end fragments; each sample's peaks are
`03_peak_calling/04_called_peaks/macs2/{id}.macs2.peaks.cut.bed`
(the narrowPeak's first six columns) and the merged peaks
`05_consensus_peaks/all_samples.macs2.consensus.peak_counts.bed`, whose
columns carry each peak's score but no strongest stretch.

**Q1228 answered (2026-12-10): A.** When no region passes the cutoffs,
Find changed regions finishes normally and says 0 changed, drawn first.
The drawing (`ui/chip-cut/nothing-changed-page.html`) asks two things,
for every bulk Guide (Bulk RNA-seq's Find changed genes the same, in
genes):
- **Q1231:** the finished step with 0 changed: the MA plot and volcano
  drawn, cards for 0 gained, 0 lost and the regions tested, one grey line
  in place of the heat map and the changed regions' signal; a green tick
  and "0 changed regions. Ready to continue." (recommended), or an amber
  triangle and "No region changed".
- **Q1232:** with fewer than 10 changed, Motifs runs only its test
  against the genome (all the antibody's peaks, the factor's own motif
  near the top) and says why, and Pathways shows "Skipped: no changed
  regions" (recommended); or both skipped, straight to the Report.

**Answered (2026-12-10): both A.**
- (Q1231) A Find changed regions (or genes) that finishes with 0
  changed shows a green tick and "0 changed regions. Ready to continue."
- (Q1232) With fewer than 10 changed, Motifs runs only its test of all
  the peaks against the genome and says why; Pathways shows "Skipped: no
  changed regions".

**Built (2026-12-10), for every bulk Guide.** R gives a figure with
nothing past the cutoffs its own kind of skip (`nothing_changed`: the
heat map, the changed regions' signal), returned as a sentence with
`facts.nothing_changed` instead of a problem, so the step finishes; any
other skipped figure is still a problem. The finished step leaves out
the heat map and the signal and says the drawn line with the cutoffs it
used; its footer says "0 changed regions. Ready to continue." (genes in
Bulk RNA-seq); the step list already said "0 changed regions". Motifs
with fewer than 10 changed compares every region with the genome
(`atac_motifs_genome_only`), its page with the drawn line, the genome's
figure and table, the step list "against the genome only". Pathways is
passed over when Find changed found fewer than 10, it hasn't run and it
wasn't run as GSEA (Bulk RNA-seq's GSEA ranks every gene): its row is
faint, "Skipped: no changed regions" (or "fewer than 10 changed
regions", or genes), a press opens it, its page says why and how to
test anyway, its footer offers Skip to Report, and the report says it
was skipped. The rule (`GuidedAnalysis::changed_count`,
`pathways_skipped`, `FEW_CHANGED`) is shared by the app and the report.

**Tried on the first run, on the lab server (2026-12-10).** LNCaP's
androgen receptor run, with 0 changed regions, through the test app:
Find changed regions finished with a green tick and "0 changed regions.
Ready to continue.", the MA plot and volcano, cards of 0 gained, 0 lost
and 449,615 tested (the third card first said "In all 0" and the Most
changed regions list kept reading; both changed to the drawing), and
the drawn grey line; Pathways faint as "Skipped: no changed regions".
It found faults, fixed: Motifs couldn't find CUT&RUN's genome copy
(nf-core/cutandrun keeps the sequence beside its IGV session, not in
`00_genome`; the hand-over now records it, and older runs are found
there); the genome-only Motifs didn't make its folder, and the daemon
refused its reply for lacking the bins' table; its What to look at and
the report's explanation still spoke of the bins' heat map. Motifs then
compared all the peaks with the genome in about two and a half minutes,
its page as drawn ("against the genome only"); its first motifs are
zinc-finger factors of repeats (ZNF93, ZNF317, ZFP57), with AR, PGR and
NR3C1 about tenth at 1.3 times the genome, as weak as the missing AR
signal says. Continue went from Motifs straight to the Report, passing
over Pathways; a press opened Pathways, which said why and offered Skip
to Report; the report was written, its Pathways section "Skipped: fewer
than 10 regions passed Find changed regions' cutoffs, so no pathways
were tested."

### How phase 4's third run, GSE252993 without its Inputs, is measured (written before the run)

Asked as Q1230; Juanjose chose to run it now (2026-12-10). The same
reads as the second run, from the same checked files: AR with vehicle
(SRR27496333, SRR27496321) and with R1881 (SRR27496332, SRR27496320),
two replicates each, the four Inputs unticked in Your reads, so SEACR
keeps each sample's strongest 5% with no IgG, Sandhill's way without a
control. "Vehicle" is the first group, R1881 the second. Nothing is
tuned to pass.

- **The run finishes for the four samples, with no IgG.**
- **More regions are gained than lost with R1881, and at least 2,000
  change.** Find changed regions' own numbers, its defaults.
- **Among the regions gained are ones nearest KLK3, TMPRSS2 and FKBP5.**
- **An androgen receptor motif (JASPAR's AR, NR3C1, NR3C2 or PGR) is
  among the first 5 in the bin that gains most.**
- **In the Signal, at the 200 most changed regions, the group the table
  says is higher is higher,** in at least 95% of the 200.
- **The report renders**, its methods saying CUT&RUN, nf-core/cutandrun,
  SEACR's strongest 5% with no IgG, own size and Read quality's numbers.

### What the third run, GSE252993 without its Inputs, gave (2026-12-10)

Run on the lab server in 1 h 11 min, the Bowtie2 index reused. Read
quality passed: 11.2 to 13.7 million usable fragments, 89.5% to 93.9%
aligned, 12% to 14% duplicates, 38% to 49% under 120 bases, 182,342 to
202,787 peaks a sample, 38% to 39% of fragments in peaks; 487,721 merged
peaks. The later steps ran in the test app on the server. Each line as
written:

- **The run finishes for the four samples, with no IgG: passed.**
- **More gained than lost, at least 2,000 changed: passed.** 3,473
  gained and 18 lost with R1881 (3,491).
- **KLK3, TMPRSS2 and FKBP5 among the gained: failed as written.**
  FKBP5's are (three regions gained); KLK3's enhancer region
  (chr19:50,850,051-50,853,900) rose 2.2-fold but its adjusted p is
  0.084, and TMPRSS2's upstream enhancer (chr21:41,518,951-41,522,300)
  2.4-fold at 0.073: both short of 0.05 with two replicates a group.
- **An AR motif among the first 5 in the bin that gains most: passed.**
  AR first (adjusted p 3 × 10⁻¹⁷), then NR3C2, NR3C1 and PGR; against
  the genome too AR's family comes first, then FOX factors. The step
  list says "Most gained: AR, NR3C2 and NR3C1 motifs".
- **In the Signal, the higher group higher at the 200 most changed:
  passed, 200 of 200.** A track with no coverage over a region reads
  as no value; the measure first counted that as not lower (80%), then,
  rightly, as 0.
- **The report renders: passed**, its methods with SEACR's strongest 5%
  and no IgG, own size, "duplicates were marked with Picard and kept",
  Read quality's numbers, no MACS3, BWA or ENCODE's measures.

Pathways found one GO term near the gained peaks (synapse organization).
Found by the run: the Quality check warned that both vehicle samples are
"more like the R1881 samples", though the PCA separates the groups on
its first axis (96.6%) and the correlation heat map's tree joins the
replicates. The check correlates the 500 most variable regions without
centring them, and here those are R1881's new AR peaks, where the
vehicle samples sit at background; every bulk Guide uses that check.

### How the fourth run, GSE252993 with its Inputs on MACS2, is measured (written before the run)

Q1229 and Q1233 to Q1235 built; the same eight libraries as the second
run, downloaded again from ENA and checked against its MD5, each sample
with its own Input, which is now Input DNA and gives MACS2. "Vehicle" is
the first group. The second run's lines, word for word but the methods',
and one for the fix itself. Nothing is tuned to pass.

- **The run finishes for the four samples, each with its Input.**
- **The peaks come from MACS2 against each sample's Input DNA, and each
  R1881 sample has more than 1,000 of them** (SEACR against the same
  Inputs gave 9 to 33). The vehicle samples' counts are recorded, with no
  bar: without hormone AR binds little.
- **More regions are gained than lost with R1881, and at least 2,000
  change.** Find changed regions' own numbers, its defaults.
- **Among the regions gained are ones nearest KLK3, TMPRSS2 and FKBP5.**
- **An androgen receptor motif (JASPAR's AR, NR3C1, NR3C2 or PGR) is
  among the first 5 in the bin that gains most.**
- **In the Signal, at the 200 most changed regions, the group the table
  says is higher is higher, and higher than its Input, in at least 95%
  of the 200.** Each track's mean over the region as the Signal draws
  it: the Input at its own size (the track's scale applied, as nf-core
  halves a control's track), and a track with no coverage there as 0.
- **The report renders**, its methods saying CUT&RUN, nf-core/cutandrun,
  MACS2's narrow peaks against each sample's Input DNA, own size and
  Read quality's numbers.

### What the fourth run, GSE252993 with its Inputs on MACS2, gave (2026-12-11)

Run on the lab server in 2 h 56 min, in a fresh folder, so the Bowtie2
index was built again; nf-core ran MACS2 once for each sample with its
own Input (its MACS2_CALLPEAK_IGG). Read quality: 13.9 to 23.0 million
read pairs a library; the samples 89.5% to 93.8% aligned, 12% to 14%
duplicates, 11.2 to 13.7 million usable fragments, 38% to 49% under 120
bases and 0.7% to 3.6% of fragments in peaks; the Inputs 97.7% to 97.9%
aligned with 12% to 13% duplicates; one warning, Vehicle_rep2's 490
peaks, under a third of the median (3,195). 13,322 merged peaks. The
Quality check gave no warning. The later steps ran in the test app on
the server. Each line as written:

- **The run finishes for the four samples, each with its Input:
  passed.**
- **The peaks come from MACS2 against each sample's Input DNA, each
  R1881 sample over 1,000: passed.** R1881_rep1 11,626 and R1881_rep2
  4,773 in nf-core's `macs2.peaks.cut.bed` files; Vehicle_rep1 1,617 and
  Vehicle_rep2 490. The merged peaks are
  `all_samples.macs2.consensus.peak_counts.bed`.
- **More gained than lost, at least 2,000 changed: passed.** 4,753
  gained and 20 lost with R1881 (4,773), against 3,473 and 18 without
  the Inputs.
- **KLK3, TMPRSS2 and FKBP5 among the gained: passed.** KLK3's upstream
  enhancer (chr19:50,850,611-50,851,050, log2 fold change 2.22, adjusted
  p 0.006), TMPRSS2's (chr21:41,521,545-41,521,889, 2.68, 0.037) and
  three of FKBP5's four regions (the strongest 4.29, 7 × 10⁻⁶).
- **An AR motif among the first 5 in the bin that gains most: passed.**
  AR first (adjusted p 2 × 10⁻²⁴), then NR3C2, NR3C1, PGR and ZNF816;
  the step list says "Most gained: AR, NR3C2 and NR3C1 motifs". Against
  the genome AR's family comes first again, then FOX factors.
- **In the Signal, at the 200 most changed regions, the higher group
  higher, and higher than its Input: passed, 200 of 200 for both.**
- **The report renders: passed**, its methods saying nf-core/cutandrun,
  "MACS2 2.2.7.1 found each sample's narrow peaks against its Input DNA"
  with the four pairs, q below 0.01 and duplicates kept, duplicates
  removed from the Input DNA only, "the Input DNA was not counted", own
  size and Read quality's numbers.

Found by the run:

- Motifs against the genome stopped the step: two groups of HOX motifs
  were both shown and both named "HOX: 8 factors", and R refused the
  figure ("factor level [9] is duplicated"). Fixed: a name already used
  takes the group's own first factors ("HOXA13, HOXB13, CDX4 and 5
  alike"), then a number, with a test in real R; the step was run again
  and passed. The motif line was read from the table written before the
  figure, which the fix does not change.
- Pathways found no Gene Ontology term near the gained peaks (the third
  run found one).
- The report names each FASTQ file with an empty SHA-256, "SHA-256"
  and nothing after it. Your reads records the files without one; the
  quick count and single-cell counting fill it in from each sample's
  `hashes.tsv`, but nf-core's pipeline route (Bulk RNA-seq's full
  pipeline, ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag) never does, and
  the report prints what it has. Older than this phase; not changed
  here.

### Juanjose's answers on phase 4's screens (2026-12-10)

Both recommendations.

- (Q1218) With *E. coli* DNA named, Find changed regions' Normalise by
  offers three choices, **E. coli spike-in** first and chosen, then
  Usable fragments and Reads in regions; its lines say why the spike-in
  is chosen and what to do when Read quality warned of too few.
- (Q1219) Without a spike-in, Normalise by's explanation in Change…
  says, for CUT&RUN and CUT&Tag only, that samples are compared by their
  own size and that a change across the whole genome doesn't show.

**Built after these answers (2026-12-10).** `QuickNormalise` gains
`spike`; the app starts Find changed regions on it when *E. coli* DNA was
named, with Change… offering E. coli spike-in, Usable fragments and
Reads in regions and the two drawn lines; without a spike-in, CUT&RUN's
and CUT&Tag's Change… adds the own-size line. R takes each sample's
`spike_in_reads` as the size factors, says so in the methods, and
refuses a table without them or a sample with none, naming Usable
fragments and Find the Peaks Again by Sample Size as the ways out. The
step's line and the report's text say which was used; the line no longer
speaks of controls when there is no IgG.

**Also fixed (2026-12-10):** `interrupt_reaches_only_the_recorded_process`
failed in full runs started as a background job: the shell sets SIGINT
to ignored there and the test's `sleep` children inherited it, so the
interrupt was sent and ignored. The children now take SIGINT's default.


## Phase 5's changed screens (2026-12-11)

Juanjose answered Q1242 ("现在开始，先画图": start now, drawings first).
Drawn only where a screen differs from the approved ones, in light and
dark, in `ui/chip-cut/` (`build_phase5.py`, the `p5-*.png` pictures),
on made-up human studies: AR CUT&RUN in LNCaP cells with Vehicle and
R1881, shaped like GSE252993, and H3K27me3 ChIP-seq in frozen prostate
tissue, normal and tumour. Nothing is built until he approves them.
Every source below was read again on 2026-12-11, its sentence checked
word for word; the rules go into `design-rules.json` with that date
when phase 5 is built.

- **Start an Analysis** (`plan-start`): "What will you plan?" gains a
  third Sequencing row, "ChIP-seq, CUT&RUN or CUT&Tag", which goes
  straight to Name and place, a connected server first, as ATAC-seq's
  plan does. The method is Experiment design's first question
  (Q1248). `window.md`'s "An experiment I'm planning" then offers it,
  as section 15 said.
- **Experiment design for a decided method** (`design-cutrun`,
  `design-chip-broad`): the questions below, then the suggestions, each
  with its reason and sources, then what to do before sequencing. The
  rail's line is the summary ("CUT&RUN · IgG · *E. coli* · 3 per
  group"). A histone mark's Guide has no Motifs step (Q981), so its
  rail has ten steps.
- **Method not decided yet** (`design-undecided`): the three methods
  side by side for the answers given, the best fit named with its
  reason, and Make the Sheet off until a method is picked (Q1249).
- **The sheet** (`design-sheet`): Make the Sheet writes
  `design/sequencing-request.pdf` and `.txt`, `design/samples.csv` and
  `design/design.md`, as for Bulk RNA-seq. The request gains the method,
  the antibody and what it is against, each sample's control and the
  spike-in.
- **When the reads come** (`reads-from-plan`): Your reads fills in each
  library's group, replicate, antibody and control from
  `design/samples.csv`, and the target and the spike-in from the
  answers, so nothing is a guess. A line says where the reads and the
  plan differ, and the reads win.
- **Recent and the notification** (`recent-notify`), for all three
  methods (Q1251).

### The questions (nine)

Section 12's eight, changed by what phases 1 to 4 decided:

| # | Question | Choices | What it changes |
|---|---|---|---|
| 1 | **Method** | ChIP-seq · CUT&RUN · CUT&Tag · Not decided yet | everything below; "Not decided yet" shows the three side by side and the sheet waits |
| 2 | **Antibody against** | its name, then Transcription factor · Histone mark, sharp · Histone mark, broad, guessed from the name by Your reads' rules (ENCODE's lists) | reads per sample; the Motifs step |
| 3 | **Control** | ChIP-seq: Input DNA, the only choice (Q984). CUT&RUN and CUT&Tag: IgG · Input DNA (Q1229, Q1250) | the control rows of the groups table; how the peaks are found |
| 4 | **Samples**, **Kept as** | Cells · Tissue; Fresh · Frozen · Fixed, for every method | the cells and fixing suggestions; Fixed points an undecided plan to ChIP-seq |
| 5 | **Cells per sample** | 1 million or more · 100,000 to 1 million · 5,000 to 100,000 · Under 5,000 · Not counted yet | which method fits; the cells suggestion |
| 6 | **Organism** | as for RNA-seq | the reference |
| 7 | **Across the genome** | No, or only at some places · Yes, or I don't know | the spike-in suggestion |
| 8 | **Groups** | the groups table, and a row for the controls with their names | `samples.csv` |
| 9 | **Collected** | All at once · In batches | batches; ChIP-seq's Inputs per batch |

### The suggestions

"Rule of thumb" marks a number or a choice no source states. The
sources are listed below with the sentence each was checked against.

| Setting | When | Suggest | Why | Sources |
|---|---|---|---|---|
| Method | Not decided, under 1 million cells | CUT&RUN or CUT&Tag; CUT&RUN for a transcription factor | ChIP-seq requires "approximately 1-10 million cells as input" | C4 |
| Method | Not decided, a transcription factor | CUT&RUN | "CUT&RUN is likely to be superior for mapping TF binding, as CUT&Tag employs elevated salt conditions … This, in turn, can strip away transcription factor-DNA interactions"; EpiCypher "does NOT recommend using CUT&Tag to map chromatin-associated proteins" | C4, C12 |
| Method | Not decided, Fixed | ChIP-seq | "formaldehyde fixation decreases the efficiency of CUT&RUN"; the CUTANA assays are "compatible with light to moderate cross-linking". Pointing to ChIP-seq is a **rule of thumb** | C8, C12 |
| Method | Not decided, a histone mark, 1 million cells or more, unfixed | any of the three; CUT&Tag needs the fewest reads, CUT&RUN is the easier to learn | "~2 million reads are equivalent to 8 million for CUT&RUN (or 20 million for ChIP-seq)"; "CUT&Tag is NOT recommended if you are: New to epigenomic mapping assays" | C5, C12 |
| Cells | ChIP-seq | The chromatin of 1 to 10 million cells a sample; under 1 million, a line that CUT&RUN and CUT&Tag were made for fewer | as above | C4 |
| Cells | CUT&RUN | 500,000 live cells a tube, counted just before; it works down to 5,000 | "While it is recommended to start with 500,000 cells, CUTANA CUT&RUN can generate high quality data down to 5,000 cells"; the Henikoff lab's protocol profiles "~100 human cells for an abundant histone modification and ~1000 cells for a transcription factor" | C12, C7 |
| Cells | CUT&Tag | 100,000 nuclei a tube; H3K27me3 was shown down to 60 cells | "slightly higher cell requirements in CUT&RUN (500,000 cells) vs. CUT&Tag (100,000 nuclei)"; "from 100,000 down to 60 cells" | C13, C5 |
| Cells | CUT&RUN or CUT&Tag, under 5,000 | Possible for an abundant target; ask the facility | the numbers above; the line itself is a **rule of thumb** | C7, C5 |
| Fixing | CUT&RUN or CUT&Tag, Fixed | Light fixation works with a lower yield; native cells or nuclei are best | as above | C8, C12 |
| Control | ChIP-seq | An Input DNA for each group in each batch, from the same chromatin, the run type and read length of the samples; Sandhill needs one for every sample (Q984) | "a separate control experiment for each cell line, developmental stage, and different culture condition/treatment"; "a control library should be prepared from every chromatin preparation and sonication batch"; "a corresponding input control experiment with matching run type, read length, and replicate structure" | C3, C1 |
| Control | CUT&RUN or CUT&Tag, IgG | An IgG for each group, made with its samples; not a tube with no antibody | "As a negative control, we recommend the use of a non-specific rabbit IgG antibody … We do not recommend a no-antibody control". One for each group is a **rule of thumb** | C8 |
| Control | CUT&RUN or CUT&Tag, Input DNA | An Input DNA for each group: MACS2 finds each sample's peaks against it, as for ChIP-seq; never IgG and Input DNA in one study | Sandhill's own rules (Q1229, Q1234) | – |
| Reads | ChIP-seq, a factor or a sharp mark | At least 20 million usable fragments a sample: ask for about 30 million reads | "Each replicate should have 20 million usable fragments"; ChIP-seq "requires ~30 million reads". The 30 million asked for is a **rule of thumb** | C1, C2, C13 |
| Reads | ChIP-seq, a wide mark | At least 45 million usable fragments: ask for about 60 million reads | "For broad-peak histone experiments, each replicate should have 45 million usable fragments." The 60 million is a **rule of thumb** | C2 |
| Reads | ChIP-seq, the Inputs | At least as many as the deepest sample each serves | "ENCODE groups sequence to a depth at least equal to, and preferably larger than, that of the ChIP sample" | C3 |
| Reads | CUT&RUN | 3 to 8 million reads a library, as EpiCypher counts them, the IgG too: ask for 8 million read pairs, which covers both ways of counting reads | "Libraries should be sequenced to a depth of 3-8 million total reads"; "only ~1/10th the sequencing depth as ChIP". The IgG's and the 8 million pairs are a **rule of thumb** | C9, C6 |
| Reads | CUT&Tag | 5 to 8 million paired-end reads a library: ask for 8 million read pairs | "CUT&Tag only requires 5-8 million paired-end reads"; "~5 million paired-end reads, which provides high-quality profiling for abundant chromatin features". The 8 million pairs are a **rule of thumb** | C13, C14 |
| Read length | ChIP-seq | Single-end 50 or longer, or paired-end; the Inputs the same | "The read length should be a minimum of 50 base pairs"; controls with "matching run type, read length" | C2, C1 |
| Read length | CUT&RUN or CUT&Tag | Paired-end; 2×25 is enough, 2×50 is common | "This pipeline does not support single-end reads". The lengths are a **rule of thumb** | C15 |
| Replicates | Always | At least 2, and 3 or more per group to find changed regions; a wide mark's peaks are kept where 2 replicates of a group agree (Q1167) | "Experiments should have two or more biological replicates"; "three replicates being the minimum for any inferential analysis" | C1, S5 |
| Spike-in | CUT&RUN, across the genome Yes | *E. coli* DNA in every tube, about 1% of the reads: 0.5 to 1 ng for 500,000 cells; the same number of cells in every tube | "The major goal is for E. coli DNA to comprise ~1% (0.2-5%) of total sequencing reads"; "For reactions using 500,000 cells, add 0.5-1 ng"; the scaling "is dependant on the cell count between samples being constant"; "many commercially available kits now have very low levels of E. coli DNA" | C10, C15 |
| Spike-in | CUT&Tag, across the genome Yes | Ask the enzyme's maker whether it carries *E. coli* DNA: the Henikoff lab's pA-Tn5 does, and its reads scale the samples; EpiCypher's is cleaned of it | "we used the small amount of tracer genomic DNA derived from the E. coli during transposase protein production to normalize sample read counts"; "CUTANA pAG-Tn5 is highly purified … residual E. coli DNA cannot be used for sequencing normalization" | C5, C14, C11 |
| Spike-in | ChIP-seq, across the genome Yes | The known way adds another species' chromatin, which Sandhill can't use yet: samples are compared by their own size | "standard ChIP-seq normalization and analysis methods fail to detect a decrease upon EZH2 inhibitor treatment"; nf-core/chipseq's spike-in request is still open | C17, C16 |
| Batches | In batches | Every group in each batch, with its control; all at once, every library in each sequencing lane | "a control library should be prepared from every chromatin preparation and sonication batch"; "randomize samples across library preparation batches and lanes"; "include all samples in each lane" | C3, S5 |
| Antibody | ChIP-seq | One characterised for ChIP-seq: note its maker, catalogue number and lot | "Antibodies must be characterized according to standards set by the ENCODE Consortium." Noting the lot is a **rule of thumb** | C1 |
| Antibody | CUT&RUN or CUT&Tag | One shown to work in the method: note its maker, catalogue number and lot | "antibodies successfully tested for specificity by immunofluorescence (IF) would be likely to work with CUT&RUN, with the caveat that IF generally involves fixation". Noting the lot is a **rule of thumb** | C8 |
| Before sequencing | CUT&RUN or CUT&Tag | Count the live cells just before, the same number for every tube; the spike-in from one dilution | as the spike-in row | C15 |
| Before sequencing | ChIP-seq | Fix and shear each batch's chromatin together; set its Input aside before the antibody | the Input is "isolated from cells that have been cross-linked and fragmented under the same conditions as the immunoprecipitated DNA" | C3 |
| Note | A histone mark | Motifs isn't a step for a histone mark: Sandhill finds motifs only for a transcription factor | Q981 | – |
| Note | Two antibodies to compare | One antibody in an analysis: plan each as its own | Q978 | – |

**Corrected from section 12 by reading the sources again:** CUT&Tag
was shown "from 100,000 down to 60 cells" (for H3K27me3), not on
"60–500,000 cells"; "typically 3 million paired-end reads suffice for
nucleosome modifications" is in none of the pages read, so it is left
out; the method rows for a factor and for fixed samples, and the depth
of a ChIP-seq control, now have sources where section 12 had none.
ENCODE's 20 and 45 million usable fragments stand as section 12 had
them.

### The sources, read on 2026-12-11

Papers through Europe PMC's full text; ENCODE's pages through the
portal's own JSON (its web page asks for a browser check); the rest as
web pages. S5 is the rules file's Conesa 2016, read again the same day
from PMC's copy (Europe PMC had stopped answering by then).

- **S5** Conesa and others, Genome Biology 2016,
  <https://doi.org/10.1186/s13059-016-0881-8>: "three replicates being
  the minimum for any inferential analysis"; "caution should be taken
  to randomize samples across library preparation batches and lanes so
  as to avoid technical factors becoming confounded with experimental
  factors"; "include all samples in each lane, which would minimize any
  possible lane effect".

- **C1** ENCODE, Transcription Factor ChIP-seq Data Standards,
  <https://www.encodeproject.org/chip-seq/transcription_factor/>:
  "Each replicate should have 20 million usable fragments."
  "Experiments should have two or more biological replicates."
  "Each ChIP-seq experiment should have a corresponding input control
  experiment with matching run type, read length, and replicate
  structure." "Antibodies must be characterized according to standards
  set by the ENCODE Consortium."
- **C2** ENCODE, Histone ChIP-seq Data Standards,
  <https://www.encodeproject.org/chip-seq/histone/>: "For narrow-peak
  histone experiments, each replicate should have 20 million usable
  fragments." "For broad-peak histone experiments, each replicate should
  have 45 million usable fragments." "The read length should be a
  minimum of 50 base pairs". H3K9me3 is listed as an exception.
- **C3** Landt and others, Genome Research 2012,
  <https://doi.org/10.1101/gr.136184.111>: "For both types of controls,
  ENCODE groups sequence to a depth at least equal to, and preferably
  larger than, that of the ChIP sample." "Regardless of the type of
  control used, ENCODE and modENCODE groups perform a separate control
  experiment for each cell line, developmental stage, and different
  culture condition/treatment". "If cost constraints allow, a control
  library should be prepared from every chromatin preparation and
  sonication batch".
- **C4** Abbasova and others, Nature Communications 2025,
  <https://doi.org/10.1038/s41467-025-58137-2>: ChIP-seq "requiring
  approximately 1-10 million cells as input". "CUT&RUN is likely to be
  superior for mapping TF binding, as CUT&Tag employs elevated salt
  conditions for pA-Tn5 binding to prevent tagmentation of accessible
  DNA. This, in turn, can strip away transcription factor-DNA
  interactions, while histone modifications stay intact."
- **C5** Kaya-Okur and others, Nature Communications 2019,
  <https://doi.org/10.1038/s41467-019-09982-5>: "from 100,000 down to 60
  cells"; "~2 million reads are equivalent to 8 million for CUT&RUN (or
  20 million for ChIP-seq)"; "we used the small amount of tracer genomic
  DNA derived from the E. coli during transposase protein production to
  normalize sample read counts".
- **C6** Skene and Henikoff, eLife 2017,
  <https://doi.org/10.7554/eLife.21856>: "requiring only ~1/10th the
  sequencing depth as ChIP"; CTCF CUT&RUN "with starting K562 cell
  numbers ranging from 600,000 to 10 million".
- **C7** Meers and others, eLife 2019,
  <https://doi.org/10.7554/eLife.46314>: "capable of profiling ~100 human
  cells for an abundant histone modification and ~1000 cells for a
  transcription factor"; "the carry-over of E. coli DNA from
  purification of pA/MNase or pAG/MNase is sufficient to calibrate
  samples in a series".
- **C8** Janssens and Henikoff, the CUT&RUN protocol on protocols.io
  (last changed 9 May 2019),
  <https://www.protocols.io/view/cut-amp-run-targeted-in-situ-genome-wide-profiling-zcpf2vn.html>:
  "As a negative control, we recommend the use of a non-specific rabbit
  IgG antibody that will randomly coat the chromatin at low efficiency
  without sequence bias. We do not recommend a no-antibody control";
  "formaldehyde fixation decreases the efficiency of CUT&RUN".
- **C9** EpiCypher, CUT&RUN Sequencing Metrics,
  <https://support.epicypher.com/docs/cut-and-run-sequencing-metrics>:
  "Libraries should be sequenced to a depth of 3-8 million total reads."
- **C10** EpiCypher, Optimizing E. coli Spike-in DNA,
  <https://support.epicypher.com/docs/optimizing-e-coli-spike-in-dna>:
  "The major goal is for E. coli DNA to comprise ~1% (0.2-5%) of total
  sequencing reads"; "For reactions using 500,000 cells, add 0.5-1 ng
  E. coli Spike-in DNA."
- **C11** EpiCypher, Can I use E. coli DNA for CUT&Tag sequencing
  normalization?, <https://support.epicypher.com/docs/e-coli-dna-cut-and-tag>:
  "CUTANA pAG-Tn5 is highly purified and depleted of contaminating
  nucleic acids, so residual E. coli DNA cannot be used for sequencing
  normalization. We do not recommend adding exogenous E. coli Spike-in
  DNA".
- **C12** EpiCypher, "ChIP-seq vs. CUT&RUN vs. CUT&Tag: Which should you
  use?" (17 November 2022),
  <https://www.epicypher.com/resources/blog/chip-seq-vs-cutrun-vs-cuttag-which-should-you-use/>:
  "While it is recommended to start with 500,000 cells, CUTANA CUT&RUN
  can generate high quality data down to 5,000 cells"; "EpiCypher does
  NOT recommend using CUT&Tag to map chromatin-associated proteins,
  which often are often weakly bound to chromatin and stripped during
  high-salt CUT&Tag washes"; "CUTANA assays are compatible with light
  to moderate cross-linking conditions"; "CUT&Tag is NOT recommended if
  you are: New to epigenomic mapping assays".
- **C13** EpiCypher, "The Complete Guide to CUT&Tag Experiments",
  <https://www.epicypher.com/resources/blog/the-complete-guide-to-cuttag-experiments/>:
  "CUT&Tag only requires 5-8 million paired-end reads to generate high
  quality genomic maps, compared to more than 30 million with ChIP-seq";
  "slightly higher cell requirements in CUT&RUN (500,000 cells) vs.
  CUT&Tag (100,000 nuclei)"; ChIP-seq "requires ~30 million reads".
- **C14** Zheng, Ahmad and Henikoff, CUT&Tag Data Processing and
  Analysis Tutorial, <https://yezhengstat.github.io/CUTTag_tutorial/>:
  "Amounts for each library are adjusted to provide ~5 million
  paired-end reads, which provides high-quality profiling for abundant
  chromatin features"; "Since a constant amount of pATn5 is added to
  CUT&Tag reactions and brings along a fixed amount of E. coli DNA, E.
  coli reads can be used to normalize epitope abundance".
- **C15** nf-core/cutandrun's usage page at the pinned commit 4dbdddb2,
  <https://github.com/nf-core/cutandrun/blob/4dbdddb2/docs/usage.md>:
  "This pipeline does not support single-end reads"; "many commercially
  available kits now have very low levels of E. coli DNA in them";
  "the normalisation approach is dependant on the cell count between
  samples being constant".
- **C16** nf-core/chipseq issue 321, "Spike ins normalization",
  <https://github.com/nf-core/chipseq/issues/321>: open since
  2022-10-28, its last comment 2025-05-21.
- **C17** Egan and others, PLoS One 2016,
  <https://doi.org/10.1371/journal.pone.0166438>: "standard ChIP-seq
  normalization and analysis methods fail to detect a decrease upon
  EZH2 inhibitor treatment."

**Not read, so not used:** EpiCypher's kit manuals (PDF) and its
nucleosome spike-ins, the CUT&Tag protocol's own page, and any number
for how deep an IgG should be sequenced. Auer and Doerge 2010 (S19,
cited by the other Guides' batch rules) couldn't be read on 2026-12-11:
the publisher's page is for subscribers, PMC's asked for a browser
check and Europe PMC answered 503. So phase 5 doesn't cite it.

### How the answers carry into the later steps

- **`design/samples.csv`** is Your reads' own sheet kind, which it reads
  today: sample, group, replicate, antibody and control, then batch. A
  control's row names IgG or Input as its antibody, which is how Your
  reads already tells a control (`chip_samples.rs`); nothing new is
  parsed.
- **The analysis's record** keeps the method, what the antibody is
  against, the control kind, the spike-in, the read layout and the reads
  planned. Opened from a plan, Your reads uses the planned method (no
  method page), the target and the spike-in.
- **Where the reads differ, the reads win**, with one line in the step
  that sees it, as for RNA-seq: "Planned 2×50 or longer; these reads are
  2×42. They are used as they are." "Planned 8 libraries; 7 arrived.
  R1881_IgG is missing." "Planned *E. coli* DNA; R1881_2 has 412 *E. coli*
  reads." (Read quality, beside its existing spike-in warning). Single-end
  reads in a CUT&RUN or CUT&Tag plan are still unticked with nf-core's
  sentence.
- **The report** starts its methods with the plan, as Bulk RNA-seq's
  does: "The experiment was planned in Sandhill before sequencing, with
  suggestions checked against published sources on 11 December 2026:
  CUT&RUN of AR in fresh LNCaP cells, 500,000 a tube, Vehicle and
  R1881, 3 of each, an IgG for each group and *E. coli* spike-in DNA;
  paired-end, 8 million read pairs a library."

### Recent and the notification

Today they use Bulk ATAC-seq's words, which count the controls as
samples ("Finding peaks: 5 of 8 samples"; "peaks ready, 8 samples";
"Found the peaks with the full pipeline on lab-server in 2h 56m.").
Drawn (Q1251 A), for ChIP-seq, CUT&RUN and CUT&Tag:

- Recent: "Finding peaks: 3 of 6 samples", the samples alone, as the
  peaks are theirs; "Peaks ready" and "Stopped: no space left" stay.
- The notification's title: "LNCaP AR CUT&RUN: peaks ready, 6 samples and
  2 controls"; its line: "Found AR's peaks with nf-core/cutandrun on
  lab-server in 2h 56m." When it stops: "3 of 6 samples and both
  controls are done."

### Questions on phase 5's screens

On one page for Juanjose, in Chinese, with the drawings in light and
dark: [`phase5-page.html`](ui/chip-cut/phase5-page.html).

1. **(Q1248) Where the method is asked when planning.**
   - **A (recommended): one row in "What will you plan?", straight to
     Name and place; the method is Experiment design's first question,
     with "Not decided yet".** Someone who hasn't chosen can be helped
     to choose.
   - B: the row, then "Which method made the libraries?" as for data
     (Q973); Experiment design without "Not decided yet".
2. **(Q1249) "Not decided yet".**
   - **A (recommended): the three side by side for the answers given,
     the best fit named with its reason, the sheet waiting for a
     method.**
   - B: Sandhill picks the best fit and shows its full suggestions; the
     method can be changed.
   - C: no "Not decided yet".
3. **(Q1250) The control for CUT&RUN and CUT&Tag in Experiment design.**
   - **A (recommended): IgG chosen, Input DNA offered,** as Your reads
     takes both since Q1229; never both in one study (Q1234).
   - B: IgG only, with a line that Input DNA also works.
4. **(Q1251) Recent's and the notification's words for these
   analyses.**
   - **A (recommended): as drawn,** the samples alone in Recent, the
     samples and controls apart in the notification, which names the
     antibody and the pipeline.
   - B: count libraries ("Finding peaks: 5 of 8 libraries").
   - C: keep Bulk ATAC-seq's words.
5. **(Q1252) Are phase 5's screens approved as drawn, so it is built?**

### Juanjose's answers on phase 5's screens (2026-12-11)

Every recommendation; the screens are approved as drawn (Q1252 A).

- (Q1248) "What will you plan?" gains one Sequencing row, "ChIP-seq,
  CUT&RUN or CUT&Tag", straight to Name and place, a connected server
  first; the method is Experiment design's first question, with "Not
  decided yet".
- (Q1249) "Not decided yet" shows the three methods side by side for the
  answers given, names the best fit with its reason and sources, and
  Make the Sheet waits for a method.
- (Q1250) The control for CUT&RUN and CUT&Tag: IgG chosen, Input DNA
  offered; never both in one study (Q1234).
- (Q1251) Recent counts the samples alone ("Finding peaks: 3 of 6
  samples"); the notification names the samples and the controls apart,
  the antibody and the pipeline.
- (Q1252) Phase 5 is built as drawn, its rules exactly as sourced above.

## Phase 5 (2026-12-11)

Built after Juanjose's answers (Q1248 to Q1252), on local main with the
CUT&RUN and CUT&Tag metro map (6604bbf2).

- **Start an Analysis:** "What will you plan?" has a third Sequencing
  row, "ChIP-seq, CUT&RUN or CUT&Tag", which goes to Name and place with a
  connected server first, as Bulk ATAC-seq's does. The analysis opens on
  Experiment design; the method is its first question.
- **The answers** (`sandhill-proto`'s `ChipPlan`): the method or Not
  decided yet, the antibody and what it is against (guessed by Your
  reads' own rules, which moved into `sandhill-proto` so the page and
  Your reads guess alike), the control (IgG chosen for CUT&RUN and
  CUT&Tag, Input DNA offered; ChIP-seq's always Input DNA), cells or
  tissue kept fresh, frozen or fixed, ChIP's own five cell bands, across
  the genome, the groups and the batches. A new plan's groups are
  Untreated and Treated: Your reads takes a library named "Control" for a
  control.
- **The rules** (`design-rules.json`, kind `chip-cut`, checked
  2026-12-11): C1 to C17 with the quotes of the sources section above,
  each checked against this plan's text by the script that wrote them,
  and S5 read again; one rule for each row of the suggestions table, with
  its rule-of-thumb marks. CUT&RUN's and CUT&Tag's Input DNA row is
  Sandhill's own (Q1229, Q1234) and names no source; the file marks it
  `own`. Not decided yet gets only the method's reason and the three side
  by side, each cell from the file's `compare` table, the first that
  matches for each method; Make the Sheet waits for a method.
- **The sheet:** every library, the controls after the samples, named
  from the group with IgG or Input (`Vehicle_IgG`; `Normal_Input_b1` and
  so on when the batches are set, a control for each group in each
  batch). `design/samples.csv` is Your reads' own sheet kind (sample,
  group, replicate, antibody, control, batch); a control's group,
  replicate and control are empty, and its antibody cell says IgG or
  Input. A test writes it and reads it back through Your reads' reader
  for CUT&RUN with IgG and ChIP-seq with Inputs by batch.
- **The steps:** a histone mark's plan has no Motifs step before its
  reads come (ten steps), and changing the antibody reshapes them.
- **When the reads come:** each library takes its row from the samples
  list through Your reads' reader, the method, the antibody, the target
  and *E. coli* (for CUT&RUN across the genome) from the answers; Your
  reads asks to confirm only when a library isn't named as planned. The
  reads are compared as libraries, the controls counted: "Planned 8
  libraries; all 8 arrived.", "… 7 arrived. R1881_IgG is missing.",
  "Planned paired-end, 2×50 or longer; these reads are 2×42. They are used
  as they are." Your reads says "From Experiment design" beside the
  target, the spike-in and the sample sheet. Only a CUT&RUN plan sets
  *E. coli* in Your reads: a CUT&Tag plan's suggestion is to ask the
  enzyme's maker, so its Spike-in starts at None. CUT&RUN's Read quality
  adds "Planned E. coli DNA; R1881_2 has 412 E. coli reads." beside its
  own warning (Q1207, unchanged) when a library carries under 1,000.
- **Recent and the notification (Q1251):** Recent counts the samples
  alone ("Finding peaks: 3 of 6 samples", "Stopped: 3 of 6 done"). The
  notification's title says "peaks ready, 6 samples and 2 controls", its
  line "Found AR’s peaks with nf-core/cutandrun on lab-server in 2h 56m."
  and, when it stops, "… 3 of 6 samples and both controls are done." The
  run page's top line, Recent and the notification count from one place
  (`PipelineRunState::samples_and_controls`).
- **The report:** the plan's paragraph, "The experiment was planned in
  Sandhill before sequencing, with suggestions checked against published
  sources on 11 December 2026: CUT&RUN of AR in fresh cells, 500,000
  cells a tube, Vehicle and R1881, 3 of each, an IgG for each group and
  E. coli DNA, about 1% of the reads; paired-end, 3 to 8 million reads a
  library."

**Different from the drawings, on purpose:** the tubes keep the other
kinds' naming (`Vehicle_1`, not the drawings' `Veh_1`); the sources'
short names follow the rules file's style ("ENCODE’s factor standards",
"Landt et al. 2012"); the ChIP-seq reads row's second sentence quotes
Landt ("ENCODE sequences each control at least as deep as its sample")
where the drawing paraphrased it; the written sheet's footer keeps Open
the Sheet beside Continue.

### The built screens beside the drawings (2026-12-11)

Taken with the check aid's `shot-views` from the debug app and a test
daemon in one scratch folder on this Mac, Light, on made-up human plans
(the three drawn ones) and the human test reads named as planned: the
Live page [`phase5-built-page.html`](ui/chip-cut/phase5-built-page.html),
each built screen (`p5-built-*.png`) above its drawing. The pictures
found three things, fixed with a test each: the step list now says a
plan's line as it is answered, as drawn; Your samples' line before the
peaks counted the IgGs as samples ("8 samples" for 6 and 2 IgG), now
the samples alone, as Recent counts them (Q1251); and the Before
sequencing row is labelled Preparing. Recent and the notification need a
real run to show, so their words are checked by tests only.

### Three things asked about after the metro map's real run (2026-12-11)

- **"8 samples and 0 controls" on the run page's header** isn't Q1251's
  counting: the picture's page was the check aid's made-up analysis
  (`guided-pipeline-file PATH cut`), an RNA-seq record of 8 samples given
  a CUT&Tag choice and no rows. A real analysis's header counts Your
  reads' rows ("6 samples and 2 controls" above). The same slip was found
  in Your samples' line, fixed as said above.
- **The thin spike-in's warning (Q1207) on the tutorial's K562 H3K27me3
  with *E. coli* named:** nf-core's scale factors 44.6 and 21.1 (10,000
  divided by the *E. coli* reads) mean about 224 and 474 reads, against
  about 77,000 for each IgG. Read quality's checks, run on those numbers,
  warn about both samples ("… has 224 reads from the spike-in, under
  nf-core’s 1,000: too few to scale by."), a warning that stops to be
  read. They don't say how far the tracks were scaled: the "about N
  times the others’" clause compares a thin sample only with samples that
  aren't thin, and never with the IgG, so it says nothing of the 160 to
  340 times above the IgG; and Read quality comes after SEACR has found
  the peaks on the scaled signal. Not changed then (asked not to); Q1254
  below changes its words.
- **"The tools’ images" still waiting after a finished run** isn't this
  Guide's: it is the setup line every nf-core run shares (2026-11-28 and
  29), done only when the bytes fetched reach the estimate, which a run
  using fewer tools never does; the metro map's phase 1 saw it on
  RNA-seq. Not changed.

### Juanjose's answer on the thin spike-in's warning (2026-12-11)

- **Q1254: A.** The warning at CUT&RUN's and CUT&Tag's Read quality for a
  sample under nf-core's 1,000 spike-in reads also says how far its track
  was scaled above its control's, worked out from the run's own scale
  factors: "By the run’s scale factors, 21.1 against 0.13, its track was
  scaled about 160 times above its IgG’s." Only the warning's words
  change.
- **Q1255: A (2026-12-11).** A sample with no *E. coli* reads, which
  nf-core leaves at a factor of 1, keeps the sentence as built: "Its
  IgG’s track was scaled by 0.13, leaving its own about 8 times above
  it."
