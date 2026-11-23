# Guided analyses in the main window

Juanjose, 2026-11-21. Status: approved by Juanjose (2026-11-21), with his choices:
count tables first, Seurat for single-cell, the report's code folded, and
the Guide in the Variables, Help, Packages and Kernels group. Mockup:
`docs/design/ui/guided-layout.html` (light and dark images beside it).
Phase 1 built on 2026-11-21: Explore a Table opens in the main window's
guided layout, and the Explore window and its layout model are gone.
Phase 2 built on 2026-11-21: Start an Analysis for bulk RNA-seq from a
count table, Find Enriched Pathways in Explore a Table, and the report.
"Your samples" became the Guide's first step instead of a set-up step in
Welcome (3.2 says why); Juanjose still reads the step texts before it ships.
Juanjose was happy with the bulk analysis on 2026-11-21 and started phase 3
the same day: Cell Ranger output before FASTQ (9 asked which comes
first), single-cell plots in the same look as bulk (PubOmixR's style,
ggsci D3 colours for clusters and samples), and the colleague trial
goes ahead alongside it.
Phase 3 built on 2026-11-22: Start an Analysis for single-cell RNA-seq
from Cell Ranger output, the six steps of section 4, and AI suggestions
of cluster names that take a click. Each step saves a Seurat object in
`results/` (`sc_filtered.rds`, `sc_clustered.rds`, `sc_named.rds`) that
the next step reads, so renaming clusters doesn't redo clustering.
On 2026-11-22 the Guide moved to the first tab of the editor, the left
column keeping Variables and the columns back at 1 : 2 : 1
(`docs/design/guide-in-editor-plan.md`); section 1 below is how it was.

## Why

Explore a Table was made for one person: the colleague who receives a
table from a bioinformatician (`docs/design/quick-tools-plan.md`). They know
what the table is because they were told. A beginner arrives with an
experiment, not a table. The hard questions come first: which files
matter, what the groups and replicates are, which steps come in which
order, and what a good result looks like. Most mistakes that spoil an
analysis happen there: no replicates, batch the same as group, normalized
values given to DESeq2, the wrong organism.

Decided by Juanjose (2026-11-21):
- Start from the experiment: a guided analysis asks what was sequenced and
  what files there are, shows every step before it runs, explains each
  step on the user's own data, and leaves a document the user owns.
- No separate window. A guided analysis is an ordinary project in the main
  window, opened in a guided layout: the expert panes are collapsed to
  their title rows, one click from open, so people between beginner and
  expert can use the Console on the same data.
- The Guide is a tab in the Variables, Help, Packages and Kernels group,
  first in its row.
- Explore a Table moves into the main window too.
- Bulk RNA-seq from a count table first; single-cell with Seurat next;
  the report's code is folded away.
- The steps are Sandhill's own tested R templates. The AI explains and
  answers questions; it never runs a step on its own. Everything works
  without an AI account.

## Words

- **Guided project:** a project with `.sandhill/analysis.json` (made by
  Start an Analysis) or `.sandhill/quick.json` (an Explore a Table
  session).
- **The Guide:** the tab that shows a guided project's steps, or an
  explored table's What we know card.
- **Guided layout** and **full layout:** two arrangements of the same main
  window (section 1). Nothing is called a beginner or expert mode.

## 1. The Guide and the guided layout (phase 1)

**The Guide tab** is the first tab of the left top group (Guide, Variables,
Help, Packages, Kernels), only in guided projects. Ordinary projects have
no Guide tab and look exactly as today, in either layout.

**The guided layout:**
- Left top: the Guide, open. Left bottom: Plots, open (Files, Git and the
  Viewer are tabs beside it).
- Middle: the editor area with the Data Explorer showing the step's
  table. The Console, Terminal and Jobs are collapsed to their title row
  (the existing collapse to a title row); a click opens them.
- Right: the AI pane, shown when Claude Code or Codex is signed in, else
  hidden, the middle taking its room.
