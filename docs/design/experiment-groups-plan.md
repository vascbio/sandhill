# Several unrelated experiments in one reads folder (Bulk RNA-seq Guide)

Juanjose asked on 2026-12-17, in Chinese, what to do in the Guide when one
delivery from the sequencing facility holds the FASTQ files of several
unrelated experiments in one folder, each experiment with its own controls
and never compared with the others. The answer for today: start one Bulk
RNA-seq analysis per experiment, pick the same folder each time, tick only
that experiment's samples in Your reads (an unticked sample isn't counted)
and name its groups in Your samples; the cost is counting once per
experiment. He then chose "按实验分组" (group by experiment): read the
folder once, mark which experiment each sample belongs to, count once, and
split into each experiment's own analysis.

**Status:** written 2026-12-17 and approved by Juanjose the same day
(Q1448–Q1455: A to every question, every recommendation; section 11).
Phases 1 and 2 were built the same day and checked on the lab server with
two human studies counted as one run (section 13); the experiments'
analyses from the full pipeline's counts are built and tested on the
pipeline's file layout, not on a real nf-core run. Phase 3 was drawn on
2026-12-21 and was approved the same day (Q1551–Q1555, all A, section 14). The first drawings, light and dark,
come from a test app (section 10) and are in
`docs/design/ui/experiment-groups/`; the questions page, in Chinese, is
`docs/design/ui/experiment-groups/questions.html`, and the proof page is
`docs/design/ui/experiment-groups/built/proof.html`.

Words used below, once:
- **The run:** one delivery from the facility: one folder of FASTQ files,
  counted together. Its analysis in Sandhill is **the run's analysis**.
- **An experiment:** samples compared with each other and with nothing
  else: their own groups and their own controls.
- **Adding up:** the step after counting that adds each gene's transcripts
  into one count per sample (tximport, inside counting today).
- **Spread (dispersion):** how much a gene's count varies between samples
  of the same group. DESeq2 estimates it for each gene and judges every
  change against it.

## The short answer

1. **Each sample's experiment is marked in Your reads:** an Experiment
   column, guessed from the sub-folders, a sample sheet column or the
   names, and confirmed by you. A folder with one experiment looks as it
   does today.
2. **The reads are counted once, as today:** one review, one job, one wait.
   The quick check and Read quality compare each sample with the other
   samples of its own experiment.
3. **Each experiment's counts are added up from its own samples** (about 8
   seconds each), so its table is exactly what counting it alone would
   give.
4. **After counting, the run's last step, Experiments, makes one ordinary
   Bulk RNA-seq analysis per experiment** beside the run's. Each has its
   own Your samples, Quality check, Find changed genes (DESeq2 on its
   samples only), Pathways, Report and Methods, and keeps a copy of its
   counted results, so it stands alone.
5. **Bulk ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag come later,** in a plan of
   their own: their pipelines merge peaks across every sample, so "count
   once, then split" doesn't carry over as it is.

This is option A (section 7). B and C are drawn beside it.

## 1. What happens today

Read in the code on 2026-12-17 (main at `9352c4c6`).

- **One analysis is one folder with one record.** `.sandhill/analysis.json`
  holds a `GuidedAnalysis` (`crates/proto/src/guided.rs:22`): one kind, one
  list of steps, one report file, one Experiment design, one set of
  figure colours. The Bulk RNA-seq steps from FASTQ are Experiment design,
  Your reads, Count the reads, Read quality, Your samples, Quality check,
  Find changed genes, Pathways and Report (`BULK_READS_DESIGN`,
  `guided.rs:69`). `docs/design.md` (section 5c) keeps one folder per
  project and leaves multi-folder workspaces out on purpose.
- **Finding the samples** (`crates/daemon/src/quick/reads/find.rs`): the
  reads folder and two folders down (`find.rs:178`); pairs, lanes and
  names from the file names; a sub-folder that holds one sample gives it
  its name (`find.rs:239`). Samples are already kept apart by the folder
  they are in, so the sub-folders are known. Names are made unique across
  the whole folder (`unique`, `find.rs:120`): a second `ctrl_1` in another
  sub-folder becomes `ctrl_1.2`.
- **Your reads** (`app/src/quick/guided/reads/view.rs`, `reads_table`,
  line 363): a row per sample with the Count tick, the name, single or
  paired, the files and the size, and a ⋯ menu (Change Files…, Rename…).
  An unticked sample isn't counted. The settled rule
  (`docs/decisions/window.md`, line 752): the samples are fixed once
  counting starts.
- **Counting** (`crates/daemon/src/quick/reads/run.rs`): one job for the
  whole analysis. Each sample is trimmed and counted on its own (fastp,
  Salmon) into `results/reads/samples/<sample>/salmon/quant.sf`
  (`destination`, `run.rs:954`), with a progress file the page is drawn
  from (`.sandhill/reads/progress.tsv`). Then **the adding up**
  (`crates/daemon/assets/quick/quick.R:270`) runs tximport over every
  counted sample at once, with `countsFromAbundance = "lengthScaledTPM"`,
  into `results/reads/gene_counts.tsv`, and `hand_over` (`run.rs:1370`)
  makes that table the analysis's counts.
- **The quick check** compares each sample's library type with the
  folder's usual one and stops the run before the long part when one
  differs (`warnings`, `crates/daemon/src/quick/reads/check.rs:361`).
  **Read quality** warns about a sample with under a third of the
  folder's median reads (`summary.rs:364`, `428`, `488`).
