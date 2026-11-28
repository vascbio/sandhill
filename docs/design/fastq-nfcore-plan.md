# Bulk RNA-seq from FASTQ, phase 4: the full pipeline on servers

Juanjose asked for this plan on 2026-11-27 ("write it now"). Status:
approved on 2026-11-27 with every recommended answer (at the end); its
screens were drawn on 2026-11-28 (Screens, at the end) and Juanjose
answered them; phase 4a's background program was built on 2026-11-28
(what building found is the last section). It is phase 4
of the approved [Bulk RNA-seq from FASTQ files](fastq-bulk-plan.md)
(phases 1 to 3 built) and keeps that plan's answers unless a question
below asks to change one. **Read** marks what was read on the web on
2026-11-27 (section 13); other sizes and times are **estimates** until
the first real run measures them.

## Why

The quick count (fastp, Salmon, tximport) gives a count table in hours,
on a laptop or a modest server, but no alignments. The approved plan
promised "the full pipeline, nf-core/rnaseq, on servers" as phase 4, on
the same sample sheet, reference folder, Read quality and hand-over,
ending with "the same study counted both ways, side by side".

## The short answer

1. **A second way to count in the same Guide:** "Full pipeline with
   alignments (nf-core/rnaseq)" in Count the reads, on servers only. The
   quick count stays the default.
2. **The server needs what the approved plan said:** 16 cores, 64 GB,
   about 500 GB free, and Apptainer, Singularity or Docker already there.
   Sandhill installs only Nextflow and Java, asked first.
3. **nf-core/rnaseq 3.28.0 with nf-core's defaults,** pinned, with a
   limits file sized to the server.
4. **The reference already on the device;** the first full run builds the
   STAR index, and Sandhill keeps it for every later run.
5. **Progress as the quick count shows it,** a row per sample, read from
   Nextflow's trace and log; Stop, and Continue Counting with `-resume`.
6. **At the end,** the counts go to Your samples, MultiQC opens in the
   Viewer, the alignments are kept, and deleting the work folder is
   offered, asked first.
7. **Clusters with a scheduler get a plan of their own.**
8. **Both counts in one analysis,** compared per sample, per gene and in
   the changed genes each finds.

## What it reuses

Read in the code (`crates/daemon/src/quick/reads/`, the pages in
`app/src/quick/guided/reads/`, `docs/protocol.md`):
- **Your reads** (`find.rs`, `mod.rs`): samples, lanes, names, and
  `data/reads.csv` already in nf-core's columns (`sample`, `fastq_1`,
  `fastq_2`, `strandedness` = `auto`).
- **The reference folder** (`reference.rs`): a folder per release (e.g.
  `human-50`) with checked downloads in `sources/` and a folder per Salmon
  index with its receipt; one build lock per release (one builder, also
  guarding downloads) and a shared lease per index while a job uses it.
- **The review, the job and the hand-over** (`plan.rs`, `run.rs`,
  `summary.rs`, `tools.rs`): space rows per disk with the settled reserve,
  the login-node check, a worker that runs as a job and outlives quitting
  and lost connections, a progress file the page is rebuilt from, Stop,
  Continue, reviewed Clean Up, notices, pinned tool sets with Check and
  Repair, and counts that become the analysis's `counts` input (later
  steps go out of date when that table changes).
- **Jobs run in the login shell** (`docs/design.md`), so a container
  system the person's start-up files load is found as in their Terminal;
  agents already follow jobs with `list_jobs` and `read_job_log`.

## 1. Who it is for, and how it is offered

**Choose the full pipeline when you need:**
- **alignments** (BAM files): reads in a genome browser such as IGV,
  coverage pictures, a knockout's missing exon, tools that need alignments
  (splicing, variants), or files for a collaborator;
- **genome-level quality measures** for a doubtful library: where reads
  fall along genes, reads in introns or between genes (a sign of DNA in
  the RNA), a second strand check, duplication against expression;
- **the standard name**, when a reviewer, core facility or the lab asks
  for "nf-core/rnaseq".

**Not needed** to find changed genes and pathways: the counts come out
much the same (section 8 shows how much) in a tenth of the time.

**How it is offered (recommended):** Start an Analysis and Your reads don't
change. On a server, Count the reads' first page gets one line under its
three: "Counted the quick way, with Salmon. Need alignments for a genome
browser? Use the Full Pipeline…"; it switches the page and the review to
the pipeline's, and "Use the Quick Count" switches back. Not shown on a
Mac (approved). After a quick count, Read quality's line "This way makes
no alignments" gains **Also Run the Full Pipeline…**, which adds a second
count to the same analysis (section 8).

## 2. What the server must have

