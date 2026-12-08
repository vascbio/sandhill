# Bulk ATAC-seq from FASTQ files

Juanjose asked for this plan on 2026-11-28 ("start with a plan. ATAC-seq
first"), with a question: would supporting ATAC-seq, CUT&Tag, CUT&RUN and
ChIP-seq be easy? Juanjose approved the plan on 2026-11-29. It
builds on the approved [Bulk RNA-seq from FASTQ files](fastq-bulk-plan.md)
and [the full pipeline on servers](fastq-nfcore-plan.md), both built, and
keeps their answers unless a question below asks to change one.

**Read** marks what was read on the web, in nf-core's code or in a small
file fetched to check it, on 2026-11-28 (section 15). Sizes and times not
marked read are **estimates** until phase 1 measures them, as in the other
FASTQ plans.

## Why

ATAC-seq maps where a cell's DNA is open. An enzyme, Tn5, cuts DNA where
it isn't wrapped around proteins and pastes sequencing adapters into the
cuts, so the reads pile up at open places: gene starts (promoters),
enhancers and the other switches that turn genes on and off. Comparing
groups shows which switches opened or closed, and the short DNA words in
those places (motifs) say which proteins, transcription factors, are
likely behind the change.

Today Sandhill's guided analyses cover RNA-seq, bulk and single-cell. A
lab doing ATAC-seq gets FASTQ files from its facility and then has to
align them, filter them, find the peaks, check the quality and compare
groups with a dozen command-line tools. This plan adds that, with the
manners of the FASTQ plans: every step shown before it runs, said in plain
words on the person's own data, asked before anything installs or
downloads, and working without an AI account.

**Is ATAC-seq, CUT&Tag, CUT&RUN and ChIP-seq easy?** Half of it is. The
reads-to-peaks half is mostly done: nf-core keeps a pipeline for each
(atacseq; cutandrun for CUT&Tag and CUT&RUN; chipseq; **read**), and
Sandhill already runs an nf-core pipeline on servers with its review,
progress, Stop, Continue and cleaning. That runner was written for
nf-core/rnaseq alone, so it has to learn to carry a second pipeline; after
that, each further assay is mostly a pin, a sample sheet and its own Read
quality. The half after the peaks is new: no Sandhill step knows about
genome regions yet. Built once for ATAC-seq as a "peaks" Guide, most of it
serves the other three (section 9). So ATAC-seq is a medium-sized piece of
work, and each assay after it is smaller.

**A few words used below.**
- A **peak** is a stretch of the genome with many more reads than its
  surroundings: an open place.
- **Consensus regions** are every sample's peaks merged into one list, so
  that all samples are counted on the same regions. Counting reads in them
  gives a count table like RNA-seq's, with regions in place of genes.
- A **fragment** is the piece of DNA between two Tn5 cuts. Paired-end reads
  give both its ends, so its length. Fragments under about 100 bases come
  from open DNA between nucleosomes ("nucleosome-free"); those of about 150
  to 300 bases span one nucleosome. A good library shows both.
- **TSS enrichment:** how much more signal sits at gene starts
  (transcription start sites) than 1 to 2 kb away. The field's main
  measure of signal against noise.
- **FRiP:** the fraction of reads in peaks.
- A **problem-region list** (ENCODE calls it an exclusion list; it used to
  be called a blacklist): places that give huge false signal in every
  experiment, such as repeats near centromeres. Reads there are removed.
- A **bigWig track:** coverage along the genome in a compact file that a
  genome browser such as IGV draws as a line of hills.
- A **motif:** the short DNA word a transcription factor binds.

## What exists today that this builds on

Read in the code and the decision files, not assumed:

- **The full pipeline runner** (`crates/daemon/src/quick/reads/pipeline/`,
  phases 4a and 4b of the FASTQ plans; Juanjose tried it on the lab server:
  "Worked as drawn"). What it already does that any nf-core pipeline can
  use:
  - finds Apptainer, Singularity or Docker in the login shell, installing
    none of them (`containers.rs`);
  - makes `sandhill-nextflow` (Nextflow 26.10.7 and Java 21) and keeps
    Nextflow's home inside `~/.sandhill`;
  - writes a limits file that caps every step at what the server may use
    (`resourceLimits`), a run script with plain log lines at low priority,
    and runs it as a job under Sandhill's worker, which outlives quitting
    and lost connections (`files.rs`, `run.rs`);
  - reads Nextflow's trace and log into a progress file the page is rebuilt
    from (`events.rs`, `state.rs`); Stop; Continue Counting with `-resume`;
    the disk watch; plain failures (`failure.rs`); the alignments' and work
    folder's sizes with Delete asked in their rows (`outputs.rs`); rows in
    Sandhill's Files (`storage.rs`);
  - keeps an aligner index once per device with a build lock, a lease while
    a run uses it and a receipt (`index.rs`);
  - its tests: a stand-in Nextflow that plays back a run, a tiny real
    Nextflow pipeline of Sandhill's own, and nf-core's stub run only when
    asked (`tests.rs`, `real_tests.rs`).
- **What in it is RNA-seq's alone,** and needs an ATAC counterpart:
  - the one pin, `assets/quick/nf-core-rnaseq.json`, loaded as a single
    global (`pipeline/mod.rs`);
  - the sample sheet's columns (`sample,fastq_1,fastq_2,strandedness`) and
    the parameters (`gencode`, `star_index`) in `files.rs`;
  - the table that maps nf-core/rnaseq's step names to the page's rows
    (`classify` in `state.rs`);
  - the server line of 16 cores, 64 GB and about 500 GB (`pipeline/plan.rs`),
    set by STAR's memory;
  - the kept index's name and receipt, which carry STAR's version;
  - the hand-over of gene counts (`handover.rs`) and Read quality's readers
    of STAR, RSeQC and Qualimap files (`quality.rs`).
- **Your reads** (`find.rs`): Illumina's names, lanes, runs, pairs, index
  reads set aside, two kinds of sample sheet, reads linked into
  `data/reads/` and never copied. Rules already differ by kind of analysis
  (bulk and single-cell).
- **The reference folder** (`reference.rs`, `reference/`): GENCODE 50 for
  human and M39 for mouse, with checked downloads that include the
  primary-assembly genome FASTA and the all-regions GTF; a build lock per
  release; leases; Change… for the folder; Download on This Mac and Send
  for servers without internet; the filter that keeps only genes on the
  genome's own sequences (`reference/annotation.rs`, made for
  single-cell); and small pinned downloads of another kind, 10x's barcode
  lists, a model for the problem-region lists.
- **The guided bulk steps in R** (`crates/daemon/src/quick/guided.rs`,
  `assets/quick/quick.R`): Your samples; Quality check (library sizes,
  distributions, PCA, correlation); Find changed genes (DESeq2, edgeR or
  limma-voom, designs of one or two factors, batch handling, an adjusted p
  and a log2 fold change cut-off); Pathways (clusterProfiler, g:Profiler or
  fgsea through PubOmixR); Report. Each reads the files the step before
  saved.
- **The Viewer** opens HTML reports; MultiQC is the named case, and
  ataqv's report is the same kind of file.
- **The kinds of analysis** are `BulkRnaseq` and `SingleCell`
  (`crates/proto/src/guided.rs`). This plan adds a third.
- **Not there:** anything that knows a genome region (BED files, peaks,
  tracks), a genome browser, and motif or nearest-gene tools.

## The short answer

1. **The peaks come from nf-core/atacseq, on servers, through the runner
   built for nf-core/rnaseq.** The runner learns to carry more than one
   pinned pipeline. Nothing new is installed beyond what the full RNA-seq
   pipeline already installs.