- **The full pipeline** keeps each sample's Salmon result
  (`results/pipeline/star_salmon/<sample>/quant.sf`) and hands on
  nf-core's table for all samples
  (`star_salmon/salmon.merged.gene_counts_length_scaled.tsv`,
  `pipeline/handover.rs:22`), made the same way.
- **Your samples onward** work on every kept sample of the analysis:
  Find changed genes fits one DESeq2 model to all of them.
- **Recent** has a row per project; a counting analysis says "Counting:
  sample 5 of 12", "Counts ready" or "Stopped: no space left"
  (`app/src/welcome/projects.rs:1510`, `app/src/welcome/mod.rs:800`).

**So today, with several experiments in one folder:** one analysis per
experiment, the folder chosen each time, only its samples ticked. That
works, and it is correct. What it costs:
- the folder read, the review, the quick check and a job once per
  experiment, and a wait for each; two counts at once on one device
  compete for the same cores;
- nothing stops a sample being ticked in two analyses, or in none;
- the quick check of an analysis sees only its own samples, which is
  right, but only because the person unticked the others by hand.

**Pieces already built that this reuses:**
- ATAC-seq's groups and replicates, guessed from a sheet or from the
  names and confirmed in Your reads (`atac_samples.rs`, `suggest` line 10,
  `guess` line 60);
- Fill from Names… in Your samples, which finds the part of the names
  that differs (`window.md`, line 647);
- single-cell's Start Again (`crates/daemon/src/quick/guided.rs:480`),
  which makes a second analysis beside a counted one: the reads linked,
  the counted results copied, the reads steps already done, so either can
  be moved or deleted without breaking the other.

## 2. Why each experiment is analysed apart

### Counting is per sample; the adding up is not

fastp and Salmon work on one sample at a time: a sample gets the same
numbers whether it is counted alone or beside fifteen others. That is
what makes counting once safe.