| | Needed (the approved plan's line) |
|---|---|
| System | Intel/AMD Linux; never a Mac (ARM Linux is refused at Connect) |
| Cores | 16 |
| Memory | 64 GB. STAR keeps the genome index in memory: about 38 GB for human (GRCh37) by nf-core's pages, "at least 16GB, ideally 32GB" for mammals by STAR's (**read**) |
| Free disk | Per study, about 500 GB for 12 samples of 30 million pairs: STAR index about 30 GB (once), tools' images 5 to 10 GB (once), work folder 20 to 40 GB a sample, results with alignments 60 to 120 GB (**estimates**) |
| Containers | Apptainer or Singularity, else Docker this account may use |
| Network | GitHub (the pipeline), Nextflow's plugin index, the image registries the pinned release names, conda-forge and bioconda (once), GENCODE or Ensembl only for missing files |
| Rights | An ordinary account, no administrator password |

Below the line the review says what is short, with the numbers, and
offers the quick count. A typical study takes about 12 to 24 hours on
such a server (**estimate**, the approved plan's).

**Containers.** A container is a sealed bundle of one tool with all it
needs; nf-core runs each tool that way. Sandhill looks in the login shell
the run will use, asks each system for its version, and asks Docker
whether this account may use it without `sudo`.
- **Apptainer or Singularity first:** they run as the person (Singularity
  "does not require administrator privileges", **read**), and their images
  are plain files Sandhill keeps, measures and can remove.
- **Docker second,** if this account may already use it. Its images stay
  in Docker's own store, which Sandhill leaves alone, and its steps run
  under Docker's service. Sandhill never asks for the `docker` group, which
  "grants root-level privileges" (Docker's words, **read**).
- **Podman** is noticed but not used: without an administrator it needs
  entries only an administrator adds (`/etc/subuid`, `/etc/subgid`) and it
  doesn't work on network disks (**read**). See question 2.
- **None:** "The full pipeline needs Apptainer, Singularity or Docker on
  this server. Its administrator can install one.", with Use the Quick
  Count. Conda for the tools is not offered (approved; nf-core asks for it
  "only as a last resort", **read** in a summary).

**What Sandhill installs,** asked first in the review with sizes:
- **`sandhill-nextflow`:** Nextflow 26.10.7 (bioconda) and Java 21
  (conda-forge's OpenJDK), as the approved plan set: Nextflow needs Java
  "17 (or later, up to 26)" and conda-forge's newest is 27 (**read**).
  Made like `sandhill-rnaseq` in `~/.sandhill/environment`, recorded, with
  Check and Repair.
- **The pipeline's code,** pinned to the release's commit, with its two
  plugins. Nextflow's home (pipelines, plugins) is set inside
  `~/.sandhill`, so nothing goes into `~/.nextflow`.
- **The tools' images** (Apptainer, Singularity), fetched by Nextflow on
  first use into a folder beside the references, following its Change…
  and listed in Sandhill's Files.
- **The STAR index** (section 4).

**Never touched:** any container system (install, settings, updates), the
`docker` group, `sudo`, modules, shell start-up files, `PATH`,
`~/.nextflow`, the person's own Nextflow, Java or conda.

## 3. The pipeline

**The release:** nf-core/rnaseq **3.28.0**, the newest (changelog
2026-11-10, GitHub's release page 12 November, nf-co.re shows 3.28.0),
needing Nextflow 25.10.4 or newer (**read**). Pinned by its commit; it
moves only after Sandhill's checks pass with a newer release, as
`sandhill-rnaseq`'s pins do. An analysis keeps its release for Continue
Counting.

**The route: nf-core's defaults, unchanged (recommended).** From its
`nextflow.config` (**read**): Trim Galore trims; `star_salmon` has STAR
align to the genome and Salmon count from those alignments; no extra
pseudo-aligner; the quality steps as shipped (FastQC, RSeQC, Qualimap,
dupRadar, duplicate marking, StringTie, bigWig, DESeq2's sample plots,
MultiQC; Preseq off). Strandedness `auto`: the pipeline "will sub-sample
the input FastQ files to 1 million reads" and lets Salmon work it out
(**read**). Why: "nf-core/rnaseq 3.28.0 with default settings" is the
sentence reviewers recognise; each change lengthens the methods.

**Files Sandhill writes into the analysis,** shown behind Show the Files in
the review; the person owns them and can run the pipeline without
Sandhill, as with the quick count's script:
- `samplesheet.csv`: Your reads' samples in nf-core's columns, naming the
  reads where they really are, since containers can't follow Sandhill's
  links. A file name nf-core refuses (a space, capitals in the ending) is
  shown in Your reads with the reason (**read**).
- `params.yaml`, as nf-core asks ("Do not use `-c <file>` to specify
  parameters", **read**): `input`, `outdir` (`results/pipeline`), `fasta`
  and `gtf` (the reference folder's checked files), `gencode: true` for
  GENCODE only, `star_index` once one is kept (else `save_reference:
  true`, section 4), `multiqc_title`. Nothing else.
- `sandhill.config`, **the limits file**: each step's cores, memory and
  time capped at what the run may use, Nextflow's share of the machine set
  the same, where images go, and the trace columns Sandhill reads. nf-core's
  steps ask for up to 12 cores and 72 GB (one kind 200 GB), and Nextflow
  fails a step asking for more than the machine has; `resourceLimits`
  "automatically reduce[s]" a request to the limit (Nextflow 24.04 on)
  (all **read**). Cores to use follow the approved rule (all but two, up
  to 16, behind Change…); memory to use is the server's less 8 GB
  (proposed).
- `run-pipeline.sh`: the one `nextflow run nf-core/rnaseq` line (commit,
  container profile, the files, the work folder, and `-resume` on
  Continue) with Sandhill's Nextflow and Java, Nextflow's home, its memory
  (`-Xms1g -Xmx4g`, nf-core's suggestion, **read** in a summary) and plain
  log lines, forced even when Nextflow sees an AI agent's settings, since
  it otherwise changes its output by itself (**read**). On Linux at low
  priority (`nice`), as the quick count.

**Memory retries.** nf-core retries a step that ran out of memory once with
twice the memory (**read**, `conf/base.config`). When the limits file
already gave it all the server has, the retry fails the same way; the
person sees one plain memory failure naming the step and the numbers, not
a loop.

## 4. The reference and the STAR index

**The same reference:** the quick count's release folder
(`~/.sandhill/references/human-50`, or where Change… put it) with its
primary-assembly genome FASTA and all-regions GTF. A device that used the
small index never downloaded the genome (that index pins only transcripts
and GTF), so the review adds it (845.6 MB human, 774.7 MB mouse).

**The GTF as it is (recommended).** nf-core filters the GTF "to ensure
that sequence names correspond to those in the genome fasta file"
(**read**), so the patches and alternative versions drop out of this route
while the quick count keeps them; section 8 names it. Also pinning
GENCODE's primary-assembly GTF would avoid that, at the cost of a second
annotation to download and keep in step.

**Other references.** Ensembl's zebrafish and rat work the same way,
without `--gencode`. A person's own reference needs a genome FASTA (reads
are aligned to the genome); transcripts only is refused with that reason.

**The STAR index, once per device (recommended).** nf-core's advice
(**read**): run with `--save_reference`, then "save them somewhere central
and reuse them in subsequent runs using ... `--star_index`". So:
- The first full run on a device builds it. Once that step has finished
  and the saved copy matches the work folder's, Sandhill moves it (copies,
  across disks) into the release folder as its own entry,
  `star-<STAR version>-rnaseq-3.28.0`, with a receipt (STAR's version, the
  release, the GTF's checksum, size, date). STAR's version in 3.28.0
  wasn't read; it is recorded when the pin is written.
- Later analyses pass `--star_index` and save about an hour. A stopped
  first run continues with its own files unchanged: passing the kept index
  instead would change the alignment steps' input, and `-resume` would
  redo every alignment. Whether that continued run saves the index into
  its results again is checked when building.
- **Locks:** the release's build lock (which also guards Salmon builds and
  downloads) is taken only for minutes, to download a missing genome and
  to move the index in, never through a run, so a quick count of the same
  reference never waits a day. A second full run starting while the first
  builds the index waits for it through a lock of its own, and says so.
- **Leases:** a run holds a shared lease on the reference's files and its
  STAR index, so Remove waits; the checked downloads stay while any index
  of the release exists (today they go with the last Salmon index).
- **Storage:** a new kind of row in Sandhill's Files (organism, release,
  STAR and pipeline versions, size, built, analyses using it, Remove asked
  in the row).

**Sizes and times** (**estimates**; neither nf-core's nor STAR's pages
give a disk size): human about 30 GB on disk, an hour on 16 cores, 32 to
38 GB of memory to build; mouse a little less, zebrafish about half.

## 5. While it runs

**One job, its own state.** As in the quick count, the run is a job
running Sandhill's worker, which starts Nextflow: it goes on when Sandhill
quits (Keep Running and Quit), the connection drops or the background
program restarts. The run is on the server, so the Mac sleeping or its
lid closing only drops the connection, which the run survives. Its record
has its own folder (`.sandhill/pipeline/`) and lock, so the two ways never
share files in one analysis.

**Before the long part.** The quick check needs the quick count's tools
and index, so the full pipeline relies on nf-core's own first steps (they
check the files and guess the strandedness). A facility's checksum list
beside the reads is still compared first.

**How the page knows.** Nextflow writes a trace row at once when a step
finishes or is reused, and nothing when one starts (**read**, its
`TraceFileObserver` source). So finished steps come from the trace (nf-core
starts a new one each run, with a suffix; the newest is read), running
ones from the plain log lines naming each step as it is handed out, and
the worker writes both as events into its progress file, so the page is
right after a reconnect. `nextflow log` can't be asked during a run (its
record allows one reader at a time, **read**).

**The page**, in the quick count's style: a top line ("4 of 12 samples
done · 3 aligning · 5h 20m so far", time left only once samples have
finished); setting-up lines when needed (installing Nextflow, fetching
the pipeline, getting the tools' images "3.1 GB of about 7 GB", building
the STAR index once on this server); a row per sample (Waiting, Checking
the reads, Trimming, Aligning, Counting, Measuring quality, Done with read
pairs and share aligned, Failed with the reason, or "Trying again with
more memory"); then the study's rows (Adding up the counts, Comparing the
samples, Making the report). No bar.

**Stop and Continue.** Stop is asked in the footer's row ("Stop the
pipeline? Finished steps are kept."). Continue Counting runs the same line
with `-resume` from the same folder; finished steps are reused and say so,
also after a server restart. This needs the work folder and Nextflow's
`.nextflow` record kept (**read**).

**Stop isn't verified yet,** so the checks test it: the job host signals
all the job's processes at once, Nextflow and its running steps together,
and Nextflow's pages don't say how it ends on a signal. Docker's steps run
under Docker's service, outside that group, and may keep running; after a
stop Sandhill looks for them by the names Nextflow gives them.

**The disk.** The work folder grows all day. When free space reaches the
settled reserve, Sandhill stops the run so it can continue later, rather
than let the disk fill (a full disk can damage Nextflow's record, and then
Continue starts over): "Stopped: the disk with the work folder has 20 GB
left. Free some space, then Continue Counting."

**The log.** Show Log opens the job's log; a failed step's own log, kept in
the work folder, is behind Show the Step's Log. Notifications as for the
quick count.

**Failures,** in plain words with one way forward:

| What happened | What Sandhill offers |
|---|---|
| A step ran out of memory even after nf-core's retry: "STAR ran out of memory aligning KO_2. The server has 64 GB; the pipeline could use 56 GB." | Use the Quick Count; another server |
| The disk filled (Sandhill stopped the run first) | Free Up Space, then Continue Counting |
| A damaged FASTQ or a pair that doesn't match; nf-core's first steps check the files (what they catch is confirmed when building) | Replace the file, then Continue Counting; or Leave Out a Sample… |
| Any other step failed: nf-core lets running steps finish, then stops the whole run (`'finish'`, **read**), where the quick count lets the others go on | Leave Out a Sample…, then Continue Counting (finished steps reused); Show the Step's Log |
| A sample aligned too little: 3.28.0 leaves samples under 5% aligned out of the count tables (**read**) | The sample named; change the organism, or go on without it |
| The container system won't start the tools for this account | Show Log; what to ask an administrator; Use the Quick Count |
| The pipeline, a plugin or an image can't be fetched (Nextflow gives up on an image after 20 minutes by default, **read**; Sandhill allows longer) | Try Again |
| Nextflow or Java missing or changed | Check and Repair |
| The server restarted, or the session was ended | Continue Counting |

## 6. When it ends

**The counts handed on.** nf-core's
`star_salmon/salmon.merged.gene_counts_length_scaled.tsv` (**read**) holds
tximport's length-scaled counts, the kind the quick count uses (inferred
from nf-core's wording; checked when building). Sandhill rounds them (the
settled rule) and writes `results/pipeline/gene_counts.tsv` in the quick
count's shape: `gene_id`, `gene_name`, a column per sample (nf-core's
column names aren't on its pages; checked when building). As the only
count, it becomes the analysis's count table as the quick count's does. A
sample missing from nf-core's table is named.

**Read quality,** the same step with this route's numbers from nf-core's
MultiQC data: read pairs; the share Trim Galore kept; **the share STAR
aligned**, in place of the quick count's share counted, which isn't
comparable (here Salmon counts from alignments); library type (nf-core's
guess, checked by RSeQC); duplicated share; ribosomal and mitochondrial
shares (from the counts, as now); and the genome measures this route
adds: reads in exons, introns and between genes, and coverage along
genes. The quick count's cutoffs (70, 50 and 30% counted by Salmon) are
not reused silently. Proposed, for Juanjose to judge before 4a ships:
uniquely aligned usually above 70%, a warning under 50%, the organism
asked under 30%; a warning when more than one read in five lands between
genes; the other checks as the quick count's.

**MultiQC:** Open the Full Report shows nf-core's report
(`multiqc/star_salmon/multiqc_report.html`, **read**) in the Viewer.

**The alignments are kept (recommended).** nf-core saves one BAM file per
sample with its index (`<sample>.markdup.sorted.bam`) and the bigWig
coverage files, not the alignments in between (**read**). The step lists
them with size and folder, says they open in a genome browser such as IGV
(Sandhill has none), and offers "Delete the Alignments (52 GB)…", asked in
its row: making them again means running the pipeline again.

**The work folder,** with the approved words: once the counts are handed
over, "Delete the work folder (412 GB)…", asked in its row with its
measured size and a line that Continue Counting won't be possible after.
Deleting hundreds of GB takes minutes, so it runs as a job. It is offered
after a stop or failure too, saying the next start begins from the start.
Nextflow's own `cleanup` setting isn't used: it deletes without asking and
"will prevent the use of the resume feature" (**read**).

**Kept:** `results/pipeline` (counts, MultiQC, alignments until deleted,
nf-core's `pipeline_info` with the trace, software versions and exact
parameters) and the four files; the STAR index, images and
`sandhill-nextflow` stay for the next analysis, listed in Sandhill's
Files. **The report's methods** come from the run's record: release and
commit, Nextflow's version, the container system, nf-core's software
versions file, the reference, "default settings", nf-core's citations.

## 7. Clusters with a scheduler (Slurm and others)

**Recommended: a plan of their own,** once phase 4 has run on a plain
server and someone with a cluster account can test with Sandhill. Every
cluster has its own rules, a wrong guess spends someone's allocation, and
nothing can be tested without an account. Nextflow already hands work to
Slurm and others (queue, `executor.account`, how many jobs at once and how
fast, **read**), and many institutions publish a ready nf-core profile in
nf-core/configs (`-profile <name>`, **read**) that Sandhill could offer.

That plan must settle: where Nextflow itself runs (the login node, or a
long, small batch job, as each site allows); per cluster, the queue,
account, time limits per step and for the run, memory per node, where the
work folder may go (a disk every node shares, **read**; scratch disks get
purged), whether compute nodes reach the internet (usually not: images
fetched on the login node first) and how Apptainer is loaded (a module);
and stopping (Nextflow cancels its jobs when the run ends, **read**, but a
Nextflow killed outright leaves them queued, so Sandhill checks the
queue). Testing: a one-machine Slurm on a Linux test machine, set up only
when asked, then one real run with a cluster account from Juanjose's lab.

Until then, a device with `sbatch`, `qsub` or `bsub` shows the approved
login-node line and its tick, for both ways.

## 8. Side by side

**One analysis, two counts (recommended).** The first count, usually the
quick one, stays the analysis's counts; the second (Also Run the Full
Pipeline…, or Also Count the Quick Way… the other way round) lands beside
it in its own folder. Use These Counts switches the table Your samples and
the later steps read; they then go out of date and run again, by the rule
the Guide already has when the counts change, once the record names which
table is in use (section 10).

