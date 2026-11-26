# A guided single-cell analysis in Python

Proposed for Juanjose, 2026-11-26. Status: a plan to read and answer; nothing
is built. Juanjose asked: "In 'Start an Analysis' in Welcome, is single cell
in Python available now?" It is not: the guided single-cell analysis runs
in R only. This plan is for a Python one, offered beside it.

How this was checked: the code and decisions named below were read, and
package facts were read from the packages' own pages on 2026-11-26 (PyPI,
their documentation, conda's listings). Nothing was installed or run, so
what the Python packages give on real data is still to be proved in the
phases. Where a fact could not be confirmed, the plan says so.

## 1. Why, for whom, and what "available" means

- **For whom:** people who do their single-cell work in Python, as Juanjose
  does (his kernel is "Python 3.12 (omicverse)"). Today they must run the
  guided analysis in R and then start again in Python to go further:
  the R steps save Seurat objects (`.rds`), which Python cannot open.
- **What "available" should mean:** Start an Analysis offers the same
  analysis in Python: the same eight steps (Your samples, Quality check,
  Clusters, Marker genes, Name the clusters, Compare conditions,
  Pathways, Report), the same honesty rules (marker genes are
  exploratory, never evidence of a condition's effect; names are the
  user's; conditions are compared between samples, never between cells),
  the same inputs (one Cell Ranger output per sample, or a GEO study),
  the same tables. It saves `.h5ad` files, which every Python
  single-cell tool reads, and a report whose code is Python.
- **What it does not mean:** the same numbers as R. The two use different
  programs for doublets, clusters and the UMAP, so cell counts, cluster
  numbers and pictures differ a little (section 5).

Recommended: mirror R's eight steps exactly. Python's tools differ inside
the steps, not in what the steps are for, and a user who knows one Guide
then knows the other.

## 2. What exists today

- **R:** the steps are settled in `docs/decisions/window.md` and built
  with scop (`docs/design/scop-plan.md`,
  `docs/design/pseudobulk-plan.md`). Each step is a request (`ScRead`,
  `ScQuality`, `ScCluster`, `ScMarkers`, `ScNames`, `ScCompare`,
  `ScPathways`) answered by an R function of the same name in
  `crates/daemon/assets/quick/quick.R`. Between steps:
  `results/sc_filtered.rds`, `sc_clustered.rds`, `sc_named.rds`,
  `sc_compared.rds`, and tables under `results/pseudobulk/`,
  `results/pathways/` and `results/genesets/`.
- **Python packages:** the kit "Single-cell in Python"
  (`crates/proto/src/install.rs`) installs scanpy, anndata, igraph,
  leidenalg, harmonypy, seaborn and scikit-learn from conda-forge, no
  versions fixed, into Sandhill's own Python 3.12. With the core it was
  measured at 201 packages and a 211 MB download (2026-11-20). The
  "Pathways and gene sets" kit adds gseapy and decoupler.
- **Every layer of the guided analysis assumes R.** There is no Python
  twin of `quick.R`. The app starts only an R kernel for the Guide
  (`quick_kernel`, `app/src/quick/mod.rs`); the daemon refuses a session
  that is not R (`crates/daemon/src/server/quick_calls.rs`); the file
  checks accept only `.rds` (`crates/daemon/src/quick/run.rs`); the
  report is R code rendered through R
  (`crates/daemon/src/quick/guided.rs`); and R and Python looks at
  Python only for a kernel, never for packages
  (`crates/daemon/src/quick/python.rs`). Already neutral: the request and
  its answer (JSON both ways), the analysis's record, the out-of-date
  rules, the AI name suggestions.
- **One thing to copy:** the agents' checker already sends a JSON request
  through one fixed Python file in the user's kernel and reads one marked
  line back (`crates/daemon/src/bio/checks.rs`). The Python steps would
  run the same way.
- **The agents' guide** `scrna-scanpy` ("Python scRNA-seq with omicverse
  first", `crates/daemon/assets/bio/scrna-scanpy/`) tells an AI agent how
  to do the first five steps by hand in a notebook, with OmicVerse 2.3.2
  first and scanpy where needed. It is marked "awaiting human domain
  review" and stops before comparing conditions.

## 3. Which package does the work

- **A. scanpy, with four small packages** for what scanpy lacks
  (PyDESeq2, harmonypy, scanpro, gseapy).
- **B. OmicVerse on top**, as scop is on top of Seurat in R: its function
  wherever it has one.
- **C. The "best" package per step.** In practice this is A with heavier
  parts (scvi-tools, pertpy), so it is covered in A's column.

| Part | A: scanpy and companions | B: OmicVerse |
|---|---|---|
| R's outlier rule (2.5 below, 5 above, on log10; 20% mitochondrial) | Not there. Sandhill writes it in about ten visible lines. | Not there either: `ov.pp.qc(mode='mads')` uses 5 both ways on the plain values and 15% by default. The same ten lines. |
| Doublets | Scrublet, kept up inside scanpy. | A Python rewrite of scDblFinder (`pyscdblfinder` 0.3.2, by OmicVerse's author), else Scrublet. |
| Normalising, variable genes, PCA, neighbours, Leiden, UMAP | scanpy's own; normalising and variable genes are Seurat's maths. | Wrappers of the same, with defaults of their own. |
| Sample correction | Harmony through harmonypy (2.1.0, needs only numpy). scVI would need PyTorch. | Its own copy of Harmony and of scVI. |
| Marker genes | Wilcoxon, either correction; no 25% and fold-change filter. | Its own helpers; not R's rules. |
| Naming | Nothing needed: the names are the user's. | AI and database namers, not used here, as scop's are not. |
| Compare conditions | `scanpy.get.aggregate` adds up; PyDESeq2 tests. | `pyDEG` calls PyDESeq2 too; its edgeR and limma are new rewrites by the same author. |
| Shares of cell types | scanpro, a Python propeller. | `single.DCT`; what runs underneath was not checked. |
| Pathways | gseapy, from gene set files on disk. | Enrichr-style libraries; what runs underneath was not confirmed. |
| Who keeps it | scverse, a community; the most used Python single-cell package. | One main author and his group. |
| How often it changes | Five releases July to November 2026; 1.13.0 (2026-11-13) needs Python 3.13 and announces new defaults in 2.0. PyDESeq2 had two releases this month. | About 27 releases in 12 months; 2.4.0 to 2.4.3 in five days this month. The agents' guide, written 2026-11-10 for 2.3.2, is four releases behind. |
| Fixing versions | conda has them (scanpy 1.13.0, PyDESeq2 0.5.4, scanpro 0.5.0). harmonypy's conda page could not be opened; the kit's dry run found it. | conda-forge has 2.2.3 (June); newer only through pip, which Sandhill's own Python does not use for kits. |
| Size | The kit as now, plus five small packages (section 7). | Its page lists many more (plotly, dask, transformers, openai among them) and its guide says to install PyTorch first. Not measured. |
| Apple silicon, Linux servers, GPU | Builds for both; no GPU needed. | Its guide has special steps for Apple silicon, not tried; no GPU needed for these steps. |
| Licence | BSD or MIT; igraph, leidenalg and harmonypy GPL. | GPL-3. |

All fit Sandhill's GPL-3-or-later licence, and Sandhill ships none of
them: the user installs them.

**Recommended: A.**

1. For the two steps that carry conclusions (Compare conditions and
   Pathways), B runs the same packages underneath: a layer more, no
   method more.
2. Sandhill's settled defaults are not OmicVerse's, so B means overriding
   its defaults at every call, as with scop's 3000 counts and 1000 genes.
3. A guided analysis often runs in the user's own Python, where Sandhill
   cannot fix versions. scanpy's calls have been steady for years; a
   layer that releases four times in a week is the likeliest to break.
4. scanpy code is what a reviewer of the report knows.

What A costs:
- It is not what Juanjose types (`ov.pp.qc`, `ov.pl…`). To soften that, the
  `.h5ad` files are laid out as OmicVerse expects (raw counts in
  `layers['counts']`, the UMAP in `obsm['X_umap']`), so `ov` opens them
  and carries on from any step.
- Sandhill owns more Python: the outlier rule, the marker filter, the
  adding-up rules, the checks and the sentences. R's single-cell part is
  about 1,800 lines; expect about the same.
- R's step and Python's are different programs, so results differ more
  than they would between two Seurat runs.

If Juanjose prefers B, the plan keeps its shape: add a pinned OmicVerse to
the kit, installed with pip, and phase 0 grows.

## 4. The steps

The same settings as R (`ScCutoffs`, `ScClusterSettings`,
`ScCompareSettings`, `ScPathwaysSettings`), so every number the user can
change is the same in both languages. Every call passes every setting
and a seed, never a package's default, because scanpy has said its
defaults will change.

| Step | What runs | Differs from R | Saves |
|---|---|---|---|
| Your samples | `scanpy.read_10x_h5` or `read_10x_mtx`; gene rows only; cells, genes, whole-number counts, organism from MT-/mt-. | No. | Nothing, as in R. |
| Quality check | Counts, genes, % mitochondrial, hemoglobin and ribosomal per cell. Doublets in each sample first, at scop's rate (1% per 1000 cells). Then, in each sample: log10 counts and genes 2.5 deviations below or 5 above the median, the genes-for-counts rule, over 20% mitochondrial. | Scrublet, not scDblFinder (question 3). | `results/sc_filtered.h5ad`; the per-sample table. |
| Clusters | Normalise to 10,000 and log; 2,000 variable genes (`seurat_v3`, Seurat's "vst"); scale; PCA; optional Harmony by sample; 30 dimensions; neighbours (k = 20); Leiden at 0.5; UMAP (minimum distance 0.3); clusters from 1. | Leiden where R uses Louvain, and scanpy's neighbour graph, so 0.5 may give another number of clusters. | `results/sc_clustered.h5ad`. |
| Marker genes | Wilcoxon, each cluster against the rest; kept when higher, in 25% of cells, log2 fold change 0.25; Bonferroni. | Sandhill computes the shares and fold change itself, so the columns mean what R's mean. | The marker table (`.csv`), R's columns. |
| Name the clusters | The user's names, "Unknown" allowed, AI suggestions. | No. | `results/sc_named.h5ad`, `sc_cluster_names.csv`. |
| Compare conditions | 4.1. | DESeq2 only. | `results/pseudobulk/`, R's files. |
| Pathways | 4.2. | Other gene sets. | `results/pathways/`, `results/genesets/`. |
| Report | 4.3. | Python code. | `report.qmd`, `report.html`. |

- **What the user can change** is what R offers: Change Cutoffs… (the
  2.5, the 5, the 20, doublets, fewest genes or counts, Remove red blood
  cells, a ribosomal cutoff), the dimensions, the resolution, Correct for
  Sample Differences.
- **What the Guide says:** the same things. Five of its sentences name
  R's packages today ("scop finds cells far from each sample's usual
  counts and genes…", "scop groups cells…", "doublets found with
  scDblFinder", "scop's rules: …", "propeller tests whether each cell
  type's share changed…"); each gets a Python wording that names what
  really ran. The methods line under a result names the Python packages
  and versions. Juanjose reads the new sentences before they ship.
- **Inside each `.h5ad`:** raw counts in `layers['counts']`, log values
  in `X` after Clusters, `obs` columns `sample`, `condition`, `cluster`,
  `cell_type`, and the Quality check's rules. Each step checks that the
  counts it reads are the ones the Quality check saved, as R does.
- **Two traps:** R's "median absolute deviation" is multiplied by
  1.4826 and Python's is not unless asked; the Python rule asks.
  Scrublet sometimes cannot find its cutoff in a small or very clean
  sample; the step then warns "Doublets could not be judged in sample
  X" and removes none there.

### 4.1 Compare conditions

R's rules, written once in Sandhill's Python: cells grouped by their
names; a sample with fewer than 10 cells of a type left out of it; a
type compared only when every condition keeps 2 samples; one sample in a
condition explained, with the shares figure only.

- **Adding up:** `scanpy.get.aggregate` sums the raw counts per sample
  and cell type; Sandhill checks the sums.
- **The test:** PyDESeq2, `~ condition`, the Wald test with its outlier
  and low-count filters on, and no shrinking of fold changes (scop has
  none either). Its authors call it a rewrite from scratch that follows
  DESeq2's defaults, and say values may differ. Phase 4 measures how far,
  by giving R's DESeq2 the very same added-up counts from Kang et al.
  2018.
- **Change…** offers the cutoffs. edgeR and limma are not offered: in
  Python they exist only as recent rewrites I can't vouch for.
- **Shares:** with 2 samples in every condition, scanpro (a Python
  propeller, MIT, on bioconda) tests whether a cell type's share
  changed. It is small and little used; phase 4 checks it against R, and
  if they disagree the shares are shown without a test.

The other way is to hand the added-up counts to R's DESeq2 and
propeller: R's exact numbers, but R and its packages needed in a Python
analysis, and two languages in one report. Not recommended. The counts
are saved as `counts.csv` and `samples.csv` per cell type, as R saves
them, so anyone can run R on them.

### 4.2 Pathways (no PubOmixR, no scop)

- **The tests:** gseapy's `enrich` for over-representation (genes higher
  and lower apart, against the genes tested), or `prerank` for GSEA with
  R's ranking (sign of the fold change times -log10 of the p-value) and
  seed. Both work from gene set files on disk.
- **The gene sets:** downloaded once per analysis, named before the
  download, saved in `results/genesets/` with their date so the report
  runs again offline, as R's are. For human, Enrichr's libraries through
  gseapy (GO Biological Process first; their exact names are checked in
  phase 5).
- **Honest differences:** these are not scop's gene sets, so terms and
  sizes differ from an R run. The methods name the library and its year.
- **Not settled: mouse.** Enrichr's GO libraries use human gene names,
  and a good mouse source was not confirmed (MSigDB's mouse collections
  are the first to check). Until phase 5 settles it, Python's Pathways
  would stop for mouse and say why.

### 4.3 Report

R's sections and headings. The code blocks are Python, each replaying a
step from `.sandhill/quick.py`, as R's replay `.sandhill/quick.R`.
Quarto renders them through the analysis's Python kernel; whether
Sandhill's own Python needs one more package for that (`jupyter`) is
checked in phase 6. Citations come from Sandhill's fixed list, as R's
do, with Python's added (scanpy, anndata, Scrublet, Harmony, Leiden,
PyDESeq2 and DESeq2, propeller and scanpro, gseapy, the gene sets).

## 5. Living beside the R version

- **Choosing:** once, at the start. In Start an Analysis, under
  Single-cell RNA-seq, a row "Work in" offers R and Python; a GEO study
  asks the same on its card. The one that is ready is picked and the
  other says what it lacks; with both ready, the last one used.
- **Which Python:** Sandhill's own in "Everything in one folder".
  Otherwise the Python that has the packages; with several, the row
  lists them by kernel name ("Python 3.12 (omicverse)") to pick from.
- **Per analysis, not per step.** The choice is written into
  `.sandhill/analysis.json` (a new entry beside its kind, so older
  analyses read as R) and shown in the Guide.
- **Switching:** an analysis can't. "Start Again in Python…" (or R)
  makes a new analysis beside it with the same data links, samples and
  conditions, and no results. Nothing is converted.
- **Why not mix:** each step reads the file the step before saved.
  Converting between `.rds` and `.h5ad` needs both languages installed
  (zellkonverter brings a Python of its own; whether anndataR reads
  without one was not clear from its page), and a converted object lacks
  what the next step checks for.
- **What is interchangeable:** the inputs (the same `data/<sample>/`
  layout, so GEO downloads and Add Samples… feed both) and every table
  (`.csv`, the same columns): markers, names, added-up counts, changed
  genes, pathways.
- **Comparable answers:** expected to agree on the biology and differ in
  the numbers. Said honestly in three places: the methods under every
  result and in the report name the packages and versions; and phase 6
  runs both languages on PBMC3k and Kang et al. 2018 and records in this
  plan the cells kept, doublets, clusters, how far the cell groups
  agree, and how well fold changes and top pathways match. The app
  never shows one language as a check on the other.
- **Shared in code:** the steps and their order, the settings, the
  out-of-date rules, the record, the Guide, the tables and Data
  Explorer, the name suggestions, the GEO and Cell Ranger set-up. New:
  `quick.py` with the seven `sc_` functions; starting a Python kernel
  for the Guide and sending it requests; `.h5ad` beside `.rds` in the
  file checks; the report's Python code; a check of Python packages.
  The app also looks for two phrases in R's answers ("Missing R
  packages", "Correct for Sample Differences"); better that the answer
  says these in a field of its own than that Python copies R's words.

## 6. Plots

Python has no PubOmixR. Either scanpy's own look, or a matplotlib style
that matches the R figures.

Recommended: **a matching style, small, built here.** About 40 lines at
the top of `quick.py` and written into the report (the plot style plan's
rule: the style is in the script): the thin black frame, black axis
text, no grid, centred title, legend below; D3's ten and twenty colours
for groups, in R's order; red `#E41A1C`, blue `#1F78B4` and grey for
higher, lower and unchanged; blue through white to red for continuous
values. scanpy draws the UMAP, violins and marker dot plot in those
colours; plain matplotlib draws the volcano, bars, shares and the PCA of
added-up samples.

The R and Python figures will be relatives, not twins: scop's figures
have details that would take real work to copy. A reusable Python
package of the style, and a switch making agents use it for Python
plots, is its own small plan, as `docs/design/plot-style-plan.md`
section 4 already says.

## 7. Getting ready

- **What must be there:** scanpy, anndata, igraph and harmonypy (in the
  kit now), and five to add to "Single-cell in Python": scikit-misc (the
  variable genes method), scikit-image (Scrublet), PyDESeq2 and scanpro
  (bioconda), and gseapy (bioconda; today only in the Pathways kit).
- **How big, how long:** 211 MB today with the core. The additions look
  small but were not measured. Phase 0 measures size and time by a dry
  run, as the kits were, and the review screen shows them.
- **Versions:** in Sandhill's own Python the kit asks for the tested
  series (scanpy 1.12, the newest for Python 3.12; PyDESeq2 0.5).
  Moving to Python 3.13 and scanpy 1.13 is done on purpose, with the
  real-data tests run again, as scop's commit is moved. (scanpy 1.13
  needs Python 3.13; Sandhill's Python and Juanjose's are 3.12.)