- Columns 1.2 : 1.8 : 1, a little wider on the left than the usual 1:2:1,
  so the five tabs and the plot fit on a 14-inch MacBook (found in the
  mockup: at 1:2:1 the tabs push the pane's buttons off).

**Switching:** a View menu item switches the project between Guided Layout
and Full Layout. Switching opens or collapses panes; it never changes the
column widths, which stay as the user dragged them. In the full layout a
guided project keeps its Guide tab, so someone who opens the Console and
keeps following the steps never loses their place.

**Close Guide and Show Guide** (the project's menu in its title-bar
capsule) remove or bring back the Guide tab for that project. Closing it
deletes nothing: the steps, results and report stay in the folder.

**Remembered per project:** which layout, which panes are open, and the
column widths are this Mac's app settings, keyed by device and folder,
like project icons; never written into the folder. A pane someone opens
stays open the next time.

**The Guide's own rules:** finished steps take one line each (number,
name, a short result or warning); only the current step is open. A step
that has a warning shows the amber triangle with its reason on that line.

## 2. Explore a Table moves into the main window (phase 1)

- Dropping or choosing a table makes the session as today, in the
  daemon's `explore/<id>` folder with `.sandhill/quick.json`, and opens it
  as a project capsule in the main window, in the guided layout. Each
  table opens as a Data Explorer tab (an Excel workbook, one per sheet).
- The Guide shows the What we know card, then Make Plots, Find Changed
  Genes and (with phase 2's pathways template) Find Enriched Pathways,
  exactly as the Explore window's Guide column does now.
- Keep stays: "Keep the plots and steps from <table>?" asks on Save
  Session…, Export…, and on closing the project capsule after making a
  plot, a table or an export, with Keep, Don't Keep and Cancel as now.
  Open as Project goes away: the session already is a project.
- Its R session is the project's R session: the Console shows the one
  visible line each template run writes, as the Explore window's session
  does now.
- The AI is the main window's AI pane. A conversation in an explored
  table still starts with its tables as @ chips.
- Several explored tables are several capsules in the one main window
  (today they can be separate windows side by side; that is given up).
- Retired: the Explore window and its layout model (`app/src/view/quick.rs`
  as a window, `app/src/quick_layout.rs`), its 2:1:1 layout with movable
  panels, and its own AI switch shared by Explore windows. Recent keeps
  listing the tables explored.

## 3. Start an Analysis (phase 2)

### 3.1 Welcome
Welcome's Start group becomes Recent, Start an Analysis, Explore a Table,
R and Python. Start an Analysis asks **"What do you have?"**:
- **Data from my own experiment** goes on to set-up (3.2).
- **A table someone gave me** goes to Explore a Table.
- **A project folder** opens the system's folder window.

Welcome opens on Start an Analysis when nothing is recent (after the
first-run question about R and Python), instead of Explore a Table.

### 3.2 Set-up, three short steps in Welcome
(Changed while building, 2026-11-21: "Your samples" moved from Welcome to
the Guide's first step. Recognising the count table and making groups need
the table loaded in R, which the analysis's own session does once its
folder is open, and the Guide already has the sample factors that Find
Changed Genes uses.)
1. **Kind of experiment.** Bulk RNA-seq: "gene expression across
   samples, starting from a count table". (Single-cell RNA-seq joins in
   phase 3.)
2. **Your files.** Choose the count table, and a sample sheet if there is
   one (CSV, TSV, TXT, Excel, gzipped or not, as Explore opens them).
3. **Name and place.** The analysis name ("Treated vs control") and its
   folder, next to the count table at first; Change… opens the system's
   folder window. A name already taken, or a folder Sandhill can't write
   to, says so.

Create makes the folder:
- `data/`: links to the count table and sample sheet (older analyses
  keep their copies);
- `results/`: what the steps write;
- `report.qmd`: the report (3.5), written when asked for;
- `.sandhill/analysis.json`: the analysis (3.4);
- `.sandhill/quick.json`: the Explore card, so the folder opens in the
  guided layout and its tables load as Explore loads them.

Sandhill trusts that folder alone, as it does a kept Explore session, and
opens it in the main window in the guided layout, at step 1.

The original files stay where they are. If an original goes missing,
the Guide names its last location and offers Locate…, which takes only
the same data, checked against the recorded SHA-256.