The adding up is different. With `lengthScaledTPM`, tximport multiplies
each gene's abundance by the gene's length **averaged over every sample
imported together** (`newCounts <- abundanceMat * rowMeans(lengthMat)`,
then scaled back to each sample's total: tximport's `R/helper.R`,
`makeCountsFromAbundance`, read on GitHub's devel branch; the tximport
1.42.0 vignette: "additionally scaled using the average transcript
length, averaged over samples and to library size"). Cutting the run's
table into experiments would therefore leave each experiment's counts
depending on the other experiments' samples: every gene shifted by the
same factor across one experiment, more where the experiments' fragment
lengths differ (different kits). Fold changes would hardly move; the
mean counts, the spread fitted from them, the low-count filter and the
rounding to whole numbers would. And counting the experiment alone again,
from its own scripts, would not give back its table.

**So each experiment is added up from its own samples' Salmon results.**
The adding up took 8.0 seconds for a whole run on the lab server
(`docs/design/performance-plan.md`, phase 2), most of it reading the
annotation, so this costs seconds. The full pipeline gets the same: the
per-experiment adding up reads `star_salmon/<sample>/quant.sf` instead of
nf-core's table of all samples.

### DESeq2 estimates one spread per gene from all the samples it is given

DESeq2's own advice (the vignette's FAQ, "If I have multiple groups,
should I run all together or split into pairs of groups?", DESeq2 1.52.0
as installed on the Mac this plan was written on; Bioconductor's release
is now 1.54.1, whose text wasn't read):

- "Typically, we recommend users to run samples from all groups together,
  and then use the `contrast` argument of the *results* function to
  extract comparisons of interest."
- "The model fit by *DESeq* estimates a single dispersion parameter for
  each gene", and that is "usually sufficient … as the final dispersion
  value will incorporate the within-group variability across all groups."
- The exception: when "one or more groups has much higher within-group
  variability than the others", it "would inflate the per-gene dispersion
  estimate for groups A and B as well", and running the comparison on a
  subset of the samples "will be more sensitive than a model including
  all samples together."

DESeq2 does not say to split experiments. Its default, all groups
together, is for groups that belong to one experiment, and this plan
keeps it: inside each experiment, all its groups go into one model.
Unrelated experiments (other cells, other treatments, sometimes other
kits) are where the FAQ's exception is most likely: a noisier experiment
would widen every gene's spread for a quieter one, and the quieter one
would find fewer changed genes. Since the experiments are never compared,
keeping them apart loses only the extra samples' help in estimating the
spread. The same holds for the Quality check's pictures, the size factors
and the low-count filter: each is made from that experiment's samples
only.

## 3. What "by experiment" needs

### 3.1 Each sample's experiment

Guessed, then shown for you to confirm, in this order:
1. **Sub-folders:** when the reads folder has sub-folders that each hold
   several samples, each sub-folder is an experiment, named after it
   (`LNCaP_DHT/`, `MCF7_siTP53/`). The finder already keeps samples apart
   by folder.
2. **A sample sheet column** named Experiment, Project or Sample_Project
   (any case), matched to the samples as the sheet's conditions are today.
3. **The names:** when the first part of the names (up to `_`, `-` or `.`)
   splits the samples into two or more sets of at least two samples each,
   and the rest of the name differs inside each set (`LNCaP_veh_1`,
   `MCF7_siNT_1`), as Fill from Names… finds parts.
4. **By hand:** each sample's experiment from its cell's menu: an
   existing experiment, New Experiment…, or Not in an Experiment.

With one experiment (the usual folder), nothing changes: no column, and
one quiet button under the table, Several Experiments…, adds it.

### 3.2 Counting once

Counting is today's: one review, one job, one progress page, Stop and
Continue Counting, the reference, the metro map for the full pipeline.
What changes is that the checks know the experiments:
- **the quick check** compares a sample's library type with its own
  experiment's usual type, so an experiment made with an unstranded kit
  no longer stops a run whose other experiments are stranded;
- **Read quality** compares a sample's reads with its own experiment's
  median, so an experiment sequenced shallower on purpose isn't flagged.

The experiments are fixed with the samples when counting starts, as the
settled rule fixes everything in Your reads. A mistake found later is put
right in the Experiments step (Move to…, section 5).

### 3.3 Adding up per experiment

When counting ends, each experiment gets its own table from its own
samples (`results/experiments/<experiment>/gene_counts.tsv` in the run's
folder), quick count and full pipeline alike. The run's table of all
samples stays, for the run's Read quality and nothing else.

### 3.4 One analysis per experiment

The run's last step, **Experiments**, lists the experiments with their
samples and makes one analysis each (Make the 3 Analyses, the names and
the place shown first). Two lines head it, from the run's count table:
whether each sample's counts are most like those of its own experiment's
samples (a sample most like another experiment's is named, since it may be
in the wrong one), and whether every counted sample is in an experiment.
Each made analysis is an ordinary Bulk RNA-seq analysis from FASTQ, so
every later step works as built:
- its record's reads hold only its samples, with the reference, the tools
  and where it was counted (the run's folder and name);
- Your reads, Count the reads and Read quality are done and read-only:
  "Counted in Run 2026-12-15, with 10 samples of 2 other experiments.",
  with Open the Run;
- its count table is its own adding up, and its samples' counted results
  are copied in (`results/reads/samples/<sample>/`, as Start Again copies
  them), so deleting or moving the run breaks nothing; the FASTQ links
  point at the original files, as today;
- Experiment design is skipped and can be filled in later, as in any
  analysis made from reads;
- Your samples, Quality check, Find changed genes, Pathways, Report and
  Methods are today's, on its samples only.

## 4. Shared and each experiment's

| | The run's analysis (shared) | Each experiment's analysis |
|---|---|---|
| Your reads: the folder, the sheet, the checksums | all samples, with the Experiment column | its samples, read-only |
| The quick check | once, each sample against its own experiment | its samples' results |
| Count the reads: the review, the job, Stop and Continue, the run page, the metro map | the run's | "Counted in Run 2026-12-15", Open the Run |
| The reference | one per device, as today | named in its Methods |
| Read quality | all samples, by experiment; MultiQC's report of the whole run | its samples' rows and checks; Open the Full Report opens the run's report, which says it covers 16 samples |
| The count table | all samples, for the run's Read quality only | its own adding up |
| Your samples, Quality check, Find changed genes, Pathways, Report, Methods | none (the run ends at Experiments) | its own |
| History | the reads steps | its own steps, starting with "Made from Run 2026-12-15" |
| Figure colours, AI conversations, project notes | its own | its own (every project has its own today) |

## 5. Edge cases

- **A sample in no experiment.** Not in an Experiment: it is still counted
  (it is ticked) and shown in the run's Read quality, but goes into no
  analysis. The Experiments step says "2 samples are in no experiment."
  and offers Move to… for each. An unticked sample isn't counted, as
  today.
- **An experiment with one group, or one sample.** Its analysis is made;
  the step warns first ("HUVEC hypoxia has one group: Find changed genes
  needs two."), and Your samples and Find changed genes say what they
  need, as they do today.
- **Two experiments that share their controls** are one experiment with
  more groups: the Experiments step says so in one line ("Experiments
  that share their controls belong together.").
- **The same sample name in two experiments** (`ctrl_1` in two
  sub-folders): the run keeps names unique (`ctrl_1.2`), as today; in the
  experiment's analysis the sample is `ctrl_1` again, since names only
  need to be unique inside one analysis, and the record keeps the run's
  name beside it.
- **Moving a sample after counting** (it was in the wrong experiment):
  Move to… in the Experiments step. Before the analyses are made, it adds
  both experiments up again (seconds). After, it does the same and the two
  analyses' later steps go out of date, by the settled rule for a changed
  count table.
- **An experiment added later** from samples in no experiment: Move to…
  New Experiment…, then Make Analysis in its row.
- **More samples for an experiment from a later run:** left out. Two runs
  are a batch, which Find changed genes would have to know about; that is
  a plan of its own. Each run is counted on its own until then.
- **Experiments of two organisms in one run** (a human and a mouse
  experiment): one organism per run in this plan, as Your reads has one
  today; the other experiment is counted as a run of its own (its samples
  ticked, today's way). The quick check already says when the reads look
  like another organism.
- **Counting again.** Continue Counting, Leave Out while counting and the
  full pipeline work in the run as today. A sample left out leaves its
  experiment too. When the run's counts change (Use These Counts, or the
  full pipeline beside the quick count), each experiment is added up again
  and its analysis's later steps go out of date.
- **Deleting one experiment's analysis:** Delete Folder… as today; the
  run's Experiments step shows the row as deleted, with Make Again (its
  table is still in the run). **Deleting the run's analysis:** the
  question in its row says "The 3 experiments' analyses keep their
  counts."; they keep working, and their "Counted in" line drops Open the
  Run.
- **Recent and Welcome back:** the run is one row ("Counting: sample 5 of
  16", then "Counts ready · 3 experiments"); each experiment's analysis is
  an ordinary row of its own, named after the experiment, with Open the
  Run in its ⋯ menu. Recent has no grouping today and this adds none.
- **Experiment design.** The run's analysis has no Experiment design step
  of its own: a plan is about one experiment. Each experiment's analysis
  has the step, skipped and fillable later, as today. An experiment
  planned before sequencing already has its own analysis waiting for its
  reads; the Experiments step's row offers Into the Plan…, which hands
  that experiment's counts to the planned analysis instead of making a
  new one, so the plan's Guide goes on (phase 3).
- **The report and the scripts:** each experiment has its own report. Its
  Methods add one sentence: "These samples were counted in one run with
  10 samples of 2 other experiments; each sample was counted on its own,
  and the gene counts were added up from this experiment's samples only."
  The run's `count-reads.sh` is copied in, as Start Again copies it, with
  the experiment's own adding-up script beside it, so its table can be
  made again from its samples' Salmon results.

## 6. Bulk ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag

**Not now (recommended); a plan of its own after this one is built.**
Their pipelines don't stop at each sample: nf-core/atacseq merges every
sample's peaks into one list of consensus regions and counts every sample
on it (`docs/design/atacseq-plan.md`, section on consensus regions), and
ChIP-seq does the same for each antibody (`docs/design/chip-cut-plan.md`).
Two unrelated experiments run together would change each other's regions
and counts. Splitting there means one pipeline run per experiment, which
is today's way (one analysis each, its samples ticked). What could come
later: one Your reads with the Experiment column that starts one pipeline
run per experiment, reusing the alignments that don't depend on the other
samples. That deserves its own measurements.

## 7. Options

### A. An Experiment column in Your reads, one analysis per experiment after counting (recommended)

Sections 3 to 5 as written.

**What changes:**
- Your reads (Start an Analysis's and the Guide's): the guess (3.1), the
  column and its menu, the summary line ("16 samples in 3 experiments,
  paired-end, 74 GB") and one line on where the guess came from.
- The quick check and Read quality: compared within each experiment; Read
  quality's table grouped by experiment.
- Counting's end: the adding up per experiment.
- A new last step for the run's analysis, Experiments, in place of Your
  samples onward when the run has more than one experiment.
- Make the Analyses: Start Again's way of making a sibling analysis,
  limited to the experiment's samples.
- The made analysis's reads steps: the "Counted in" line and Open the Run.
- The record: each sample's experiment in the run's reads record, and the
  run's folder and name in each experiment's.

**Risks:** the run's analysis is a new shape (its Guide ends at
Experiments); a guess from names can be wrong, which is why it is always
shown first; more folders on disk (a run plus one per experiment).

**Size:** about three to four days with the tests: the guess and the
column (one), the checks and the adding up per experiment (one), the
Experiments step and Make the Analyses (one to two).

### B. An Experiments step of its own after Read quality

Your reads stays as it is. Every Bulk RNA-seq analysis from FASTQ gets a
step, Experiments, between Read quality and Your samples:
- One Experiment (the usual case) goes straight on to Your samples, the
  step drawn done with "All 16 samples are one experiment.";
- Several Experiments shows the same table and guess as A's column, with
  a picture of how alike the samples' counts are, so samples of one
  experiment can be seen to belong together, and Make the Analyses; the
  run's steps after it are then drawn skipped ("Each experiment goes on
  in its own analysis.").

**Better than A:** Your reads and the settled rule don't change; the
experiments are set while looking at the counts, with the "how alike"
picture beside them (A sets them before counting, checks them against the
counts afterwards in one line, and puts a mistake right with Move to…).
**Worse than A:** a tenth step in the rail of every FASTQ analysis, also
with one experiment; the experiments are known only after hours of
counting, so the quick check and Read quality still compare across the
whole folder (an unstranded experiment beside stranded ones stops the
quick check, an experiment sequenced shallower is flagged).
**Size:** about the same as A.

A can borrow B's picture: the Experiments step can show the same "how
alike" figure before Make the Analyses.

### C. One analysis holding the experiments as tabs

Your reads gets A's column; counting and Read quality are shared; from Your
samples on, the Guide shows a row of tabs, one per experiment, and each tab
has its own Your samples, Quality check, Find changed genes, Pathways and
Report, with results in `results/<experiment>/` and one report per
experiment.

**Better:** one project and one row in Recent; the run and its experiments
in one window.
**Worse:** the largest change by far. The record holds one list of steps,
one report, one Experiment design and one set of colours
(`GuidedAnalysis`); each would become per experiment, and every step's
code, the report, the scripts and Methods, History, the AI's `guide_state`
and `guide_suggest`, figure options, the notebook beside the Guide, and
Recent's words would have to name the experiment. A mistake in that
plumbing would let a change in one experiment mark another's steps. One
experiment's folder can't be handed to the person it belongs to.
**Size:** two weeks or more, with a long tail of checks.

### D. Today's way

One analysis per experiment, the folder chosen each time, its samples
ticked. Nothing to build. A one-line hint could be added under Your reads'
table ("Several experiments in this folder? Start one analysis for each,
and tick its samples here.").

### Side by side

| | A | B | C | D |
|---|---|---|---|---|
| Folder read and counted | once | once | once | once per experiment |
| Experiment set | in Your reads, before counting | after Read quality | in Your reads | by the ticks |
| Checks within each experiment | yes | no | yes | yes |
| Each experiment's analysis | an ordinary one | an ordinary one | a tab | an ordinary one |
| Rail of a one-experiment analysis | unchanged | one more step | unchanged | unchanged |
| Settled rules changed | few (section 8) | few | many | none |
| Size | 3–4 days | 3–4 days | 2 weeks or more | none |

### Recommendation: A

- Each experiment ends up an ordinary analysis, so Find changed genes,
  Pathways, the report, the scripts, the AI's tools, Recent and Delete all
  work as built, and each experiment's DESeq2 sees only its samples.
- The experiment is known before sequencing, usually already written in
  the folder's sub-folders, the sheet or the names, and Your reads is where
  the samples are listed and ticked.
- Knowing it before counting lets the quick check and Read quality compare
  each sample with its own experiment (B can't), and a folder with one
  experiment looks exactly as today.
- Counted once, added up per experiment: the same tables as counting each
  experiment alone, at the cost of seconds.

## 8. Settled decisions this touches

Written into the decision files, with the date, once approved.

- **`docs/decisions/window.md`, Bulk RNA-seq from FASTQ:** Your reads gains
  the Experiment column; the samples and their experiments are fixed once
  counting starts (the rule stays, and now covers the column); a run with
  several experiments ends at a step called Experiments, which makes one
  analysis per experiment; the quick check and Read quality compare within
  each experiment.
- **`docs/decisions/window.md`, Recent:** the run's words "Counts ready · 3
  experiments"; Open the Run in an experiment's ⋯ menu.
- **`docs/design/fastq-bulk-plan.md`, section 7** ("this is the analysis's
  count table"): in a run with several experiments the run's table of all
  samples is for Read quality only; each experiment's own table is its
  analysis's. That plan is history; the decision file wins.
- **Inputs are linked, never copied** (2026-11-22): unchanged for the
  FASTQ files. The counted results copied into each experiment are
  Sandhill's own results, as Start Again copies them, not inputs.
- **Estimated counts are rounded and reported** (2026-11-23): applies to
  each experiment's table.
- **`docs/decisions/agents.md`:** none; the AI sees each experiment's
  analysis as any other.

## 9. How it would be built, phases and checks

**Phase 1: the column, counting once, adding up per experiment.**
- The daemon: the guess (`find.rs`, a new `experiments.rs` beside
  `atac_samples.rs`), each sample's experiment in `ReadsSample`
  (`crates/proto/src/reads.rs:54`, optional, so older records read as
  one experiment), the checks within each experiment (`check.rs`,
  `summary.rs`), the adding up per experiment (`quick.R`'s adding up run
  once per experiment; the full pipeline's from `star_salmon/<sample>/`).
- The app: Your reads' column, menu and lines (`reads/view.rs`), Read
  quality grouped by experiment, Start an Analysis's found line.
- Checks: property tests for the guess (every sample gets exactly one
  experiment or none; a folder with one experiment gets no column; a guess
  never splits a sample's lanes), a daemon test that a sample's counts in
  its experiment's table equal those from counting that experiment alone
  (tximport run on the same `quant.sf` files), the quick check's library
  type within an experiment, screen tests of the column.

**Phase 2: the Experiments step and the analyses.**
- The run's Experiments step with its two lines (each sample most like
  its own experiment; every counted sample in one), Make the Analyses,
  Move to…, Make Again; the made analysis's "Counted in" line and Open
  the Run; Recent's words; the Methods sentence; the scripts copied.
- Checks: a daemon test that a made analysis stands alone (the run's
  folder moved, then deleted: its Guide, report and scripts still work),
  that Move to… marks only the two analyses' later steps out of date, a
  real DESeq2 run on human data on one experiment's analysis matching the
  same experiment counted alone, and screen tests.

**Phase 3: plans and the rest.** Into the Plan… for an experiment planned
before sequencing; the "how alike" figure on the Experiments step, if
wanted.

Data for the checks: human only. A public human study with two
unrelated experiments isn't at hand as FASTQ; the checks can make one run
from two human GEO studies' FASTQ files on the lab server (for example
GSE52778's airway samples beside another human study's), counted
together and each alone.

## 10. Drawings

Drawn on 2026-12-17 in a test app: Sandhill's check aid with a temporary
home and daemon of its own, nothing of an installed Sandhill used. The
pages are made up and nothing was counted: a run of 16 human samples in
three experiments, in a folder `/Volumes/Sequencing/run-2026-12-15` with a
sub-folder each:
- **LNCaP DHT:** vehicle and DHT, three each (`veh_1`, `DHT_1`…);
- **MCF7 siTP53:** siNT and siTP53, three each;
- **HUVEC hypoxia:** normoxia and hypoxia, two each.

The new pieces were drawn by temporary code in the app, taken out before
this commit; the rest (the step list, the tables, Your samples, Recent) is
Sandhill as built. Every picture is in `docs/design/ui/experiment-groups/`
in light and dark (`<name>-light.jpg`, `<name>-dark.jpg`), the Files
column cut off.

| Picture | What it shows | Questions |
|---|---|---|
| `now` | Today (D): LNCaP DHT's own analysis on the run's folder, its six samples ticked and the other ten left out. | Q1448 |
| `a-reads` | A: the run's Your reads with the Experiment column, "16 samples in 3 experiments" and where the guess came from; the run's Guide ends at 5 Experiments. | Q1448, Q1449 |
| `a-split` | A, after counting: the run's Experiments step, its two lines, each experiment's samples and Make the 3 Analyses. | Q1450, Q1451, Q1453 |
| `a-made` | A: LNCaP DHT's analysis made beside the run, its reads steps done ("Counted in Run 2026-12-15, with 10 samples of 2 other experiments"), Open the Run, its Your samples; the title bar holds the run and its three analyses. | Q1450, Q1452 |
| `recent` | A: Recent with the run ("Counts ready · 3 experiments") and its three analyses ("From Run 2026-12-15"). | Q1452 |
| `b-step` | B: the Experiments step between Read quality and Your samples: One or Several Experiments, each sample's experiment, and how alike the samples' counts are. | Q1448 |
| `c-tabs` | C: one analysis, the experiments as tabs over Your samples and the steps after it. | Q1448 |

Made up for the pictures: the shades of B's "how alike" figure (drawn, not
computed), Recent's folder lines (`~/Analyses/…`; the test home was a
temporary folder) and the counting's numbers. The run's pictures show
Experiment design skipped as its first step; as section 5 says, the run's
analysis has no Experiment design step (a plan is about one experiment),
and that is how it is built.

## 11. Questions for Juanjose

Tagged on the page; each has a recommended answer. **Answered on
2026-12-17: A to every question** (Juanjose, every recommendation).

- **Q1448. Which way?** A. An Experiment column in Your reads, one analysis
  per experiment after counting (**recommended**). B. An Experiments step
  of its own after Read quality. C. One analysis with the experiments as
  tabs. D. Keep today's way.
- **Q1449. How does each sample get its experiment at first?** A. Guessed
  from the sub-folders, a sheet column or the names, always shown for you
  to confirm (**recommended**). B. Set by hand only.
- **Q1450. When are the experiments' analyses made?** A. After counting,
  with Make the Analyses in the run's last step (**recommended**). B. With
  the run at once, each one's Count the reads following the run and its
  Your samples open while counting, as a FASTQ analysis's is today.
- **Q1451. Each experiment's count table?** A. Added up from its own
  samples, the same as counting it alone (**recommended**). B. The run's
  table cut into columns.
- **Q1452. Where do the experiments' analyses go?** A. Beside the run's,
  each with its own copy of its counted results, so it stands alone
  (**recommended**). B. Inside the run's folder, using the run's results.
- **Q1453. A counted sample in no experiment?** A. Allowed: counted, kept
  in the run, in no analysis, said in one line (**recommended**). B. Every
  counted sample must be in an experiment.
- **Q1454. Experiments of two organisms in one run?** A. One organism per
  run; the other experiment counted on its own (**recommended**). B. An
  organism per experiment in one run.
- **Q1455. Bulk ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag?** A. Not now; a
  plan of their own after this is built (**recommended**). B. Plan them
  now too.

## 12. What was checked, and what wasn't

- **Read:** the code named in section 1, at `9352c4c6`; the decisions in
  `docs/decisions/window.md`; the FASTQ, nf-core, ATAC-seq, ChIP-seq,
  Experiment design and performance plans.
- **Sources:** DESeq2's vignette (1.52.0, as installed on this Mac, lines
  2804–2840 of `DESeq2.Rmd`); tximport's `R/helper.R` on GitHub (devel
  branch, not a tagged release) and its 1.42.0 vignette, read through a
  page reader on 2026-12-17.
- **Not read or not checked:** DESeq2 1.54.1's own text; how Illumina's
  demultiplexing names project folders (its pages didn't say; the
  sub-folder guess doesn't depend on it); the size of the difference
  between a cut table and a per-experiment adding up on real data (not
  measured: no test was asked for); nothing was counted, and no real
  reads, R or agents were used for the drawings.

## 13. Built (2026-12-17)

Phases 1 and 2 were built on 2026-12-17, as section 9 says, in the commits
after the answers. Phase 3 (Into the Plan…, the "how alike" figure) is
left for later.

**Phase 1.** Your reads' Experiment column, with its guess (the
sub-folders, a sample sheet's column, or the names) and its menu; the
run counted once; each experiment added up from its own samples' Salmon
results into `results/experiments/<experiment>/` (`gene_counts.tsv`, the
list of `quant.sf` files it used, `add-up-counts.sh`, and a stamp of those
files' sizes and times, so counting again adds up again only the
experiments whose samples changed); the quick check's library type
within each experiment; Read quality grouped by experiment.

**Phase 2.** The run's Experiments step: its two lines (each sample most
like its own experiment's; every counted sample in one), a row per
experiment with Open, Make Again or Make Analysis, an "In no experiment"
row, Rename… and Move to… in each experiment's menu, and Make the N
Analyses. Each made analysis holds only its samples: its FASTQ links point
at the original files, it has its own copies of its samples' Salmon
results and fastp reports, its own table and `add-up-counts.sh`, its
`count-reads.sh`, and a Read quality of its own samples with MultiQC's page
of the whole run. "Counted in Run …", with Open the Run while the run is
where it was, heads Your reads, Count the reads, Read quality and Your
samples; counting is refused there ("These samples were counted in Run …;
this analysis keeps the counts it was made with. Count again there.").
Recent says "From Run …" for a made analysis and "Counts ready · 2
experiments" for the run, its menu has Open the Run, and the run's delete
question says "The 2 experiments' analyses keep their counts.". The
Methods say where the samples were counted and that the gene counts were
added up from the experiment's samples only, and name `count-reads.sh` and
`add-up-counts.sh`. Counting again (Continue Counting, Use These Counts)
adds up each experiment again and brings its analysis up to date, its
steps after Read quality out of date and the change in its History.

**The full pipeline's counts.** A run whose counts in use are the full
pipeline's makes its experiments' analyses from them, as from the quick
count's. Each made analysis copies, for each of its samples, the
pipeline's Salmon folder (`star_salmon/<sample>/`) and the small files its
Read quality reads (STAR's log, Picard's, RSeQC's and Qualimap's
measurements, Trim Galore's report), MultiQC's page of the run and
`pipeline_info`; the alignments (BAM) and coverage tracks (bigWig) stay in
the run, as nothing after Count the reads reads them. Its table is
`results/pipeline/gene_counts.tsv`, added up from its own samples, so its
later steps, Methods ("Reads were processed with nf-core/rnaseq …", then
where it was counted and "The adding up is in add-up-counts.sh.") and Read
quality (measured on its own copies) are those of an analysis that ran the
pipeline. Its Count the reads table says Aligned (STAR's share aligned to
one place) where the quick count's says Counted, and Read quality shows
only the way it was made from. Use These Counts in the run, either way,
switches every made analysis with it: its table and Read quality become
the other way's, its later steps go out of date, and History says "Counts:
the quick count's counts → the full pipeline's counts, as Run … uses
now". The pipeline continued in the run brings them up to date as
counting again does.

**Found while checking on real data and fixed:** a made analysis's step
list said "Counted 4 of 4 samples in 0.0s" (it now says "Counted in Run
2026-12-17: …"), and an analysis open in another tab didn't show a Move
to… or Rename… made in the run until it was opened again (it now reads
its record again, unless it is running a step).

**Checked with real data (human only),** on the lab server, with a test
daemon whose home was a temporary folder on the data disk:
- One run of two human studies in two sub-folders of one folder: GEO's
  GSE52778 (airway: 4 samples, paired-end, the first million read pairs of
  each) and GSE147507's series 1 (NHBE: 6 samples, single-end, a million
  reads each). The guess came from the sub-folders; the quick check passed
  with the two layouts side by side; the 10 samples were counted in 10 min
  3 s with GENCODE 50's smaller index.
- Each experiment's table equals tximport run by hand (lines written apart
  from Sandhill's `quick.R`, the same choices) on that experiment's own
  `quant.sf` files: airway's 82,323 genes × 4 samples and NHBE's × 6,
  identical.
- The airway analysis made from the run against airway counted as an
  analysis of its own (Salmon run again): Salmon mapped the same reads both
  times (929,958 and 930,340 for two samples) but shared them among
  transcripts a little differently, so 4,032 of 82,323 genes differ, by at
  most 99 reads. The Guide's Find changed genes in each (untreated against
  dex): 99 and 98 genes, 98 of them the same; the other gene's FDR is
  0.0498 against 0.066; the log2 fold changes correlate at 0.99944 over
  23,805 genes.
- What a shared table would have given: the run's table of all ten
  samples cut to airway's four differs from the made table in 15,354
  genes, by up to 4,218 reads, though both come from the same Salmon
  results; with DESeq2 (`~ cell + dex`), 36 genes change sides of padj <
  0.05, against 5 between the two Salmon runs.
- Standing alone: with the run's folder moved away, the airway analysis
  dropped Open the Run and its Find changed genes, run again, gave the
  same table byte for byte; its `add-up-counts.sh`, run by hand in a copy
  of its folder, gave its table byte for byte.
- In the test app, through the check aid's commands, which call what the
  buttons and menu items call: Make the 2 Analyses; N61311_dex moved out of
  airway and back (airway's later steps went out of date and its table
  came back identical to tximport's); NHBE renamed "NHBE SARS-CoV-2" (its
  analysis's record followed).
- After the full pipeline's route was added, airway's analysis was set
  aside and made again from the same run with the new build (Make
  Again's call, sent to the daemon directly; 3 seconds): its tables,
  Salmon copies, scripts, sample sheet, MultiQC copy and Read quality
  were the same as the first one's, byte for byte.
- The full pipeline's route in a daemon test: a run of three experiments
  with nf-core/rnaseq's files for each sample (and a BAM, its index and a
  bigWig that must stay behind) and real R with tximport: the made
  analysis's table equals tximport on its samples' pipeline results, its
  Read quality's numbers come from its own copies, its Methods and
  Count the reads say the pipeline's words, its script makes the same
  table with the run moved away, and Use These Counts switches the made
  analyses to the pipeline's counts and back.

**Not checked:** a made analysis's Report (not rendered); the run deleted,
only in the daemon tests; Make the Analyses and Make Again pressed in the
app (the check aid's command calls what Make the Analyses calls; Make
Again's call was sent to the daemon directly; the screen tests only check
that the buttons are there); Rename… and Move to… through their menu (a
native menu: the check aid's commands did what its items do); Recent's
Open the Run pressed; the full pipeline's route on a real nf-core/rnaseq
run (the run here was counted by the quick count only; its route was
checked on the pipeline's file layout in the daemon test).

## 14. Phase 3 drawings and answers (2026-12-21)

Juanjose approved A for every question, Q1551–Q1555, on 2026-12-21. The
[questions and drawings](ui/experiment-groups/phase-3/questions.html)
cover the last step of a run with several experiments, as approved in
Q1448–Q1455. The run's existing Experiments step is where each experiment
can go into a plan or become its own new analysis.

### Into the Plan…

The row offers **Into the Plan…** once its experiment's counts are
ready. Review names the run, experiment, destination and sample IDs.
The destination is an existing Bulk RNA-seq analysis made from
Experiment design. Continue on… follows the existing planning flow
when the devices differ (Q1555 A). The destination is checked again when
the person confirms, in case its samples or progress changed while the
review was open. A plan without sample IDs points back to its sample
sheet so the review has names to check.

On confirmation, the original plan keeps its Experiment design and
sample groups, including any planned pairs and batches. It receives
the experiment's own table and its own copies of the counted results
needed by the Guide, following phase 2's rules for the quick count and
the full pipeline. The Guide opens the original analysis on Your
samples, with the source run in the reads steps and in History and
Methods. The run's experiment row opens that same analysis. Make the
Analyses skips an experiment already handed over. A change to the run
that alters sample membership calls for another sample review before
the plan can receive a changed table. Counts from separate runs are
never combined by this action.

### What Juanjose chose

| Question | A (approved) | Other choices considered |
|---|---|---|
| Q1551. Where to see how alike the samples are | In the run's existing Experiments step, folded below the table. The check and the place to fix a sample's assignment are together. | B. Put the figure in the run's Read quality. C. Keep the existing check and omit the figure. |
| Q1552. How to find the plan | Let the person pick. Put a same-name candidate first so differently named plans can still be found. Review the samples before using the counts. | B. Offer the unique same-name candidate for confirmation. With no unique match, the person can rename or make a separate analysis. |
| Q1553. What to do when sample IDs differ | List missing and unexpected IDs and wait for exact agreement. This keeps counts attached to the intended groups and pairs. | B. Let the person match renamed samples one to one and record the original IDs in History. Missing or extra samples still stop the transfer. |
| Q1554. What to do when the plan has progressed | Use plans waiting for reads, including ones that have finished Experiment design or exported its sheet. Once there are counts, the existing results are kept and the new table can go to a separate analysis. | B. For an idle plan, explicitly back up the current analysis beside it, replace the count table and mark affected later steps out of date. Go back to Your samples for review. |
| Q1555. What if the plan and the run are on different devices | Offer Continue on…, as Your reads already does. With confirmation, the waiting plan continues on the counting device and the plan on the first device links to it. | B. Offer Into the Plan… only within one device, with Make Analysis or the existing Your reads flow available. |

The similarity drawing uses the same comparison as the built check:
counts per million, genes with an average of at least one count per
million across the run, then Pearson correlation on log₂(CPM + 1).
The row and column blocks use the experiment order. Colour and numbers
both show the same values. The figure helps review assignments, whose
changes still use Move to….

### Drawings and data

Light and Dark were photographed from the 1650 × 962-point test window
on the main display, then cropped to the parts each choice changes.
The new panels used temporary drawing code. The test app used an
isolated app home and daemon and started no agent or R session.
The unpublished page passed `ghostex visual check` at all six sizes in
both appearances. Its 24 JPEGs are each under 150 KB.

The ten human samples are the same ones used in section 13. GEO's
NCBI-generated human gene counts were joined by Gene ID into one
ten-sample table for the drawings. The two inputs are
[GSE52778](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE52778)
(airway, GSM1275862, GSM1275863, GSM1275866, GSM1275867) and
[GSE147507](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE147507)
(Series 1 NHBE, GSM4432378–GSM4432383). There were 39,376 common human
gene IDs, 15,306 kept for correlation. All ten samples were closer to
their own experiment by the check's median comparison. The phase 2
temporary count folder was unavailable. The drawings use the public
counts and a staged Guide state, with sample mismatch and prior work
shown as examples. The FASTQ files were not counted again for this
design review.

### Built and checked (2026-12-21)

The run’s Sample similarity panel starts folded. Opening it computes
the correlations from the count table in use. Larger figures show
groups of rows and columns at a time and identify each sample by its
number and name. The test window showed the combined airway and NHBE
GEO gene counts as a 10 × 10 figure in Light and Dark.

The handoff used the [published human airway Salmon
outputs](https://github.com/mikelove/airway2) and their [GENCODE 29
annotation](https://www.gencodegenes.org/human/release_29.html). The
temporary phase 2 results were gone. Two sets of four airway samples
formed the handoff run. One set was the same four airway samples as in
phase 2. Sandhill added them up from their Salmon outputs in an isolated
test and Into the Plan… opened the existing analysis on Your samples.
The plan's sheet, including its groups, people and batches, stayed in
place. All 58,294 gene rows for the four samples matched a separate
tximport run on those samples byte for byte. The Guide's Find changed
genes code ran separately on both copies with the same paired design
(DESeq2, `~person + group`). Both normalised and differential tables
matched byte for byte, with 564 changed genes.

The daemon refused mismatched sample IDs, a changed sheet after review,
and a plan with counts. Failure while installing files leaves the
plan's existing files in place. Two isolated daemons exercised Continue
on…, its link to the copied plan, and a repeated request. Make the
Analyses skipped both plans. An adopted plan keeps its received counts
if the counting run is edited or counted again.

The screen test used the quick-count layout with published Salmon
outputs. The two-device check used two daemon connections. A new full
nf-core run and a fresh FASTQ count were outside this check. See the
[finished screens](ui/experiment-groups/phase-3/built/index.html).