- **In the user's own Python** Sandhill fixes nothing. A step reads the
  versions first; one outside the tested series is a warning under the
  result ("Tested with scanpy 1.12; this Python has 1.13"), never a
  stop, and the methods record what really ran.
- **A missing package:** R and Python gains a "Ready for" line about
  single-cell in Python for each Python. The step names what is missing
  and offers Open R and Python, as R's does, where the existing
  ask-first row installs it (what, from where, which tool, which folder,
  the exact command; Cancel or Install). No silent installs.
- **One list.** R's needed packages are written in four places that do
  not quite agree (the R file, the daemon, the kit, the tests). Python's
  are written once, and all four read it.
- **On a server:** the same checks and kit run on the server. Every
  package has an x86-64 Linux build and none needs a GPU.

## 8. What the agents do

- **One file layout.** The guided `.h5ad` files use the names the
  agents' guide uses (`layers['counts']`, the log values, the cluster
  column, `obsm['X_umap']`), so an agent asked to go further starts from
  the Guide's files, not from the raw data. The agents' checker today
  also looks for OmicVerse in the kernel; it must accept scanpy alone.
- **One more paragraph in the guide:** "In a guided analysis, read
  `.sandhill/analysis.json` first: the steps, settings and files are
  there. Do not redo a finished step; explain it or continue from its
  file."