### 3.3 The steps of a bulk RNA-seq analysis
Each step has, in the Guide: what it is for in one line; its choices
(sensible defaults already picked); Run; then the result as a sentence
made from the numbers, "What to look at" for its figure, its checks, and
Continue or Change….

1. **Your samples.** One line says what the count table is
   ("counts.csv: 21507 genes, 6 samples."). It stops, with the reason
   and what to do, when the values aren't whole numbers ("These look
   normalized. Finding changed genes needs the raw counts: ask your core
   facility for them."). The sample factors, as Find Changed Genes takes
   them: read from the sample sheet, or made in the Guide. The first
   level of each factor is the reference. Checked at once, in plain
   words:
   - each group has at least two samples, else Continue waits ("Each
     group needs at least 2 samples to find changed genes");
   - a batch that is the same as the groups is a warning ("Every control
     is in batch 1, so batch and group can't be told apart").
   Changing them later makes the steps after it out of date.
2. **Quality check.** Library sizes; PCA of log2 counts per million on the
   500 most variable genes, coloured by group (shaped by batch when
   there is one); sample correlation heatmap. These are the existing Make
   Plots templates. Checks, each a warning, never a stop:
   - a library smaller than a third of the median library;
   - a sample more like another group than its own: its mean
     correlation, on those 500 genes, is higher with another group's
     samples than with its own group's.

   Leave Out a Sample… asks which and why; the reason goes in the
   report, and the steps after it run again without that sample.
3. **Find changed genes.** Find Changed Genes with its defaults: DESeq2;
   for one factor with two levels, "Compare two groups"; with more
   levels, "Each group against the reference"; for two factors, the
   recommended start in its table. Before it runs, the step says what it
   compares ("Compares metastasis vs control and GBM vs control.").
   Change… opens the full Find Changed Genes choices (method, ready-made
   designs, own formula, batch). It makes a results table per comparison
   and the normalized values, then a volcano plot for each comparison.
   Checks: raw counts; at least two samples per group; batch not the
   same as group.
4. **Pathways.** Gene Ontology over-representation with clusterProfiler's
   `enrichGO`, as designed in Explore's phase 4 and built here, for every
   comparison of step 3: up and down genes tested separately, all three
   ontologies, the background being every gene tested in step 3, offline
   from org.Hs.eg.db or org.Mm.eg.db. It makes the enrichment tables and
   a dot plot for each direction of each comparison. For an organism
   other than human or mouse, the step says so and the analysis goes on
   to the report without it. The same template gives Explore a Table its
   Find Enriched Pathways.
   In the report, a step of two or more comparisons gives each its own
   heading, with its figures under it (Juanjose, 2026-11-21).
5. **Report.** Writes `report.qmd` (3.5) and, with Render Report, makes
   `report.html` with Quarto. Without Quarto, the step offers it through
   R and Python's usual ask-before-installing row (conda-forge's quarto).

Packages a step needs and the user lacks show in that step as the
existing missing-packages row, asked before anything installs.

### 3.4 How the steps run
- Steps run Sandhill's R templates (`crates/daemon/assets/quick/quick.R`,
  extended) in the project's R session, through `quick/run.rs`, with
  settings passed as JSON, never as code. Each run shows one line in the
  Console.
- **The Console can't break a step.** Each step reads what the steps
  before it saved: the files in `data/` and `results/`, named in
  `analysis.json`, never objects in memory. After a run, its results are
  also left in the session under plain names (`counts`, `samples`, `dds`,
  `res`, `go_up`, `go_down`) for the user to explore; changing them
  changes nothing in the analysis. Each step's sentence names the files
  it used.
- `analysis.json` records:
  - the kind and the inputs (paths and SHA-256);
  - the factors;
  - for each step: its status (not run, done, warning, out of date), its
    settings, its outputs (paths and SHA-256), its checks (pass,
    warning or fail, each with its reason), and the package versions the
    session reported.
- Changing a step's settings marks the steps after it out of date;
  Continue runs them again in order. A run cut short leaves the step as
  it was before.