2. **Sandhill uses 2.2.0dev at one tested commit**, as Juanjose chose on
   2026-11-29. The [stub check](#phase-1-startup-check-2026-11-29)
   passed on Sandhill's Nextflow 26.10.7 with its default syntax checker.
3. **No Mac way in these phases.** ATAC reads must be aligned to the
   genome; there is no shortcut like Salmon's. The tools exist for Apple
   silicon, but a Mac way would be a second pipeline of Sandhill's own,
   kept in step with nf-core by hand (question 1).
4. **nf-core's default settings, with narrow peaks as the one change.**
   Sandhill supplies what nf-core needs for a reference it doesn't know:
   GENCODE's genome and annotation, ENCODE's problem-region list, the
   effective genome size, the name of the mitochondrial chromosome and
   ENCODE's list of gene starts.
5. **The reference stays GENCODE 50 and M39.** The first run on a server
   builds BWA's index and Sandhill keeps it, as it keeps STAR's. Human
   uses ENCODE's GRCh38 problem-region list, the same file nf-core bundles.
   ENCODE has none for mouse GRCm39, so mouse uses a published list made
   with ENCODE's method (question 5).
6. **Groups and replicates are named in Your reads, before the run,**
   because nf-core/atacseq uses them to merge each group's replicates into
   one track. This differs from RNA-seq, where groups are named while the
   reads are counted (question 4).
7. **Read quality judges each sample by ENCODE's ATAC-seq standards:**
   usable fragments, alignment rate, duplicates, mitochondrial reads, the
   fragment-size pattern, TSS enrichment and FRiP, each with its pass mark
   and where the mark comes from.
8. **The Guide after the peaks is in R, as bulk RNA-seq's is:** Your
   samples, Quality check, Nearby genes (ChIPseeker), Find changed regions
   (DESeq2 on the consensus counts, normalised as DiffBind does by
   default), Motifs (monaLisa with JASPAR 2024), Pathways (the existing
   step, on the genes near changed regions) and Report.
9. **Seeing the signal:** nf-core's bigWig tracks, an IGV session that
   Sandhill writes, Open in IGV on this Mac (copying only the tracks from a
   server), and figures in the Guide.
10. **The other three assays come later,** each in a plan of its own, on a
    shared "peaks" Guide (section 9).
11. **Three phases,** each ending with Juanjose opening public human data
    on the lab server, with written gates: ENCODE's own numbers for phase
    1, a published androgen experiment for phase 2.

## 1. Where it runs

**Recommended: on a connected server only, the one holding the reads, as
for the full RNA-seq pipeline.** Start an Analysis gets the same "Count
on:" row; this Mac isn't offered, by the settled rule for nf-core
pipelines. The Guide after the peaks runs where the analysis is, in its R,
as every Guide does. Opening the tracks in IGV happens on the Mac
(section 8).

**What the server must have** (checked before anything starts, from the
numbers the background program already reports):

| | Least (**estimate**) | Comfortable (**estimate**) |
|---|---|---|
| System | Intel/AMD Linux (ARM Linux is refused at Connect) | the same |
| Cores | 8 | 16 |
| Memory | 32 GB | 64 GB |
| Containers | Apptainer or Singularity, else Docker this account may use (as approved) | the same |
| Network | GitHub, Nextflow's plugin registry, and the image registries at Seqera, Galaxy and Quay | the same |
| Rights | an ordinary account, no administrator password | the same |

**Why lower than RNA-seq's line.** The full RNA-seq pipeline's 64 GB came
from STAR, which keeps a 30 GB index in memory. BWA, nf-core/atacseq's
default aligner, peaked at 7.40–7.93 GB of resident memory per sample on the
lab server (**measured**). Building its index peaked at 4.66 GB. Picard's
duplicate marking had the highest individual task peak, 28.99 GB in the
merged K562 group.
nf-core's steps still ask for up to 12 cores and 72 GB, one kind for 200 GB
(**read**, 2.1.2's `conf/base.config`), and the limits file caps them at
the server's size. One known exception: 2.1.2 sorts each group's merged
coverage in memory (`bedtools sort`), which one user measured at "80-120Gb
in total" for GRCh38 (**read**, nf-core/atacseq issue 344). The
development version fixes it, and the pinned 2.2.0dev commit has the fix
(phase 1 startup check); section 5's Continue Without Group Tracks stays
for a group that still runs out of memory.
The [phase 1 run](#phase-1-on-the-lab-server-2026-12-06) measured one server
with 16 physical cores, 32 logical CPUs and 132.61 GB of usable RAM. The
8-core, 32-GB review line is still provisional.

**Free disk.** Phase 1 occupied 238.49 GB for work and results with
18.60 GB of compressed inputs already on the server. The kept BWA index
and tools' images used another 9.91 GB.

**A typical study** of 6 samples (2 groups of 3) with 50 million read
pairs each, about 30 GB of compressed reads. The first estimate was 200 GB
free and 12 to 24 hours on a 16-core server; phase 1 exceeded that disk
estimate with four smaller samples. Scaled from phase 1's measurements as
LNCaP's is in section 11 (**estimate**, 2026-12-06): about 400 GB free for
work and results, and about 6 to 7 hours on a server like the lab's (2×100
reads, so the alignments grow with the read pairs, about 1.9 times
phase 1's). A measured six-sample run will replace it.

**What a server doesn't need:** an administrator, R or Python of the
person's own (the analysis's R is set up as for every Guide), a scheduler.

**A cluster's login node** gets the approved line and its tick ("I'm
allowed to run this here"); clusters stay in a plan of their own, as
approved for RNA-seq.

## 2. Getting the peaks: nf-core/atacseq

### The pipeline and its release

nf-core/atacseq is the community's ATAC-seq pipeline, under the MIT licence
(**read**). Its steps, from its README (**read**): FastQC; Trim Galore;
alignment with BWA (the default), Bowtie2, Chromap or STAR; Picard to merge
a sample's lanes and runs and mark duplicates; filters (below); Picard's
metrics; bigWig tracks "scaled to 1 million mapped reads"; deepTools'
profile at genes and its fingerprint; MACS2 peaks; HOMER's annotation of
the peaks; consensus regions with BEDTools and their counts with
featureCounts; DESeq2's PCA and clustering; ataqv's ATAC-seq report; the
same again on each group's merged replicates; an IGV session file; and
MultiQC.

**Releases** (**read**, GitHub): 2.1.2 on 2023-08-07 (its changelog says
2022-08-07, which can't be right, since 2.0 is dated 2022-11-30), 2.1.1
and 2.1.0 on 2023-07-21, 2.0 on 2022-11-30. Its development version,
"2.2.0dev", had commits through October 2026 and proposed fixes waiting in
November 2026 (**read**). It brings MACS3 3.0.4 in place of MACS2 2.2.7.1,
newer Bowtie2, BWA, Picard, samtools and Trim Galore, code that passes
Nextflow's stricter checker, an optional Tn5 shift, and fixes for the
faults below (**read**, its changelog). Its "2.2" milestone has five open
issues and no date (**read**).

**Approved: pin 2.2.0dev by its commit** and move to 2.2.0 once it is
released and passes Sandhill's checks (answer 2). The exact revision and
its startup check are [recorded below](#phase-1-startup-check-2026-11-29).

### What the original 2.1.2 recommendation depended on

- `sandhill-nextflow` holds Nextflow 26.10.7. 2.1.2 asks for
  `!>=23.04.0` (**read**, its `nextflow.config`), so the version is
  allowed.
- **The syntax checker.** "In Nextflow 26.04 and later, the strict parser
  is enabled by default. You can disable it by setting `NXF_SYNTAX_PARSER`
  to `v1`"; and "In the future, the legacy parser will be removed"
  (**read**, Nextflow's strict-syntax page). 2.1.2 was written before it:
  the development version lists "Make pipeline code compliant with strict
  Nextflow v2 syntax parser" (**read**). So 2.1.2's run script sets
  `NXF_SYNTAX_PARSER=v1`, only in that script; nf-core/rnaseq's runs stay
  as they are.
- **The plugin.** 2.1.2 names the `nf-validation` plugin without a version
  (**read**). That plugin has been archived: "renamed to nf-schema… will
  not receive any future updates". Its last version, 1.1.4 of 2024-08-07,
  declares `Plugin-Requires: >=22.10.0` (**read**). Nextflow 26.10 fetches
  plugins from `registry.nextflow.io` (**read**, its 26.10 notes), and that
  registry still serves nf-validation, 1.1.4 being its newest of 13
  releases (**read**, the registry's record). Whether it works on 26.10.7
  isn't known.
- **What 26.10 removed** (`-with-weblog`, the `echo` directive; **read**)
  and deprecated (a step's `when:`, which nf-core's modules use) is checked
  in the same run.
- **Evidence for the newer line:** the development version's own tests
  passed "12/12 tests… on Nextflow 25.10.4 and 12/12 on 26.10.5"
  (**read**, its pull request 476).

The approved 2.2.0dev pin takes the same startup check on Nextflow 26.10.7
with Sandhill's sheet, parameters and limits. The gate passes when
nf-core accepts the files and starts its steps, as with RNA-seq. Its
test profile supplies yeast by default, so Sandhill points it at small
published human fixtures for this check.

### What it makes

The pinned workflow publishes under `results/pipeline/` once Sandhill
points `outdir` there (`bwa/` is the aligner's folder):

| What | Where | Used by Sandhill for |
|---|---|---|
| Filtered alignments per sample (lanes and runs merged) | `bwa/merged_library/*.mLb.clN.sorted.bam` and `.bai` | kept; the usable-fragment count |
| Alignment numbers | `bwa/library/samtools_stats/`, `bwa/merged_library/samtools_stats/`, `picard_metrics/` | Read quality |
| Tracks per sample, "scaled to 1 million mapped reads" | `bwa/merged_library/bigwig/*.bigWig` | seeing the signal |
| Each sample's peaks, with summits when narrow | `bwa/merged_library/macs3/narrow_peak/*_peaks.narrowPeak` | Read quality, IGV |
| Consensus regions and their counts | `…/macs3/narrow_peak/consensus/*.bed`, `*.featureCounts.tsv`, `*.featureCounts.tsv.summary` | the hand-over and FRiP |
| HOMER's nearest-gene annotation | `…/narrow_peak/*.annotatePeaks.txt`, `consensus/*.annotatePeaks.txt` | not used (section 7) |
| DESeq2's PCA and sample distances | `…/consensus/deseq2/` | not used; the Quality check draws its own |
| ataqv's numbers and report | `bwa/merged_library/ataqv/narrow_peak/`, `html/` | Read quality, the Viewer |
| deepTools' profiles at genes and gene starts, fingerprint | `bwa/merged_library/deeptools/` | Read quality's figure |
| The same per group (merged replicates) | `bwa/merged_replicate/` (`.mRp.` files) | group tracks |
| IGV session | `igv/narrow_peak/igv_session.xml` | not used; Sandhill writes its own (section 8) |
| A copy of the genome | `genome/` | Motifs reads sequences from it |
| MultiQC | `multiqc/narrow_peak/multiqc_report.html` | the Viewer |

**What it doesn't make:** a table of differential regions. Its README
lists "Differential accessibility analysis", but the outputs are DESeq2's
PCA, clustering, saved object and size factors only, a script "to get an
idea of the reproducibility within the experiment" (**read**). Nor motifs,
pathways or figures of the changed regions. Those are the Guide's work.

**Its filters** (**read**, README): reads on mitochondrial DNA, on problem
regions, marked as duplicates, not primary, unmapped, placed at several
places, with more than 4 mismatches, soft-clipped, with an insert over
2 kb, with mates on different chromosomes or not facing each other, and
pairs where one mate failed. Duplicates are marked at the library level
and removed in the filtered files.

### Its settings

**Approved: nf-core's defaults, with narrow peaks** (answer 3).
The pinned defaults include BWA, removal of mitochondrial, duplicate and
multi-placed reads, and MACS3 with `--keep-dup all
--nomodel`, and with `--broad --broad-cutoff 0.1` unless `--narrow_peak`;
consensus regions from the union of every sample's peaks
(`min_reps_consensus` 1); Preseq off; DESeq2's `vst`.

**Narrow peaks.** ENCODE's ATAC-seq pipeline calls "Punctuate peaks
(narrowPeaks)" (**read**), MACS3's own ATAC-seq examples are narrow calls
(**read**), and narrow peaks carry summits, which the Motifs step uses.
Cost: one change from nf-core's defaults, said in the methods.

**The aligner stays BWA,** nf-core's default. ENCODE's pipeline uses
Bowtie2 (**read**), which is likely faster on short reads (**estimate**);
question 3 offers it.

**The files Sandhill writes,** as for nf-core/rnaseq, shown behind Show the
Files and runnable without Sandhill:
- `samplesheet.csv` in nf-core/atacseq's columns (section 4);
- `params.yaml`: `input`, `outdir`, `fasta`, `gtf` (filtered to the
  genome's sequences, section 3), `blacklist`, `mito_name: chrM`,
  `macs_gsize`, `tss_bed`, `narrow_peak: true`, `save_reference: true`, the
  kept `bwa_index` when present, and `multiqc_title`;
- `sandhill.config`, the limits file, with Nextflow's `resourceLimits`;
- `run-pipeline.sh`, with the pinned commit and `NXF_SYNTAX_PARSER=v2`.

**The effective genome size, always passed.** MACS2 needs the size of the
genome reads can be placed on. For a genome that isn't one of nf-core's
own, 2.1.2's help says "if this parameter is not specified then the MACS2
peak-calling and differential analysis will be skipped" (**read**).
Sandhill passes deepTools' value for the read length, made with the same
k-mer method nf-core uses when given `--read_length` (**read**):

| Read length | GRCh38 | GRCm39 |
|---:|---:|---:|
| 50 | 2,708,135,512 | 2,309,746,861 |
| 75 | 2,765,133,945 | 2,410,055,689 |
| 100 | 2,820,945,813 | 2,468,088,461 |
| 150 | 2,884,242,992 | 2,495,461,690 |
| 200 | 2,909,040,054 | 2,521,902,382 |
| 250 | 2,919,128,283 | 2,538,633,971 |

The row used is the largest not above the reads' length, and 50 for
shorter reads. MACS3's own page says "A slight difference in the number
won't cause a big difference of peak calls" (**read**). For the other
species and own files, Sandhill uses the genome's count of non-N bases,
deepTools' first method (never tested, by the human-and-mouse rule).

### Two faults in 2.1.2, and what Sandhill does about them

- **FRiP counted once per peak a read touches.** nf-core counts reads in
  peaks with `intersectBed … -bed -c -f 0.20` and sums the last column, "so
  the sum counts read–peak pairs rather than reads… which can push FRiP
  above 1.0" (**read**, nf-core/atacseq's pull request 459, a proposed fix
  not yet merged; 2.1.2's code has the same line, **read**). ataqv does the
  same: its count of good reads in peaks grows once for every peak a read
  overlaps (**read**, `Peaks.cpp`). So Sandhill uses neither, and takes
  FRiP as DiffBind reports it: each sample's fragments in the consensus
  regions, from featureCounts' summary (section 6).
- **Consensus regions one base too long.** The BED start, counted from 0,
  is written as the SAF start, counted from 1, so a read ending exactly at
  a region's first base is counted (**read**, pull request 476, also
  waiting). The effect on counts is negligible; the risks section names it.

### A Mac way? (question 1)

- **No shortcut.** Salmon counts RNA reads against transcripts without
  aligning them; peaks are places on the genome, so ATAC reads must be
  aligned to it.
- **The tools exist for Apple silicon** (**read**, bioconda's records):
  Bowtie2 2.5.5, samtools 1.25, MACS3 3.1.0, BEDTools 2.31.1, deepTools
  4.1.0, ataqv 1.3.1, featureCounts in subread 2.1.1, bedGraphToBigWig 502,
  and Picard 3.5.0 (Java, any system). Preseq 3.2.0 has no Apple-silicon
  build.
- **Memory isn't the problem:** Bowtie2's footprint "for the human genome
  … is typically around 3.2 gigabytes of RAM" (**read**). MACS3 runs its
  chromosomes one after another on a Mac: "macOS and other unsupported host
  contexts use the serial chromosome loops" (**read**).
- **Per sample of 50 million pairs on an Apple-silicon Mac with 8 fast
  cores** (**estimates**): Bowtie2 about 1 to 1.5 hours, at about 4 to 6 GB
  of memory with sorting; filtering and duplicates about 15 minutes; MACS3
  15 to 30 minutes; about 10 GB of temporary disk and 3 GB kept. Bowtie2's
  human index once: 1 to 3 hours to build, about 4 GB on disk. A 6-sample
  study: 8 to 12 hours on a 16 GB Mac.
- **What it would cost Sandhill:** its own script of about 15 steps copying
  nf-core's filters and quality numbers, Read quality made from different
  files, its own tests, and a second answer to explain whenever it differs
  from nf-core's. None of it carries over to ChIP-seq or CUT&RUN, which have
  their own nf-core pipelines.
- **What it would give:** laptops and servers without containers; and
  Sandhill's checks could run it end to end on a tiny genome, which they
  can't do with nf-core's containers.
- **Recommended: not in these phases.** Decide after phase 3 whether
  Juanjose's colleagues without such a server need it.

## 3. The reference

| | Human | Mouse |
|---|---|---|
| Release (as today) | GENCODE 50, GRCh38.p14 | GENCODE M39, GRCm39 |
| Genome, primary assembly (already pinned) | 845.64 MB | 774.68 MB |
| Annotation, all-regions GTF (already pinned) | 128.72 MB | 91.74 MB |
| Annotation passed to nf-core | filtered to the genome's own sequences | the same |
| BWA's index | built by the first run, then kept (about 5.5 GB, 1 to 2 hours; **estimate**) | the same |
| Problem regions | ENCODE's GRCh38 list, ENCFF356LFX, 910 regions | excluderanges' GRCm39 list, 3,147 regions (question 5) |
| Gene starts for TSS enrichment | ENCODE's GRCh38 list, ENCFF766FGL, 19,899 genes | made from GENCODE M39 the same way |
| Effective genome size | deepTools, by read length | the same |
| Mitochondrial chromosome | `chrM` | `chrM` |

**Why filter the annotation.** The all-regions GTF names genes on patches
and alternative versions of chromosomes that the primary-assembly genome
doesn't have. nf-core makes its gene and gene-start files from the GTF;
filtering keeps them on sequences the reads are aligned to. Sandhill
already does this for single-cell (`reference/annotation.rs`).

**BWA's index, once per server.** As approved for STAR's: the first run
passes `--save_reference`; once that step has finished and the saved copy
matches, Sandhill moves it into the release folder as its own entry
(`bwa-0.7.19-atacseq-2.2.0dev`, with a receipt), and later runs pass
`--bwa_index`. It uses the same build lock and leases as STAR. Drawing the
Storage row and Remove is later work.

**The human problem-region list.** ENCODE's "GRCh38 unified" exclusion
list, ENCFF356LFX, released in 2020 in ENCODE's DAC exclusion list set
ENCSR636HFF; 8,211 bytes, MD5 `393688b4f06c9ce26165d47433dd8c37`
(**read**, ENCODE's records). It is the list ENCODE's current ATAC-seq
pipeline uses for GRCh38 (**read**, its `build_genome_data.sh`), and the
list nf-core/atacseq 2.1.2 bundles for GRCh38 as
`assets/blacklists/v3.0/hg38-blacklist.v3.bed` (**read**, its usage page
and `igenomes.config`). The two files are identical once unpacked (checked:
the same SHA-256, 910 regions). Its sequence names are `chr1` to `chr22`,
`chrX` and `chrY`, as in GENCODE's genome (checked). The Boyle lab's older
v2 lists (hg38 and mm10 among them, last changed in 2019) are the ones the
ENCODE Blacklist paper describes (Amemiya, Kundaje and Boyle, Scientific
Reports 2019; **read**).

**Mouse GRCm39 has no ENCODE list.** ENCODE's mouse lists are for mm10 and
mm9 (**read**, ENCSR064IDX), the Boyle lab's for mm10 (**read**), and
nf-core bundles none for GRCm39 (**read**). The excluderanges project
(Ogata and others, Bioinformatics 2023; its code under MIT) published
`mm39.excluderanges`, "Defined by the Boyle-Lab/Blacklist software, High
Signal and Low Mappability regions", 3,147 regions (**read**, its README),
on Zenodo: record 21480958, CC BY 4.0, `mm39.excluderanges.rds`, 21,010
bytes, MD5 `31fb7836575fd41f4f5e213f2fbebf1e` (**read**). It is an R object,
not a BED file; BEDbase's copy answered "not found" on 2026-11-28.
Recommended (question 5): the builder turns it into a BED once, with R's
GenomicRanges, and Sandhill ships that BED with its notice. Juanjose tests
mouse himself.

**The gene starts.** ENCODE says its TSS cut-offs "are dependent on the
reference files used" (**read**). So for human Sandhill passes ENCODE's own
GRCh38 list as `--tss_bed`: ENCFF766FGL,
`hg38_gencode_v29_tss_unique.zero_based.bed.gz`, one start per gene on the
main chromosomes, 19,899 lines, 241,212 bytes, MD5
`d108aa2a392ce5dd207fb8769a6e8240` (**read** and checked). ENCODE's
pipeline names ENCFF493CCB, the same genes with each start one base away
(**read**, checked); "zero_based" in the newer file's name says which one
was corrected. ataqv and deepTools use the passed list. For mouse, Sandhill
makes the same kind of list from GENCODE M39, one start per protein-coding
gene; 19,899 is about the number of protein-coding genes in GENCODE, which
suggests how ENCODE made its list (an inference, not read). The way of
making it is checked on human only: Sandhill makes the human list the same
way from GENCODE 50 and compares it with ENCODE's. The mouse list is made,
never tested on mouse data (the human-and-mouse rule; Juanjose tests mouse
himself), and the mouse cut-offs are proposals.

**Shipped inside Sandhill, not downloaded.** The three small files, about
330 KB together, ship with Sandhill, each with its source, checksum and
terms. A server without internet then needs nothing beyond the genome and
annotation it already gets through Download on This Mac and Send. ENCODE:
"External data users may freely download, analyze and publish results
based on any ENCODE data without restrictions" (**read**). excluderanges:
CC BY 4.0, which asks for credit in the notice.

**Where it is kept:** the release folder (`~/.sandhill/references/human-50/`
or where Change… put it) gains the BWA index entry and the three files.
Each analysis records which ones it used, and its methods name them.

## 4. Your reads for ATAC-seq

- **Paired-end expected.** The fragment sizes and the nucleosome check
  need both ends. Single-end libraries still run (nf-core takes both,
  **read**), with one line saying those checks are missing; their reads
  are extended to 200 bases for the tracks (nf-core's `fragment_size`,
  **read**).
- **Groups and replicates, named here, before the run** (recommended,
  question 4). nf-core/atacseq's sheet is `sample,fastq_1,fastq_2,replicate`:
  `sample` is the experimental group, `replicate` counts its biological
  replicates from 1, and a replicate's lanes or re-sequencing are more rows
  with the same group and replicate (**read**, its usage page). nf-core
  uses the groups to merge each group's replicates into one track and one
  peak set. So the sample table gains Group and Replicate columns, guessed
  from the names (`WT_1`, `WT_2`, `KO_1` give groups WT and KO), shown and
  editable before the run.
  - **At least two replicates per group,** as ENCODE asks: "Experiments
    should have two or more biological replicates" (**read**). A group of
    one runs, with a line that Find changed regions can't test it.
  - **Names.** nf-core turns spaces into underscores and adds `_REP1`, and
    `_T1` for runs (**read**); featureCounts names its columns after the
    alignment files. Sandhill keeps the map from the person's names to
    nf-core's and back, so the Guide shows the person's names.
  - **Changing groups after the run** doesn't change the pipeline's
    results; Your samples can still change the factors the Guide uses. One
    line says that new group tracks would need a new run.
- **Controls** (input DNA) aren't used in ATAC-seq; nf-core's
  `--with_control` stays off.
- **Sample sheets:** Sandhill's own kind (a sample column and conditions;
  the first condition becomes the group), or an nf-core/atacseq sheet used
  as written. Sandhill writes `samplesheet.csv` in nf-core's columns either
  way.
- **Read length,** read from the first reads, sets the effective genome
  size; under 45 bases is a warning, ENCODE's minimum (**read**).
- **Before the long part:** a facility's checksum list, pairs, file kinds
  and read length are checked first. The quick count's quick check needs
  Salmon, so, as for the full RNA-seq pipeline, nf-core's first steps
  (FastQC) check the rest.
- **The organism:** Human and Mouse; Other… keeps zebrafish, rat and own
  files, never tested.

## 5. While it runs

The full pipeline's page with ATAC's rows uses a mapping from the pinned
pipeline's step names, as for nf-core/rnaseq:
- **the top line:** "4 of 6 samples done · 2 aligning · 5h 20m so far",
  the time left only once samples have finished;
- **setting-up lines** while they matter: `sandhill-nextflow`, the
  pipeline, the tools' images, preparing the reference, building BWA's
  index (once on this server);
- **a row per sample:** Waiting, Checking the reads (FastQC), Trimming,
  Aligning (BWA), Filtering (merging, duplicates, the filters), Finding
  peaks (MACS3), Measuring quality (Picard, ataqv, deepTools, the track),
  Done with its usable fragments and peaks, or Failed with the reason;
- **the study's rows:** One track per group, Consensus regions and counts,
  Comparing the samples, Making the report.

Stop, picking up again with `-resume`, the disk watch, Recent and the
macOS notification work as approved for the full RNA-seq pipeline.

**Failures** that are new for ATAC-seq; the rest are the full RNA-seq
pipeline's table:

| What happened | What Sandhill offers |
|---|---|
| A sample has almost no reads left after trimming (nf-core removes samples under `min_trimmed_reads`, 10,000, "from further processing"; **read**) | The sample named; Leave Out a Sample… |
| MACS3 finds no peaks in a sample: "No open places were found in KO_2. Its reads may be mostly background." | Look at Read quality and Leave Out a Sample… |
| A group's merged track runs out of memory: "Making one track for WT ran out of memory." | Continue Without Group Tracks (`--skip_merged_replicate_bigwig`), reusing finished steps |
| The stub-run problems (parser, plugin) if a later pin hits them | Check and Repair; Show Log |

## 6. When it ends: the hand-over and Read quality

### The hand-over

Sandhill writes, in the analysis:
- `results/peaks/regions.bed`: the consensus regions, each named by its
  place (`chr1:10001-10500`) instead of nf-core's `Interval_N`, which
  changes between runs, with the strongest summit inside it;
- `results/peaks/region_counts.tsv`: `region_id`, then a column per
  sample in the person's names; featureCounts' whole numbers, so nothing is
  rounded;
- `results/peaks/library_sizes.tsv`: each sample's usable fragments, from
  the filtered alignments' counts, for normalising (section 7);
- links to nf-core's per-sample peaks, tracks, alignments, MultiQC and
  ataqv's report.

The region counts become the analysis's counts input, as the gene counts
do for RNA-seq; since phase 4b the record names which table is in use, so
a third kind of table needs no new mechanism.

### Read quality

| Measure | From | Pass mark | Where the mark comes from |
|---|---|---|---|
| Read pairs | Trim Galore's and FastQC's reports | shown | — |
| Alignment rate | samtools flagstat of the library alignments | ideal above 95%, acceptable above 80%; a warning under 80% | ENCODE: "greater than 95%, though values >80% may be acceptable" (**read**). ENCODE's pipeline aligns with Bowtie2; BWA places almost every read somewhere, so this mark is easy to pass and says little about the organism |
| Uniquely placed share | ataqv: read pairs placed in proper pairs with mapping quality 30 or more (field names checked when building) | under 50% the step asks whether the organism is right | proposed, in place of the alignment rate for this question |
| Usable fragments (after nf-core's filters) | flagstat of `*.mLb.clN` | 25 million per replicate; a note between 10 and 25 million, a warning under 10 million | ENCODE: "25 million non-duplicate, non-mitochondrial aligned reads for single-end sequencing and 50 million for paired-ended sequencing (i.e. 25 million fragments…)" (**read**); the 10 million line proposed |
| Mitochondrial share | ataqv, on the alignments before filtering | shown, never a warning by itself; its cost shows in usable fragments | nf-core: some cell types and tissues give "typically 20–80%" (**read**) |
| Duplicates (a stand-in for library complexity) | ataqv: duplicates among reads on the autosomes (`duplicate_autosomal_reads` of `total_autosomal_reads`, **read**, its source) | 1 minus that share, against ENCODE's ATAC bands for NRF: ideal above 0.9, acceptable 0.7 to 0.9, concerning under 0.7 | ENCODE's ATAC-seq library complexity table (**read**). Its real measures (NRF, PBC1, PBC2) need the read positions before duplicates are removed, which nf-core neither keeps nor computes; the step says this is a stand-in. Autosomes only, because mitochondrial DNA is small and heavily duplicated and would make a sample look worse than it is |
| Fragment sizes | Picard's insert sizes, and ataqv's | a nucleosome-free peak under 100 bases and a mononucleosome bump between 147 and 294 bases | ENCODE: both "must be present" (**read**); Sandhill's rule for "present" (a local high in each range) proposed and tried on phase 1's data |
| TSS enrichment | ENCODE v1.8.0 on nf-core's filtered, deduplicated BAM and the shipped gene starts. Shift the reads towards their cut sites, take 400 bins over 2 kb on either side, divide by the background in the outer 100 bases at each end, and report the highest bin | Human: concerning under 5, acceptable 5 to 7, ideal above 7. Mouse: ENCODE's mm10 bands of 10 to 15 acceptable and above 15 ideal, proposed and untested for GRCm39 | [ENCODE's bands](https://www.encodeproject.org/atac-seq/#standards) and [v1.8.0 calculation](https://github.com/ENCODE-DCC/atac-seq-pipeline/blob/v1.8.0/src/encode_task_tss_enrich.py#L51-L100) |
| FRiP | featureCounts' summary on the consensus regions: fragments assigned, out of all it read, as DiffBind reports FRiP | ideal above 0.3, acceptable above 0.2; a warning under 0.2 (proposed for this measure) | ENCODE: "should be >0.3, though values greater than 0.2 are acceptable" (**read**), but on its own reproducible peaks; that the summary counts each fragment once is checked when building |
| Peaks per sample | MACS3 | shown; a warning under a third of the study's median, the Quality check's rule for library sizes | ENCODE's numbers (more than 150,000 replicated, 70,000 IDR peaks; **read**) describe its own pooled and reproducible sets made with a looser cut-off: shown as context, not used as a pass mark |
| Replicates agreeing | the Quality check's PCA and correlation on the region counts | the Quality check's rules | ENCODE uses IDR, which nf-core doesn't compute |

ataqv gets each sample's alignments with duplicates marked but nothing yet
filtered, its own peaks, the gene starts and the mitochondrial name
(**read**, 2.1.2's workflow), so one file per sample gives the mitochondrial,
nonduplicate and high-quality shares. The ataqv report keeps its own
calculations. Read quality's TSS score uses the ENCODE calculation
(question 779, 2026-12-06) and its FRiP uses featureCounts.

The TSS calculation uses the pysam already in nf-core's pinned deepTools
image, the published BAM and index, and the gene starts passed to the
pipeline. It runs when Read quality is prepared and when a saved analysis
with a legacy score is opened. The four finished human libraries scored
30.30, 23.61, 22.11 and 18.71 against ENCODE's 29.60, 23.12, 21.90 and
18.51 in GM12878 replicate order followed by K562 replicate order. Each
was ideal and within 2.4% of ENCODE. A small indexed alignment with a
known peak-to-background ratio of 8 scored 8.

**Figures:** fragment sizes per sample, signal around gene starts
(deepTools' profile), usable fragments per sample and FRiP per sample.
**Open the Full Report** shows MultiQC's page, and ataqv's report beside it,
in the Viewer.

**What to look at,** in the step's own words, and the cut-offs above, are
proposals Juanjose reads and approves before phase 1 ships, as for every
step. Each warning names the sample and offers Leave Out a Sample….

**What is kept, and cleaning.** The filtered alignments, per sample and per
group, are kept and listed with their size, with Delete the Alignments…
asked in their row, as approved. Deleting the work folder is offered as
approved (194.02 GB, 10.43 times the compressed reads on the phase 1 run).
nf-core's copy of the genome in `genome/` (3.15 GB on that run) stays while
the Motifs step needs it and is listed with its size.

## 7. The Guide after the peaks

### In R only

Bulk RNA-seq's Guide is R only, as settled, and the tools for regions are
Bioconductor's. Python has no maintained tool for peaks and motifs that
Sandhill could stand behind as readily (**estimate**). Question 13.

### The steps

**Your samples.** Groups and replicates come from Your reads; other factors
(batch, donor) are added as today, with Levels and the Keep tick.

**Quality check.** The existing bulk step on the region counts: usable
fragments as library sizes, distributions, PCA and the correlation heatmap,
plus each sample's share of reads in regions.

**Nearby genes.** ChIPseeker's `annotatePeak` with a gene table Sandhill
builds once per server from the same GENCODE annotation and keeps in the
reference release folder beside BWA's index, with its lock and receipt
(question 788) (`txdbmaker::makeTxDbFromGFF`;
`makeTxDb*` moved out of GenomicFeatures, **read**). For each region: the
nearest gene (its ID, and its symbol from the annotation), the distance to
its start, and where the region falls: promoter, 5′ or 3′ UTR, exon,
intron, downstream or between genes, in ChIPseeker's order of priority; a
promoter is 3 kb either side of a gene start, its default (**read**).
Figures: the shares by place, and the distance to the nearest gene start.
It runs before Find changed regions, which labels regions by their nearest
gene. Why ChIPseeker and not the HOMER file nf-core already writes:
question 8.

**Find changed regions.** The existing Find changed genes, on regions:
- **DESeq2 by default,** with edgeR and limma-voom still offered, the same
  designs and batch handling.
- **Normalised by each sample's usable fragments** (the whole library) by
  default. That is DiffBind's own default, `DBA_NORM_LIB` with
  `DBA_LIBSIZE_FULL` (**read**), and DiffBind's guide advises "it is
  probably a good idea to avoid using the consensus count matrix (Reads in
  Peaks) for normalizing unless there is a good prior reason to expect
  balanced changes in binding" (**read**). "Reads in regions", DESeq2's
  own way, is a choice behind Change… for studies expected to change only a
  little.
- **An MA plot first,** so a person sees whether most regions sit on zero.
  Reske, Wilson and Chandler compared eight ways and found that
  "researchers should systematically compare multiple normalization methods
  before continuing with differential accessibility analysis", using MA
  plots to spot shifts (Epigenetics & Chromatin 2020; **read**).
- **Left out: normalising on background windows.** DiffBind's
  `background=TRUE` uses 15,000-base bins counted by csaw, which needs the
  alignments in R (**read**), and csaw has no Apple-silicon build on
  bioconda (**read**).
- **What changes from the gene version:** region IDs instead of gene IDs;
  no Add Gene Symbols and no organism package; labels from the nearest gene;
  "up" and "down" said as "opened" and "closed"; the heatmap of the most
  changed regions; the same cut-offs as genes (adjusted p below 0.05, and a
  log2 fold change above 1), settled by question 789.
- Why DESeq2 and not DiffBind or csaw: question 6.

**Motifs.** monaLisa, on the changed regions:
- the regions are put in five bins by their log2 fold change, the closed
  regions in two and the opened in three, so no bin mixes them, as
  monaLisa's `bin` does around zero (**read**; the phase 2 drawings,
  question 792); at most 2,000 regions are picked from each bin, the same
  way every time (question 790);
- each region's sequence is the 200 bases around its strongest summit,
  read from nf-core's genome copy with Biostrings; equal widths are what
  monaLisa recommends (**read**);
- the motifs are JASPAR 2024's core vertebrate motifs through TFBSTools
  (**read**);
- the test is monaLisa's own R method, which "follows the
  findMotifsGenome.pl tool from Homer version 4.11 … and gives very similar
  results" and "does not require the user to have the Homer tool"
  (**read**);
- the result is a heatmap of motifs enriched in each bin, and a table with
  each motif's transcription factor and adjusted p.

**Motifs against the genome** (Juanjose, 2026-12-07, Q903–Q908;
`docs/design/motifs-against-the-genome-plan.md`). Motifs by bin compares
the bins with each other, so a factor whose motif sits in every open
region (FOXA1 in LNCaP) never stands out there. The step also asks which
motifs are more common in the open regions than in the rest of the
genome, always, with no setting (Q907):
- 20,000 of the consensus regions on the chromosomes (sequences of at
  least 1 Mb), picked at random with the step's seed, the same ones every
  time (Q903); each read as the 200 bases around its summit;
- against monaLisa's genome background, which follows HOMER's: for each
  region two random stretches of the same length from the chromosomes
  outside the open regions (Q904), one of each two kept so that their GC
  content matches the regions', then weighed by GC; the same JASPAR 2024
  motifs (one per factor for human, Q888) and monaLisa's Fisher test,
  p-values adjusted for the motifs tested;
- the opened, unchanged and closed regions, up to 5,000 of each, tested
  the same way, in the table only (Q905);
- a second figure, "Motifs in all open regions, against the genome": for
  the 15 strongest rows, the share of regions with the motif against the
  share of genome stretches, and how many times more common; motifs that
  are nearly the same DNA word (monaLisa's motif similarity, 0.75 or more)
  share one row, named by their family or their factors (Q906);
- a second table, `motifs_vs_genome.csv`, every motif with its row; a
  line of the step's sentence, a slide and a script drawing the figure
  from that table; Motifs by bin gains the subtitle "Each bin against the
  other bins".

On LNCaP's 205,757 regions, as built, the whole Motifs step took 2 minutes
50 seconds and 8.6 GB on 4 cores (the genome is read into memory, about
3 GB), within the app's 10-minute wait; all regions would take 12 minutes
and 33 GB. The LNCaP gate passed: FOXA1's row (forkhead, 28 factors) came
first against the genome, FOXA1's own motif 11th of 816 at 2.4 times, and
AR first in the most-opened bin (2026-12-07).

JASPAR2024's package downloads JASPAR's database, 11,755,520 bytes, on first
use (**read**); Sandhill fetches it once into the analysis, after a line
saying so and its review, like Pathways' gene set libraries, so results
repeat offline. JASPAR's data are CC BY 4.0 (**read**). JASPAR 2026 is out
but has no Bioconductor package yet (**read**); Sandhill stays on 2024
until one exists. Why monaLisa: question 7.

**Pathways.** The existing step. Its gene lists are the genes nearest to
opened regions and the genes nearest to closed regions, each run apart;
the background is every gene nearest to a tested region. By default every
changed region gives its nearest gene; a choice keeps only regions within
the promoter distance of Nearby genes (question 791). GSEA isn't offered
for regions, since a region gives no ranking of genes (question 792).
Question 9 has the alternative (GREAT's method).

**Report.** The methods paragraph from the record: nf-core/atacseq
2.2.0dev at its pinned commit and settings (narrow peaks), BWA's version, the GENCODE release
and genome, the problem-region list, the effective genome size, the gene
starts, the samples left out and why, Read quality's numbers, then each
Guide step's packages and versions with their citations.

### Packages, versions and where they install

Into the analysis's R, on demand, asked first, as DESeq2 is today. Newest
now (**read**, Bioconductor 3.24 on R 4.6):

| Package | Version | Licence |
|---|---|---|
| DESeq2 | 1.54.0 | LGPL (>= 3) |
| ChIPseeker | 1.50.0 | Artistic-2.0 |
| txdbmaker | 1.9.0 | Artistic-2.0 |
| monaLisa | 1.20.0 | GPL (>= 3) |
| TFBSTools | 1.52.0 | GPL-2 |
| JASPAR2024 | 0.99.7 (data CC BY 4.0) | GPL-2 |

ChIPseeker always brings an hg19 gene package with it
(`TxDb.Hsapiens.UCSC.hg19.knownGene`), which Sandhill doesn't use
(**read**). In Sandhill's own R folder (micromamba and bioconda), bioconda's
recipes are at Bioconductor 3.22 on R 4.5; ChIPseeker, monaLisa and
JASPAR2024 are any-system packages there (**read**).

**On the device** (**estimates**): DESeq2 on 100,000 regions and 12
samples, under 2 GB and a few minutes; the gene table from GENCODE's
annotation, a few minutes and 2 to 4 GB, once per server and release
(question 788); monaLisa on 10,000 changed regions and about 800 motifs,
10 to 30 minutes on 4 cores and about 4 GB. Since at most 2,000 regions
are read from each of five bins (question 790), 10,000 is the most it
reads, whatever the study.

## 8. Seeing the signal

**What a person needs most,** in order:
1. To see that the experiment worked: reads piled up at gene starts, and
   the fragment-size pattern. Read quality's figures.
2. To see the result at a few places: each group's signal at the most
   changed regions and at a gene they care about. A figure in Find changed
   regions, drawn from the bigWig tracks; rtracklayer reads only the
   stretch it needs.
3. A browser picture for a paper, or a closer look: IGV.

**The tracks.** nf-core's bigWigs, per sample and per group, "scaled to 1
million mapped reads" (**read**), so samples compare by eye; each sample's
peaks, the consensus regions, and Sandhill's changed regions (opened red,
closed blue, as the volcano) as BED files. Each bigWig is about 150 to 400
MB (**estimate**).

**IGV** is a desktop app, "completely open for anyone to use under an MIT
open-source license" (**read**), at version 2.19 with 3.0 in beta
(**read**). nf-core's session file names files by their full paths on the
server and "will only work if the results are kept in the same place"
(**read**), and points at its genome copy. So Sandhill writes its own
session (`results/browser/igv_session.xml`): paths relative to the session,
IGV's own hg38 or mm39 genome named instead of a 3 GB copy, the group tracks
first, a colour per group, the changed regions, and the most changed
regions as a list to step through.

**Open in IGV** (recommended, question 10):
- **an analysis on this Mac:** opens the session in IGV; without IGV, one
  line says so with a link to IGV's download page. Sandhill doesn't install
  IGV.
- **an analysis on a server:** Copy the Tracks to This Mac (2.4 GB)…
  copies the bigWigs, the BED files and the session into a folder the
  person picks, asked first with the size, then opens them. The alignments
  stay on the server.

GENCODE's main chromosome names (`chr1`) match IGV's hg38; its scaffold
names don't (GENCODE `KI270302.1`, UCSC `chrUn_KI270302v1`;
**estimate**, checked in phase 3), so tracks on scaffolds may not draw.

**Not in this plan:** a genome browser inside Sandhill. igv.js (MIT,
version 3.8.9; **read**) could show the tracks in the Viewer, reading only
the stretch on screen, but it needs the daemon's file server to answer
partial reads and indexed annotation files: a plan of its own. That plan
is [a genome browser inside Sandhill](done/genome-browser-plan.md), written on
2026-12-07 after Juanjose asked for a browser of Sandhill's own in place
of IGV; Juanjose approved it on 2026-12-07 (Q940–Q947) and it replaces
answer 10 below.

## 9. Reuse for CUT&Tag, CUT&RUN and ChIP-seq

**Planned here: ATAC-seq only.** What the others would share, and where
they differ:

| | ATAC-seq (this plan) | ChIP-seq | CUT&RUN, CUT&Tag |
|---|---|---|---|
| nf-core pipeline, newest release | atacseq 2.1.2 (2023-08-07); Sandhill pins 2.2.0dev at `73155d2b` | chipseq 2.1.0 (2024-10-07; **read**) | cutandrun 3.2.2 (2024-02-01; **read**) |
| The runner | shared | shared | shared |
| Your reads | groups, replicates | plus antibody and control (input DNA) columns in its sheet (**read**) | plus an IgG control, optional (**read**) |
| Reference | GENCODE, problem regions, genome size, BWA's index | the same | the same, plus a spike-in genome, E. coli by default (**read**): another species, which needs Juanjose's word under the human-and-mouse rule |
| Peaks | narrow | narrow for transcription factors, broad for histone marks | SEACR by default (**read**), or MACS2 |
| Read quality | TSS enrichment, fragments, mitochondria, FRiP | FRiP, fingerprint, strand cross-correlation | FRiP, fragment sizes, the spike-in share |
| Normalising | library size | library size; controls handled by the peak caller | spike-in by default (**read**), else library size |
| The Guide | the peaks Guide | the same; motifs only for transcription factors | the same |

**Built once, in a reusable way, in this plan:** a runner that carries any
pinned nf-core pipeline (pin, sheet, parameters, step table, index kind,
hand-over and quality readers per pipeline); the problem-region lists and
genome sizes in the reference folder; the region hand-over
(`regions.bed`, `region_counts.tsv`, `library_sizes.tsv`); Nearby genes,
Find changed regions, Motifs and Pathways on regions; the IGV session
writer. **Different for each:** the pin, the sheet's columns, the step
table, Read quality's readers and marks, and the normalising choices.

## 10. The screens

Following the FASTQ drawings (`docs/design/ui/fastq-bulk/` and
`fastq-nfcore/`) wherever a screen has a twin. Items 1 to 5 are drawn on
[the phase 1 screens](ui/atacseq/screens-page.html) (questions 382 to
387) and item 6 on [the phase 2 screens](ui/atacseq/phase2-screens-page.html)
(questions 788 to 792). Item 7 and the region figure of item 6 are phase
3's (section 11).

**New**
1. **Start an Analysis:** "Bulk ATAC-seq" in What did you sequence?, with
   one line ("FASTQ files; peaks are found on a server with nf-core/atacseq").
2. **Your reads for ATAC-seq:** the sample table with Group and Replicate
   columns, the guessed groups to confirm, the pairs and read length, the
   files set aside.
3. **The review:** the server against ATAC's lines, the container system,
   `sandhill-nextflow`, the pipeline with "nf-core's default settings, with
   narrow peaks", the reference with BWA's index ("built by this run, then
   kept") and the three small files, each disk with what goes on it, the
   time, Show the Files.
4. **Find the peaks, running:** the top line, setting-up lines, the
   sample rows and the study's rows; stopped; failed; done with "Files the
   run kept".
5. **Read quality for ATAC-seq:** summary, tiles, four figures, the table
   with the pass marks, What to look at, Open the Full Report (MultiQC and
   ataqv).
6. **Nearby genes, Find changed regions** (the MA plot, the volcano with
   gene labels, the region figure), **Motifs** (the heatmap, the table, the
   JASPAR line and its review), **Pathways** on nearby genes.
7. **Open in IGV** and Copy the Tracks to This Mac…, with its review.

**Changed:** the Guide's header and rail (ten steps); Sandhill's Files (BWA's
index and the three files under References); Recent and the notification
("Finding peaks: 4 of 6 samples", "Peaks ready"); the report's methods.

## 11. How it is built, the phases, the gates and the checks

### How it is built

- **Daemon:** the runner becomes "a pinned nf-core pipeline": per pipeline,
  its pin, sheet writer, parameters, step table, index kind, hand-over and
  quality readers, chosen by the analysis's kind; nf-core/rnaseq becomes
  the first user of that shape, with no change in behaviour. New:
  `assets/quick/nf-core-atacseq.json` (release, commit, plugin, images and
  their sizes), the three small files with a `NOTICE`, the ATAC readers
  (ataqv's JSON, Picard, flagstat, MACS2, featureCounts' summary,
  deepTools' tables), the region hand-over, the IGV session writer, and R
  actions in `quick.R` (nearby genes, changed regions, motifs, the signal
  figure).
- **Proto** (`crates/proto`, `docs/protocol.md`): a kind `BulkAtacseq` with
  its steps; the pipeline methods take the pipeline's name, so the same
  methods serve both.
- **Record:** `analysis.json` names the pipeline, its pin, the reference
  files used and the group map.
- **App:** Start an Analysis's new kind; Your reads' columns; the pages in
  `app/src/quick/guided/reads/` with ATAC's words and rows; the Guide's new
  steps.

### Phases

Each ends with something Juanjose opens on real human data.

1. **Peaks on one server.** First, before anything else is built, the stub
   check (section 2). Then the background program: the runner carrying two
   pipelines, Your reads with groups and replicates, the review, progress
   rows, Stop and Continue, failures, the kept BWA index, hand-over, Read
   quality and its marks, MultiQC and ataqv paths for the Viewer, and
   Delete the Work Folder. Draw and approve the screens separately.
   [Lab run measurements](#phase-1-on-the-lab-server-2026-12-06) record time,
   memory and disk per sample, the index and the images.
   *Juanjose opens:* ENCODE's GM12878 and K562 ATAC-seq on the lab server,
   with Read quality beside ENCODE's own numbers (question 11).
2. **The peaks Guide.** Your samples, Quality check, Nearby genes, Find
   changed regions, Motifs, Pathways and Report.
   *Juanjose opens:* the LNCaP androgen study (GSE247591) through to the
   motifs and the report.
3. **Seeing the signal, and the rest.** Sandhill's IGV session, Open in
   IGV, Copy the Tracks to This Mac, the region figure; Storage rows,
   Recent and the notification's words.
   *Juanjose opens:* the LNCaP tracks in IGV on his Mac, and a human study
   of his own if he has one.

Later plans, not phases: a Mac way (if question 1 says so), a genome
browser inside Sandhill, starting from a facility's nf-core/atacseq results
folder, CUT&Tag, CUT&RUN and ChIP-seq, clusters, and public FASTQ.

### The studies

- **ENCODE GM12878 against K562** (ENCSR095QNB, ENCSR483RKN): 2 replicates
  each, paired-end 2×100, 35 to 42 million pairs per replicate, 18.6 GB of
  FASTQ in all (**read**, ENCODE's records). ENCODE publishes each
  replicate's NRF, PBC1, PBC2, FRiP, mitochondrial share, usable fragments
  and its reproducible (IDR) peaks. The experiment JSON also embeds the
  per-replicate TSS values. The expected difference is well known
  (PU.1, IRF and EBF motifs open in the
  B-cell line, GATA in K562; **estimate**, not checked against a paper on
  these data).
- **GSE247591, LNCaP prostate cancer cells, vehicle against 10 nM R1881**
  (a synthetic androgen) for 24 hours: 3 against 3, paired-end 2×51, 82 to
  119 million pairs per sample in two runs each, 38.5 GB of FASTQ
  (**read**, ENA's records; on 2026-12-06 ENA listed 593,961,853 read
  pairs and 38.51 GB in the 12 runs of these six samples). The paper (Safi and others, Nature
  Communications 2024) reports 73,415 regions opened and 29,993 closed with
  DiffBind, and androgen response elements, FOXA1 and HOXB13 as the top
  motifs (**read**). The authors' per-sample peaks and tracks are on GEO
  (**read**).
- **Why not others** (**read**): ENCODE's A549 dexamethasone series is
  single-end 51 bases; GSE172116 (macrophages with LPS, 3 against 3, 14.6
  GB) is a good runner-up with a published answer (NF-κB, IRF and STAT) but
  only condition-mean tracks to compare with.
- **Terms:** ENCODE: "freely download, analyze and publish results… without
  restrictions" (**read**); reads in SRA and ENA carry "no use restrictions
  or licensing requirements" (**read**, ENA's policy page).
- **What the lab server used for the ENCODE pair** (**measured**): 4 h 12 min
  for Nextflow and 238.49 GB of work and results with the reads already on
  the server. The built index and images used another 9.91 GB. The
  ENCODE study's six IGV tracks total 1.579 GB.
- **What LNCaP should need on the lab server** (**estimate**, scaled on
  2026-12-06 from the ENCODE run for the phase 2 drawings; it replaces the
  earlier estimate of 250 GB free and 12 to 24 hours): about **520 GB of
  free disk** for work and results (450 to 740 GB: a work folder of about
  430 GB, 370 to 620, and results of about 90 GB, 77 to 120), plus
  Sandhill's free-space reserve, and about **10 hours** for Nextflow (6½
  to 11). It assumes the FASTQs are already on the server, GENCODE 50 again,
  and BWA's index and the images kept from phase 1; on another server add
  9.91 GB and the index's 38 minutes. How: phase 1's 189 tasks add up to
  exactly its measured 194.02 GB work folder, so each kind of file was
  scaled by what makes it. LNCaP has 3.85 times the read pairs and 2.07
  times the FASTQ bytes (**read**). Trimmed reads grow with the bytes
  (×2.07); alignments between the bytes and the pairs (×2.07 to ×3.85,
  about ×2.5 likely, since a 51-base read takes less room than a 100-base
  one); files made once per sample, such as deepTools' 3 GB matrices, with
  the samples (×1.5). Time: the 63% of phase 1's task time spent on reads
  scaled by the bases (×1.96) to the pairs (×3.85), the 36% spent once per
  sample by ×1.5, from the 3 h 34 min left without building the index.
  Picard's 27.9 to 29.0 GB peak was the same for every sample, so the most
  memory one step needs should stay about the same. The Guide's R steps:
  minutes each, Motifs 10 to 30 minutes on 10,000 regions (section 7;
  measured on LNCaP: 41 seconds, then 2 minutes 50 seconds with the
  check against the genome).

### The gates

Written now, so the results can't move the line.

**Phase 1, on GM12878 and K562** (proposals).

*Like with like.* ENCODE aligns with Bowtie2 and calls peaks its own way,
and its per-replicate FRiP is computed on its reproducible ("IDR
thresholded") and pseudoreplicated peak sets (**read**, the quality records
of ENCSR092SRS), not on one sample's peaks. So only numbers measured the
same way get a pass line; the others are recorded beside ENCODE's and
written into this plan, as single-cell's gate did, so a difference isn't
taken for a fault.
- the run finishes for all four replicates, and the hand-over has regions,
  counts and library sizes;
- each replicate's mitochondrial share, measured before filtering on both
  sides, is within 5 points of ENCODE's;
- Sandhill's duplicate stand-in (autosomes only) is within 0.1 of ENCODE's
  NRF, a margin rather than equality because the two count positions after
  different aligners and filters;
- at least 90% of ENCODE's reproducible (IDR) peaks for each cell line are
  overlapped by the peaks Sandhill found for that cell line (its group's
  merged peaks);
- recorded, with no pass line: FRiP beside ENCODE's, usable fragments
  beside ENCODE's, and TSS enrichment beside ENCODE's bands. The
  [lab comparison](#phase-1-on-the-lab-server-2026-12-06) also includes the
  ENCODE TSS values found in the experiment JSON.

If it fails, building stops and the numbers go to Juanjose.

**Phase 2, on LNCaP** (proposals):
- more regions open than close with R1881, and at least 10,000 open (the
  paper found 73,415 and 29,993 with another method), judged with
  question 789's cutoffs: adjusted p below 0.05 and more than 2-fold;
- in the most-opened bin, an androgen-receptor motif (JASPAR's AR, or the
  near-identical GR and PR motifs) is among the top 10; FOXA1's row is
  among the top 5 of Motifs against the genome (Juanjose, 2026-12-07,
  Q908, which replaced FOXA1 in the most-opened bin: it opens with R1881
  no more than elsewhere, Q889);
- regions near known androgen-driven genes (KLK3, TMPRSS2, FKBP5) are among
  the opened ones; Juanjose judges the biology, as for single-cell's cell
  types.

### Checks

Following `CLAUDE.md`: real tools where possible, skipped with a message
when missing, temporary folders from `tests/common`. Nothing in the checks
downloads a genome, containers or public reads.

- **The stand-in Nextflow** plays back the pinned 2.2.0dev workflow's log lines,
  trace rows and output files, made by hand from its documented outputs
  until phase 1's real run is recorded: the page's states and rows, each
  failure, Stop and Continue, the group map, the hand-over (stable region
  IDs, the person's names, library sizes) and Read quality's numbers.
- **The readers** on small real files saved from phase 1's run (an ataqv
  JSON, Picard's metrics, flagstat, a narrowPeak, featureCounts' summary).
- **The tiny real Nextflow pipeline** uses steps named like nf-core/atacseq's
  and the v2 parser. It checks the reviewed limits and cached steps.
- **The pinned 2.2.0dev workflow's own stub run,** only when asked, as for
  RNA-seq 3.28.0. It is phase 1's first step.
- **The R steps with real R** (skipped without the packages): a made-up
  genome of about 100,000 bases with a GTF of a dozen genes, regions with
  known counts in two groups, and a made-up motif planted in the "opened"
  regions. DESeq2 finds the planted regions, ChIPseeker names the nearest
  genes, and monaLisa finds the planted motif from a small motif list made
  for the test (the real JASPAR database is fetched only when asked).
- **The human problem-region and gene-start files:** their checksums and
  sequence names, against GENCODE 50's names and the shipped `NOTICE`. The
  mouse list ships as the builder made it and isn't tested, by the
  human-and-mouse rule; the unit test of the gene-start maker uses a
  made-up GTF.
- **App tests without a window:** Start an Analysis's new kind, the pages'
  states, the device verdicts, and the texts.
- **Never in the checks:** a real genome, nf-core's containers, public
  reads. Those are Juanjose's openings at the end of each phase.

## 12. Settled decisions this touches

Written into the decision files, with the date, once approved.

- **`docs/decisions/window.md`, Start an Analysis:** a third kind, Bulk
  ATAC-seq, starting from FASTQ files on a server; its Guide is Your reads,
  Find the peaks, Read quality, Your samples, Quality check, Nearby genes,
  Find changed regions, Motifs, Pathways and Report.
- **The FASTQ bulk plan's answer 6** ("named in Your samples, which opens
  while the reads are counted"): ATAC-seq names groups and replicates in
  Your reads, before the run, if question 4 is answered as recommended.
  RNA-seq keeps its rule.
- **The full pipeline's server line** (16 cores, 64 GB, about 500 GB): ATAC
  has its own lines once phase 1 measures them.
- **`docs/decisions/devices.md`, FASTQ reference storage:** a release
  folder also holds BWA's index and the three small files; the tools'
  images for nf-core/atacseq go in `images` beside the others.
- **"The full pipeline… on servers only… Sandhill installs no container
  system":** unchanged; the second pipeline follows it.
- **`docs/decisions/licences.md`:** nf-core/atacseq (MIT), fetched by
  Nextflow at the person's request with its images; the three small files
  shipped in Sandhill: two from ENCODE (free to use, cited) and one made
  from excluderanges' list (CC BY 4.0, credited); the Guide's packages
  installed on request (DESeq2 LGPL (>= 3), ChIPseeker and txdbmaker
  Artistic-2.0, monaLisa GPL (>= 3), TFBSTools GPL-2, JASPAR2024 GPL-2 with
  JASPAR's data CC BY 4.0); IGV (MIT) not shipped.
- **"Focus on human and mouse":** the region lists and gene starts exist
  for human and mouse only; Other… species run without a problem-region
  list, with the genome size from non-N bases, never tested.
- **Unchanged:** inputs linked, never copied; quitting (the run is a job);
  folder trust and the lock; the free-space reserve; ARM Linux refused;
  "estimated counts are rounded" doesn't apply (featureCounts gives whole
  numbers); gene symbols come from the annotation, as for FASTQ RNA-seq.
- **`docs/decisions/agents.md`:** a conversation in an ATAC analysis gets
  Read quality's table, and the changed regions, as @ chips.

## 13. Risks and what is left out

**Risks**
- **A development pin** (2.2.0dev at `73155d2b`, question 2): not a
  release, so fixes may still land; the pin moves to 2.2.0 once it is
  released and checked. It runs on Nextflow 26.10.7's newer syntax checker
  (phase 1 startup check), so 2.1.2's older-checker limit no longer holds
  Nextflow back.
- **Known faults at the pin:** FRiP (avoided: Sandhill counts fragments in
  the consensus regions) and the consensus regions' one base (negligible);
  the merged groups' memory is fixed at the pin (section 1).
- **Moving to 2.2.0 renames files** (consensus counts become
  `*.featureCounts.tsv`, MACS2 becomes MACS3; **read**): the readers follow
  the pin, and the checks guard the move.
- **ENCODE's marks were set for ENCODE's pipeline** (Bowtie2, looser peak
  calls), so FRiP and peak numbers from nf-core can differ for the same
  reads; phase 1's gate measures by how much. The mouse marks are
  proposals.
- **Normalising changes answers** (Reske and others): library size by
  default, Reads in regions as a choice, the MA plot shown first.
- **Mitochondria-heavy samples** (some tissues give 20–80%, **read**) leave
  few usable fragments; Read quality says so in that line.
- **Tracks on scaffolds** may not draw in IGV (section 8).
- **JASPAR's first download** needs the network on the analysis's device;
  the line and review say so, and Download on This Mac and Send can carry
  it like other files.
- **The explanations and cut-offs must be right:** Juanjose reads every
  step text, What to look at and warning before each phase ships.

**Left out**
- **A Mac way** (question 1) and **a genome browser inside Sandhill**
  (section 8).
- **Footprinting** (where a factor sits inside a peak), **nucleosome
  positions**, the **Tn5 shift** (off in 2.1.2; an option in 2.2.0,
  **read**).
- **Reproducible peak sets by IDR**, which nf-core doesn't compute.
- **Other peak callers** (Genrich, HMMRATAC) and other aligners than
  nf-core's.
- **DiffBind and csaw themselves,** and normalising on background windows.
- **Joining ATAC-seq with RNA-seq** of the same samples, which Reske and
  others advise: a later plan.
- **Single-cell ATAC-seq and multiome.**
- **Starting from a facility's nf-core/atacseq results folder:** a natural
  later addition, since the hand-over reads those files anyway.
- CUT&Tag, CUT&RUN and ChIP-seq (section 9); clusters; public FASTQ;
  copying reads between devices; Python (question 13).

## 14. Measurements to make

- The [startup check](#phase-1-startup-check-2026-11-29) confirmed Nextflow
  26.10.7 can fetch the plugin and start the pinned workflow.
- The [phase 1 lab run](#phase-1-on-the-lab-server-2026-12-06) measured time,
  peak memory and retained disk per task, the work and results folders,
  BWA index time, memory and size, image count and size, and track sizes.
- Still to measure are the time to copy tracks to the Mac and the Guide's
  R steps' time and memory on LNCaP.

## 15. What was read on the web, and what wasn't

Read on 2026-11-28 through GitHub's and ENCODE's interfaces, package records,
and web pages; no browser was started. Three small files were fetched to
check them (ENCFF356LFX, ENCFF493CCB, ENCFF766FGL, together about 490 KB).

- **nf-core/atacseq:** the release list; at tag 2.1.2, `nextflow.config`,
  `conf/base.config`, `conf/modules.config`, `conf/igenomes.config`,
  `nextflow_schema.json`, `modules.json`, `docs/usage.md`, `docs/output.md`,
  the README, the workflow file, the ataqv module, the FRiP and genomecov
  modules, the consensus script and the bundled lists' folder; on the
  development branch, the changelog, `nextflow.config` and `conf/base.config`;
  open pull requests 459 and 476, issue 344, the milestones.
- **Nextflow:** the strict-syntax page and the 26.04 and 26.10 notes; the
  nf-validation repository, its releases and manifest; the plugin
  registry's record for nf-validation.
- **ENCODE:** the ATAC-seq standards page and the terms page (through the
  portal's JSON), the data use policy, the records of ENCFF356LFX,
  ENCSR636HFF, ENCFF493CCB, ENCFF766FGL, ENCSR294YNI and ENCSR064IDX, the
  ATAC-seq pipeline's `build_genome_data.sh`; for the studies, experiment,
  file and quality records (which peak sets FRiP is computed on).
- **Problem regions:** the Boyle lab's Blacklist repository; excluderanges'
  README, DESCRIPTION, licence and metadata; its Zenodo record.
- **Genome size and tools:** deepTools' effective genome size page; MACS3's
  callpeak page and releases; Bowtie2's manual and releases; ataqv's README,
  releases, licence and source (`Metrics.cpp`, `Peaks.cpp`); bioconda's
  records for the tools in section 2.
- **The Guide's packages:** Bioconductor 3.24's pages, manuals, vignettes
  and licences for DiffBind, csaw, ChIPseeker, txdbmaker, chromVAR,
  monaLisa, motifmatchr, TFBSTools, universalmotif, rGREAT, JASPAR2024 and
  DESeq2; Reske, Wilson and Chandler 2020 and Schep and others 2017 in full
  (Europe PMC); HOMER's pages; JASPAR's about and downloads pages; MEME
  Suite's copyright page; bioconda's records.
- **IGV:** its desktop documentation and tags; igv.js's releases.
- **Other pipelines:** nf-core/chipseq 2.1.0's usage page; nf-core/cutandrun
  3.2.2's `nextflow.config`.
- **The studies:** ENA's and ENCODE's records, GEO's pages, and the LNCaP
  and macrophage papers (PubMed Central).

**Not read, or not settled:**
- 2.1.2's commit, its image list and sizes, and the versions of every tool
  it runs (written with the pin);
- whether nf-validation 1.1.4 works on 26.10.7, and whether 2.1.2 starts
  there (the stub check); the registry does serve it (**read**);
- whether featureCounts' summary counts a fragment once when it overlaps
  two consensus regions, and the names of ataqv's fields for uniquely
  placed pairs (its duplicate and peak fields were read in its source);
- how ENCODE made its TSS list (inferred from its size). The later
  [lab comparison](#phase-1-on-the-lab-server-2026-12-06) found its TSS
  enrichment values for GM12878 and K562 in the experiment JSON;
- the GENCODE and IGV names for scaffolds (estimated);
- excluderanges' BED form (BEDbase answered "not found");
- any measured time, memory or disk for nf-core/atacseq (its pages give
  none);
- GEO's own terms page (behind a captcha; the SRA and ENA policy was read).

## Questions for Juanjose

Each with the choices, what each costs, and a recommendation.

1. **Where do the peaks come from?**
   - **Recommended: nf-core/atacseq on servers, through the runner Sandhill
     already has; no Mac way in these phases.** Costs: people without a
     server that has Apptainer, Singularity or Docker can't start. Gives:
     one pipeline whose runner also serves ChIP-seq and CUT&RUN later, the
     name reviewers know, little new beyond the runner.
   - Add a Mac way later, as a fourth phase (Bowtie2, samtools, MACS3 in
     Sandhill's own script). Costs: a second pipeline to write, test and
     keep in step with nf-core; 8 to 12 hours for 6 samples on a Mac
     (**estimate**). Gives: laptops, and end-to-end checks in Sandhill's
     own tests.
   - The Mac way first, as bulk RNA-seq did. Costs: the server path waits,
     and Sandhill's own filters and quality numbers must match nf-core's
     before anyone trusts them.

2. **Which nf-core/atacseq?**
   - **Recommended: 2.1.2, its newest release (2023-08-07), with Nextflow's
     older syntax checker switched on for its runs only, once the stub
     check passes; 2.2.0 when it is released and checked.** Costs: tools
     of 2022–2023 (MACS2 2.2.7.1), the FRiP fault (Sandhill counts FRiP its
     own way), the merged groups' memory; Nextflow can't move past the
     version that removes the older checker while 2.1.2 is pinned.
   - The development version (2.2.0dev) pinned to a commit. Costs: not a
     release, and fixes are still landing (pull requests 459, 474, 476
     open). Gives: MACS3, newer tools, the fixes, code for Nextflow's new
     checker.
   - Keep an older Nextflow (25.10) for this pipeline only. Costs: two
     Nextflow versions in `sandhill-nextflow` to keep and repair. Gives:
     2.1.2 on the Nextflow it was closer to, if the stub check fails on
     26.10.7.
   - Wait for 2.2.0. Costs: no date; ATAC-seq waits.

3. **Which settings?**
   - **Recommended: nf-core's defaults with narrow peaks, BWA as the
     aligner.** Costs: one change to state in the methods. Gives: summits
     for motifs, peaks like ENCODE's kind.
   - nf-core's defaults unchanged (broad peaks). Costs: no summits, so
     motif windows come from region centres; peaks unlike ENCODE's.
   - Narrow peaks and Bowtie2, ENCODE's aligner. Costs: a second change;
     a Bowtie2 index instead of BWA's. Gives: closer to ENCODE's own
     pipeline, likely faster on short reads (**estimate**).

4. **When are groups and replicates named?**
   - **Recommended: in Your reads, before the run, guessed from the names
     and confirmed,** because nf-core uses them for one track per group.
     Costs: a change from RNA-seq's rule for this kind; renaming groups
     later means a new run for the group tracks.
   - Later, in Your samples, while the run goes (each library its own
     sample for nf-core). Costs: no group tracks, only one per sample.
     Gives: RNA-seq's order kept; a wrong group never costs a run.

5. **Problem regions for mouse GRCm39 (ENCODE has none)?**
   - **Recommended: excluderanges' GRCm39 list, made with ENCODE's
     blacklist software (3,147 regions, CC BY 4.0), turned into a BED once
     and shipped with its credit.** Costs: from a university lab, not
     ENCODE; you test mouse yourself.
   - ENCODE's mm10 list moved to GRCm39's coordinates. Costs: regions that
     don't map across are lost; another conversion to explain.
   - No list for mouse. Costs: false peaks in repeats, which can top the
     changed regions.

6. **How are changed regions found?**
   - **Recommended: DESeq2 on nf-core's consensus counts, in the existing
     Find changed genes made to work on regions, normalised by each
     sample's usable fragments (DiffBind's default), with Reads in regions
     as a choice and an MA plot first.** Costs: no normalising on
     background windows. Gives: DiffBind's default analysis without needing
     the alignments in R; the designs and batch handling Sandhill already
     has.
   - DiffBind itself. Costs: it counts again from the alignments, so the
     analysis's R must read hundreds of GB of BAM files; its background
     normalising needs csaw, which has no Apple-silicon build on bioconda.
     Gives: the name reviewers know.
   - csaw (windows, no peaks needed). Costs: many choices a beginner can't
     make, the alignments in R, more memory.

7. **Which motif tool?**
   - **Recommended: monaLisa (GPL (>= 3)) with JASPAR 2024 (CC BY 4.0),
     motifs per fold-change bin, its own R method that follows HOMER's.**
     Costs: a 12 MB JASPAR download per analysis. Gives: opened and closed
     regions in one picture; no HOMER to install.
   - chromVAR (MIT). Costs: built "primarily for single-cell or sparse"
     data; GC correction and background regions to explain. Gives: a motif
     score per sample.
   - HOMER (GPL-3, version 5.1, on bioconda for both systems). Costs: not
     R; writes "preparsed" files next to the genome, so it needs to write
     there. Gives: the classic name.

8. **Which nearest-gene annotation?**
   - **Recommended: ChIPseeker (Artistic-2.0) with a gene table from the
     same GENCODE annotation.** Costs: more packages (it also brings an
     hg19 gene package Sandhill doesn't use); a few minutes to build the
     table. Gives: the promoter distance as a setting, R figures, and the
     same step for ChIP-seq and CUT&RUN later.
   - nf-core's HOMER annotation, already made. Costs: a fixed promoter
     rule, columns left blank with a GTF (nf-core's words). Gives: nothing
     to install or run.

9. **Pathways for the genes near changed regions?**
   - **Recommended: the existing Pathways step on the nearest genes, opened
     and closed apart, against every gene near a tested region.** Costs:
     genes with long stretches around them collect more regions, which the
     background only partly corrects.
   - GREAT's method (rGREAT, MIT). Costs: it fetches chromosome lengths
     and gaps from UCSC unless given them; no Apple-silicon build on
     bioconda; another method to explain. Gives: the correction for gene
     neighbourhood size.
   - No pathways for ATAC-seq. Costs: one fewer answer.

10. **Seeing the signal?**
    - **Recommended: Sandhill's own IGV session, Open in IGV on this Mac,
      Copy the Tracks to This Mac for a server analysis, and a figure of
      each group's signal at the most changed regions; you install IGV from
      its own site.** Costs: an app outside Sandhill; copying a few GB of
      tracks.
    - Sandhill also installs IGV for the person (bioconda's IGV 2.19.9
      with Java, in a tool set). Costs: one more pinned tool set to keep.
    - A browser inside the Viewer now (igv.js). Costs: a plan of its own;
      the daemon's file server must answer partial reads.

11. **Which public human studies do you open?**
    - **Recommended: both: ENCODE's GM12878 against K562 at the end of
      phase 1 (18.6 GB, ENCODE's own quality numbers to compare), and the
      LNCaP androgen study GSE247591 at the end of phase 2 (38.5 GB, a
      published answer: androgen, FOXA1 and HOXB13 motifs).** Costs: two
      downloads by hand.
    - LNCaP only. Costs: Read quality checked only against the authors'
      peaks, not ENCODE's numbers.
    - ENCODE's pair only. Costs: no treatment study with a published motif
      answer.

12. **The names of the new steps:** "Your reads", "Find the peaks", "Read
    quality", then "Your samples", "Quality check", "Nearby genes", "Find
    changed regions", "Motifs", "Pathways", "Report"; picking up again is
    "Continue Finding Peaks".
    - **Recommended: these.** Costs: two new verbs beside RNA-seq's.
    - "Count the reads" for the second step, as in RNA-seq. Costs: the
      step finds peaks first, which its name wouldn't say.

13. **Python?**
    - **Recommended: R only, as bulk RNA-seq.** Costs: someone who works
      only in Python uses R for this Guide.
    - R and Python. Costs: Python counterparts to choose, pin and test for
      each step, roughly doubling phase 2.

## Juanjose's answers (2026-11-29)

Approved, with every recommended answer except the version:

1. **Where the peaks come from:** nf-core/atacseq on servers, through Sandhill's runner; no Mac way in these phases.
2. **Version: the development version (2.2.0dev), pinned to one commit** (not 2.1.2). It brings MACS3, newer tools, the fixes and code for Nextflow's new syntax checker; it isn't a release and fixes are still landing, so the pin is one tested commit, moved to 2.2.0 when that is released and checked.
3. **Settings:** nf-core's defaults with narrow peaks, BWA as the aligner.
4. **Groups and replicates** are named in Your reads before the run, guessed from the names and confirmed.
5. **Mouse problem regions:** excluderanges' GRCm39 list, shipped as a BED with its credit.
6. **Changed regions:** DESeq2 on nf-core's consensus counts, in Find changed genes made to work on regions, normalised by usable fragments, MA plot first.
7. **Motifs:** monaLisa with JASPAR 2024.
8. **Nearest genes:** ChIPseeker with a gene table from the same GENCODE annotation.
9. **Pathways:** the existing Pathways step on the nearest genes, opened and closed regions apart.
10. **Seeing the signal:** Sandhill's own IGV session, Open in IGV, Copy the Tracks to This Mac, the region figure; the person installs IGV.
    *Replaced on 2026-12-07* by the [genome browser plan](done/genome-browser-plan.md)'s answers (Q940–Q947): the signal is seen in Sandhill's own Signal tab beside the Guide (phase 1 built on 2026-12-08); no Open in IGV; Copy the Tracks to This Mac stays as an extra with an IGV session in its folder; the region figure is drawn by R.
11. **Public studies:** both, ENCODE's GM12878 against K562 (phase 1) and LNCaP GSE247591 (phase 2).
12. **Step names** as proposed, with "Continue Finding Peaks".
13. **R only.**

## Phase 1 startup check (2026-11-29)

- **Pin** [`73155d2b59d37f521e3f00228d559031d2e7847f`](https://github.com/nf-core/atacseq/commit/73155d2b59d37f521e3f00228d559031d2e7847f),
  the upstream `dev` tip on 2026-11-29. It has the merged strict-parser
  changes, BWA 0.7.19, MACS3 3.0.4 and the fix for sorting merged group
  tracks. It uses `nf-schema@2.5.1`. The open FRiP and SAF fixes are outside
  this revision.
- **Startup passed.** Ran the commit's unmodified source with `-profile test
  -stub`, Nextflow 26.10.7 and OpenJDK 21.0.13.1, in the isolated Mac
  copy of sandhill-nextflow. Nextflow used parsers v2, downloaded and
  started the pinned plugin, and accepted Sandhill's sheet, narrow-peak
  parameters and limits. Inputs were [nf-core's small human test fixtures](https://github.com/nf-core/test-datasets/tree/b0a0c57889483a816d42483b412bb919bc3d546d/data/genomics/homo_sapiens)
  with ENCODE's GRCh38 problem regions and gene starts. Eleven tasks
  started and ten finished. The uncontainered run exited when
  `GET_AUTOSOMES` called `python`, which was outside the test's system-only
  path. The run took 9.71 seconds with 1.11 GB peak resident memory and
  27.5 MB of input downloads. These measure the stub startup.

## What building phase 1's background program found (2026-11-29)

- **Images.** The pinned default path lists 25 distinct images, with
  about 4.49 GB in registry sizes for the Apptainer route. The number
  comes from the registries' response headers and the BEDTools image's
  manifest. A run downloads fewer images when a step is skipped or its
  image is already present. Docker manages its own cache and sizes.
- **Small human BWA check.** BWA 0.7.19 built its five index files from
  the published GRCh38 chromosomes 21 and 22 fixture. On this Mac that
  took 113 seconds with 243 MB peak resident memory. The index files total
  171 MB. The whole-genome index still needs measuring on the server.
- **Counts and FRiP.** This pin uses the original BED start in its SAF
  conversion. Sandhill uses the BED for region coordinates and keeps
  the integer counts that nf-core supplied. Subread 2.0.1 adds one
  `Assigned` status per assigned fragment, even under `-O`. Sandhill
  divides it by the total of the summary statuses. nf-core skips the
  consensus count step when fewer than two libraries supply peak files.
- **Read quality.** ataqv's high-quality autosomal share includes properly
  paired, nonduplicate alignments at mapping quality 30 or more. The
  proposed advisory below 50% also asks about duplication and mitochondria.
  Single-end runs can report the mitochondrial share from unfiltered
  `idxstats`. Their ataqv pair measures and insert-size checks are
  unavailable. The gene-start figure uses the deepTools reference-point
  matrix. The pinned workflow's `plotProfile` table uses the scaled gene
  body even though its filename says `reference_point`. The draft
  fragment-size check looks for a local high in
  each ENCODE range after smoothing across 11 bases, with a height of at
  least 5% of the biggest smoothed bin. Check the draft marks against the
  first lab study before approving the screens.
- **Recovery.** Continue Without Group Tracks skips only the merged bigWig
  step. Group peaks stay enabled. After leaving a sample out, the pipeline
  closes gaps in its replicate numbers. The earlier published files move
  beside the results before Nextflow republishes the current names.
  Delete the Work Folder removes Nextflow's resume record with its work.
- **Still to measure on the server.** Run GM12878 and K562 through the
  four-replicate gate. Measure peak overlaps, Read quality beside ENCODE,
  per-step time and memory, sizes of the full BWA index and alignments,
  and disk space for the results and work folder. The review's 8 cores,
  32 GB and 200 GB for a typical study are provisional.

## Juanjose's answers on the phase 1 screens (2026-11-29)

Questions 382 to 387, on `docs/design/ui/atacseq/screens-page.html`; every recommended answer:
- **The rail shows all ten step names** in phase 1, the seven later ones faint (Q382).
- **The provisional server line** (8 cores, 32 GB) is a yellow warning; Set Up and Find Peaks stays allowed (Q383).
- **One sample with peaks and no consensus counts** ends done, with its peaks; FRiP and the later steps say they need two or more samples (Q384).
- **Single-end Read quality** shows a faint dash for measurements that don't exist, with one line saying which and why (Q385).
- **MultiQC and ataqv** each get their own button, opening in the Viewer (Q386).
- **Build the screens as drawn** (Q387), including the drawings' wording table, Leave Out a Sample… after a finished run, and ataqv's numbers read for single-end samples where ataqv has them.

## Juanjose's answer on the built screens' words (2026-11-29)

Question 397: **the words the builder added beyond the drawings are fine**, as listed in [atacseq-words.md](atacseq-words.md) (Your reads' group lines, the review and progress lines, Read quality's single-end, FRiP and ENCODE-band lines, and leaving a sample out of finished counts).

## Phase 1 on the lab server (2026-12-06)

Find the peaks finished on four paired-end human libraries with GENCODE
50, nf-core/atacseq 2.2.0dev at `73155d2b`, Nextflow 26.10.7 and
Apptainer. The analysis used the eight FASTQs in `atac-encode-reads`.
Their recorded checksums match the portal's files by biological replicate
and mate. The analysis folder `atac-encode-reads analysis` holds the trace,
the finished Read quality record and the hand-over.

### Read quality beside ENCODE

Pairs below are **Sandhill / ENCODE**. Sandhill's values come from ataqv
on the unfiltered, duplicate-marked alignments (mitochondrial share,
autosomal duplicates and TSS), filtered BAM flagstat's `read1` (usable
fragments), featureCounts' sample-consensus summary (`Assigned` divided by
all statuses), and MACS3's peak totals. Sandhill uses the nonduplicate
share as its NRF stand-in. PBC1 and PBC2 are ENCODE-only values.

| Sample | Mitochondrial % before filtering | Nonduplicate / NRF | ENCODE PBC1 / PBC2 | Usable fragments | FRiP % (consensus / IDR) | ENCODE FRiP % (pseudoreplicated) | TSS enrichment (ataqv, the first method) | Sandhill MACS3 peaks |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| GM12878 1 | 13.55 / 13.93 | 0.795037 / 0.797448 | 0.805035 / 5.211989 | 22,552,218 / 23,478,485 | 66.86 / 55.24 | 61.47 | 5.5 / 29.60 | 72,199 |
| GM12878 2 | 9.70 / 10.31 | 0.885045 / 0.885662 | 0.892109 / 9.578795 | 23,862,929 / 24,897,361 | 58.13 / 46.63 | 52.59 | 4.7 / 23.12 | 78,070 |
| K562 1 | 11.41 / 12.08 | 0.817700 / 0.817303 | 0.826487 / 5.993679 | 24,927,853 / 25,799,449 | 44.25 / 34.05 | 38.82 | 4.7 / 21.90 | 69,281 |
| K562 2 | 12.58 / 13.14 | 0.825114 / 0.823590 | 0.832691 / 6.206465 | 23,019,122 / 23,893,400 | 41.59 / 30.53 | 35.42 | 4.5 / 18.51 | 62,117 |

The TSS column records the first method, ataqv's, as measured on
2026-12-06. Read quality now computes TSS enrichment the ENCODE way
(question 779, commit 00980fc3): 30.30, 23.61, 22.11 and 18.71 in table
order against ENCODE's 29.60, 23.12, 21.90 and 18.51, each ideal and
within 2.4% (section 6).

The GRCh38 alignment files in the experiment JSON give ENCODE's
`frac_mito_reads` on unfiltered alignments and `read1`, NRF, PBC1, PBC2 and
TSS on the filtered files. Sandhill divides mitochondrial reads by ataqv's
total reads. ENCODE divides by the sum of mitochondrial and non-mitochondrial
mapped reads from separate alignments, both before filtering. Individual
ENCODE TSS metric URLs returned HTTP 403. The experiment JSON includes
the scores anonymously in each filtered file's `quality_metrics`.
Per-replicate FRiP comes from the replicate-specific IDR BEDs
ENCFF917REN, ENCFF614SMH, ENCFF117MSK and ENCFF976CEI and the
pseudoreplicated BEDs ENCFF851FBD, ENCFF158ORB, ENCFF656YON and ENCFF858JFG,
in table order. [GM12878 experiment JSON](https://www.encodeproject.org/experiments/ENCSR095QNB/?format=json)
· [K562 experiment JSON](https://www.encodeproject.org/experiments/ENCSR483RKN/?format=json)
· [ENCODE mitochondrial share calculation](https://github.com/ENCODE-DCC/atac-seq-pipeline/blob/v1.8.0/src/encode_task_frac_mito.py#L36-L64)

### Gate verdicts

- **Finished and handed over, pass.** All four libraries have peaks. Find
  the peaks is marked done with `results/peaks/regions.bed`,
  `region_counts.tsv` and `library_sizes.tsv`. The 136,618 region IDs
  match in both files, each region has a summit inside it, and the counts
  contain integers for all four libraries. All four sizes match filtered
  flagstat and the featureCounts summary totals.
- **Mitochondrial share, pass.** Absolute differences in table order are
  0.38, 0.61, 0.67 and 0.56 percentage points, within 5 in every library.
- **Nonduplicate stand-in versus NRF, pass.** Absolute differences in
  table order are 0.002411, 0.000617, 0.000397 and 0.001524, within 0.1 in
  every library.
- **Reproducible peaks, pass for both cell lines.** Bedtools 2.31.1
  `intersect -u` counted each ENCODE peak once if it shared at least one
  base with that cell line's merged MACS3 narrow peaks. An independent
  interval count agreed. The released pooled BEDs have IDR cutoff 0.05.
  The conservative BEDs give the same verdict.

| Cell line | Sandhill merged peaks | ENCODE GRCh38 BED | ENCODE peaks overlapped | Verdict at 90% |
|---|---:|---|---:|---|
| GM12878 | 89,367 | [ENCFF945SYZ](https://www.encodeproject.org/files/ENCFF945SYZ/) | 149,194 / 155,153 (96.16%) | Pass |
| K562 | 91,679 | [ENCFF925CYR](https://www.encodeproject.org/files/ENCFF925CYR/) | 118,760 / 123,009 (96.55%) | Pass |

The conservative sets overlap at 134,829 of 138,366 (97.44%) in GM12878
and 115,596 of 119,271 (96.92%) in K562.
[GM12878 conservative BED](https://www.encodeproject.org/files/ENCFF346CZA/)
· [K562 conservative BED](https://www.encodeproject.org/files/ENCFF695IGF/)

FRiP, usable fragments and TSS enrichment are recorded without a pass
line. All FRiP values are above the 30% benchmark, with different peak
sets behind the numbers. Sandhill's usable counts are below 25 million
and above 10 million in all four libraries. ENCODE reaches 25 million in
K562 replicate 1. Using the GRCh38 bands on the screen (below 5 concerning,
5–7 acceptable, above 7 ideal), ataqv's first-method scores put Sandhill's
first GM12878 replicate in acceptable and the other three in concerning.
The ENCODE-way scores Read quality now uses are all ideal (30.30 to 18.71,
above), as are all four of ENCODE's own. ENCODE labels those bands for GRCh38 RefSeq TSS
annotation. Sandhill used ENCODE's GENCODE v29 gene starts
(`ENCFF766FGL`) with the GENCODE 50 alignment reference.
[ENCODE's bands](https://www.encodeproject.org/atac-seq/#standards)
· [Gene-start BED](https://www.encodeproject.org/files/ENCFF766FGL/)

The TSS methods explain the gap in the first method's scores, which led to question 779. ataqv 1.3.1 counts coverage over
whole high-quality autosomal fragments within 1 kb on either side,
normalizes against the outer 100 bases at each end, and reports the
center base. ENCODE v1.8.0 uses shifted reads from the filtered,
deduplicated BAM, normalizes against the outer 100 bases of a 2 kb
window on each side, and reports the highest of 400 bins. Whole
fragments can spread the signal and raise the surrounding coverage.
The maximum of each saved ataqv profile was less than 0.008 above its
center score, so changing the choice of position alone would close
little of this gap.
[ataqv coverage](https://github.com/ParkerLab/ataqv/blob/1.3.1/src/cpp/Metrics.cpp#L958-L1054)
· [ataqv score](https://github.com/ParkerLab/ataqv/blob/1.3.1/src/cpp/Metrics.cpp#L1156-L1200)
· [ENCODE TSS calculation](https://github.com/ENCODE-DCC/atac-seq-pipeline/blob/v1.8.0/src/encode_task_tss_enrich.py#L51-L100)

### Time, memory and disk

Nextflow took **4 h 12 min** from session start to exit and completed all
189 tasks with zero failures or retries in that session. An earlier
genome download attempt failed before Nextflow started. The 4 h 12 min
covers the successful session, including building the index and getting
the images. Nextflow recorded up to seven tasks and 16 task CPUs at once.
The server had 16 physical cores, 32 logical CPUs and 132.61 GB RAM.

| What was measured | Result | Estimate it updates |
|---|---|---|
| ENCODE study runtime | 4 h 12 min | Section 11's 6–10 h for the ENCODE study |
| Work folder | 194.02 GB, 10.43 times the 18.60 GB of compressed inputs | Section 6's work-folder estimate of about 5 times the reads |
| Results | 44.47 GB, including 44.46 GB of nf-core results and 14.48 MB of Sandhill tables and regions | Section 14's results size |
| Work, results and one-time assets | 238.49 GB for work and results plus 9.91 GB for the index and images, about 248.41 GB with FASTQs already present | Section 1's 6 times the reads plus 20 GB and section 11's 130 GB for this study. This is the retained footprint from one run |
| BWA MEM | 7.40–7.93 GB peak per sample, 9 min 57 s to 14 min 10 s per sample | Section 1's 6 GB alignment estimate |
| BWA 0.7.19 index | 38 min 04 s, 4.66 GB peak RAM, 5.425 GB kept in five index files | Section 14's whole-genome measurement, following the small human fixture check |
| Apptainer images | 25 distinct files used by traced tasks, 4.489 GB on disk (23.1–852.3 MB per image) | Section 14 and the pin's 25-image, 4.49 GB registry estimate |
| Published reference and filtered alignments | Genome FASTA 3.15 GB. Four sample BAMs 10.80 GB, two merged BAMs 10.78 GB, excluding indexes | Section 6 and the phase 1 background notes |
| IGV bigWig tracks | GM12878 187.7 MB and 210.4 MB, merged 329.8 MB. K562 234.2 MB and 221.9 MB, merged 395.1 MB. Total 1.579 GB | Section 11's 2–3 GB estimate for this study. Copy time remains to be measured |

Picard duplicate marking used the most memory (27.94–27.95 GB per sample
and 28.37–28.99 GB per merged group). deepTools' scaled-region matrix took
12 min 40 s to 13 min 21 s per sample and peaked at 16.09–16.16 GB.
These measurements leave the review's core and RAM minimums and the
estimates for LNCaP and a six-sample study provisional.

Each cell below is **task seconds / peak resident memory (MB) / retained
task disk (MB)**. Time and peak RSS are Nextflow's `realtime` and
`peak_rss` from `execution_trace_2026-12-06_05-47-57.txt`. The short
tasks with zero time or zero RSS have that value in the trace. Disk is
allocated space from `du` on each task directory after completion, with
staged symlinks counted only as links. The trace has no transient disk
peak. Times overlap and are measured separately for each task. MB and GB
are decimal.

**Per sample (140 tasks).**

| Step | GM12878 1 | GM12878 2 | K562 1 | K562 2 |
|---|---:|---:|---:|---:|
| Reads, FASTQC | 120.0 / 3,733 / 2.29 | 112.0 / 3,757 / 2.29 | 131.0 / 3,801 / 2.35 | 125.0 / 3,704 / 2.35 |
| Reads, TRIMGALORE | 157.3 / 82.6 / 6,611 | 148.0 / 68.2 / 6,128 | 166.8 / 96.1 / 7,300 | 159.9 / 88.0 / 6,898 |
| Alignment, BWA_MEM | 596.9 / 7,404 / 5,746 | 600.3 / 7,504 / 5,345 | 850.4 / 7,910 / 6,540 | 799.3 / 7,928 / 6,181 |
| Alignment, SAMTOOLS_SORT | 56.7 / 5,577 / 3,805 | 57.7 / 5,573 / 3,774 | 69.7 / 5,584 / 4,694 | 64.5 / 5,583 / 4,437 |
| Alignment, SAMTOOLS_INDEX | 6.66 / 26.0 / 3.03 | 5.99 / 25.0 / 2.79 | 7.35 / 26.9 / 2.83 | 7.80 / 26.4 / 2.86 |
| Alignment, SAMTOOLS_IDXSTATS | 0.07 / 12.7 / 0.05 | 0.07 / 3.55 / 0.05 | 0.07 / 3.49 / 0.05 | 0.12 / 3.43 / 0.05 |
| Alignment, SAMTOOLS_FLAGSTAT | 13.8 / 7.69 / 0.05 | 11.8 / 7.73 / 0.05 | 13.9 / 7.71 / 0.05 | 14.9 / 7.71 / 0.05 |
| Alignment, SAMTOOLS_STATS | 56.1 / 10.7 / 0.16 | 52.6 / 10.5 / 0.16 | 64.1 / 10.5 / 0.16 | 62.8 / 10.8 / 0.16 |
| Alignment, PICARD_MERGESAMFILES_LIBRARY | 0.62 / 34.5 / 0.04 | 0.64 / 27.3 / 0.04 | 0.62 / 28.3 / 0.04 | 0.65 / 27.8 / 0.04 |
| Duplicate marking, PICARD_MARKDUPLICATES | 394.2 / 27,948 / 3,995 | 377.7 / 27,941 / 3,935 | 468.7 / 27,937 / 4,898 | 431.3 / 27,936 / 4,628 |
| Duplicate marking, SAMTOOLS_INDEX | 5.95 / 25.9 / 3.05 | 5.76 / 25.7 / 2.81 | 9.40 / 26.6 / 2.85 | 6.75 / 26.4 / 2.88 |
| Duplicate marking, SAMTOOLS_IDXSTATS | 0.07 / 13.2 / 0.05 | 0.07 / 11.8 / 0.05 | 0.07 / 3.56 / 0.05 | 0.07 / 12.4 / 0.05 |
| Duplicate marking, SAMTOOLS_FLAGSTAT | 12.2 / 7.82 / 0.05 | 11.3 / 7.45 / 0.05 | 14.7 / 7.80 / 0.05 | 13.3 / 7.59 / 0.05 |
| Duplicate marking, SAMTOOLS_STATS | 54.8 / 10.6 / 0.16 | 52.5 / 10.6 / 0.16 | 65.2 / 10.7 / 0.16 | 61.0 / 10.5 / 0.16 |
| Filtering, BAMTOOLS_FILTER | 311.0 / 14.3 / 2,527 | 342.0 / 14.5 / 2,840 | 370.0 / 14.4 / 3,150 | 349.0 / 14.6 / 2,958 |
| Filtering, SAMTOOLS_SORT (before orphan removal) | 56.2 / 5,550 / 3,397 | 58.8 / 5,545 / 3,716 | 61.8 / 5,551 / 3,922 | 57.7 / 5,549 / 3,667 |
| Filtering, BAM_REMOVE_ORPHANS | 98.0 / 22.0 / 3,258 | 107.0 / 22.2 / 3,561 | 111.0 / 22.2 / 3,716 | 110.0 / 22.2 / 3,474 |
| Filtering, SAMTOOLS_SORT (after orphan removal) | 32.2 / 5,547 / 2,393 | 37.9 / 5,541 / 2,689 | 37.8 / 5,549 / 2,947 | 34.3 / 5,544 / 2,767 |
| Filtering, SAMTOOLS_INDEX | 4.21 / 25.5 / 2.85 | 4.21 / 25.2 / 2.61 | 4.99 / 22.9 / 2.56 | 4.54 / 23.9 / 2.59 |
| Filtering, SAMTOOLS_IDXSTATS | 0.08 / 3.58 / 0.05 | 0.07 / 8.93 / 0.05 | 0.07 / 8.72 / 0.05 | 0.07 / 9.28 / 0.05 |
| Filtering, SAMTOOLS_FLAGSTAT | 8.17 / 7.70 / 0.05 | 9.09 / 7.48 / 0.05 | 9.69 / 7.56 / 0.05 | 8.60 / 7.29 / 0.05 |
| Filtering, SAMTOOLS_STATS | 37.0 / 9.48 / 0.15 | 39.9 / 9.57 / 0.15 | 44.0 / 9.51 / 0.15 | 39.9 / 9.49 / 0.15 |
| Quality, PICARD_COLLECTMULTIPLEMETRICS | 104.3 / 2,313 / 0.18 | 105.8 / 2,414 / 0.19 | 114.8 / 2,449 / 0.20 | 99.9 / 2,314 / 0.19 |
| Signal, BEDTOOLS_GENOMECOV | 51.8 / 2,954 / 862.0 | 55.4 / 2,000 / 1,014 | 61.1 / 5,274 / 1,204 | 56.2 / 4,788 / 1,146 |
| Signal, UCSC_BEDGRAPHTOBIGWIG | 18.0 / 105.7 / 187.8 | 19.0 / 83.3 / 210.5 | 23.0 / 111.7 / 234.3 | 22.0 / 122.8 / 222.0 |
| Peaks, MACS3_CALLPEAK | 117.0 / 1,048 / 18.0 | 127.6 / 1,090 / 19.5 | 135.2 / 1,137 / 16.6 | 126.2 / 1,088 / 14.9 |
| Peaks, FRIP_SCORE | 75.0 / 64.8 / 0.06 | 81.0 / 68.5 / 0.06 | 84.0 / 62.7 / 0.06 | 79.0 / 58.3 / 0.06 |
| Peaks, MULTIQC_CUSTOM_PEAKS | 0.01 / 0.00 / 0.06 | 0.02 / 3.04 / 0.06 | 0.01 / 0.00 / 0.06 | 0.01 / 0.00 / 0.06 |
| Quality, ATAQV | 86.2 / 85.4 / 6.97 | 91.1 / 80.5 / 7.50 | 98.5 / 79.7 / 6.49 | 90.3 / 77.0 / 5.84 |
| Peaks, HOMER_ANNOTATEPEAKS | 553.8 / 17,538 / 16.6 | 558.4 / 17,576 / 17.9 | 552.9 / 17,549 / 15.5 | 546.5 / 17,475 / 13.9 |
| Quality, DEEPTOOLS_PLOTFINGERPRINT | 9.00 / 1,459 / 1.35 | 13.0 / 1,518 / 1.55 | 14.0 / 1,515 / 1.68 | 10.0 / 1,521 / 1.63 |
| Signal plots, DEEPTOOLS_COMPUTEMATRIX_REFERENCE_POINT | 18.0 / 1,024 / 81.8 | 18.0 / 1,034 / 87.3 | 19.0 / 1,024 / 92.1 | 19.0 / 1,017 / 90.9 |
| Signal plots, DEEPTOOLS_PLOTHEATMAP | 11.0 / 1,349 / 12.1 | 12.0 / 1,351 / 12.9 | 13.0 / 591.7 / 13.5 | 11.0 / 1,350 / 13.1 |
| Signal plots, DEEPTOOLS_COMPUTEMATRIX_SCALE_REGIONS | 760.0 / 16,091 / 2,852 | 761.0 / 16,159 / 3,084 | 801.0 / 16,146 / 3,303 | 779.0 / 16,144 / 3,263 |
| Signal plots, DEEPTOOLS_PLOTPROFILE | 80.0 / 5,687 / 0.07 | 81.0 / 5,489 / 0.07 | 83.0 / 12,267 / 0.07 | 75.0 / 5,418 / 0.07 |

**Per cell line (24 tasks).**

| Step | GM12878 | K562 |
|---|---:|---:|
| Group alignment, PICARD_MERGESAMFILES_REPLICATE | 374.9 / 1,484 / 5,119 | 404.1 / 1,477 / 5,671 |
| Group duplicate marking, PICARD_MARKDUPLICATES | 493.3 / 28,367 / 5,116 | 532.3 / 28,995 / 5,665 |
| Group duplicate marking, SAMTOOLS_INDEX | 7.25 / 27.0 / 2.91 | 8.30 / 27.1 / 3.01 |
| Group duplicate marking, SAMTOOLS_IDXSTATS | 0.07 / 3.54 / 0.05 | 0.07 / 11.9 / 0.05 |
| Group duplicate marking, SAMTOOLS_FLAGSTAT | 14.8 / 7.65 / 0.05 | 16.0 / 7.55 / 0.05 |
| Group duplicate marking, SAMTOOLS_STATS | 69.5 / 9.55 / 0.16 | 76.1 / 10.3 / 0.16 |
| Group peaks, MACS3_CALLPEAK | 243.7 / 2,040 / 21.0 | 272.7 / 2,166 / 20.7 |
| Group signal, BEDTOOLS_GENOMECOV | 93.9 / 5,681 / 1,715 | 105.9 / 5,184 / 2,241 |
| Group signal, UCSC_BEDGRAPHTOBIGWIG | 32.0 / 162.5 / 329.8 | 41.0 / 198.0 / 395.1 |
| Group peaks, FRIP_SCORE | 154.0 / 75.5 / 0.06 | 162.0 / 76.9 / 0.06 |
| Group peaks, MULTIQC_CUSTOM_PEAKS | 0.01 / 0.00 / 0.06 | 0.01 / 0.00 / 0.06 |
| Group peaks, HOMER_ANNOTATEPEAKS | 546.1 / 17,612 / 20.0 | 553.1 / 17,533 / 20.1 |

**Shared (25 tasks).**

| Step | Seconds / peak RSS in MB / retained MB |
|---|---:|
| Reference, GUNZIP_TSS_BED | 0.01 / 3.57 / 0.96 |
| Reference, GUNZIP_BLACKLIST | 0.01 / 3.82 / 0.06 |
| Input, SAMPLESHEET_CHECK | 0.00 / 4.96 / 0.04 |
| Reference, GUNZIP_GTF | 8.70 / 5.50 / 4,689 |
| Reference, GUNZIP_FASTA | 10.5 / 5.60 / 3,151 |
| Reference, SAMTOOLS_FAIDX | 1.94 / 6.88 / 0.05 |
| Reference, GET_AUTOSOMES | 0.00 / 4.78 / 0.04 |
| Reference, GENOME_BLACKLIST_REGIONS | 0.00 / 8.05 / 0.07 |
| Reference, GTF2BED | 43.0 / 11,625 / 91.3 |
| Reference, BWA_INDEX | 2,284 / 4,658 / 5,425 |
| Sample consensus, MACS3_CONSENSUS | 3.00 / 14.1 / 64.7 |
| Peaks, PLOT_MACS3_QC | 3.00 / 317.7 / 2.60 |
| Sample consensus, SUBREAD_FEATURECOUNTS | 21.0 / 234.5 / 7.86 |
| Sample consensus, HOMER_ANNOTATEPEAKS | 552.7 / 17,750 / 28.6 |
| Reports, ATAQV_MKARV | 0.63 / 5.78 / 5.37 |
| Peaks, PLOT_HOMER_ANNOTATEPEAKS | 4.00 / 252.7 / 0.12 |
| Sample consensus, DESEQ2_QC | 13.0 / 810.0 / 6.90 |
| Group consensus, MACS3_CONSENSUS | 2.00 / 113.6 / 47.9 |
| Reports, IGV | 0.00 / 3.00 / 0.18 |
| Group peaks, PLOT_MACS3_QC | 3.00 / 265.9 / 1.90 |
| Group consensus, SUBREAD_FEATURECOUNTS | 23.0 / 136.9 / 8.36 |
| Group peaks, PLOT_HOMER_ANNOTATEPEAKS | 2.00 / 246.6 / 0.11 |
| Group consensus, DESEQ2_QC | 13.0 / 826.7 / 7.27 |
| Group consensus, HOMER_ANNOTATEPEAKS | 542.8 / 17,653 / 30.5 |
| Reports, MULTIQC | 18.3 / 234.3 / 15.6 |

### The Read quality screen findings

**Fixed** (2026-12-06). Commit b83e67aa counts only failed checks as
warnings and shows acceptable values as plain notes (question 778), which
settles the first two findings below; commit fd65fc4b finds the
title-prefixed MultiQC report, also when a saved analysis is opened,
which settles the third. The findings are kept as found.

- **Usable fragments warning.** The daemon's `Measure::Usable` sets
  `Warning` at 10 million through just under 25 million and `Fail` below
  10 million. The approved drawing also gives its 23.1-million example a
  warning mark. Section 6 and the card's words call for a note in the
  middle band and a warning below 10 million. The app's warning tile and
  Guide rail count every outcome other than `Pass`, and the usable
  fragments table uses the warning colour below 25 million. Four of the
  12 marks come from this band. The smallest fix is to put the four
  middle-band messages in Read quality's existing plain notes, drop the
  middle-band table tint, and use `Warning` below 10 million. Reassess
  the saved quality numbers when opening the screen so the fix works for
  this run. [Daemon bands](../../crates/daemon/src/quick/reads/pipeline/atac_quality/words.rs)
  · [App marks and table](../../app/src/quick/guided/reads/atac/quality.rs)
  · [Approved drawing](ui/atacseq/screens-page.html)
- **Acceptable nonduplicate and TSS bands.** The daemon's shared `band`
  function explicitly maps acceptable to `Warning` and concerning to
  `Fail`. This accounts for four acceptable nonduplicate marks, one
  acceptable TSS mark, and three concerning TSS marks among the 12.
  Section 6 calls the middle bands acceptable and the approved drawing
  uses ideal examples for both measures. The warning treatment for these
  acceptable bands comes from the implementation. The usable-fragments
  fix would leave eight marks. [Daemon bands](../../crates/daemon/src/quick/reads/pipeline/atac_quality/words.rs)
  · [Approved drawing](ui/atacseq/screens-page.html)
- **Dimmed MultiQC button.** The 1.65 MB HTML exists at
  `results/pipeline/multiqc/narrow_peak/atac-encode-reads-analysis_multiqc_report.html`.
  The task passes the analysis title to MultiQC, which puts it in the
  filename. The daemon looks for `multiqc_report.html` at that location
  and saves an empty `multiqc_report` path. The app enables the button
  only when that path is present. ataqv's fixed `html/index.html` exists
  and was saved. The smallest fix is to let the daemon resolve the
  default name or a single title-prefixed report in that folder, both
  when saving the quality record and when opening a saved analysis whose
  path is empty. The existing button can open the path it receives.
  [Default path](../../crates/proto/src/atac.rs)
  · [Daemon report lookup](../../crates/daemon/src/quick/reads/pipeline/atac_quality.rs)
  · [App button](../../app/src/quick/guided/reads/atac/quality.rs)

## Juanjose's answers on the phase 2 screens (2026-12-06)

Questions 788 to 792, on [the phase 2 screens](ui/atacseq/phase2-screens-page.html); every recommended answer:
- **Nearby genes' gene table is kept with the reference** on each server, beside BWA's index, made once for the release with the same lock and receipt (Q788).
- **A changed region needs an adjusted p below 0.05 and more than 2-fold**, as a changed gene does (Q789). Phase 2's gate is judged on these cutoffs.
- **Motifs reads at most 2,000 regions from each of the five bins**, picked the same way every time (Q790).
- **Pathways' default genes are the nearest gene of every changed region**; only regions at promoters stays a choice under Change… (Q791).
- **Build the screens as drawn** (Q792), with the choices that rode on it: the groups come from Your reads and only Levels… is left in Your samples; no GSEA for regions; closed and opened regions in separate motif bins (two and three); the MA plot before the volcano; the Quality check's library-size bars with the part in regions inside; Read quality's footer says “Ready to continue”.