- **The disagreement:** the guide says "OmicVerse first"; the guided
  steps (with A) are scanpy. Recommended: the guide keeps OmicVerse for
  work an agent does by hand, says that guided files are made with
  scanpy and open in OmicVerse, and takes the guided defaults as its own
  (the outlier rule and 20%, 30 dimensions, 0.5, the seeds), so the
  agent and the Guide answer the same question the same way. Its
  OmicVerse version is brought up to date then.
- **Names:** the suggestions work from the marker table, the same in
  both languages, with the same rule (two of the cluster's top markers,
  and a click). OmicVerse's and CellTypist's automatic namers stay out.
- **The helper's words** in a guided analysis mention R ("only write
  your own R code if the user asks"); a Python analysis says Python.
- **Compare conditions and Pathways** are not in the agents' guide. An
  agent asked to compare conditions is pointed to the Guide's step.

## 9. Screens that are new or differ

For the designer, following `docs/design/look-refresh-plan.md`; nothing
is drawn here.

1. **Start an Analysis, "What did you sequence?":** the "Work in"
   row under Single-cell RNA-seq, each language with one line (ready, or
   what is missing), and the list of Pythons when there are several.
2. **The GEO study card:** the same row beside "Analyse as
   single-cell".
3. **"This Mac needs a few things…"** on Start an Analysis: its Python
   wording.