### 3.5 The report
- `report.qmd`: one section per finished step, each with the plain
  explanation, the figure, the first rows of its table, and the code
  that ran (the same code `steps.R` records). Its header sets
  `code-fold: true`, so the code is folded away and opens with a click.
- It ends with a methods paragraph (method, design, cutoffs, samples left
  out and why, package versions) and the citations of the packages used.
- Sandhill writes `report.qmd` from `analysis.json`. It never overwrites
  a report the user has changed: `analysis.json` keeps the SHA-256 of the
  last report written, and when the file differs, the new report goes to
  `report-2.qmd` (then `-3`), and the step says so.

### 3.6 The AI in a guided analysis
The AI pane works as in any project. A conversation in a guided project
starts with the analysis's tables as @ chips and Sandhill's guide for
explaining results in plain words: say what the data can't show, never
name a direction or a cutoff the analysis doesn't record. It can explain
any figure or number, and suggest a change, which only takes effect when
the user clicks it in the Guide.

## 4. Single-cell RNA-seq with Seurat (phase 3)

Start an Analysis gains Single-cell RNA-seq: "cells and their genes,
starting from Cell Ranger output".
- **Your files:** one or more Cell Ranger outputs: an `outs` folder, a
  `filtered_feature_bc_matrix` folder or its `.h5` file (read with
  hdf5r). Each becomes a sample; the sample sheet names its condition.
  Recognition says cells and genes per sample, and the organism from the
  gene names (`MT-` human, `mt-` mouse).
- **Steps:**
  1. **Your samples.**
  2. **Quality check:** genes per cell, counts per cell and percent
     mitochondrial, as violin plots per sample. The cutoffs suggested
     are worked out from the data (three median absolute deviations from
     the median), never fixed percentages, shown on the plots and
     changeable. It reports cells kept and removed per sample, and why.
  3. **Clusters:** `NormalizeData`, `FindVariableFeatures`,
     `ScaleData`, `RunPCA` with an elbow plot and a sentence on the
     dimensions used (30 at first), `FindNeighbors`, `FindClusters`
     (resolution 0.5 at first, with what raising or lowering it does),
     `RunUMAP`. With several samples, a UMAP coloured by sample and a
     check: a cluster made almost only of one sample is a warning, with
     Correct for Sample Differences (`IntegrateLayers` with Harmony) as
     the choice it offers.
  4. **Marker genes:** `FindAllMarkers` (positive markers, at least 25%
     of cells, log2 fold change at least 0.25), a top-markers table and
     a dot plot. The sentence says these are for describing clusters,
     not evidence of a difference between conditions.
  5. **Name the clusters:** a table, one row per cluster, with its top
     markers. Names are typed by the user. The AI may suggest a name with
     the markers behind it; a suggestion takes a click. "Unknown" is
     always allowed.
  6. **Report,** as in 3.5.
- Packages: Seurat (and hdf5r for `.h5`, harmony for the correction),
  from the Single-cell in R kit or asked for in the step.
- Every check from the analysis checks plan's quality and result
  checkpoints that applies to these steps runs here
  (`docs/design/bioinformatics-assistance-plan.md`, section 5).

## 5. How it is built

- App:
  - `app/src/workbench.rs`: `TopTab::Guide`, shown only in guided
    projects.
  - `app/src/shell/guided_layout.rs` (new): the two layouts and
    switching, following `focus_mode.rs`.
  - `app/src/prefs.rs`: the layout remembered per project.
  - `app/src/panes/guide.rs` (new): the Guide. The card and the Make
    Plots and Find Changed Genes controls move here from
    `app/src/view/quick.rs` and `app/src/view/quick/differential.rs`;
    `app/src/quick.rs` keeps the session logic and runs inside the
    project's `Workbench`.
  - `app/src/view/quick.rs` (the window) and `app/src/quick_layout.rs`
    are removed.
  - `app/src/welcome/start_screen/start_analysis.rs` (new): "What do you
    have?" and set-up.
- Daemon:
  - `crates/daemon/src/analysis/` (new): `analysis.json`, the steps, their
    checks and the report writer.
  - `crates/daemon/assets/quick/quick.R`: the quality checks, `enrichGO`
    and, in phase 3, the Seurat steps.
  - `crates/daemon/assets/analysis/`: the report's skeletons.