**The comparison,** at the end of Read quality once both exist:
1. **Per sample:** read pairs, share kept, share placed (the quick count's
   share counted beside the full pipeline's share aligned), library type.
2. **Per gene:** how many genes each table has and both share; how closely
   each sample's two counts agree (the correlation of their logs, "0.99 in
   every sample"); one figure of the two counts against each other; the
   genes that differ most, with the reason where known.
3. **The answer:** Find changed genes on both tables with the same groups
   and settings (minutes): how many each finds, how many both, how close
   the fold changes are ("1,198 found both ways; 42 only with the quick
   count, 37 only with the full pipeline, most near the cut-off").
4. **What is expected to differ,** said plainly so nobody takes it for a
   mistake: two trimmers (fastp, Trim Galore); two ways of placing reads
   (Salmon alone with the genome as a decoy, or STAR aligning and Salmon
   counting from the alignments); Salmon 2.12.0 against the pipeline's
   2.11.0 (**read**, its changelog); genes on the genome's patches and
   alternative versions, which only the quick count keeps (where such a
   gene has a copy on the main chromosomes, the quick count is expected to
   share the reads between them, some immune genes among them; not
   measured yet, the comparison will show it); samples only one way left
   out.

It names no winner: there is no true count to measure against, and how
much the two agree is the finding. Tables and figure go to
`results/compare/`; the report gets a paragraph if the person wants one.

## 9. The screens

Drawn on 2026-11-28: see Screens, at the end.

**New:**
1. Count the reads' way line (servers only), and the pipeline's first page
   (three lines; Change… with Cores to use and Where the work folder goes).
2. The pipeline's review (section 2's lines, each disk with its purposes,
   the container system or what's missing, `sandhill-nextflow`, the
   pipeline and "nf-core's default settings", the reference and "STAR
   index: built by this run, then kept", download and time, Show the
   Files, the login-node line and tick).
3. Running (top line, setting-up lines, sample and study rows, Stop asked
   in the footer, Show Log).
4. Stopped and failed (what is done, the reason, Continue Counting, Leave
   Out a Sample…, Show the Step's Log, the work folder's size and Delete).
5. Done (the hand-over, the alignments' row, the work folder's row).
6. Read quality for the full pipeline (table, checks, genome measures,
   Open the Full Report).
7. Both counts (the comparison, Use These Counts), and Also Run the Full
   Pipeline… on Read quality's "no alignments" line.

**Changed:** R and Python (a `sandhill-nextflow` row like
`sandhill-rnaseq`'s); Sandhill's Files (STAR index rows under References,
the images, Nextflow's pipelines, with size and Remove); Recent and the
notifications ("Full pipeline: 4 of 12 samples", "Counts ready",
"Stopped: no space left"); the Guide's header and Count the reads' line
(the way used); the report (the pipeline's methods, and the comparison's
paragraph if wanted).

## 10. How it is built, the phases and the checks

**How it is built.** The daemon gets
`crates/daemon/src/quick/reads/pipeline/`: finding the container system
and making `sandhill-nextflow`; the review and the four files; the worker
(Nextflow, trace and log into the progress file, Stop, the disk watch,
Continue); keeping the STAR index; the hand-over and Read quality from
nf-core's files; the comparison. Its assets are the `sandhill-nextflow`
pins and the pipeline pin (release, commit, image list with measured
sizes). The protocol (`crates/proto`, `docs/protocol.md`) gets methods
beside the reads ones (review, start, state, stop, continue, deleting the
work folder and the alignments, Use These Counts, the comparison), and
`analysis.json` the pipeline's record. Today the count table's place is
fixed (`results/reads/gene_counts.tsv`, in the page's state, the
out-of-date rule and `docs/protocol.md`); a pipeline-only analysis and
Use These Counts need the record to name which table is the analysis's
counts. The app gets the pages above, in `app/src/quick/guided/reads/`.

**Phases,** each ending with something Juanjose opens on real data:
- **4a. The full pipeline on one server:** the way line, the review,
  `sandhill-nextflow`, the run with progress, Stop, Continue and failures,
  the STAR index kept, the hand-over, Read quality, MultiQC, the
  alignments, the work folder's Delete, and the measurements that replace
  this plan's estimates. *Juanjose opens:* the study counted in phase 1,
  counted again with the full pipeline on a server through to the volcano
  plot, then deletes the work folder.
- **4b. Side by side:** two counts in one analysis, the comparison, Use
  These Counts. *Juanjose opens:* the same study counted both ways, side
  by side (the approved plan's opening).

Later plans, not phases: clusters (section 7), servers without internet
(nf-core's download tool fetches a pipeline and its images ahead,
**read**), a genome browser in Sandhill.

**Checks** (`CLAUDE.md`: real tools where possible, skipped with a message
when missing, temporary folders from `tests/common`):
- **A stand-in Nextflow** (always runs) plays back a real run's trace,
  log and MultiQC data, saved from 4a's first real run (until then made by
  hand from nf-core's documented outputs). It checks the page's states,
  rows, retries, each failure, Stop and Continue, the hand-over (rounding,
  a missing sample), Read quality's numbers and the comparison's sums.
- **Real Nextflow with a tiny pipeline** (skipped without Nextflow or
  Java): a few plain shell steps of Sandhill's own, named and tagged like
  nf-core's, no containers, seconds long. It checks that trace rows appear
  as steps finish, a run stopped by a signal is picked up by `-resume`
  without redoing finished steps, the limits file caps a greedy step, and
  the disk watch stops a run.
- **nf-core's own stub run, only when asked** (like the real-GENCODE
  test): nf-core's tests run the whole pipeline with `-stub` (**read**),
  replacing each step's work with a placeholder, so in minutes it checks
  that Sandhill's sheet, parameters and limits pass the pinned release's
  own checks. It needs the network (pipeline, plugins, nf-core's test
  files); whether it runs without a container system is unknown and is
  tried first when building.
- **Not in Sandhill's checks:** nf-core's test profile (it needs a
  container system and downloads the tools' images), a real STAR index,
  Docker's steps on Stop, real servers' container systems, real sizes and
  times. Juanjose's openings on a real server cover them.
- The pins move only after these pass, as `sandhill-rnaseq`'s do.

## 11. Settled decisions this touches

Written into the decision files with the date once approved.
- **`docs/decisions/window.md`, Start an Analysis:** Count the reads offers
  the full pipeline on servers; Read quality offers Also Run the Full
  Pipeline…; an analysis can hold two counts, with Use These Counts;
  picking up again stays Continue Counting.
- **`docs/decisions/devices.md`, FASTQ reference storage:** the reference
  folder also holds STAR indexes and the pipeline's images; the checked
  downloads stay while any index of a release exists.
- **`docs/decisions/devices.md`, One folder:** Nextflow's home is inside
  `~/.sandhill` and `~/.nextflow` is not used. The work folder may go on
  another disk, a second exception beside the reference folder, still
  listed and removable in Sandhill's Files.
- **What Sandhill installed:** also `sandhill-nextflow`, the pipeline's
  code and the images in Sandhill's folder; Docker's images are Docker's
  and stay.
- **The approved FASTQ plan's phase 4 lines, kept:** servers only, 16
  cores, 64 GB, about 500 GB, a container system already there and none
  installed, no Conda, the work folder's Delete asked first.
- **Unchanged:** quitting (the run is a job), folder trust, inputs linked
  never copied (the pipeline reads the originals), estimated counts
  rounded and reported, the free-space reserve (now also stopping a run).
- **`docs/decisions/licences.md`:** nf-core/rnaseq (MIT), Nextflow
  (Apache-2.0), OpenJDK (GPL-2.0 with the Classpath Exception), checked
  when the pins are written. Nextflow fetches the tools' images from the
  registries nf-core names at the person's request; Sandhill ships none.
- **`docs/decisions/agents.md`:** a conversation in such an analysis gets
  the pipeline's Read quality table, and the comparison's, as @ chips.

## 12. Risks and what is left out

**Risks**
- **Sizes and times are estimates** until 4a's real run; the review says
  so.
- **Servers differ:** user namespaces off or restricted (Ubuntu 24.04 and
  later, **read**), Docker without the group. The review says what it
  found; a run's first minutes show the rest.
- **nf-core moves fast:** a release can rename options or change behaviour
  (3.28.0 changed what happens to weakly aligned samples, **read**); the
  pin and the checks guard it.
- **A server that ends a person's processes at logout** stops the run, as
  it stops the quick count (`docs/design.md`: a job "is killed with the
  host if the user's whole session is"); Continue Counting picks up.
- **Stop and Docker** (section 5).
- **Network disks:** Apptainer warns against keeping its own cache on NFS
  or Lustre (**read**), so Sandhill points that cache and Apptainer's
  temporary folder at a local disk and keeps only finished images beside
  the references; NFS can also report changing file times, making Nextflow
  redo steps, which its "lenient" mode avoids (**read**).
- **The person's own settings in `~/.nextflow`** are expected to be
  ignored once Nextflow's home is elsewhere; checked when building.
- **The two counts will differ,** and the comparison's words must keep
  that calm; Juanjose reads them, and the new cutoffs, before they ship.

**Left out:** clusters (section 7); servers without internet; Podman
(question 2); other nf-core routes and options (HISAT2, RSEM,
pseudo-alignment only, UMIs, removing ribosomal RNA, contamination
screens); other nf-core pipelines (fetchngs, scrnaseq); Seqera Platform,
Wave and clouds; a genome browser inside Sandhill; servers below the
approved line (lowering it waits for real measurements); the person's own
Nextflow, nf-core settings and institutional profiles (with clusters);
Conda for the tools; Macs; ARM servers.

## 13. What was read on the web, and what wasn't

Read on 2026-11-27 through a page reader; no browser was started.
**nf-core/rnaseq:** `nextflow.config`, `conf/base.config`,
`assets/schema_input.json`, `docs/output.md`, `conf/test.config` and
nf-co.re/rnaseq in full; the top of `CHANGELOG.md` (3.28.0 to 3.23.0) and
of the releases page; `docs/usage.md`, whose last part (resume, profiles,
Conda, background runs, `NXF_OPTS`) came only as a summary; the `tests`
folder and two of its tests. **Nextflow:** install, reports, cache and
resume; config pages for trace, executor, unscoped settings, apptainer
and singularity; environment variables; Slurm; the `run` and `clean`
commands; `resourceLimits`; the `TraceFileObserver` source; GitHub's
releases; anaconda.org's nextflow and openjdk. **Containers and tools:**
anaconda.org's apptainer; Apptainer's installation and user-namespace
pages; nf-core's software-dependencies, offline and download pages;
Docker's post-install page; Podman's manual page; STAR's README; the
nf-core/configs README.

Not read, or not settled:
- the commit 3.28.0 points to, and the STAR version it uses;
- nf-co.re's "last release 6 days ago", which doesn't fit 10 to 12
  November; the changelog and GitHub also differ by two days;
- the count tables' column names; anything on the work folder's size or
  cleaning (nf-core's pages say nothing); what nf-core's file check
  catches;
- "last resort" for Conda, from the usage page's summary; nf-core's
  software-dependencies page says Conda "may provide poorer
  reproducibility" and is a fallback "when containers are unavailable";
- which status a reused step gets in the trace (the code has `CACHED`; its
  caller wasn't read), and whether `NXF_APPTAINER_CACHEDIR` exists;
- Nextflow's own Java bundle is "Added in version 27.04", so it isn't in
  the pinned 26.10.7; Sandhill keeps its own Java 21;
- the platforms of the bioconda and conda-forge packages (the approved
  plan read Nextflow's as not tied to one kind of machine);
- STAR's manual (a PDF that couldn't be read), so no index size is quoted;
  Podman's rootless tutorial didn't answer, so its manual page was used.

## Questions for Juanjose

Each with the choices, what each costs, and a recommendation.

1. **Where is the full pipeline offered?**
   - **Recommended: a second way in Count the reads, on servers only, and
     Also Run the Full Pipeline… after a quick count.** Costs: one more line
     on a page beginners read. Gives: the quick count stays the obvious
     start; the full pipeline is there when alignments are needed.
   - A third start in Start an Analysis. Costs: a beginner chooses between
     two ways before knowing what either means.
   - Only after a quick count. Costs: someone who knows they need
     alignments first waits for a count they don't want.

2. **A server with no Apptainer, Singularity or Docker?**
   - **Recommended: as approved: say an administrator must install one and
     offer the quick count; Sandhill installs no container system.** Costs:
     such servers can't run the full pipeline.
   - Sandhill installs Apptainer into its own folder, asked first, where the
     server allows it (conda-forge has Apptainer 1.5.4, **read**). Costs:
     one more thing to pin, test and repair; it fails where user namespaces
     are off or restricted, as on Ubuntu 24.04 and later unless an
     administrator changes a setting (**read**).
   - Also use Podman once an administrator has set it up for this account.
     Costs: a third container system to test; not on network disks.

3. **Which route through nf-core/rnaseq?**
   - **Recommended: nf-core's defaults, unchanged.** Costs: the slow quality
     steps run too, part of the 12 to 24 hours. Gives: "default settings"
     in the methods, under the name reviewers know.
   - The defaults with fastp as trimmer, as in the quick count. Costs: a
     less standard run, a longer methods line. Gives: one difference fewer
     in the comparison.
   - Skip the slowest quality steps. Costs: fewer of the genome measures
     that are a reason to choose this route. Gives: a few hours.

4. **How is the STAR index built?**
   - **Recommended: by the first full run on a device, with nf-core's own
     `--save_reference`, then kept in the reference folder and reused.**
     Costs: the first run takes about an hour longer, and a second run
     started meanwhile waits. Gives: exactly nf-core's index, no lock held
     for long.
   - By Sandhill before the first run, with the pipeline's own STAR. Costs:
     the reference's build lock held about an hour, keeping quick counts of
     that reference waiting; Sandhill must follow how each nf-core release
     prepares its index.
   - Inside each analysis. Costs: about 30 GB and an hour again per study.

5. **The alignments (BAM files)?**
   - **Recommended: kept and listed with their size, Delete the
     Alignments… asked in the row.** Costs: 60 to 120 GB for a typical
     study (**estimate**) until deleted.
   - Deleted after the run unless "Keep the alignments" was ticked. Costs:
     the main reason to choose this route is gone by default.

6. **Where does the work folder go?**
   - **Recommended: inside the analysis folder, with Change… to another
     disk (a data or scratch disk), remembered for that server.** Costs: a
     second place outside `~/.sandhill`, like the reference folder, where
     Sandhill writes large files.
   - Always beside the reference folder. Costs: one disk holds both.
   - Always inside the analysis. Costs: fails when the analysis is in a
     small home folder.

7. **Clusters with a scheduler (Slurm)?**
   - **Recommended: a plan of their own after phase 4, once someone has a
     cluster account to test with.** Costs: people whose only big machine
     is a cluster wait.
   - In phase 4, Slurm only. Costs: section 7's questions for every
     cluster, a longer phase, and nothing to test on unless someone lends
     an account.

8. **How are the two counts shown side by side?**
   - **Recommended: in one analysis, compared at the end of Read quality
     including the changed genes each finds; the first count stays the
     analysis's until Use These Counts.** Costs: the record and the pages
     must handle an analysis with two counts.
   - Two separate analyses and a Compare with Another Analysis… page.
     Costs: the groups named twice, two of everything to keep.
   - Numbers only, without the changed genes. Costs: it answers "do the
     counts agree?" but not "does it change my result?".

9. **Which server for phase 4's openings?** It needs 16 cores, 64 GB of
   memory, about 500 GB free, and Apptainer, Singularity or Docker.
   - **Recommended: the lab server used in phase 1, if it has those**
     (phase 4a's review will say; its administrator can say now). Costs:
     none if it qualifies.
   - A university cluster. Costs: waits for the cluster plan.
   - A rented cloud server for a day. Costs: money, and setting it up.

## Juanjose's answers (2026-11-27)

All nine as recommended, and the plan approved:

1. **Where it's offered:** a second way inside Count the reads, on servers only, plus "Also Run the Full Pipeline…" after a quick count.
2. **A server without a container system:** say an administrator must install Apptainer, Singularity or Docker, and offer the quick count; Sandhill installs none.
3. **Route:** nf-core's defaults, unchanged.
4. **STAR index:** built by the first full run with nf-core's own option, then kept in the reference folder and reused.
5. **Alignments:** kept and listed with their size; "Delete the Alignments…" asked in their row.
6. **Work folder:** inside the analysis folder, with Change… to another disk, remembered for that server.
7. **Clusters with Slurm:** a plan of their own after phase 4.
8. **Side by side:** one analysis, compared at the end of Read quality including the changed genes; the first count stays until "Use These Counts".
9. **Phase 4's real data:** the lab server from phase 1, if it qualifies.

## Screens (drawn 2026-11-28)

Section 9's screens for phases 4a and 4b, drawn in the built app's look
(phase 1's Count the reads in `app/src/quick/guided/reads/` and the
approved FASTQ drawings), at real size, in dark and light, on a server:
`docs/design/ui/fastq-nfcore/screens-page.html`. Sizes and times are this
plan's estimates; where it gives none (sandhill-nextflow's size, the
versions of Apptainer, Docker and STAR) they are placeholders until 4a's
first run. What each drawing settles:

1. **Choosing** (screen 1): the quick count stays Count the reads' page;
   on a server the plan's line sits under its three lines with Use the
   Full Pipeline…, and the pipeline's page has Use the Quick Count. That
   page has three lines on what will happen, What this step makes (gene
   counts, the alignments, nf-core's MultiQC report), and Change… with
   Cores to use and Where the work folder goes. A Mac shows no line.
2. **The review** (screen 2): opened in place by Set Up and Count (Count
   when everything is there). The server against section 2's line, a line
   per disk with what goes on it, the container system found (Apptainer or
   Singularity; Docker, its images in Docker's own store) or the
   administrator line with Use the Quick Count (Podman noticed, not used);
   then Nextflow (sandhill-nextflow), Pipeline (nf-core's default settings,
   the tools' images), Reference ("STAR index: built by this run, then
   kept"), Work folder with Change…, In all with a line that sizes and
   times are estimates, a line on where downloads come from (nothing
   needs an administrator's password), and the four files behind Show the
   Files. Also drawn: a server with no reference yet (the genome comes
   first), everything ready, a server under the line, too little disk, a
   login node, and a run waiting for another run's STAR index.
3. **Running** (screen 3): the top line ("4 of 12 samples done · 3
   aligning · 5h 20m so far", time left once samples finish), setting-up
   lines (sandhill-nextflow, the pipeline, the images, the STAR index), a
   row per sample with the plan's states and the share aligned, then the
   study's three rows. No bar. "Stop the pipeline? Finished steps are
   kept." is asked in the footer's row; Continue Counting says how many
   finished steps were reused. The Guide's header names the way whose
   counts are in use ("· full pipeline"); a quick count alone keeps
   today's header.
4. **Stopped and failed** (screen 4): each row of section 5's table with
   its way forward, a failed sample's row with its reason ("Failed · out
   of memory"), Show the Step's Log beside Show Log, and after any
   stop or failure the work folder's size and Delete, asked in its row
   with "The next start begins from the start."
5. **Done** (screen 5): the hand-over, then "Files the run kept": the
   alignments with Delete the Alignments (52 GB)… and the work folder with
   Delete the Work Folder (412 GB)…, each asked in its row; deleting the
   work folder runs as a job. A sample nf-core left out is named.
6. **Read quality** (screen 6): summary, tiles, figures, the checks with
   section 6's proposed cutoffs (for Juanjose to judge before 4a ships),
   a table with exons, introns and between genes, Open the Full Report
   with nf-core's MultiQC in the Viewer, and Also Count the Quick Way….
   Page question A: four figures (adding where the reads fall and
   coverage along genes) or the quick count's two.
7. **Both counts** (screen 7): Also Run the Full Pipeline… on the quick
   count's line about alignments (servers only); two pills, Quick count
   and Full pipeline, under the titles of Count the reads and Read quality
   (page question B: or one under the other); the comparison at the end
   of Read quality: two cards with Use These Counts, per sample, per gene
   with one figure and the genes that differ most, the changed genes both
   ways, what is expected to differ, no winner, and a tick to add the
   report's paragraph. After Use These Counts the later steps are out of
   date until they run again.
8. **What changes elsewhere** (screens 8 to 11): a sandhill-nextflow row
   in R and Python, on servers; in Sandhill's Files, Nextflow's
   pipelines, the STAR index and the tools' images under References, and
   a Work folders group, each with Remove asked in its row and refused
   while a run holds it; Recent's and the notification's words; the
   report's methods and the comparison's paragraph.

The page lists its new wording for Juanjose's approval; the plan's own
wording counts as approved. One change from the plan: the work folder's
button is in title case, "Delete the Work Folder (412 GB)…", like every
Sandhill button. The page's last question asks whether to build these
screens as drawn.

## Juanjose's answers on the screens (2026-11-27)

All as recommended: Read quality for the full pipeline has **four figures** (adding where the reads fall and coverage along genes); two counts in one analysis show as **two pills**, "Quick count" and "Full pipeline"; the drawings' **new wording** is approved; the **Read quality cutoffs** are used as proposed (uniquely aligned usually above 70%, a warning under 50%, the organism asked about under 30%, a warning when more than one read in five lands between genes); the work folder's button is **"Delete the Work Folder (412 GB)…"** in title case like every Sandhill button; and the screens are **built as drawn**.

## What building phase 4a's background program found (2026-11-28)

The background program is built (`crates/daemon/src/quick/reads/pipeline/`);
the screens are separate work. Read in nf-core/rnaseq's source at the
pinned commit, or seen with Nextflow 26.10.7 on this Mac:
- **The pin:** 3.28.0 is commit `f24c6c0e9469d04975d87c3a8bf9020800978782`
  (GitHub's release, 12 November), plugins `nf-schema@2.7.3` and
  `nf-core-utils@0.7.0`. It runs STAR 2.7.11b, Salmon 2.11.0, MultiQC
  1.35 and Trim Galore 2.3.0. The kept index is named
  `star-2.7.11b-rnaseq-3.28.0`.
- **The images:** the default route uses 27 images; their Apptainer files
  measured 7.36 GB in all as served on 2026-11-27 (each size is pinned).
- **sandhill-nextflow:** 68 packages for Intel/AMD Linux, 288.8 MB to
  download, 603.7 MB installed (measured by unpacking them on a Mac),
  OpenJDK 21.0.13.1 and Nextflow 26.10.7 with its own jar (no download
  at first start).
- **The count table:** `gene_id`, `gene_name`, then a column per sample,
  as nf-core's tximport template writes it; the length-scaled table is
  tximport's `lengthScaledTPM`, as inferred. Samples under 5% uniquely
  aligned are left out of it and named by Sandhill.
- **The limits:** 3.28.0 sets no `resourceLimits` of its own, so the
  limits file is what keeps a step within the server; a step asking for
  64 cores and 500 GB ran at the limits.
- **Nextflow's behaviour:** a reused step's trace row says `CACHED`; a
  continued run saves reused steps' files into the results again (so a
  kept STAR index's second copy is removed); a run stopped by a hangup
  continues with `-resume`; `~/.nextflow` settings are ignored once
  Nextflow's home is elsewhere, and nothing is written there; Nextflow
  changes its output for AI agents when `AGENT` or `CLAUDECODE` is set,
  and `NXF_AGENT_MODE=false` keeps the plain lines.
- **Read quality** reads nf-core's per-sample files (STAR's report, Trim
  Galore's, Picard, RSeQC, Qualimap, Salmon) rather than MultiQC's data
  tables, whose names change between MultiQC releases; Trim Galore's
  report is read with nf-core's own patterns.
- **nf-core's own stub run** (Juanjose allowed it on 2026-11-28; run in
  the test folder from the pinned commit's code, offline once its two
  plugins were downloaded): nf-core's checks first refused the sheet,
  because an input path may have no space (`^\S+\.csv$`) and analyses are
  often named with spaces; the genome and GTF have the same rule. Now
  `params.yaml` names a link without spaces when the analysis's path has
  one, and a reference folder with a space is a problem in the review.
  With that, nf-core accepted Sandhill's sheet, parameters and limits and
  started 14 steps (preparing the reference, merging lanes, its file
  check, FastQC). It stopped at Trim Galore: from 3.28.0 each step asks
  its tool for its version even in a stub run, so a stub run doesn't go
  through without a container system or the tools. GitHub's hourly limit
  for fetches without signing in was reached after four fetches of the
  pipeline; a server can meet it too, and it reads as a fetch to try
  again.
- **Not tried:** Docker's steps on Stop, real container systems, a real
  STAR index, real sizes and times.

## Juanjose's answers on the built screens (2026-11-28)

After phase 4a's screens were built (questions 273 to 275):
- **The new wording is fine:** every line the screens added that wasn't in the plan or the drawings, as listed in the screens thread's report (the review's waiting and setting-up lines, the failures' ways forward, "Leave out KO_3?", the done lines, the pills' lines, the R and Python, Sandhill's Files and Recent lines).
- **The differences from the drawings are fine for now;** phase 4b gives the background program the missing details (which analysis builds a STAR index and how long it took, a damaged file's name, the image that couldn't be fetched, which analyses use the images and pipelines, Also Count the Quick Way…) so the screens can match the drawings.
- **The quick count's phase 2 screens built early stay as built:** its Read quality, the sandhill-rnaseq row, references in Sandhill's Files and the notifications.

## Phase 4a on the lab server (Juanjose, 2026-11-28)

Juanjose tried phase 4a's opening on the lab server (question 284): the full pipeline from Read quality's Also Run the Full Pipeline… through the review, sandhill-nextflow, the run, Stop and Continue Counting, the notification and Delete the Work Folder…. His answer: "Worked as drawn."

## What building phase 4b found (2026-11-28)

Both counts are built, the background program and the screens
(`crates/daemon/src/quick/reads/counts.rs` and `compare.rs`,
`app/src/quick/guided/reads/compare/`). What building found:
- **One counts input:** the record's `reads.counts` names the table in
  use and it is the analysis's only `counts` input; the other table stays
  in its folder. Each way rebuilds its Count the reads step from its own
  files, so Use These Counts can switch back and forth; the quick count's
  measurements are kept in `.sandhill/reads/quality.json` so they survive
  the switch. A second count's hand-over leaves the record alone.
- **The comparison's numbers:** the correlation is Pearson's, of
  log2(count + 1), over the genes in both tables that either way counts in
  that sample. The genes that differ most are picked among genes with a
  mean of at least 100 counts either way, so a gene with 0 against 40
  isn't one. "Only in the quick count" genes on the genome's patches and
  alternative versions are found from the annotation: their sequence holds
  none of the full pipeline's genes. A gene in both tables whose symbol
  also has such a copy gets the reason "shares its reads with its copies
  on alternative versions of chromosome 6". The figure is drawn in base R.
  The numbers are kept until either table changes.
- **The changed genes both ways** run Find changed genes' last recorded
  request (its groups, settings and method) on both tables with the
  samples in both, in a job, with the analysis's R. A gene "near the
  cut-off" is found one way only, with an adjusted p under twice the
  cut-off and a fold change above three quarters of it the other way.
  Checked on this Mac's R with DESeq2 on two made-up tables of 400 genes.
- **fq 0.12.0's words** (installed in a test folder and run on damaged
  copies): a read that fails a check is `<file>:<line>:<column>: [<code>]
  <check>: …` (`P001` is a pair whose names differ, `S003` on line 1 is
  not FASTQ); a compressed file that ends early is an I/O error naming no
  file ("unexpected end of file", "corrupt deflate stream"), so Sandhill
  reads the sample's files to find the one that ends early; a pair with
  fewer reads in one file says which side ended. nf-core's file check
  writes fq's words to the step's `.command.err`.
- **Nextflow 26.10.7's words** for an image that can't be pulled (read
  in its own code): "Failed to pull singularity image", then the pull's
  command and the container system's words; the registry's reason is read
  from those (timed out or exit 137/143, couldn't be reached, refused).
- **The STAR index's builder** writes its analysis's name into the build
  lock, so a waiting run names it; the kept index's receipt has how long
  STAR took (its trace's time).
- **Not tried:** a real second count on the lab server, real containers
  and registries, and the comparison on real tables of 60,000 genes
  (made-up tables only).

## Juanjose's answers on phase 4b (2026-11-28)

Questions 287 to 289, after phase 4b was built:
- **The changed genes are compared by themselves,** as built: once Find changed genes has run, the comparison runs it on the other table with the same groups and settings; the "Compare the Changed Genes" button shows only if it didn't start.
- **The comparison's choices are fine:** gene names from the table instead of "the HLA genes"; four genes that differ most in Read quality and twenty in `results/compare/`; "agree closely" at a correlation of 0.95 or more; "near the cut-off" as found one way only, the other way under twice the adjusted-p cut-off and above three quarters of the fold-change cut-off; genes that differ most need a mean of at least 100 counts; each sample's correlation kept in `results/compare/samples.tsv` only.
- **4b's new wording is fine,** as listed in the 4b thread's report.