4. **R and Python:** each Python's "Ready for" line and its Add… or
   Install…; the kit's longer package list.
5. **The Guide's top:** which language the analysis runs in; "Start
   Again in Python…" / "Start Again in R…" in the project's menu, asked
   in a card (nothing is removed, so no red button).
6. **The Guide's waiting lines:** "Starting Python…", "Waiting for
   Python...", "Set up Python first.", and Open R and Python when
   packages are missing.
7. **The five explanations that name R's packages:** their Python
   wordings.
8. **Quality check:** the doublets cell of the cutoffs table (it reads
   "scDblFinder" today) and the "could not be judged" warning.
9. **Compare conditions, Change…:** the three method choices become one
   line, "DESeq2".
10. **Pathways:** the row that names the gene set download before it
    happens, and the stop for mouse.
11. **A result's methods line:** the version warning.
12. **Opening a Python analysis with only R ready** (and the reverse):
    the Guide says which language it needs and offers Open R and Python.

Everything else (the steps, their tables, Change Cutoffs…, Name the
clusters, the Report step) is the R screen unchanged. Look refresh rules
that bear on these: the accent only on the one main button; a missing
thing says what is missing, what will appear, and the next step as a
button; rows in a group with one hairline and no fill; a question in a
row has Cancel before the verb.