- `crates/proto/src/lib.rs`: `AnalysisCreate`, `AnalysisState`,
  `AnalysisRun`, `AnalysisReport`.
- This touches more than eight files and adds a module to the daemon and
  the app, which is why it is built in phases.

## 6. Phases

Each phase is useful without the next.
1. **The Guide and the guided layout, with Explore a Table moved in.**
   Explore users get the Console and the rest of the IDE when they want
   them.
2. **Start an Analysis for bulk RNA-seq from a count table,** with the
   pathways template (also given to Explore a Table) and the report.
3. **Single-cell RNA-seq with Seurat from Cell Ranger output.**

## 7. Settled rules this changes

Written into the decision files, with the date, once approved.
- `docs/decisions/window.md`:
  - Explore a Table no longer opens its own window; guided projects open
    in the main window's guided layout (Guide tab first in the left top
    group, columns 1.2 : 1.8 : 1, Console, Terminal and Jobs collapsed);
    the Explore window's 2:1:1 layout, movable panels and shared AI
    switch retire.
  - Start group: Recent, Start an Analysis, Explore a Table, R and Python;
    Welcome opens on Start an Analysis when nothing is recent.
- `docs/decisions/agents.md`: conversations in guided projects start with
  the analysis's tables as @ chips, as Explore's do.
- `docs/decisions/devices.md`: a folder made by Start an Analysis is
  trusted when Sandhill makes it, as a kept Explore session is; the
  folder around it is not.

## 8. Not included

- **FASTQ files.** Alignment and counting belong on a server; that is a
  plan of its own (nf-core/rnaseq and nf-core/scrnaseq, run as Jobs).
- **`.h5ad` input for single-cell.** It needs a reliable way to find the
  raw counts (`layers`, `raw` or `X`) and to read them into R; Cell
  Ranger output covers the usual first case.
- **Comparing conditions within single-cell clusters** (pseudobulk). It
  needs at least two samples per condition; it comes after phase 3.
  (Built on 2026-11-22: `pseudobulk-plan.md`.)
- **Pathways for organisms other than human and mouse.** (KEGG, Reactome
  and GSEA came with PubOmixR on 2026-11-21: `pubomixr-plan.md`.)
- **Guided analyses on servers.** Phases 1 to 3 are for This Mac, as
  Explore a Table is.
- **Python (Scanpy) for single-cell.**

## 9. What could make this wrong

- **The main window may still feel busy** to a newcomer: its title bar,
  status bar and menus stay. After phase 1, two or three of Juanjose's
  colleagues who aren't bioinformaticians try it. If they get lost, a
  separate focused window comes back (the Explore window stays in the
  git history).
- **Most beginners might start from FASTQ, not a count table.** Then the
  FASTQ plan comes before phase 3.
- **The explanations must be right.** Juanjose reads every step's
  explanation, "What to look at" and check message before phase 2 and
  phase 3 ship.

## 10. Checks

- Phase 1:
  - every Explore a Table test still passes with the session in the main
    window;
  - app tests without a window: the guided and full layouts, switching
    keeping widths, Close Guide and Show Guide, the layout remembered per
    project, no Guide tab in ordinary projects;
  - the window looks like the mockup in light and dark (Juanjose looks).
- Phase 2:
  - a daemon test with a real R kernel (skipped, with a message, when R or
    a package isn't installed) runs the steps on a small count table it
    makes from real human genes (`crates/daemon/tests/guided.rs`). It
    checks:
    - the files and `analysis.json` statuses;
    - `code-fold: true` in `report.qmd`;
    - that changing `res` in the session doesn't change step 4's input:
      every step loads its input from the files in `data/` and `results/`;
    - that a changed `report.qmd` is never overwritten;
  - the Guide's first step stops on normalized values and a group of one
    sample, and warns of a batch that is the same as the groups (app
    tests in `app/src/quick/guided.rs`);
  - Juanjose's review of the texts.
- Phase 3: the same kind of daemon test on a small Cell Ranger-shaped
  fixture: quality cutoffs from the data, clusters, markers, names, and
  the report.
