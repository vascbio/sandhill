# Bulk RNA-seq from FASTQ files

Juanjose approved every recommended answer on 2026-11-27. Phase 1's
background program and Mac measurements are recorded here. The approved
screen drawings and Juanjose's openings of his own studies are separate
work. Figures for nf-core and larger studies are still estimates unless
marked as measured.

## Why

Today the guided bulk analysis starts from counts: a count table of the
person's own, or a GEO study whose ready files Sandhill reads
(`docs/decisions/window.md`, Start an Analysis). A sequencing facility
hands over FASTQ files, not counts. `guided-analysis-plan.md` left them
out on purpose (section 8: "Alignment and counting belong on a server;
that is a plan of its own") and named the risk (section 9: "Most
beginners might start from FASTQ, not a count table").

This plan adds the missing front: from a folder of FASTQ files to the
count table the existing steps already take, with the same manners as the
rest of the Guide: every step shown before it runs, said in plain words
on the person's own data, asked before anything installs or downloads,
and working without an AI account.

## What exists today that this builds on

Read in the code and the decision files, not assumed:

- **Jobs** (`crates/daemon/src/jobs.rs`, `app/src/panes/bottom/jobs.rs`):
  a job is a terminal of kind `job` under its own small host program, so
  it keeps running when Sandhill quits, when the connection drops and
  when the background program restarts. Its output is kept on disk as its
  log. The Jobs tab lists jobs with Running, Finished, Stopped or
  "Failed, exit N", the time, the processor and memory in use, and Stop,
  Run again and Remove. The app tells of each job that ended, also those
  that ended while it was closed. On a Mac the Mac is kept awake while a
  job runs (a laptop on battery still sleeps when its lid closes). A
  `.nf` file already runs with `nextflow run`.
- **Devices** (`crates/link/src/ssh.rs`, `docs/decisions/devices.md`):
  servers are reached over ssh with Sandhill's background program on
  them; Intel/AMD Linux only (ARM Linux is refused at Connect). The
  background program already reports each device's cores, memory and
  free disk.
- **Installs** (`crates/daemon/src/quick/install.rs`, `runtime_plan.rs`,
  `own.rs`, `space.rs`): every install is planned and shown first (what,
  where, the tool, the commands, the download size), checks free space
  before it starts, runs as a job, and is written into What Sandhill
  Installed so it can be removed. Sandhill's own micromamba installs from
  conda-forge and bioconda into Sandhill's folder. `sandhill-omicverse`
  is the model for a tool set with exact pinned versions that move only
  after Sandhill's tests, with Check and Repair.
- **Reading counts** (`crates/daemon/src/quick/geo/counts.rs`,
  `recognise.rs`): Salmon, kallisto and RSEM files are recognised;
  estimated counts are rounded and the report says so. A Salmon file
  whose rows are transcripts is refused today ("sum the transcripts to
  genes first (for example with tximport)"). This plan adds that summing.
- **The guided bulk steps** (`crates/daemon/src/quick/guided.rs`,
  `assets/quick/quick.R`): Your samples, Quality check, Find changed
  genes, Pathways, Report, each reading the files the step before saved.
- **The Viewer** (`app/src/panes/viewer.rs`): an `.html` file opens in
  it with its scripts and pictures; MultiQC reports are named in
  `docs/design.md` as a case it was made for.
- **The device row** in the GEO page ("Download on:") already lets the
  person pick which device does the work.

## The short answer

1. **Count with Salmon, not with the big pipeline, first.** Sandhill
   writes a short, readable script: fastp (trims and measures the reads),
   Salmon (counts), tximport in R (adds transcripts up to genes), MultiQC
   (the report). nf-core/rnaseq comes later, on servers only, for people
   who need alignments.
2. **It runs on a connected server or on this Mac**, on whichever device
   the FASTQ files are. Sandhill checks cores, memory and disk first and
   says plainly when a device is too small.
3. **The tools go into one pinned set, `sandhill-rnaseq`,** made by
   Sandhill's micromamba in Sandhill's folder, reviewed first. No Java,
   no Nextflow, no containers, no administrator rights for this path.
4. **The reference is GENCODE, human and mouse,** one pinned release,
   downloaded and indexed once per device and reused by every analysis.
5. **Three new steps go in front of the existing five:** Your reads,
   Count the reads, Read quality. Then Your samples and the rest, as
   today.
6. **Clusters with a scheduler and public FASTQ from GEO/SRA are left out
   of this plan,** each with a reason and a place to come back to.

## 1. Where it runs

**Recommended: both a connected server and this Mac, the device being the
one that holds the FASTQ files.** Start an Analysis gets the same device
row the GEO page has ("Count on: This Mac / server name"), and the folder
window browses that device. Reads are never copied between devices in
this plan (section 14).

Why both: with the Salmon path (section 2) the work fits on an ordinary
Apple-silicon laptop for a small study, and Juanjose's colleagues who have
no server can still start. A server stays the better place for a full
study, and the page says so.

**What a device must have** (the Salmon path; all checked before
anything starts, from numbers the background program already reports):

| | Least | Comfortable |
|---|---|---|
| System | Intel/AMD Linux server, or an Apple-silicon Mac on macOS 14 | the same |
| Cores | 4 | 8 to 16 |
| Memory | 16 GB (small index, see 4) | 32 GB or more (full index) |
| Free disk | the reference (section 4) + about 10 GB + room for one sample's trimmed reads at a time | 100 GB |
| Network | reaches conda-forge, bioconda and GENCODE, once | the same |
| Rights | an ordinary account; no administrator password | the same |

The device review uses the approved 16 GB minimum and selects the full
index from 32 GB. On the Mac, the largest measured build peaked at
26.78 GB. The four index measurements are in section 4.

**What a server does not need:** Docker, Singularity, Java, Nextflow, a
scheduler, R (unless the analysis itself lives there, as today).

**On a shared server** the run is polite by default: it uses all but two
cores, up to 16, and runs at low priority (`nice`). "Cores to use" is a
choice behind Change….

**On a Mac laptop, if someone tries:**
- **Enough memory and disk:** it runs. The page says "This will take
  about N hours on this Mac. Keep it plugged in." The Mac is kept awake
  while the job runs, as for every job. Closing the lid on battery puts
  the Mac to sleep; the run pauses and goes on when it wakes.
- **16 GB of memory:** offered with the small index (section 4), with one
  line on what that gives up.
- **8 GB of memory, or too little free disk:** refused before anything
  downloads, with the numbers ("This Mac has 8 GB of memory; counting
  human reads needs 16 GB.") and "Use a Server…", which opens Devices.
- **A restart or shutdown** stops the run; Continue picks up after the
  last finished sample (section 6).

**The later nf-core path** (section 2) is for servers only and asks much
more: 16 cores, 64 GB of memory, about 500 GB of free disk and Apptainer,
Singularity or Docker already on the server. On a Mac it is not offered.

## 2. Which way to get counts

Two ways were compared for a typical study: 12 samples, 30 million read
pairs each, human.

### nf-core/rnaseq

The community's standard pipeline, run by Nextflow. The current release
is **3.28.0** (changelog dated 2026-11-10; GitHub's release page says 12
November), and it needs Nextflow 25.10.4 or newer (**read**). Its
defaults, **read** from its own `nextflow.config`: the aligner is
`star_salmon` (STAR aligns to the genome, Salmon counts from the
alignments), the trimmer is Trim Galore, no pseudo-aligner unless asked,
and a long list of quality tools that are all on (FastQC, RSeQC,
Qualimap, dupRadar, duplicate marking, StringTie, bigWig files, DESeq2's
sample plots, MultiQC). Salmon alone is `--skip_alignment
--pseudo_aligner salmon`.

What it costs:
- **Memory:** its own pages say STAR needs "typically around 38GB for the
  Human GRCh37 reference genome" (**read**); STAR's own README says "at
  least 16GB, ideally 32GB" for mammals (**read**). The pipeline's
  standard steps ask for up to 12 cores and 72 GB each, and one class of
  step for 200 GB (**read**, `conf/base.config`); on a smaller machine
  Sandhill must write a limits file or the run refuses to start.
- **Disk:** the STAR index is about 30 GB; each sample leaves several
  copies of its reads and alignments in Nextflow's work folder, about 20
  to 40 GB a sample, so **300 to 500 GB for 12 samples**, plus 60 to 120
  GB of results when alignments are kept (**estimates**; nf-core's pages
  give no figure, see section 15).
- **Time:** about 12 to 24 hours on a 16-core, 64 GB server
  (**estimate**).
- **Software:** Nextflow, Java 17 to 26 (**read**), and about 40 tools.
  nf-core's pages say "Please only use Conda as a last resort" and "We
  highly recommend the use of Docker or Singularity containers"; its ARM
  profile is called experimental (**read**, from a summary of the usage
  page). So in practice it needs containers, which need an administrator
  to have set up.

What it gives that the light way doesn't: alignments (BAM files) to look
at in a genome browser, genome-level quality measures (where in genes the
reads fall, duplication against expression, intron and intergenic
shares), and a name every reviewer and core facility knows.

### The light way: fastp, Salmon, tximport

Salmon counts reads against the transcripts directly, without writing
alignments. tximport (a Bioconductor package) adds the transcripts up to
genes. This is the route Bioconductor's own DESeq2 workflow teaches, and
it is what nf-core runs inside `star_salmon` for the counting itself.

What it costs:
- **Mac measurement (Apple silicon, 64 GB, 20 cores, 16 used):** One
  million paired reads from a human GEUVADIS library (ENA ERR188297),
  153.63 MB compressed, used 141.47 MB of trimmed files. This was a
  standalone measurement outside the automated checks.

  | Step | Wall time | Peak resident memory |
  |---|---:|---:|
  | fastp | 14.21 s | 1.49 GB |
  | Salmon, small index | 17.46 s | 4.47 GB |
  | Salmon, full index | 30.96 s | 13.28 GB |

  Trimming and counting took 31.67 s with the small index and 45.17 s
  with the full index. Time includes loading the index. These times
  exclude input verification, tximport and MultiQC. Adding up the
  genes once per analysis took 70.80 s (small) and 71.10 s (full),
  peaking at 0.76 GB and 0.71 GB respectively. Each table held 82,323
  genes with the matching annotation. The daemon also ran the full
  count with the macOS lock on and a reference location outside its
  default reference folder. fastp kept 965,682
  pairs. Salmon placed 94.72% of those with the small index and 91.76%
  with the full index. The small and full indexes have separate methods
  records because their counts can differ. Disk sizes and memory use
  decimal GB and MB. The benchmark ran the same program options as the
  counting script. [ENA run record](https://www.ebi.ac.uk/ena/browser/view/ERR188297)
- **Space in an analysis:** The script holds one sample's trimmed reads
  at a time by default and deletes them when that sample finishes. The
  review reserves 1.5 times the largest sample's input size for those
  files, or 1.5 times all input sizes when keeping them, plus room for
  the count tables and logs.
- **Larger studies:** The review estimates time from input size, index
  and cores. A 30-million-pair sample and a server have yet to be timed.
- **Software:** three programs from bioconda (Salmon 2.12.0, fastp 1.4.0,
  MultiQC 1.35 are the current ones, **read**) and tximport in R. Salmon
  and fastp are built for Intel/AMD Linux and for Apple-silicon Macs, and
  MultiQC is a Python package not tied to one kind of machine (**read**);
  that everything MultiQC depends on installs on an Apple-silicon Mac is
  checked when the pins are written.

What it gives up: no alignments, so nothing to open in a genome browser
and no genome-level quality measures. Two of the useful ones can still be
had cheaply from the counts: the share of reads on ribosomal RNA genes
and on mitochondrial genes (the annotation names each gene's type).

### Recommendation

**The light way first, as Sandhill's own tested script; nf-core/rnaseq
later as a second choice on servers ("Full pipeline with alignments").**

Reasons:
- For finding changed genes the counts are as good; the difference is in
  the extras, not the answer.
- It runs where Juanjose's colleagues are: a laptop, or a modest server
  with no administrator.
- It is a tenth of the time and a hundredth of the disk, so a first
  attempt that goes wrong costs an afternoon, not a weekend.
- Sandhill can test it end to end on a tiny data set in its own checks
  (section 12); nf-core's smallest test still pulls its containers.
- The script is short enough to read. It is written into the analysis
  folder and runs without Sandhill, as `steps.R` does: the person owns
  it.

The sample sheet Sandhill writes uses nf-core/rnaseq's own columns
(`sample`, `fastq_1`, `fastq_2`, `strandedness`; **read**), so the same
folder can be handed to a core facility's nf-core run unchanged, and
Sandhill's later nf-core choice starts from the same file.

### How the light way works, step by step

For each sample, in turn (several at once on a big server):
1. **fastp** removes adapters and poor ends, and writes its measurements.
2. **Salmon** counts the trimmed reads against the index, working out the
   library type by itself (`--libType A`, which looks at the first few
   thousand reads; **read**), with its corrections for sequence and GC
   bias on.
3. The trimmed reads are deleted; the sample is marked done.

Then once:
4. **tximport**, using the pinned counting environment's R, adds
   transcripts up to genes and writes the gene count table. Your
   samples reads that table in the analysis's R session. The counts are tximport's
   length-scaled ones, which DESeq2, edgeR and limma can take as an
   ordinary count table; they are rounded to whole numbers, and the
   report says they are estimates, as the settled rule for Salmon files
   already has it.
5. **MultiQC** gathers fastp's and Salmon's measurements into one page.

## 3. How the software gets there

**Recommended: one pinned tool set, `sandhill-rnaseq`, made by Sandhill's
micromamba from conda-forge and bioconda, in Sandhill's folder
(`~/.sandhill/environment`), on the device that counts.** It is made the
way `sandhill-omicverse` is: an exact list shipped with Sandhill
(`sandhill-rnaseq.json`, per platform), which moves only after
Sandhill's tests pass with the new versions.

- **Asked first, with the usual review:** what and why ("Salmon, fastp
  and MultiQC, to count your reads"), the packages and versions, the
  measured download and installed size, the free space, the tool, the
  folder and the commands. The Mac package archives total 462.30 MB and
  the installed environment measured 2.11 GB. The tools live under
  `environment/reads-tools`, separate from the R and Python setup.
  They installed in 72 seconds
  in the isolated test home. The Linux archives total 535.09 MB from
  a package solve for x86-64 Linux. One pinned dependency declares
  glibc 2.28 or later. Its installed size awaits a server.
- **Recorded** in What Sandhill Installed, so it is listed with its size
  and can be removed there; Check and Repair compares it with the shipped
  list.
- **tximport** is pinned at 1.38.2 in the same reviewed environment.
  The counting job uses that environment's R to add up the transcripts.
  Your samples and the later Guide steps read its table in the analysis's
  chosen R session. Counting leaves that session's packages alone.
- **Why not use what the server already has** (its own Salmon, a module,
  a conda of the person's): the index a Salmon builds is tied to its
  version, and Sandhill can only stand behind what it tested. "Use the
  tools already on this server" is left out for now (section 14).

**What Sandhill never touches:** the person's own conda and its
environments, modules, shell start-up files, `PATH`, anything that needs
`sudo`, Docker or Singularity themselves. It never installs a container
system.

**For the later nf-core choice** (phase 4): Nextflow and Java go into a
second pinned set from the same channels (Nextflow 26.10.7 is on bioconda
as a package not tied to one kind of machine; conda-forge's newest Java,
27, is outside the range
Nextflow's page gives, 17 to 26, so Sandhill pins 21; **read**). The
pipeline's own tools come from Apptainer or Singularity when the server
has one, else Docker when the person may use it; with neither, Sandhill
says the full pipeline needs one of them and that an administrator
installs it, and offers the light way. Conda for the pipeline's tools is
not offered, since nf-core itself calls it a last resort.

## 4. The reference

**Recommended: GENCODE, human and mouse, one pinned release.**

| | Human | Mouse |
|---|---|---|
| Release now (**read**) | GENCODE 50, GRCh38.p14 | GENCODE M39, GRCm39 |
| Genome (primary assembly), download | 845.64 MB | 774.68 MB |
| All transcripts, download | 183.55 MB | 135.51 MB |
| Matching all-regions annotation (GTF), download | 128.72 MB | 91.74 MB |
| Together for the full index | 1.16 GB | 1.00 GB |
| Small index on disk, measured | 2.08 GB | 1.42 GB |
| Full index on disk, measured | 10.54 GB | 8.71 GB |

The Mac measurements used Salmon 2.12.0 at 16 threads. Wall time below is
Salmon's index build, after the checked downloads. Peak scratch and index
space were sampled during the build. The compressed sources are extra.

| Index | Wall time | Peak resident memory | Peak build space seen |
|---|---:|---:|---:|
| Human, small | 10.56 s | 5.31 GB | 4.44 GB |
| Mouse, small | 7.79 s | 4.70 GB | 2.65 GB |
| Human, full | 185.59 s | 26.78 GB | 20.86 GB |
| Mouse, full | 185.41 s | 23.59 GB | 20.14 GB |

The full build puts the primary genome after the transcripts and lists
its sequence names as decoys. The all-regions GTF includes patches,
alternate loci and scaffolds from the all-transcript FASTA. The
chromosome-only human GTF left 12,136 transcripts without annotation in
the first measurement. Repeating tximport with the all-regions GTF
matched the transcripts. The compressed files are pinned to the sizes
and MD5 checksums published with [human release 50](https://ftp.ebi.ac.uk/pub/databases/gencode/Gencode_human/release_50/MD5SUMS)
and [mouse release M39](https://ftp.ebi.ac.uk/pub/databases/gencode/Gencode_mouse/release_M39/MD5SUMS).

Why GENCODE:
- It is the same gene annotation as Ensembl's for human and mouse
  (GENCODE's FAQ: "essentially identical", **read**), in the form the
  field quotes in papers.
- It offers the transcripts as a ready file, so nothing has to be cut out
  of the genome first, and its annotation carries each gene's symbol and
  type, so **gene symbols come from the same file the counts were made
  with**: no extra package and no symbols that disagree with the counts.
- It publishes checksums beside the files (`MD5SUMS`, **read**).

Why not the others:
- **iGenomes:** nf-core's own page says its files "are significantly
  outdated. For example, human annotations are from Ensembl release 75",
  a copy it says was downloaded in July 2015 (**read**).
- **Ensembl directly:** right for other organisms (phase 3), but for
  human and mouse it adds nothing over GENCODE and needs two transcript
  files joined.

**Two indexes, and which is used.** Salmon's authors recommend an index
that also holds the whole genome as a "decoy", so a read from outside any
known gene isn't counted for a look-alike gene; nf-core builds this kind.
It needs much more memory to build. A plain transcripts-only index is
small and quick and is what many labs use.
- **Recommended: the full index (genome as decoy) on a device with 32 GB
  of memory or more; the small index below that,** with one line saying
  so ("This Mac has 16 GB, so Sandhill uses the smaller index. A few
  genes with close look-alikes can get slightly more reads."). Which
  index was used is stored with the analysis. The 32 GB line leaves room
  above the measured Mac build. Server measurements still need to be made.

**Where it is kept:** a new part of Sandhill's folder,
`~/.sandhill/references/<organism>-<release>/`, on the device that
counts: the downloaded files, their checksums and where they came from,
and the index with the Salmon version that built it. One copy per device,
used by every analysis there. Because many servers give a small home
folder, the review shows the folder with its free space and a Change…
that picks another (a data or scratch disk); the choice is remembered for
that device.

**Built once.** The first analysis on a device downloads and builds; the
next finds it ("Human reference GENCODE 50: ready, built 2026-12-03").
Two analyses that ask at the same time wait for one build. A newer
Sandhill with a newer pinned release builds a new folder beside the old;
analyses made before keep using theirs, and Resources and Storage lists
each with its size and Remove (asked first, and refused while an analysis
is using it).

**Asked first,** in the same review as the tools: what is downloaded,
from where, how big, how long the index takes, and where it goes.
Downloads are checked against Sandhill's pinned checksums and thrown away
when they don't match, as files for servers are.

**Other organisms.** The first published choices are zebrafish
(GRCz11) and rat (GRCr8), both pinned to [Ensembl release
116](https://jun2026.archive.ensembl.org/info/data/ftp/index.html).
Sandhill checks the sizes and SHA-256 digests of their files and
uses the symbols from that release's GTF. The zebrafish pin uses the
GTF that includes alternative scaffolds. The default GTF leaves out
6,029 transcripts present in the published cDNA.

For your own reference, choose a GTF and a genome or transcript FASTA.
Sandhill can make the transcript sequences from the genome and GTF
exons. A transcript FASTA alone with the GTF uses the smaller index.
The check identifies missing transcript names, a different transcript
version, or genome sequence names and coordinates that do not match.
Sandhill keeps its own checked copies in the reference folder.

For a server without internet access, **Download on This Mac and
Send** downloads the same pinned files into this Mac's reference
folder and sends them over the open Sandhill connection. A later
attempt resumes from the bytes the server has saved. The server
verifies the files before it builds its own index. Its counting tools
need to be installed separately if it cannot reach their download sites.

**Phase 3 Mac measurement.** Zebrafish was the smaller choice. Its
published genome FASTA is 503 MB compressed, compared with 851 MB for
rat. On Apple silicon (64 GB, 20 cores, 16 used), the smaller GRCz11
index took 20.94 seconds from the start of index preparation until
counting could check the reads. Salmon peaked at 1.82 GB resident memory
and the daemon and its jobs together peaked at 1.96 GB, sampled every
0.15 seconds. The index used 209 MB and the compressed reference inputs
54.8 MB. The disk stayed above 155 GB free. The full Ensembl index
and a real fish study are still to be tried.

## 5. The sample sheet: Your reads

**Finding the files.** The person picks a folder. Sandhill looks in it
and two folders down for `.fastq.gz`, `.fq.gz`, `.fastq` and `.fq`, and
reads the names:
- **Pairs:** `_R1`/`_R2`, `_1`/`_2`, `.R1.`/`.R2.`, `.1.`/`.2.` before
  the ending, with or without Illumina's `_001`.
- **Lanes:** `_L001`, `_L002`… of the same sample are one sample with
  several files, counted together (the same rule as nf-core's sheet: the
  same sample name on several rows).
- **A sample's name:** the file name without the sample number (`_S7`),
  lane, read and ending; or the folder's name when each sample has its
  own folder. Made safe for R and unique, as GEO titles are.
- **Set aside, with the reason shown:** index reads (`_I1`, `_I2`),
  `Undetermined` files, and a read 1 with no read 2 when the others are
  paired.

**The table.** One row per sample: a tick (all ticked at first), the
name (editable), single or paired, its files, their size. Above it one
line: "12 samples, paired-end, 58 GB, in /data/run42". A row's menu
changes its files when the guess is wrong. Nothing is counted for an
unticked sample.

**An existing sheet.** A sample sheet can be chosen as today (CSV, TSV,
TXT, Excel). Two kinds are understood:
- the kind the bulk analysis already reads (a sample column and one
  column per condition): its names are matched to the samples found, by
  exact name first; guesses must be confirmed, as in the GEO matching
  table; its conditions go on to Your samples;
- an nf-core/rnaseq sheet (`sample`, `fastq_1`, `fastq_2`,
  `strandedness`): used as written.

Sandhill writes `data/reads.csv` in nf-core's columns either way, with
`strandedness` set to `auto`.

**Conditions** are not needed to count. They are named in Your samples,
as today. Recommended: Your samples opens for naming the groups **while
the reads are being counted**, since that is when the person is waiting;
its checks on the counts wait for the counts.

**Organism.** Your reads offers human, mouse, the pinned Ensembl
species and your own reference files. The quick check says when the
selected reference is a poor match for a sample.

**Strandedness and single or paired.** Never asked. Salmon works the
library type out, and the step reports it per sample in plain words
("paired-end, stranded (reverse)"). Samples that differ from the others
are a warning.

**The quick check.** Before the long run, Sandhill counts the first
million reads of every sample (about a minute each once the index
exists; **estimate**). It catches, before hours are spent: a read 1 and
read 2 that don't belong together, a file cut short, the wrong organism
("Only 3% of sample KO_2's reads match the human reference. Is this
mouse?"), and samples of different library types. nf-core does the same
kind of sub-sampling to work out strandedness (1 million reads, **read**).

**What kind of library.** This is for standard RNA-seq (poly-A or
ribosomal-RNA-depleted, full-length). Your reads says so in one line; 3′
libraries (QuantSeq) and UMIs are left out (section 14).

## 6. While it runs

**The run is one job,** so everything Jobs already promises holds: it
goes on when the Mac sleeps, when Sandhill quits, when the connection
drops, and when the background program restarts. It shows in the Jobs
tab like any job, with its log.

**Progress the person can follow,** in the Count the reads step:
- one line on top: "Sample 5 of 12 · counting · 1 h 12 min so far",
  and, once the first sample is done, "about 1 h 40 min left" worked out
  from the samples already finished, never promised before;
- the reference first, when it is new: "Downloading the human reference:
  640 MB of 1.1 GB", then "Building the index (once on this server)";
- a row per sample: waiting, trimming, counting, done (with its reads
  and the share counted), or failed (with the reason, section 8).

How the Guide knows: the script writes a line to a small progress file in
the analysis folder each time a sample changes state. The Guide reads
that file, so it shows the truth after a reconnect or a restart of
Sandhill without anything having had to stay connected.

**Stopping.** Stop asks in its row ("Stop counting?" Cancel, then Stop):
finished samples are kept; the one in progress is thrown away.

**Resuming.** Continue runs the same script again; a sample marked done
is skipped, so only unfinished samples run. The same after a dropped
connection, a restart of the server, a Mac that was shut down, or a
failure that was fixed. (For the later nf-core choice this is Nextflow's
own `-resume`, which needs its work folder and its `.nextflow` folder
kept; **read**.)

**Quitting Sandhill.** The quit card works as settled: Keep Running and
Quit leaves the count running; Stop All and Quit stops it like every job.

**Telling the person.**
- Inside Sandhill: the existing notice for a job that ended, and the
  analysis's row in Recent says "Counts ready" or "Stopped: no space
  left".
- Recommended in addition: a macOS notification when a count ends or
  fails while Sandhill is not in front ("Treated vs control: counts
  ready, 12 samples"). Sandhill has no system notifications today, so
  macOS asks the person once to allow them. With Sandhill quit, nothing
  can be sent; the news is there when it opens.

**The log.** Show Log opens the job in the Jobs tab. Each tool's own
output is also kept per sample in the analysis folder, so a failure can
be read later.

## 7. When it ends

**Read quality** (a step of its own). On top, Sandhill's own summary, a
sentence made from the numbers ("12 samples, 28 to 34 million read pairs
each; 91% to 94% counted; all paired-end, stranded (reverse)."), and a
table per sample: reads, share kept after trimming, share counted,
library type, duplicated share, share on ribosomal RNA genes, share on
mitochondrial genes. Under it, Open the Full Report shows MultiQC's page
in the Viewer.

**What to look at,** in the step's own words (Juanjose reads and approves
these and the cutoffs before it ships, as for every step):
- **Share counted** (reads Salmon could place): usually above 70% for a
  good library on the right organism. A warning under 50%; under 30%
  the step asks whether the organism is right.
- **Reads per sample:** a sample with under a third of the median is a
  warning, the same rule the Quality check uses for library sizes.
- **Library type** the same in every sample.
- **Ribosomal RNA share:** a warning above 20% (the depletion or poly-A
  selection didn't work well for that sample).
- **Duplicated share** is shown with a line that high values are normal
  in RNA-seq for highly expressed genes, and is never a warning by
  itself.

Each warning names the sample and offers Leave Out a Sample…, which is
the existing one.

**The counts handed on.** Count the reads writes, in the analysis folder:
- `results/reads/gene_counts.tsv`: one row per gene, with `gene_id` (as
  GENCODE writes it, `ENSG00000141510.17`), `gene_name` (the symbol) and
  one column of whole numbers per sample. **This is the analysis's count
  table:** Your samples opens on it exactly as it opens a table the
  person chose, so nothing after it changes;
- `results/reads/gene_tpm.tsv` and `gene_lengths.tsv`, for people who
  want them;
- each sample's Salmon folder (`quant.sf` and its measurements) and
  fastp's files;
- `results/reads/multiqc_report.html`.

**Gene IDs to symbols.** The symbols are already in the table, taken from
the annotation the counts were made with, so Add Gene Symbols has nothing
to do and no organism package is needed for it. Pathways still uses
`org.Hs.eg.db` or `org.Mm.eg.db` as today; the version ending of the IDs
is dropped before matching, as the settled rule says.

**The report** gains a methods paragraph made from the record: the tools
and versions, the GENCODE release and genome, which index, the library
type found, reads per sample, samples left out and why, and that the
counts are estimates rounded to whole numbers; with the tools'
citations.

**What is kept, and cleaning.**
- Kept: everything in `results/reads/` (under 1 GB for 12 samples,
  **estimate**) and the script.
- Not kept: trimmed reads, deleted as each sample finishes. "Keep the
  trimmed reads" is a choice behind Change…, with their size said.
- Never touched: the person's FASTQ files. `data/reads/` holds links to
  them, never copies, as the settled rule for inputs says.
- The reference stays for the next analysis; it is listed with its size
  on Resources and Storage and removed there, asked first.
- A stopped or failed run can leave part of a sample behind; the step
  says how much and offers Clean Up, asked first.
- For the later nf-core choice, cleaning matters much more: its work
  folder is 300 to 500 GB for a study like this (**estimate**). When a
  run has finished and its counts are safe, the step says the folder's
  measured size and offers "Delete the work folder (412 GB)…", asked
  first, with one line that resuming this run is no longer possible
  afterwards. Alignments in the results are listed with their size too.

## 8. When it fails

Each failure is said in one or two plain sentences with what to do,
never as the tool's own error; the tool's error is behind Show Log.
Recognised from the exit code and the log, per sample where it can be:

| What happened | What Sandhill says | What it offers |
|---|---|---|
| Not enough memory (checked first; else the system kills the tool) | "The server ran out of memory while building the index. It has 16 GB; this needs about 30 GB." | Use the Smaller Index; or another device |
| Not enough disk (checked first with the measured need; again before each sample) | "The disk holding the analysis is full: 2 GB free, the next sample needs about 6 GB." | Free Up Space (the existing one); then Continue |
| A FASTQ file cut short or damaged | "KO_2_R2.fastq.gz ends in the middle of a read. It was probably not copied completely." | Check the file against the facility's checksum; replace it, then Continue (only that sample runs); or Leave Out a Sample… |
| Read 1 and read 2 don't match | "KO_2's two files have different numbers of reads, so they aren't a pair." | Choose the right files in Your reads |
| A file that isn't FASTQ | "sample.bam is an alignment file, not reads." | Nothing; the row is set aside |
| A tool is missing or broken | "Salmon isn't where Sandhill installed it." | Check and Repair |
| No network for the tools or the reference | "This server couldn't reach GENCODE (ftp.ebi.ac.uk)." | Try Again; or, in phase 3, Download on This Mac and Send |
| A download that doesn't match its checksum | "The download was damaged on the way and was thrown away." | Try Again |
| The reference folder can't be written or is too small | The folder, its free space and the need | Change… the reference folder |
| Almost no reads counted | "Only 3% of the reads match the human reference." | Change the organism; or go on |
| The device restarted, or the Mac was shut down | "Counting stopped when the server restarted. 7 of 12 samples are done." | Continue |
| R stopped during the adding-up step | The settled words for a Guide step whose R stopped | Run |

One sample's failure doesn't stop the others: the run goes on and the
step ends as "11 of 12 samples counted", with the failed one named.

When a facility's checksum list (`MD5.txt`, `md5sum.txt`) lies beside
the reads, the quick check compares the files with it and says so ("All
24 files match the facility's checksums"), which settles most damaged
files before the run.

## 9. Cluster schedulers (Slurm and others)

**Recommended: out of this plan.**

- On a cluster, Sandhill's background program runs on the login node,
  where heavy work is not allowed; the work has to be handed to the
  scheduler. Every cluster differs (queues, accounts, time limits, where
  big files may go), so this is a set of questions of its own, and a
  wrong guess wastes someone's allocation.
- Nextflow already knows the schedulers (Slurm, LSF, SGE, PBS and others,
  **read**), which is one more reason the nf-core choice is the right
  home for it. Clusters come with phase 4 or in a plan of their own.

**What this plan does do:** when the device has a scheduler's commands
(`sbatch`, `qsub`, `bsub`), the page says: "This looks like a cluster's
login node. Most clusters don't allow heavy work here. Sandhill can't
hand work to the scheduler yet." and the person ticks "I'm allowed to
run this here" to go on. Nothing is refused, since some labs' "cluster"
is one big machine.

## 10. Public data (FASTQ from GEO or SRA)

**Recommended: out of this plan; the next plan after it.**

- For human studies GEO already gives ready counts, and for many others
  the authors' count files work; both are built. Reads are only needed
  for the rest.
- The downloads are large (50 to 60 GB for the typical study,
  **estimate**) and slow, and they fail in their own ways, so they
  deserve their own progress, retry and space rules.
- It builds directly on this plan: once reads are in a folder, everything
  here applies.

When it comes, the recommendation is: the GEO page gains "Count from the
reads" for a study with no usable counts; the files come from ENA's ready
FASTQ copies over HTTPS first (no extra tool), with `fasterq-dump`
(sra-tools 3.4.1 is on bioconda for Linux and Apple-silicon Macs,
**read**) when ENA has none. nf-core/fetchngs (1.13.0, **read**) belongs
with the nf-core choice, not with the light way.

## 11. The screens

For a designer to draw later. Nothing is drawn here.

**New**
1. **Start an Analysis, kind of experiment:** Bulk RNA-seq now asks what
   the person starts from: "A count table" (today's) or "FASTQ files
   (reads from the sequencer)", each with one line on what it needs.
2. **Start an Analysis, your reads folder:** the "Count on:" device row
   (built like "Download on:"), Choose the Folder…, an optional sample
   sheet, then one line on what was found ("12 samples, paired-end, 58
   GB"), and Name and place as today.
3. **Your reads** (Guide step 1): the summary line, organism, the sample
   table (tick, name, single or paired, files, size), the files set
   aside with reasons, the sample sheet card, and the quick check's
   result.
4. **The review before counting** (opens under Count the reads' button,
   like the Python downloads' reviews): the device's verdict (cores,
   memory, disk, each with a tick or the reason), the tools to install,
   the reference to download and build with its folder and Change…, the
   total download, the free space, the expected time, and the script.
   Parts already there read "ready".
5. **Count the reads** (Guide step 2): before the run (what will happen,
   in three lines), during it (the top line, the reference line, the
   sample rows, Stop, Show Log), after a stop or failure (what is done,
   the reason, Continue, Clean Up), and done.
6. **Read quality** (Guide step 3): the summary sentence, the per-sample
   table, the warnings, "What to look at", Open the Full Report.
7. **The MultiQC report in the Viewer:** the Viewer as it is; listed so
   the designer checks MultiQC's own page in light and dark.
8. **The login-node line** and its tick (section 9).
9. **The macOS notification** texts (count ready, count stopped).

**Changed**
10. **The Guide's header and rail** for a FASTQ analysis: eight steps
    (Your reads, Count the reads, Read quality, Your samples, Quality
    check, Find changed genes, Pathways, Report); the header names the
    organism and the reference.
11. **Your samples:** open for naming groups while counting runs, with a
    line that its checks wait for the counts.
12. **R and Python:** a row for the read-counting tools (not made, Make…;
    or ready, with the pinned versions and Check and Repair), like
    `sandhill-omicverse`'s.
13. **Resources and Storage, What Sandhill Has Put Here:** the references
    (organism, release, index, size, used by which analyses, Remove) and
    the tool set.
14. **Recent:** an analysis's row says Counting, Counts ready or Stopped.
15. **The report:** the reads paragraph in the methods.

## 12. How it is built, the phases and the checks

### How it is built

- **Daemon**, a new module `crates/daemon/src/quick/reads/`:
  - `find.rs`: file names to samples, pairs and lanes; the sample sheet
    kinds; writes `data/reads.csv`.
  - `reference.rs`: the pinned releases, download with progress and
    cancel (the daemon's existing downloader), checksums, the index, the
    lock that makes two analyses share one build, the list for Storage.
  - `plan.rs`: the review (device verdict from the existing system
    numbers, tools, reference, space with the settled reserve rule).
  - `run.rs`: writes the script and starts it as a job; reads the
    progress file; Stop, Continue and Clean Up.
  - `summary.rs`: reads fastp's and Salmon's measurement files into the
    Read quality numbers and checks.
  - `failure.rs`: the table of section 8.
  - `assets/quick/sandhill-rnaseq.json` (the pins), a script template,
    and a `tximport` action in `assets/quick/quick.R`.
- **Record:** `analysis.json` gains the reads as inputs (path, size and
  SHA-256, the checksum worked out as each sample is read), the
  reference and tools used, the three steps, and the counts as a step's
  output that Your samples reads. The kind stays bulk RNA-seq.
- **Protocol** (`crates/proto`): find reads, plan, start, state, stop,
  clean; the reference list and removal.
- **App:** `app/src/welcome/start_analysis/reads.rs`; the three steps
  beside the existing bulk steps; the R and Python row; the Storage
  rows; the macOS notification.
- This touches both the app and the daemon in many files, which is why
  it is phased.

### Phases

Each ends with something Juanjose opens on real data.

1. **Reads to counts, on one device.** Start an Analysis from a FASTQ
   folder, Your reads, the review, the tools and the human and mouse
   references, Count the reads with progress, Stop and Continue, the
   count table handed to Your samples and on through the existing steps.
   Also here: the measurements that replace this plan's estimates
   (memory to build each index, time and disk per sample), on a server
   and on a Mac.
   *Juanjose opens:* a real study of his own, from its FASTQ folder to
   the volcano plot, on a server; and a small one on his Mac.
2. **Read quality and failures.** The Read quality step and its checks,
   MultiQC in the Viewer, the quick check, the failure messages of
   section 8, Clean Up, the methods paragraph, the notification, the R
   and Python and Storage rows, Your samples open during the run.
   *Juanjose opens:* the same study's Read quality, and a copy with one
   file cut short on purpose and one mouse sample among the human ones.
   The automated check uses paired reads from seeded random DNA with no
   15-base match on either strand of the small human reference. This replaces
   the mouse transcript formerly used by the automated check.
3. **More references and getting them there.** Other organisms from
   Ensembl or the person's own files; Download on This Mac and Send for
   a server without network; the reference folder on another disk.
   *Juanjose opens:* a study of an organism his colleagues use (zebrafish
   or rat, his pick).
4. **The full pipeline, nf-core/rnaseq, on servers.** Its own short plan
   first (containers found, the limits file, progress from Nextflow's
   trace file, `-resume`, the work folder's cleaning, clusters or not),
   building on everything above: the same sheet, reference folder, Read
   quality and hand-over.
   *Juanjose opens:* the same study counted both ways, side by side.

Later plans, not phases of this one: public FASTQ from GEO and SRA
(section 10), and single-cell reads.

### Checks

Following `CLAUDE.md`: every daemon feature gets an integration test
with the real tools, skipping with a message when one is missing, with
temporary folders from `tests/common`.

- **A tiny reads set, kept in the repo** (`tests/fixtures/reads/`, about
  2 MB): a short stretch of one human chromosome with its few GENCODE
  genes as the "reference", and six samples of about 2,000 read pairs
  made from those transcripts with known counts, three "treated" with
  two genes raised. One sample also split over two lanes, one
  single-end. The small script that made them is kept beside them. No
  test downloads a genome.
- **Daemon tests with real Salmon, fastp and MultiQC** (skipped with a
  message when missing): the names are read into the right samples; the
  index builds; the run counts; the progress file passes through the
  right states; a run stopped half-way and continued counts only what
  was left; a file cut short names its sample and the others finish; the
  count table matches the known counts closely; the MultiQC page is
  written.
- **With real R** (skipped when R or tximport is missing): the count
  table goes through Your samples, Quality check and Find changed genes,
  and the two raised genes are found.
- **File names:** unit tests on a list of real-world name patterns in
  `tests/fixtures/reads-names.json` (Illumina's, facility folders, lanes,
  index reads, singles), which grows with every pattern someone meets.
- **The reference download:** a local web server standing in for
  GENCODE, as the GEO tests do: progress, cancel, a dropped connection, a
  wrong checksum thrown away, two analyses sharing one build. One test
  against the real GENCODE, run only when asked.
- **Failures:** each row of section 8 from a saved log or a made-up
  small case (a full disk is tested with a tiny disk image only when
  asked).
- **App tests without a window:** the pages' states (found, reviewing,
  running, stopped, failed, done), the device verdicts for 8, 16 and 64
  GB, and the texts.
- **Never in the checks:** a real genome, nf-core's containers, or
  public reads. Those are Juanjose's real-data openings at the end of
  each phase.
- The pinned tools move only after these tests pass with the new
  versions, as `sandhill-omicverse`'s do.

## 13. Settled decisions this touches

Written into the decision files, with the date, once approved.

- **`docs/decisions/window.md`, Start an Analysis:** bulk RNA-seq starts
  from a count table **or from FASTQ files**; a FASTQ analysis has three
  steps before Your samples; Your samples may open while counting runs.
- **`guided-analysis-plan.md`, section 8** ("Alignment and counting
  belong on a server… nf-core/rnaseq… run as Jobs"): changed. Counting
  with Salmon also runs on this Mac; nf-core/rnaseq becomes the later,
  server-only choice. That plan is history; the decision file wins.
- **`docs/decisions/devices.md`, One folder:** `~/.sandhill` gains
  `references`, and the reference folder may be moved to another disk on
  a device, which is a new exception to "one folder" (it is still listed
  and removed from Sandhill's Files).
- **What Sandhill installed:** the record also covers the
  `sandhill-rnaseq` tool set and each reference; removal follows the
  same rule (only what is still as Sandhill left it).
- **"Sandhill carries no R or packages":** unchanged. The tools are
  installed on request, reviewed first.
- **Inputs are linked, never copied** (2026-11-22): holds for reads.
  Missing reads are named with Locate…, as other inputs are.
- **Estimated counts are rounded and reported** (2026-11-23): applies to
  these counts.
- **Gene symbols** (2026-11-19): unchanged for tables that lack them;
  FASTQ analyses get symbols from the annotation instead.
- **Quitting** (2026-11-08): unchanged; a count is a job like any other.
- **Folder trust and the lock:** the analysis folder is trusted when
  Sandhill makes it, as today. Under the lock (Sandhill's own R and
  Python chosen), the counting job must still be able to write to the
  reference folder; the builder checks this on a Mac and on Linux.
- **The free-space reserve** (the smaller of 10% of the disk and 20 GB,
  2026-11-26) is the rule used here too.
- **ARM Linux servers** stay refused at Connect, so nothing is added for
  them.
- **`docs/decisions/licences.md`:** Salmon 2.12.0 (BSD-3-Clause),
  fastp (MIT), MultiQC (GPL-3.0-or-later) and tximport (LGPL >= 2) are
  installed into the reviewed environment. GENCODE makes its data
  open access. See the sources in the decision file.
- **`docs/decisions/agents.md`:** a conversation in a FASTQ analysis
  starts with the Read quality table as an @ chip beside the others.
- **A new permission:** macOS notifications, if question 8 is answered
  yes.

## 14. Risks and what is left out

**Risks**
- **Salmon's new index format:** Salmon 2.12.0 produced counts on the
  real human benchmark, and tximport read both sets of results. The
  reference folder records which Salmon version built each index.
- **Server estimates:** The measured times are from this Mac. The review
  gives an estimate for time, with a remaining time based on completed
  samples once they start to finish.
- **Two indexes mean two slightly different answers** for a few genes on
  different machines. The methods say which; an analysis never switches
  index half-way.
- **"No alignments" may disappoint** someone whose reviewer asks for a
  genome-browser picture. The answer is phase 4; the Read quality step
  says in one line what this way does not make.
- **File names are endless.** Some facility will name files in a way the
  rules miss; the table lets the person fix it by hand, and the name
  list in the tests grows.
- **Shared servers.** Even at low priority, a count can annoy a
  neighbour; the login-node line and "Cores to use" are the guard.
- **Small home folders on servers** can't hold a reference; hence the
  Change… on the reference folder from the first phase.
- **The explanations and cutoffs must be right.** Juanjose reads every
  step text, "What to look at" and warning before phases 1 and 2 ship,
  as before. The cutoffs in section 7 are proposals for him to judge.
- **The sandbox on Linux** (bubblewrap) and long-running tools reading
  from one disk and writing to another have not been tried together.

**Left out**
- Clusters with a scheduler (section 9) and public reads (section 10).
- **Copying reads from the Mac to a server.** The reads must already be
  on the device that counts. Uploading 60 GB through Sandhill needs its
  own progress and resume.
- **3′ libraries (QuantSeq), UMIs, small RNA, long reads (Nanopore,
  PacBio).** Your reads says the step is for standard RNA-seq.
- **Reads that aren't FASTQ:** BAM, CRAM, SRA files, `.bz2`.
- **Removing reads from another organism** (mouse cells in a human graft)
  or ribosomal RNA before counting.
- **Transcript-level results** (which isoform changed), new transcripts,
  fusions, variants.
- **DESeq2's own way of taking Salmon's output** (with gene lengths as an
  extra correction) instead of a plain count table. It would need Find
  Changed Genes to change; the length-scaled counts used here are the
  accepted plain-table form.
- **The tools already on a server** in place of Sandhill's pinned set.
- **Python.** Bulk RNA-seq runs in R, as settled.
- **Single-cell reads** (Cell Ranger, nf-core/scrnaseq): a plan of its
  own.

## 15. What was checked on the web, and what couldn't be

Read on 2026-11-27, through a page reader (no browser was started):

- **nf-core/rnaseq:** `nextflow.config`, `conf/base.config` and the
  README on GitHub in full; the first part of `CHANGELOG.md`,
  `docs/usage.md`, `docs/output.md` and the releases page word for word,
  the rest of each only as a summary; nf-co.re/rnaseq and its results
  page. **Not read:** nf-co.re's own usage, output and parameters pages
  (the same texts on GitHub were used), the parameter list, and the end
  of the changelog. **Not found anywhere:** how long or how much disk a
  run takes (the results page lists only folders), the column names of
  its count tables, and what it says about cleaning the work folder. Its
  release date differs between the changelog (10 November) and GitHub
  (12 November).
- **Nextflow:** install, conda, cache-and-resume, reports and executor
  pages (now at docs.seqera.io) and GitHub's releases.
- **Packages:** anaconda.org's records for salmon, star, fastp, fastqc,
  multiqc, sra-tools, kallisto, subread, samtools, trim-galore, nextflow,
  bioconductor-tximport, bioconductor-tximeta and conda-forge's openjdk:
  newest version and which systems each is built for.
- **Salmon:** its manual page and GitHub releases (the newest release's
  notes only in part). **STAR:** its README (no disk figure there).
- **nf-core/fetchngs:** its page and releases; its current usage page
  was not read.
- **GENCODE:** the human and mouse pages, the two download folders with
  file sizes, and the FAQ. Release dates aren't on those pages. The FAQ
  doesn't name the annotation's fields; that the GTF carries
  `gene_name` and `gene_type` is from memory and is checked in phase 1.
- **Ensembl:** the download folders for the genome and cDNA files; the
  annotation folders answered "not found", so its current release number
  and GTF sizes are unknown.
- **nf-core's reference genomes page** (the iGenomes warning). The
  iGenomes site itself showed nothing readable.
- **Could not be reached:** refgenie's server of ready-built indexes (its
  certificate has expired), so there are no read sizes for Salmon
  indexes; the index sizes in section 4 are estimates.

## Questions for Juanjose

Each with the choices, what each costs, and the recommendation.

1. **Which way to get counts first?**
   - **Recommended: Salmon first (fastp, Salmon, tximport), nf-core/rnaseq
     later on servers.** Costs: no alignments and no genome-level quality
     measures until phase 4. Gives: runs on a laptop or a modest server,
     hours instead of a day, about 1 GB of results instead of hundreds
     of GB of work files, nothing an administrator must install.
   - nf-core/rnaseq only. Costs: a server with 64 GB of memory, 500 GB
     free and containers already set up; no Mac; about a day per study;
     Sandhill can't test it fully in its own checks. Gives: the standard
     name, alignments, every quality measure.
   - Both in the first phase. Costs: roughly twice the building and
     testing before anything can be opened.

2. **Where may it run?**
   - **Recommended: a connected server or this Mac, wherever the reads
     are, with the device checked first.** Costs: more cases to test (Mac
     and Linux); a small Mac is refused with the reason.
   - Servers only. Costs: colleagues without a server can't start.
     Gives: one system to test.
   - This Mac only. Costs: full-size studies are slow or impossible on a
     laptop.

3. **Which index on a device with less memory?**
   - **Recommended: the full index (whole genome as decoy) from 32 GB of
     memory up, the small index below, said in one line and in the
     methods.** Costs: two machines can give slightly different counts
     for a few look-alike genes.
   - The small index everywhere. Costs: gives up the more careful
     counting that Salmon's authors and nf-core use. Gives: one answer
     everywhere, 1 GB instead of 15 to 20 GB, minutes instead of an hour.
   - The full index everywhere. Costs: 16 GB Macs and small servers are
     refused.

4. **Where is the reference kept?**
   - **Recommended: once per device in `~/.sandhill/references`, with
     Change… to put it on another disk, remembered for that device.**
     Costs: a second place Sandhill writes to on servers with a small
     home folder (still listed and removable from Sandhill's Files).
   - Always inside `~/.sandhill`. Costs: fails on servers whose home
     folder is limited to a few GB.
   - Inside each analysis. Costs: 15 to 20 GB and an hour again for
     every analysis.

5. **Trim the reads?**
   - **Recommended: yes, with fastp, which also gives the read quality
     numbers in the same pass.** Costs: a few minutes a sample and one
     sample's trimmed reads on disk for a short while.
   - No trimming; measure only. Costs: adapters stay in; counts are
     almost the same for good libraries, a little worse for short
     inserts. Gives: slightly faster.

6. **When are the groups named?**
   - **Recommended: in Your samples as today, which opens for naming
     while the reads are counted.** Costs: a step that is open before its
     table exists, which needs one extra line of explanation.
   - Only after counting, exactly as today. Costs: the waiting time is
     wasted and the person comes back to a question.
   - At set-up, before counting. Costs: a longer set-up for something
     counting doesn't need.

7. **What happens to trimmed reads?**
   - **Recommended: deleted as each sample finishes; "Keep the trimmed
     reads" behind Change….** Costs: they must be made again if someone
     wants them later (minutes a sample).
   - Always kept. Costs: as much disk again as the original reads (about
     60 GB for the typical study).

8. **A macOS notification when a count ends or fails?**
   - **Recommended: yes.** Costs: macOS asks the person once whether
     Sandhill may show notifications; Sandhill has none today, so this
     is a new kind of thing to build and keep.
   - Only inside Sandhill (the existing notice, and Recent). Costs:
     someone working in another app doesn't learn that a three-hour run
     ended.

9. **Clusters with a scheduler (Slurm and others)?**
   - **Recommended: out of this plan, with the login-node line and its
     tick; they come with the nf-core phase or their own plan.** Costs:
     people whose only big machine is a cluster wait.
   - In now, Slurm only. Costs: several more questions per cluster
     (queue, account, time limit, where files may go), and nobody to
     test on unless Juanjose has a Slurm account to lend.

10. **FASTQ from GEO or SRA?**
    - **Recommended: out of this plan; the next plan.** Costs: a public
      study with no usable counts still can't be started from Sandhill
      until then.
    - In now. Costs: large, slow downloads with their own failures added
      to the first phases, before counting one's own reads is solid.

11. **Which real reads do you open at the end of phase 1?**
    - **Recommended: a study of your own on the lab server, plus a small
      one copied to your Mac.** Costs: you choose the two folders; no
      public download is needed.
    - A small public mouse study that I name and you download by hand
      for the check. Costs: an hour of downloading; gives a result that
      can be compared with a published one.

12. **The names of the three new steps:** "Your reads", "Count the
    reads" and "Read quality" (next to the existing "Quality check",
    which is about the samples).
    - **Recommended: these three, and the existing "Quality check"
      becomes "Sample quality" in FASTQ analyses only if you find the two
      too alike.** Costs of renaming: one settled name changes in one
      kind of analysis.
    - Keep "Quality check" as it is everywhere. Costs: two steps with
      "quality" in the name, three apart.

## Juanjose's answers (2026-11-27)

All twelve as recommended, and the plan approved:

1. **Counts:** Salmon first (fastp, Salmon, tximport, MultiQC); nf-core/rnaseq later, on servers (phase 4).
2. **Where:** a connected server or this Mac, wherever the reads are, with the device checked first.
3. **Index:** the full index (whole genome as decoy) from 32 GB of memory up, the small index below, said in one line and in the methods.
4. **Reference:** once per device in `~/.sandhill/references`, with Change… to another disk, remembered for that device.
5. **Trimming:** yes, with fastp.
6. **Groups:** named in Your samples, which opens while the reads are counted.
7. **Trimmed reads:** deleted as each sample finishes; "Keep the trimmed reads" behind Change….
8. **Notification:** yes, a macOS notification when a count ends or fails.
9. **Clusters with a scheduler:** out of this plan.
10. **FASTQ from GEO or SRA:** out of this plan; the next plan.
11. **Phase 1's real data:** a study of Juanjose's own on the lab server, plus a small one copied to his Mac.
12. **Step names:** "Your reads", "Count the reads", "Read quality"; "Quality check" becomes "Sample quality" in FASTQ analyses only if Juanjose finds the two too alike.

## Screens (drawn 2026-11-27)

Section 11's screens for phases 1 and 2, drawn in the built app's look
(Welcome and the Guide as they are in `app/src`), at real size, in dark
and light, on a server and on this Mac:
`docs/design/ui/fastq-bulk/screens-page.html`. Every size and time in the
drawings is this plan's estimate, a placeholder until phase 1 measures
it. What each drawing settles:

1. **Starting** (screens 1 and 2): Bulk RNA-seq's line names both
   starts, and "What do you start from?" is a step of its own, as "Work
   in R or Python?" is. FASTQ files lead to "Your reads": "Count on:"
   built like GEO's "Download on:", the reads folder and sample sheet
   lines, Choose the Folder…, and one line on what was found and what was
   set aside. Looking, nothing found and a server not connected are drawn
   too. Name and place is today's; the folder is made on the device that
   counts.
2. **The Guide** (screen 10): the same Guide with eight steps. The header
   reads "Bulk RNA-seq · human, GENCODE 50 · 12 samples", with one chip
   for the reads folder (not one per file) and one for the sheet. Each
   step's line follows the built rule; while counting, Count the reads'
   line says where it is ("Sample 5 of 12 · counting"). No new marks.
   The rail keeps "Quality check"; the page asks Juanjose to say whether it
   reads too much like "Read quality" (answer 12).
3. **Your reads** (screen 3): the summary line, Organism as two pills,
   the table (Count tick, name, single or paired, files, size, and a ⋯
   menu with Change Files… and Rename…), the cards Sample sheet, Checksums
   and Quick check, the files set aside with their reasons, and a sheet's
   guesses confirmed as in GEO's matching table. **The quick check runs
   as the first part of counting**, since it needs the index (section 5
   had it before the run). Its results come back to Your reads, and a
   sample that looks wrong stops the run before the long part, with
   Don't Count KO_2 or Go On.
4. **The review** (screen 4): the footer's Set Up and Count (Count the
   Reads once everything is there) opens it in place, like Python's
   downloads. It shows the device's lines (system and cores, memory,
   disk, each with a tick or a cross), the tools and their pins, R's
   tximport, the reference (release, download, index, folder and
   Change…), the total download, free space and time, the script behind
   Show the Script, and one line that macOS will ask about notifications.
   Parts already there read "ready". A refusal (an 8 GB Mac, too little
   disk, a reference that doesn't fit the home folder) gives the numbers,
   drops the verb, offers Use a Server…, Free Up Space or Change…, and the
   footer says why. A login node gets the plan's line and its tick, and
   the verb waits for the tick. A missing tximport is installed the usual
   way, into the library chosen; counting can start meanwhile.
5. **Count the reads** (screen 5): before (three lines; Change… with
   Cores to use and Keep the trimmed reads), setting up, downloading,
   building the index, the quick check, stopped after the check, running
   (the top line, the reference line, a row per sample: Waiting, Trimming,
   Counting, Done with its read pairs and share counted, or Failed), Stop
   asked in the footer's row, stopped, continued, done, done with 11 of
   12, and on this Mac. Picking up again is **Continue Counting**, because
   the footer's Continue goes to the next step. Times use the settled
   format ("1h 12m so far", not "1 h 12 min"). Page question A: words
   and rows only, or a thin bar too.
6. **Failures** (section 8): each row in this plan's words with its one
   way forward and Show Log. One sample's failure lets the others finish;
   Clean Up is asked in its row; R stopping uses the settled words.
7. **Read quality** (screen 6): the summary sentence, tiles, the
   per-sample table under them, the checks with Leave Out a Sample…
   beside a warning, What to look at, Open the Full Report, and the line
   that this way makes no alignments. Page question B: two figures (reads
   per sample, and the ribosomal share), like the steps around it, or the
   table only.
8. **MultiQC in the Viewer** (screen 7): the Viewer as built. MultiQC's
   page is sketched; how it looks in dark is checked in phase 2.
9. **Your samples during counting** (screen 11): open for naming groups,
   one line saying its checks wait for the counts, and Continue waiting
   too. The gene symbols card says they come with the counts.
10. **R and Python** (screen 12): sandhill-rnaseq as its own row before
    the environment cards, on the device picked in the device tabs: Make…
    and its review; "Ready for counting reads" with the pins and the
    settled pinned line; Needs repair with Repair….
11. **Sandhill's Files** (screen 13): a References group with a row per
    reference (organism, release and assembly, folder, index and Salmon
    version, when built, which analyses use it, size). Remove is asked in
    the row and refused while an analysis counts with it. sandhill-rnaseq
    is listed under Sandhill's folder.
12. **Recent and the notification** (screens 9 and 14): Recent's words
    "Counting: sample 5 of 12", "Counts ready" and "Stopped: no space
    left" (with the waiting dot). A macOS banner says counts ready,
    counting stopped, or 11 of 12 counted. macOS asks once, the first time
    Count is pressed.
13. **The report** (screen 15): the reads paragraph of the methods, with
    the tools' citations.

Not drawn: the nf-core screens (phase 4). The page lists its new wording
for Juanjose's approval; wording this plan gives is approved already. The
page's last question asks whether to build these screens as drawn.

## Juanjose's answer on the screens (2026-11-27)

**Build the screens as drawn** (Q221). He left the other four questions unanswered, so the drawn (recommended) answers stand: counting's progress as words and a row per sample, no bar; Read quality with its table and two figures (read pairs per sample, reads on ribosomal RNA genes); the drawings' new wording as drawn; and "Quality check" keeps its name beside "Read quality".

## Juanjose's answers on the built phase 2–3 screens (2026-11-28)

Questions 296 to 299:
- **Phase 3's screens are fine as built** (they weren't drawn first): the organism pills Human, Mouse, Zebrafish, Rat and Your Own Files; the "Your reference" card (name, GTF, genome FASTA, transcripts FASTA; the genome gives the full index, transcripts only the smaller one); the count review naming the real reference with its folder and Change…; Download on This Mac and Send.
- **The new wording is fine:** phase 2's added lines and all of phase 3's.
- **Failure messages use the drawings' words, keeping the measured numbers** where the drawing has a place for them, instead of the background program's own sentences. Single-cell's approved failure lines stay as they are.
- **The background program closes the screens' gaps:** the methods paragraph saved in the record so the Report step shows its drawn methods box; the count time without the wait after Leave Out; the smaller-index review honouring Change…; Leave Out while counting runs, as drawn; the number of files a checksum list names, before counting.

## After the screens' gaps were closed (Juanjose, 2026-11-28)

- **Reference choices:** the quick count shares single-cell's Other… list, own-files form and Download on This Mac and Send (questions 307, 301 and 308); other species and own files stay as options but are never tested ("Focus on human and mouse" in `docs/decisions/window.md`). Sandhill keeps its current references, GENCODE for human and mouse (his note: "forget about the priorities on the references. Just keep current way.").
- **The new wording is fine** (question 313): Leave Out while counting ("Counting goes on for the other samples. [Sample]'s files stay where they are.", "Left out while counting.", "Choose a sample to leave out.", "Continue Counting to leave those samples out of the saved counts."), the checksums card's lines, and the methods' variants with citations.