## 10. Phases

Each ends with something Juanjose opens on real data. Each step gets a
daemon test with a real Python kernel that skips, with a message naming
what is missing, when the kernel or a package is not there, plus app
tests without a window. Temporary folders come from `tests/common`. The
R tests' made-up 10x data is written by an R script, so the Python tests
get the same data from a Python one. PBMC3k and Kang et al. 2018 are the
copies on this Mac that the R tests read. The tests install nothing into
Juanjose's Python. Sizes: small is about a day's work, medium a few days,
large about a week.

| Phase | Built | Juanjose checks | Tests | Size |
|---|---|---|---|---|
| 0. The road | The language choice and its record; a Python kernel for the Guide; requests reaching it; the Python package check; the kit's additions, measured; Your samples. | Start a Python analysis on PBMC3k and see its samples, cells and genes. | A 10x folder and an `.h5` are read; a raw matrix is refused; a missing package is named; an older analysis still opens as R. | Large |
| 1. Quality check | The outlier rule, doublets, hemoglobin and ribosomal, Change Cutoffs…. | PBMC3k beside R's result (R kept 2,419 of 2,700; 101 doublets). | Made-up data with planted bad cells; the rule's cutoffs equal R's on the same counts. | Medium |
| 2. Clusters | Normalising to UMAP, Harmony, the figures in the matching style. | PBMC3k's UMAP; Kang et al. 2018 with and without Correct for Sample Differences. | The same seed gives the same clusters twice; too few cells or dimensions say why. | Medium |
| 3. Markers and names | Marker genes, Name the clusters, AI suggestions. | PBMC3k's clusters show the known markers (MS4A1 in B cells, LYZ in monocytes). | Planted marker genes are found in their cluster only. | Small |
| 4. Compare conditions | Adding up, PyDESeq2, scanpro, figures. | Kang et al. 2018: ISG15 and IFI6 higher in stimulated CD14 monocytes, beside R's table. | The pseudobulk plan's planted-genes test and its 10-cell and 2-sample rules; R's DESeq2 on the same counts when R is there. | Medium |
| 5. Pathways | gseapy, gene sets saved, mouse settled or refused. | Kang et al. 2018: the top GO term for genes higher in stimulated monocytes is a virus or interferon response. | It runs again from the saved gene sets with the network off. | Medium |
| 6. Report and comparison | `report.qmd` in Python, citations, the R-against-Python record, the guide's paragraph. | The rendered report for both datasets; the comparison table in this plan. | The report renders; a report the user changed is never written over. | Medium |
| 7. GEO and finish | GEO single-cell studies in Python; the last screens; the decisions written into `docs/decisions/`. | A GEO study from Welcome to Report in Python. | The GEO single-cell test with Python chosen. | Small |

The designer draws screens 1 to 6 before phase 0 is built, the rest
before their phase. Phase 0 is the large one because every layer assumes
R today; the phases after it are mostly Python. Nothing is pushed
without Juanjose's word.

## 11. Risks, and what is left out

- **scanpy moves.** 1.13 needs a newer Python and 2.0 will change
  defaults. Sandhill passes every setting, tests a named series, and
  warns outside it.
- **PyDESeq2 is not DESeq2, and scanpro is not propeller.** If phase 4
  finds either not close enough to R, that part is held back and the
  choice returns to Juanjose.
- **Gene sets come from a website** that can change or be unreachable;
  saving them in the project limits the harm. Mouse is open.
- **Whose Python.** In "Use what's on this computer" the steps run with
  whatever versions the user has; the version warning is the only guard.
- **Two versions to keep in step.** Every later change to the
  single-cell steps is made twice. Shared settings, and tests on the
  same datasets, are the guard.
- **Memory and disk.** An `.h5ad` per step repeats the data, as the
  `.rds` files do. Not measured for large studies.

Left out: trajectories and RNA velocity; CITE-seq, multiome and other
multi-modal data; spatial data; scVI and other deep-learning correction;
automatic cell type naming; GPU speed-ups; paired or multi-factor
designs (R's has none either); converting between `.rds` and `.h5ad`;
and whole-study `.h5ad` files from GEO as an input (a natural next step
for Python, worth its own plan).

## 12. Questions for Juanjose

1. **The package:** scanpy with PyDESeq2, harmonypy, scanpro and gseapy
   (recommended), or OmicVerse wherever it has a function, pinned and
   installed with pip.
2. **The steps:** R's eight, with the same defaults and rules
   (recommended), or a Python-shaped set.
3. **Doublets:** Scrublet, inside scanpy and long used (recommended), or
   the Python rewrite of scDblFinder: closer to R's method, but new,
   kept by one person, and not looked at beyond its package page.
4. **Compare conditions:** PyDESeq2, measured against R before it ships
   (recommended), or R's DESeq2 on the added-up counts, which needs R in
   a Python analysis.
5. **Choosing the language:** once, when the analysis starts, with
   "Start Again in…" to change (recommended), or a project setting that
   can be flipped.
6. **Results across languages:** tables interchangeable, objects not,
   no conversion (recommended), or a converter between `.rds` and
   `.h5ad`.
7. **Plot style:** a matching matplotlib style of about 40 lines built
   here, a reusable package as its own later plan (recommended), or
   scanpy's default look.
8. **The agents' guide:** stays "OmicVerse first" for hand work, takes
   the guided defaults and learns to read a guided analysis
   (recommended), or becomes scanpy first to match the Guide.
9. **Where to start:** phases 0 and 1 on PBMC3k, the designer drawing
   the language choice meanwhile (recommended), or all drawings first.
