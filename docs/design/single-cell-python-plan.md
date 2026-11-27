# A guided single-cell analysis in Python, with OmicVerse

Proposed for Juanjose, 2026-11-26, and revised the same day to his answers
(section 13): OmicVerse does the work, following its own workflow and
defaults. Phases 0 through 2 cover the background program through Clusters.
The screens and later analysis steps are separate phases.

Juanjose asked: "In 'Start an Analysis' in Welcome, is single cell in Python
available now?" It is not. This plan adds one beside the R analysis.

How this was checked: OmicVerse 2.4.3 (released 2026-11-13, the newest)
was read in its source code, its tutorials, its release notes and its
PyPI page on 2026-11-26. Nothing was installed or run, so what it does
on real data is for the phases to prove. "Read in the code" below means
exactly that: read, not seen running.

## 1. Why, and what "available" means

- **For whom:** people who work in Python and use OmicVerse, as Juanjose does
  (his kernel is "Python 3.12 (omicverse)"). Today they must run the
  guided analysis in R, whose Seurat files (`.rds`) Python can't open.
- **Available means:** Start an Analysis offers single-cell RNA-seq in
  Python, run by OmicVerse in OmicVerse's order and with its defaults,
  saving `.h5ad` files and a report in Python.
- **Sandhill's own rules stay, whatever the package:**
  - Marker genes are exploratory, never evidence of a condition's effect.
  - Names are the user's; AI and automatic names are suggestions that
    take a click.
  - Each step reads the files the step before saved, never the session's
    objects.
  - Conditions are compared between samples (pseudobulk), never between
    cells.
  - Nothing installs silently.
- **The two languages filter and cluster differently, on purpose.** The
  same data will keep different cells and give different clusters:

| | R (scop), settled | Python (OmicVerse 2.4.3) |
|---|---|---|
| Cells removed | per sample: 2.5 deviations below or 5 above the median log10 counts and genes | fixed: 500 counts or fewer, 250 genes or fewer |
| Mitochondrial | over 20% | over 20% in OmicVerse's tutorial, 15% as its function's default (question 1) |
| Doublets | scDblFinder, each sample, before other filters | OmicVerse's Python copy of scDblFinder, after the filters |
| Genes kept | all | in at least 3 cells and 0.05% of cells |
| Normalising | 10,000 counts per cell, then log | 500,000 per cell, then log |
| Variable genes | 2,000 (Seurat's vst) | 2,000 (Pearson residuals) |
| Dimensions | 30 | 50 |
| Neighbours | 20 | 15 |
| Clusters | Louvain, resolution 0.5 | Leiden, resolution 1.0 or chosen automatically (question 1) |
| UMAP | minimum distance 0.3 | minimum distance 0.5 |
| Marker genes | Wilcoxon: higher, in 25% of cells, log2 fold change 0.25 | OmicVerse Wilcoxon on all kept genes (question 1) |
| Compare conditions | scop's DESeq2 | OmicVerse's pseudobulk, then PyDESeq2 |
| Shares of cell types | propeller | Figure, plus scCODA with the optional add-on. |
| Pathways | scop's gene sets | Enrichr's 2021 and 2022 libraries |
| Figures | scop's, D3 colours | OmicVerse's own look |

## 2. What exists today

- **R:** settled in `docs/decisions/window.md`, built with scop
  (`docs/design/scop-plan.md`, `docs/design/pseudobulk-plan.md`); each
  step is a request answered by an R function in
  `crates/daemon/assets/quick/quick.R`, saving `results/sc_*.rds`.
- **Every layer assumes R:** the Guide's kernel (`app/src/quick/mod.rs`),
  the daemon's session check (`crates/daemon/src/server/quick_calls.rs`),
  the `.rds` file checks (`crates/daemon/src/quick/run.rs`), the report
  (`crates/daemon/src/quick/guided.rs`). Already neutral: the request and
  answer (JSON), the record, the out-of-date rules, the name suggestions.
  The agents' checker (`crates/daemon/src/bio/checks.rs`) already runs a
  JSON request through one fixed Python file, as the Python steps would.
- **Python today:** the kit "Single-cell in Python" installs scanpy and
  friends from conda-forge, without OmicVerse; R and Python checks Python
  for a kernel only, never for packages.

## 3. OmicVerse 2.4.3, as read

- **What it is:** a GPL-3 Python package by Zehua Zeng's group (Zeng et
  al. 2024, Nature Communications 15, 5983) covering bulk, single-cell, spatial and
  more. 2.4.3 is a 15.6 MB download, says it runs on Python 3.9 to 3.12,
  needs pandas below 3 and anndata below 0.14, and brings transformers,
  openai, plotly and dask among about 40 packages. Since 2.4.3 it no
  longer installs scanpy (its `scanpy` extra does). PyTorch is listed
  only for parts this plan doesn't use; that the steps here run without
  it is expected, and confirmed in phase 0.
- **Its single-cell workflow,** from its tutorials: quality check,
  normalising and variable genes, scaling, PCA, neighbours, UMAP, Leiden
  (with an automatic resolution chooser), cell cycle, markers; then batch
  correction (Harmony first), cell type annotation (SCSA, CellTypist, AI
  annotators, voting), conditions and cell-type shares, and enrichment.
- **Found in the code, and designed for below:** a usage report sent on
  first use (section 7); a default doublet finder in a package OmicVerse
  doesn't install, with a quiet switch to Scrublet when it is missing;
  a tutorial that keeps only the variable genes, losing the full counts
  Compare conditions needs; documents that disagree with the code; a plot
  set-up that silences warnings kernel-wide; and `ov.single.DEG`, which
  tests cells against cells pooled across cell types, exactly what the
  pseudobulk plan forbids. It is not used.

## 4. The steps

The Python Guide has nine steps, one more than R's: OmicVerse splits
preparing the cells from clustering them, and the split lets the user try
another resolution without redoing PCA. Every OmicVerse call is given
every argument, with OmicVerse 2.4.3's defaults written out, so a changed
default in a later release can't change a result unnoticed.

| Step | What runs | Saves | The user can change |
|---|---|---|---|
| Your samples | Each sample's 10x matrix read (OmicVerse's reader or scanpy's, checked in phase 0), samples joined. | Nothing, as in R. | Samples, conditions. |
| Quality check | `ov.pp.qc(mode='seurat', tresh={'mito_perc': 0.2, 'nUMIs': 500, 'detected_genes': 250}, min_genes=200, min_cells=3, doublets=True, doublets_method='scdblfinder', filter_doublets=True, batch_key='sample')`; the recommended 20% mitochondrial cutoff was approved in answer 1. | `results/sc_filtered.h5ad` | The three cutoffs; fixed cutoffs or OmicVerse's deviation rule (`mode='mads'`, 5 deviations both ways, in each sample); doublets on or off. |
| Normalise | `ov.pp.preprocess(mode='shiftlog\|pearson', target_sum=500000, n_HVGs=2000, identify_robust=True)`, `ov.pp.scale(max_value=10)`, `ov.pp.pca(layer='scaled', n_pcs=50)`; optionally `ov.single.batch_correction(methods='harmony', n_pcs=50, batch_key='sample')`. | `results/sc_normalised.h5ad` | Number of variable genes; dimensions; Correct for Sample Differences (off at first). |
| Clusters | `ov.pp.neighbors(n_neighbors=15, n_pcs=50)` on the PCA or Harmony result, `ov.pp.umap(min_dist=0.5)`, `ov.pp.leiden(resolution=…)` or `ov.single.auto_resolution(...)` (which one starts is question 1); `ov.pp.score_genes_cell_cycle` shown on the UMAP. | `results/sc_clustered.h5ad` | Resolution, or choose it automatically. |
| Marker genes | `ov.single.find_markers(groupby='cluster', method='wilcoxon', pts=True)` on the log values of all kept genes. | `results/sc_markers.csv` with the R columns. OmicVerse's dot plot of the top markers. | |
| Name the clusters | The user's names, with separate suggestions from the signed-in AI helper and local OmicVerse SCSA. | `results/sc_named.h5ad`, `results/sc_cluster_names.csv`, and a UMAP coloured by name. | Names. |
| Compare conditions | `ov.single.pseudobulk`, then `ov.bulk.pyDEG(...).deg_analysis(method='DEseq2')` per cell type. The optional add-on runs `ov.single.DCT(method='sccoda')` on the shares. | `results/pseudobulk/`, including `shares.csv` when scCODA runs | Cutoffs and minimum cells per sample. |
| Pathways | `ov.bulk.geneset_enrichment` or `ov.bulk.pyGSEA` per cell type and comparison. | `results/pathways/`, `results/genesets/` | Library, over-representation or GSEA, cutoffs. |
| Report | `report.qmd` in Python. | `report.qmd`, `report.html` | As in R. |

**Quality check.** OmicVerse 2.4.3 keeps cells with more than 500 counts,
more than 250 genes and mitochondrial share below 20% with the approved
fixed cutoffs. A cell right on any of those three cutoffs is removed.
Change Cutoffs… also offers five median absolute deviations either way
in each sample, calculated on the raw counts and gene totals. OmicVerse
uses the chosen minimum if a calculated lower bound is zero or negative.
The mitochondrial cutoff applies in both modes. Before doublet detection,
the final filters require at least 200 genes per cell and expression
in at least three cells per gene. Hemoglobin and ribosomal shares are
measured and shown in percent, as is mitochondrial share, which
OmicVerse stores as a fraction.

With `batch_key='sample'`, OmicVerse 2.4.3 calls pyscdblfinder 0.3.2
separately for each sample after those filters. The pinned two-sample
Guide test observed a separate call with 428 eligible cells in each
sample. All ten planted doublets were removed. The step checks that the
calls and scores belong to those cells, that the method agrees with what
OmicVerse recorded and that both `X` and `layers['counts']` contain the
kept raw counts. A missing doublet package stops the step by name.
A fallback to Scrublet stops the pinned run with the reason and appears
as a warning in a person's own Python when Scrublet returns valid calls
and scores. The per-sample table counts every applicable removal reason.
The outcomes figure counts each cell once, under its first reason for
removal or under Kept.

**Normalise keeps every gene.** OmicVerse uses `shiftlog|pearson`, with a
target of 500,000 counts. In 2.4.3, its robust-gene cutoff is 0.05% of
cells. Its CPU size-factor calculation excludes a gene if it takes more
than 20% of the counts in any cell. Sandhill applies OmicVerse's recorded
size factors and log transform to the full filtered panel. The variable
genes come from the robust panel. The figure measures every gene's mean
and Pearson residual variance and highlights the ones OmicVerse chose.
Scaling (maximum 10) and PCA run on a copy of just the variable genes.
The saved file has all filtered genes, raw counts in `layers['counts']`,
log values in `X`, and the PCA coordinates, loadings and variance.
Compare conditions will read the full raw counts from the saved object.

Correct for Sample Differences is off by default. On, it runs Harmony by
sample on the PCA coordinates in CPU mode. The 2.4.3 wrapper writes both
`X_pca_harmony` and `X_harmony` in place. Sandhill checks the shape and
values of the returned coordinates, keeps both when present, and records
which one supplied Clusters. This release imports PyTorch before it
reaches its NumPy Harmony implementation. Sandhill gives that dispatcher
a CPU-only import inside the call so it reaches the installed NumPy
implementation with the existing pin. There is no new package to install.

**Clusters.** Neighbours use 15 nearby cells and the PCA or Harmony
coordinates from Normalise. UMAP uses a minimum distance of 0.5. By
default, OmicVerse runs Leiden at 14 resolutions from 0.2 to 1.5. It
measures how closely the clusters agree in five subsamples of 80% of the
cells, then subtracts the same measure on shuffled data with three
subsamples. The null shuffles each of the scaled variable genes across
cells and builds its own PCA and neighbour graph in both modes. The chosen
resolution has the highest difference among those with at least three clusters.
“Set It” uses the requested resolution directly. Numbering starts at one.

The cell-cycle map shows OmicVerse's G1, S and G2M calls. When the genes
needed to score the phases are absent, the map says Unscored. All cells
remain. The existing R sample warning rule also applies here. A cluster
with at least 20 cells and at least 90% from one sample sets
`integration_suggested` when there are two or more samples. If Harmony
has already run, the warning gives the count and sample.

**Marker genes.** OmicVerse's Wilcoxon test compares each cluster with all
other cells on the log values of every kept gene. The table shows genes
with raw p < 0.01, log2 fold change at least 0.25 and detection in at
least 25% of cells in the cluster, as in the R Guide. The Python test
uses OmicVerse's Benjamini–Hochberg adjustment across all genes. The
Guide checks the adjustment and the detection fractions. The table says
“exploratory”. Markers describe clusters. They aren’t evidence that a
condition changed a gene.

**Name the clusters.** SCSA compares the saved marker genes against
CellMarker's human or mouse reference for normal cells across all tissues.
It returns the highest scoring match and its supporting genes for each
cluster it can score. The score is SCSA's Z-score. For AI suggestions,
the signed-in helper receives each cluster's top markers through the
existing Guide tools. The person can use either suggestion, type a name
or leave the field blank to save “Unknown”.

**Compare conditions** (Juanjose's answer 4: PyDESeq2, measured against R):
- `ov.single.pseudobulk(sample_col='sample', groups_col='cell_type',
  layer='counts', mode='sum', min_cells=10)` adds up each sample's cells
  of each named cell type. Its default `min_cells` is 0; Sandhill passes
  10, the settled rule.
- A cell type is compared only when every condition keeps 2 samples;
  with one sample in a condition the step explains and shows shares
  only, as in R. With one condition it is skipped.
- Per cell type, `ov.bulk.pyDEG(counts).deg_analysis(group1=other
  condition's samples, group2=reference samples, method='DEseq2',
  alpha=0.05, cooks_filter=True, independent_filter=True,
  multipletests_method='fdr_bh', n_cpus=1)`. Sandhill passes the chosen
  adjusted p-value cutoff as `alpha` (0.05 by default). This is
  OmicVerse's wrapper of PyDESeq2: design `~ condition`, the Wald test,
  no shrinking of fold changes (scop has none either). With three or more
  conditions, each is compared with the reference. `normalize()` is never
  called first: it replaces the counts.
- A gene counts as changed when adjusted p is below 0.05 and absolute
  log2 fold change is above 1. Both cutoffs can be changed. The table
  includes `pct_higher` and `pct_lower`, the fraction of retained samples
  in each group with a nonzero count for that gene, as in R.
- Measuring: on Kang et al. 2018, R's DESeq2 is given the very same
  added-up counts; the fold changes, adjusted p-values and lists of
  changed genes are compared and the numbers written into this plan for
  Juanjose before the step ships.

**Changes in cell type shares.** If the tested scCODA add-on is present
and each condition has at least two samples, the Guide uses
`ov.single.DCT(method='sccoda')` on the counts of each cell type in each
sample. For each pair it supplies an object with only the two conditions
and the column named `condition`. The first condition is the baseline.
scCODA chooses its reference cell type and uses CPU JAX, 1,000 warmup
draws, 10,000 posterior draws and seed 42. The gene test's minimum-cell
cutoff applies only to expression. The composition table records the
reference, each credible change and its log2 fold change, and which
types had no credible change. The shares figure is descriptive whenever
a model cannot run.

**Pathways.** OmicVerse runs over-representation and GSEA on the
computer. Each test reads a saved Compare conditions table and uses
the tested gene symbols. Over-representation uses the saved changed
gene cutoffs and tests higher and lower genes separately with
Benjamini–Hochberg adjusted p-values. GSEA ranks tested genes by signed
−log10 of the gene p-value, with 1,000 permutations and seed 42. Its
term cutoff uses OmicVerse's false discovery rate. Both methods use
the chosen gene set size limits after matching the tested genes.

The Guide downloads the chosen library once after approval, checks its
size and SHA-256, and keeps it in `results/genesets/`. The sources are the
versioned files OmicVerse lists for `ov.utils.download_pathway_database`,
plus KEGG 2021 from Enrichr. The download sends a request for that one
public reference. OmicVerse receives the saved gene sets as a
dictionary and runs the analysis offline.

**Mouse.** WikiPathways 2019 Mouse was made for mouse genes. GO
biological process 2021 and Reactome 2022 use human gene names in
mouse spelling (ISG15 becomes Isg15). The spelling change can leave
some sets incomplete because genes differ between species. The result
and methods say which library was used.

**Report.** Quarto uses the completed step requests to redraw the
figures with `.sandhill/quick.py`. Replay writes to temporary space,
and the report reads the Guide's saved tables. Methods record the
versions, environment, CPU mode and OmicVerse privacy state from the
saved runs. Citations come from Sandhill's fixed list. If the person
changed the last report, Sandhill makes `report-2.qmd` or the next free
name. HTML has the same filename stem. Quarto uses the project's
selected direct Python or the Guide's last direct Python when available.
Otherwise it can use the ready pin. The report source can be written
before Quarto is installed.

## 5. Living beside R

- **Choosing** (answer 5): once, when the analysis starts. In Start an
  Analysis, a step of its own after Single-cell RNA-seq, "Work in R or
  Python?" (Juanjose, 2026-11-27; first planned as a row under the
  Single-cell RNA-seq choice); on a GEO study's card, a row "Work in: R /
  Python". The language is written into the analysis's
  record and, with the kind, decides its step list; older analyses read
  as R. "Start Again in Python…" (or R) makes a new analysis with the
  same data and samples and no results.
- **Results** (answer 6): inputs and tables are interchangeable, objects
  are not, and nothing is converted. Python's tables use R's file names
  and column names (OmicVerse's `log2FC`, `qvalue` and its enrichment
  columns are renamed), so a table from either opens the same way.
- **Comparable answers:** both languages record their packages, versions
  and cutoffs in the results and report. The measurements below show
  how well the results agreed on PBMC3k and Kang et al. 2018. The app
  presents the analysis in the language the person chose.
- **New code:** `quick.py`, a Python kernel for the Guide, `.h5ad` in
  the file checks, the Python report, a check of Python packages. Two
  phrases the app looks for in R's answers become fields of the answer.
  Everything else (the Guide, the record, tables, name suggestions, GEO
  and Cell Ranger set-up) is shared.

## 6. Figures: OmicVerse's look (answer 7)

- Each step starts with `ov.plot_set()`: scanpy-style settings, text
  size 14, white background, no grid, 300 dots per inch when saved.
  Sandhill passes no font: asking for Arial makes OmicVerse download a
  font from GitHub.
- Colours: OmicVerse's own 28-colour list (`ov.pl.sc_color`, starting
  dark blue `#1F577B`, purple `#A56BA7`, pink `#E0A7C8`, green
  `#7CBB5F`), then longer lists past 28 groups.
- Figures: `ov.pl.embedding` (UMAP), OmicVerse's quality violins, the
  resolution curve, `ov.pl.markers_dotplot`, `ov.pl.volcano`,
  `ov.pl.cellproportion` (shares), and OmicVerse's enrichment plots (the
  exact function confirmed in phase 5).
- `ov.plot_set` turns off Python's warnings in the whole kernel, which
  the user may also be working in; Sandhill puts them back afterwards. Its
  logo and GPU report are kept out of the step's answer.
- The R and Python reports will look different, on purpose. No style is
  built here.

## 7. Pinning, installing, and keeping it working

- **Which Python:** question 3; recommended, a separate pinned
  environment, `sandhill-omicverse` (Python 3.12), made on request.
- **The pin:** [one list shipped with Sandhill](../../crates/daemon/assets/quick/sandhill-omicverse.json)
  gives the exact versions and conda builds for Apple silicon and x86-64
  Linux. It includes Python 3.12.16, OmicVerse 2.4.3 with its `scanpy`
  extra, Scanpy 1.12.5, pyscdblfinder 0.3.2 with CPU xgboost, and
  PyDESeq2 0.7.0. That release accepts the old design argument OmicVerse
  uses. The conda-forge builds of scikit-misc examined in phase 0 report
  a Python package version of 0.0.0, which fails OmicVerse's dependency
  check. The pin uses the PyPI wheel for scikit-misc 0.5.3.
- **One OpenMP library.** On Apple silicon the `anndataoom-fast` 0.1.6
  wheel includes its own copy of the library that runs parallel work.
  Loading it alongside conda-forge's `llvm-openmp` crashed the app's
  Python kernel in Quality check on PBMC3k. The same daemon test crashed
  when its one-thread settings were removed. After pip finishes, Sandhill
  replaces the wheel's private copy with a link to the library in the
  pinned environment. The install review lists this step and its package.
  The Mac regression test checks that the kernel loads one OpenMP library
  and runs Quality check with its normal thread settings. It kept 2,598
  of 2,700 PBMC3k cells and called 97 doublets. The Linux pin
  uses the same link for either wheel build, pointing to conda-forge's
  `libgomp`. Both Linux wheel layouts and their required symbols were
  checked. A native Linux kernel run still needs testing.
- **Installing:** conda-forge has only OmicVerse 2.2.3, so OmicVerse
  comes from PyPI with pip, given the exact list; packages that conda has
  at the same versions come from conda. The ask-first row in R and
  Python shows both commands, the folder and the size; nothing installs
  until the user clicks. Pip here changes a settled rule (section 11).
  The pin contains no PyTorch on either platform.
- **Check and Repair** reads the installed package versions and conda builds
  against the shipped list. Check lists the missing packages and the versions
  or builds that differ. Repair is available for an environment Sandhill made
  and has recorded. It shows the folder, the package list, the full download
  estimate and free space, then the conda and pip reinstall commands. After
  approval, it reinstalls the exact builds and versions in that order and checks
  the list again. It also checks and restores the OpenMP link even when all
  package versions already match. A pin from before that change needs Repair
  before the Python Guide will run. The review uses the creation measurements
  below for an uncached download. Sandhill only reports on a person's existing
  Python.
- **SCSA's marker database.** “Get the Database” reviews one download
  of **14.8 MB (14,772,644 bytes)**. The checked file is kept at
  `results/genesets/scsa/pySCSA_2023_v2_plus.db` in the analysis folder.
  Suggestions read it offline. Sandhill checks its exact size and SHA-256
  (`a41d04e6cb54e8ce8389c8854b7b6862d83463535157fec3058ca5f255020c5a`)
  after downloading and before opening it in OmicVerse.
  [Stanford's published reference](https://purl.stanford.edu/cv694yk7414).
- **Size and time** (measured 2026-11-27). The review shows these estimates
  and the current free space on the disk where the environment will go.

  | Platform | Download | Environment on disk | Time to make |
  |---|---:|---:|---:|
  | Apple silicon | 359.2 MB | 2.04 GB | 54 seconds before the report additions |
  | Linux x86-64 | 439.2 MB | Unmeasured | Unmeasured |

  The original Mac measurement used an empty conda package cache and
  bypassed the pip cache. Phase 6 added `nbformat`, `nbclient` and their
  six exact dependencies for Quarto. Installing them left the analysis
  packages at the same versions. They add 899,864 download bytes on
  Apple silicon and 916,248 on Linux x86-64. The Mac environment occupied
  2,039,451,648 bytes on disk after installation. Download totals sum
  the conda archives and PyPI wheels. The Linux estimate combines the
  original solve and checked wheels with the report package sizes.
  Linux still needs a real install and kernel run.
- **scCODA add-on.** A separate [exact package list](../../crates/daemon/assets/quick/sandhill-sccoda.json)
  includes pertpy 1.4.0, JAX and jaxlib 0.12.1, and NumPyro 0.22.0.
  Install it only after reviewing both commands and approving it in
  Sandhill's own `sandhill-omicverse`. Check and Repair verifies and
  restores it once approved. The Mac install compared every original
  Python distribution version and conda build before and after.
  All original versions and builds matched, and pip reported no broken
  requirements. The original PyPI solve required building blitzgsea
  1.3.54 from source. This lock uses conda-forge's blitzgsea 1.3.40
  build and mpmath 1.4.1, then 20 PyPI wheels. All packages are prebuilt.

  | Platform | Extra download | Extra disk space | Time to add |
  |---|---:|---:|---:|
  | Apple silicon, measured | 72,677,940 bytes | 360,235,008 bytes | 20 seconds |
  | Linux x86-64, dry run | 97,411,677 bytes | Unmeasured | Unmeasured |

  The download includes 553,189 bytes from conda-forge on each platform.
  The Linux dry run used the existing Linux pin with glibc 2.28 and
  selected the Linux CPU wheels. The Linux kernel still needs a run.
- **Apple silicon, servers, GPU:** OmicVerse's compiled helpers have
  ready builds in the phase 0 pin for Apple silicon and x86-64 Linux.
  Sandhill runs OmicVerse in its default CPU mode: its GPU
  mode needs NVIDIA's RAPIDS, and its mixed mode would use the Mac's GPU
  for only some parts, making results depend on the machine. The mode is
  in the methods.
- **Moving the pin** happens on purpose, as scop's does: the new version
  goes into a throwaway environment, the pin tests run, their recorded
  numbers are compared with the last ones, Juanjose sees the differences,
  and only then does the list change.
- **A user's own OmicVerse,** when chosen: Sandhill reads its version
  before each step. The pinned version runs as is. Another 2.4 release
  runs with a warning under the result and in the methods ("Tested with
  OmicVerse 2.4.3; this Python has 2.4.1"). Older than 2.4.0, whose
  computing back-end and defaults changed, is refused with the reason and
  an offer of the pinned environment. Sandhill never upgrades it.
- **What breaks most often,** from the release notes of 2.3.0 to 2.4.3:
  defaults changed inside small releases (2.4.0 the computing back-end
  and Leiden method, 2.4.1 the doublet rate, 2.4.3 the UMAP and scanpy
  dropped), a quality-check crash brought by 2.4.0 and fixed in 2.4.1,
  wrong results fixed in 2.4.3, and documents that disagree with the
  code. The guards: exact pins; every argument passed; after each call,
  Sandhill checks that what it expects exists (the Harmony result, the
  doublet method used, the layers) and stops with the reason if not; and
  the tests in section 10.
- **The usage report** (question 2). Read in OmicVerse 2.4.3's code
  (`omicverse/utils/_analytics_sender.py`, called from
  `omicverse/_settings.py`); not seen running:
  - It fires the first time OmicVerse's settings load. In the code read,
    that happens with the first use of `ov.pp` (so in every guided
    analysis), not on a bare `import omicverse`.
  - It asks `ip-api.com` for the computer's location, then sends one
    request to `8.130.139.217`, both over plain HTTP.
  - The request carries a short code made from the computer's name, the
    operating system and Python version, the time zone, the country,
    region, city, postcode, latitude and longitude, the internet provider
    and the public IP address.
  - There is no switch to turn it off. One setting changes where the
    second request goes; the location request still goes.
  - Failures are ignored, but the import waits for them; from its two
    time limits (5 and 10 seconds), offline it could stall about 15
    seconds. Not measured.
  - OmicVerse's README doesn't mention it.
  - Juanjose's own OmicVerse use outside Sandhill does this too, if his
    version has the same code.

## 8. What the agents do (answer 8)

- The guide stays "OmicVerse first". It moves from 2.3.2 to the pinned
  version and to the guided steps' calls and defaults (preprocess with
  Pearson residuals, 50 dimensions, Leiden as chosen), so an agent and
  the Guide give the same answer. The test `real_omicverse_all_stages…`
  changes with it.
- It gains one paragraph: in a guided analysis, read
  `.sandhill/analysis.json` first, and continue from the Guide's files
  rather than redoing a finished step.
- The agents' checker accepts the guided `.h5ad` layout (counts in
  `layers['counts']`, the log values, `cluster`, `X_umap`).
- Names go only through Sandhill's suggestions, with their rule (two of
  the cluster's top markers, and a click). Agents don't call OmicVerse's
  AI annotators, which need their own key (question 4).
- Asked to compare conditions, an agent points to the Guide's step and
  never uses `ov.single.DEG` for it.
- The helper's instructions in a Python analysis say Python, not R.

## 9. Screens that are new or differ

For the designer, following `docs/design/look-refresh-plan.md`; nothing
is drawn here.

1. **Start an Analysis**, a step of its own after Single-cell RNA-seq
   ("Work in R or Python?"; Juanjose, 2026-11-27), and **the GEO study
   card** ("Work in: R / Python"), each with one line (ready, or what is
   missing), and the Python environment used.
2. **R and Python:** the OmicVerse environment's card (its pinned
   versions, "Ready for single-cell in Python", Make…, size and time in
   the review), and the version warning for a user's own OmicVerse.
3. **The Guide:** the language at its top; "Start Again in Python…" /
   "Start Again in R…" in the menu, asked in a card (nothing is
   removed); nine steps, with Normalise new; Python wordings of the
   waiting lines, "This Mac needs a few things…" and the steps'
   explanations, which Juanjose reads before they ship.
4. **Quality check, Change Cutoffs…:** fixed cutoffs or the deviation
   rule, the three numbers, doublets on or off; no Remove red blood
   cells; the doublet method's name in the table.
5. **Normalise:** variable genes, dimensions, Correct for Sample
   Differences.
6. **Clusters:** a resolution, or "Choose Automatically" with its curve;
   the cell-cycle UMAP.
7. **Marker genes:** Wilcoxon with OmicVerse's marker dot plot.
8. **Name the clusters:** an SCSA suggestion beside the AI's, and the
   one-time download of SCSA's database (question 4).
9. **Compare conditions, Change…:** PyDESeq2 is a line of text. When the
   add-on runs, show scCODA's credible changes alongside the shares figure.
10. **Pathways:** the library list, the download row before it happens,
    and the mouse note.

## 10. Phases

After the look refresh (answer 9). Each phase ends with something Juanjose
opens on real data, and each step gets a daemon test with a real Python
kernel plus app tests without a window.
- The tests use the pinned `sandhill-omicverse` environment, found by
  name, never Juanjose's own "omicverse" kernel (which the agents' OmicVerse
  test prefers today), and skip with a message naming what is missing.
  They install nothing; folders come from `tests/common`.
- Data: made-up 10x data written by a Python script, and the copies of
  PBMC3k and Kang et al. 2018 on this Mac that the R tests read.
- Every test that runs OmicVerse fails if anything reaches for the
  network: the usage report, the font, any download nobody asked for.
  Gene sets and SCSA's database come from local copies.

Sizes: small about a day, medium a few days, large about a week.

| Phase | Built | Juanjose checks | Tests | Size |
|---|---|---|---|---|
| 0. The road | The language choice and record; the pinned environment, measured; a Python kernel for the Guide; the usage report stopped (if Juanjose agrees); Your samples. | Make the environment; start a Python analysis on PBMC3k; see its samples. | 10x folder and `.h5` read; raw matrix refused; missing package named; older analyses open as R; no network during a run. | Large |
| 1. Quality check | `ov.pp.qc`, the doublet check, Change Cutoffs…. | PBMC3k results below. | Planted bad cells and doublets removed, deviation and doublets choices tested, a missing doublet package named, and no network requests. | Medium |
| 2. Normalise and Clusters | Preprocess to Leiden, Harmony, automatic resolution, cell cycle, figures. | PBMC3k's UMAP; Kang et al. 2018 with and without Correct for Sample Differences. | Same seed, same clusters; full counts kept; Harmony's result found; the full stability curve and pick checked offline. | Medium |
| 3. Markers and names | Markers, Name the clusters, AI and SCSA suggestions. | PBMC3k's clusters show the known markers (MS4A1 in B cells, LYZ in monocytes). | Planted markers in their cluster only. Local human and mouse SCSA, download review, saving names and reading them back, and no network during analysis. | Small |
| 4. Compare conditions | Pseudobulk, pyDEG with PyDESeq2, and a shares figure. | Kang et al. 2018: ISG15 and IFI6 higher in stimulated CD14 monocytes; results beside R's on the same counts. | The pseudobulk plan's planted-genes test, 10-cell and 2-sample rules, one condition, and the local Kang comparison. | Medium |
| 4. scCODA add-on | Optional install and repair of the exact versions, with a shares test in Compare conditions. | Kang 2018 with the same samples and cell types. | Asked-first installation, repair, missing add-on, sample limits, offline result and fixed-seed repeat. | Medium |
| 5. Pathways | Asked-first gene set download, over-representation and GSEA, figures, mouse. | Kang et al. 2018: terms higher in stimulated CD14 monocytes, beside R's. | Runs again offline, tests both mouse library types, handles a cell type with no changed genes, and detects missing or damaged files. | Medium |
| 6. Report and comparison | `report.qmd` in Python; the R-against-Python record; the agents' guide moved. | Both reports; the comparison written into this plan. | The report renders; a changed report is never written over. | Medium |
| 7. GEO and finish | GEO single-cell studies in Python; decisions into `docs/decisions/`. | A GEO study from Welcome to Report. | The GEO test with Python. | Small |

Nothing is pushed without Juanjose's word.

### Phase 1 measurement on the local PBMC3k copy

Both analyses read the same 2,700 cells. The Python result was measured
through the daemon and its real kernel on Apple silicon with the pinned
environment and the approved fixed cutoffs. The R row is the earlier
recorded result. R finds doublets before the other filters. Python scored
the 2,695 cells remaining after the first checks and kept 13,714 genes in
`sc_filtered.h5ad`. The Guide test recorded no network attempts.

| Analysis | Cells kept | Cells removed | Called doublets |
|---|---:|---:|---:|
| Python, OmicVerse 2.4.3 and scDblFinder (Python) | 2,598 | 102 | 97 |
| R, scop and scDblFinder | 2,419 | 281 | 101 |

### Phase 2 measurements on the local 10x copies

The Python Guide ran in the pinned environment on Apple silicon. Each run
used 2,000 variable genes, 50 PCA dimensions, 15 neighbours and automatic
resolution. The R comparison ran Sandhill's existing scop template at
resolution 0.5 with 15 PCA dimensions for PBMC3k and 20 for Kang. Both
languages used doublet detection for PBMC3k and left it off for Kang.

| Data and settings | Cells read | Python kept | Python clusters and resolution | R kept | R clusters |
|---|---:|---:|---|---:|---:|
| PBMC3k, PCA | 2,700 | 2,598 | 7 at 0.6 | 2,406 | 8 |
| Kang 2018, PCA | 24,679 | 24,531 | 13 at 0.5 | 24,155 | 19 |
| Kang 2018, Harmony by sample | 24,679 | 24,531 | 12 at 0.6 | 24,155 | 13 |

The R PBMC3k row is a fresh run with 115 doublet calls. The earlier R
comparison above kept 2,419 and called 101. Python kept all 13,714 genes
from its PBMC3k quality check and all 15,700 from Kang, with raw counts and
log values in each saved object. The cell-cycle map accounted for all cells.
PBMC3k had 1,667 G1, 794 S and 137 G2M cells. Both Kang runs had 9,393 G1,
9,218 S and 5,920 G2M cells. The Python Guide tests recorded no network attempts.

### PBMC3k Quality check repeatability (2026-11-27)

The R Guide ran Quality check twice on the same local PBMC3k files and
with the same cutoffs. Both runs kept **2,406 of 2,700** cells and called
**115** doublets. The saved cell barcodes, their order and all their
per-cell metadata matched. scop starts with seed 11 and scDblFinder runs
with one worker. The R step stays as it was.

The three input files match the archived copy and the recorded cutoffs
match the November 22 reference. The R software has changed. A saved run
from November 25 with the same cutoffs used R 4.5.3, Seurat 5.5.1,
scDblFinder 1.24.10 and Matrix 1.7.5. It kept 2,382 cells and called
142 doublets. Today's runs used R 4.6.2, Seurat 6.0.0, scDblFinder 1.26.9
and Matrix 1.7.6. The November 22 result of 2,419 kept and 101 doublets
recorded the scop revision but no full package list. The two installed
scop revisions have the same Quality check code. The records leave the
exact software change behind the earlier doublet count unresolved.

The Python Guide also ran Quality check, Normalise and Clusters twice
on that copy. Both runs called the same **97 doublets**, kept the same
**2,598 barcodes** in order, and assigned every cell to the same one of
**7 clusters at resolution 0.6**. The full automatic-resolution curve
matched across runs. The pinned environment recorded no network attempts.

### Phase 3 measurements on the local PBMC3k copy

OmicVerse's Wilcoxon test looked at 13,714 kept genes in each of the
seven clusters. The Guide exported **1,757 exploratory marker rows**.
SCSA returned a suggestion for every cluster from the checked local file.

| Cluster | Cells | Known marker in the table | SCSA's highest match | Score |
|---|---:|---|---|---:|
| 1 | 580 | LYZ | Monocyte | 14.14 |
| 4 | 76 | LYZ | Monocyte | 10.67 |
| 7 | 335 | MS4A1 | B cell | 10.89 |

The mouse fixture returned B cell for the cluster planted with Ms4a1
and other B-cell genes. In the same fixture, all 14 planted markers
appeared only for their own clusters. The real-kernel tests recorded no
network attempts during the marker, naming or SCSA runs.

### Phase 4 measurements on the local Kang 2018 copy

Both Guides used the same 24,155 cells from 16 samples (8 control, 8
stimulated) and the same seven R Guide cell-type labels. The Python
test read those exact cells and raw counts. It checked each sample
sheet and every summed count against R's files before the comparison.
Both fitted `~ condition`. R used scop 0.9.2 and DESeq2 1.52.0. Python
used OmicVerse 2.4.3 and PyDESeq2 0.7.0, with no network requests.
To repeat the comparison, set `SANDHILL_KANG2018_FILTERED` to the local
10x copy and `SANDHILL_KANG2018_PARITY` to a test folder. Run the R Kang
Guide test first to save the matched inputs, then the Python Kang
comparison test to check the sums and write `measurements.json`.

Changed means adjusted p below 0.05 and absolute log2 fold change
above 1. The overlap counts genes called changed by both Guides out of
all those called by either. Every shared call agreed in direction. The
correlation uses the finite log2 fold changes reported by both Guides.

| Cell type | R higher / lower | Python higher / lower | Changed by both / either | Fold-change correlation |
|---|---:|---:|---:|---:|
| CD4 T cells | 355 / 73 | 372 / 87 | 423 / 464 | 0.99999 |
| CD8 T cells | 119 / 4 | 140 / 9 | 122 / 150 | 0.99848 |
| NK cells | 210 / 37 | 237 / 60 | 247 / 297 | 0.99994 |
| B cells | 342 / 101 | 370 / 128 | 438 / 503 | 0.99997 |
| Dendritic cells | 444 / 134 | 498 / 183 | 575 / 684 | 0.99989 |
| CD14+ Monocytes | 1,137 / 882 | 1,188 / 1,012 | 2,015 / 2,204 | 0.99998 |
| FCGR3A+ Monocytes | 487 / 223 | 524 / 305 | 710 / 829 | 0.99999 |

CD14+ monocytes used all 16 samples. ISG15 and IFI6 were higher after
stimulation in both Guides.

| Gene | R log2 fold change | Python log2 fold change | R adjusted p | Python adjusted p |
|---|---:|---:|---:|---:|
| ISG15 | +7.17982 | +7.17975 | 3.18 × 10⁻⁴⁵ | 1.65 × 10⁻⁵⁰ |
| IFI6 | +4.51643 | +4.51643 | 3.60 × 10⁻²² | 2.32 × 10⁻²² |

The fold changes and directions agree closely on this dataset. Python
called more genes changed in each cell type. In CD14+ monocytes, 185
passed only in Python and four passed only in R. The two Guides use
different rules before adjusting p-values. PyDESeq2 applies independent
filtering, leaving finite adjusted p-values and fold changes for 9,970
CD14+ monocyte genes. scop reapplies Benjamini–Hochberg to its 14,872
non-missing p-values for that type. The comparison leaves both Guides'
tested methods in place for Juanjose to review.

The scCODA add-on used the same 24,155 cells, seven cell types and eight
samples per condition. It chose dendritic cells as the reference and
found no credible change in any of the other six cell types. Both runs
with seed 42 returned identical rows and CSV bytes. The real-kernel test
recorded no network attempts. To repeat it, point
`SANDHILL_SCCODA_TEST_PREFIX` at a separate `sandhill-omicverse` with the
add-on and `SANDHILL_SCCODA_KANG` at the matched Kang counts folder above.

### Phase 5 download measurements

The download review uses the byte lengths from files fetched on this
Mac. Each of the six figshare copies matched the corresponding Stanford
file byte for byte. Each project stores only the libraries it uses.
The hashes and exact addresses live in [the library list](../../crates/daemon/assets/quick/pathway-libraries.json).

| Library | Bytes | Sources in order |
|---|---:|---|
| GO biological process 2021 | 1,537,117 | Stanford Digital Repository, figshare |
| GO cellular component 2021 | 275,406 | Stanford Digital Repository, figshare |
| GO molecular function 2021 | 337,792 | Stanford Digital Repository, figshare |
| Reactome 2022 | 780,732 | Stanford Digital Repository, figshare |
| WikiPathways 2021 human | 188,411 | Stanford Digital Repository, figshare |
| WikiPathways 2019 mouse | 63,863 | Stanford Digital Repository, figshare |
| KEGG 2021 human, from Enrichr | 209,631 | Enrichr |

### Phase 5 Pathways on Kang 2018

The Python Guide used the matched run from phase 4, with 5,415 CD14+
monocytes across 16 samples. Both Guides used the same cell labels and
raw counts for Compare conditions. Each used its own changed gene
list, GO annotations, and test background for Pathways.

| Over-representation | Higher terms below 0.05 | First higher term | Adjusted p |
|---|---:|---|---:|
| R, scop's locally installed human GO BP | 460 | Defense response to virus | 4.60 × 10⁻²⁷ |
| Python, GO biological process 2021 | 169 | Type I interferon signaling pathway | 1.35 × 10⁻²⁵ |

Python used 9,968 distinct tested gene symbols and also had 22 lower
terms below the cutoff. Cellular response to type I interferon
(GO:0071357) tied for first with type I interferon signaling pathway
(GO:0060337). Defense response to virus came fourth in Python
(GO:0051607, adjusted p 4.28 × 10⁻²³). R's first interferon term was
response to type II interferon at rank 22 (adjusted p 2.71 × 10⁻¹⁴).

With the same Python comparison and library, GSEA returned **41
positive** and **16 negative** terms below the cutoff. **Intra-Golgi
vesicle-mediated transport** (GO:0006891, NES +1.63) is the first
positive row in a tie at the smallest reported FDR. **Positive
regulation of interferon-beta production**, **response to
interferon-gamma**, and **regulation of viral genome replication** are
among the other terms in the tie. OmicVerse reported zero for those
FDRs from its sampled null.

The workspace test also ran Pathways after the Python Guide's own
quality filter on the local annotated samples. Its first higher ORA
term was type I interferon signaling pathway (adjusted p 1.54 × 10⁻²³).
Its first positive GSEA row was positive regulation of defense response
to virus by host, tied at the smallest reported FDR.

The Python kernel recorded no network attempts. The mouse fixture
found the planted type II interferon term in the native WikiPathways
file and the planted interferon-gamma signaling term in the human GO
file with mouse spelling. It also checked the tested background,
adjusted cutoff, identical reruns and the warnings for a quiet cell
type. To rerun those tests, point `SANDHILL_PATHWAY_REFERENCE_DIR` at
the local copies of the two files. The Kang test can use
`SANDHILL_KANG2018_PARITY` from the phase 4 measurement to repeat the
same-cell comparison.

### R and Python results on the same studies

Both runs used the same filtered 10x inputs. For cluster agreement,
each cell was matched by its sample and barcode. The adjusted Rand
index measures how often the two clusterings put the same cells
together, with 1 for identical grouping and around 0 for chance
agreement. R used resolution 0.5 with 15 dimensions for PBMC3k and
20 for Kang. Python used 50 dimensions and automatic resolution.
Kang's comparison ran with doublet removal turned off in both languages.

| Measure | R | Python | Agreement |
|---|---|---|---|
| PBMC3k, 2,700 cells read | 2,406 kept, 115 doublets, 8 clusters | 2,598 kept, 97 doublets, 7 clusters at 0.6 | 2,390 shared cells, adjusted Rand index 0.577 |
| Kang, 24,679 cells read, without Harmony | 24,155 kept, 19 clusters | 24,531 kept, 13 clusters at 0.5 | 24,155 shared cells, adjusted Rand index 0.627 |
| Kang with Harmony | Same kept cells, 13 clusters | Same kept cells, 12 clusters at 0.5 | 24,155 shared cells, adjusted Rand index 0.793 |
| Kang CD14+ monocytes, matched counts and cell types | 2,019 changed genes | 2,200 changed genes | 2,015 shared out of 2,204 distinct calls. Fold-change correlation 0.99998. ISG15 and IFI6 higher after stimulation in both. |
| Kang CD14+ monocyte pathways, higher GO biological process terms | 460 passing. Defense response to virus first. | 169 passing. Type I interferon signaling tied for first. Defense response to virus fourth. | Three of the first ten names match: defense response to virus, negative regulation of viral process, negative regulation of viral genome replication. |

The clustering comparison uses the two workflows' own saved groups.
The separate daemon test on Kang found 11 Python clusters with Harmony
at resolution 0.5. The agreement above was measured on the matched run
with 12 Python clusters.
Compare conditions and the pathways comparison then use the same
cell identities so differences reflect the tests, changed-gene
lists and gene set versions. See the phase 4 and 5 measurements for
fold changes and adjusted p-values.

### Report and GEO checks

The real-kernel test looked up a filtered 10x study on a local GEO
fixture. It used four samples in two conditions, including one 10x H5
file. It ran every Python step and rendered the report with Quarto.
The report kept the source accession and download checksums, and it
included the figures, tables and methods. After an edit to
`report.qmd`, another render kept the edits and wrote `report-2.qmd`
and `report-2.html`. Every saved result had the same checksum after
rendering. Both Python kernels and the Quarto Python process loaded
the privacy block, and the test recorded no outgoing Python requests.

### Phase 0 handoff for the screens

- **Choose and reopen the language.** `GuidedCreate.language` and
  `GuidedCreateGeo.language` accept `"r"` or `"python"` for single-cell.
  Omitting them means R. GEO takes Python with `source.kind = tenx`. Read
  `GuidedRead → GuidedAnalysis.language` and `steps[].id` for the rail.
  Python includes `normalise` between Quality check and Clusters. Use
  `GuidedStartAgain { project, language }` after the user confirms the
  card. It takes the other language and returns the sibling project path.
  See [the calls](../../crates/proto/src/lib.rs) and
  [the record](../../crates/proto/src/guided.rs).
- **Choose a Python.** `GuidedPythonReadiness { kernel?, project? }` takes
  a kernel ID and optionally the project folder. Omit the kernel to check
  the pin. The reply has `pinned.{name,folder,kernel,state,packages,measurements}`
  and a nullable `selected`. For `pinned.state = ready`, show “Ready for
  single-cell in Python”. For `not_made`, offer “Make…” and use the
  measured size. `needs_attention` means that folder exists with a missing
  kernel or packages that differ from the pin. `unsupported_platform` means
  the pin is unavailable on this machine. `measurements` has
  `download_bytes`, `installed_bytes` and `install_seconds`. Linux has
  only the download size. `packages[]` has `name`, `spec`, `version`
  and `source` (`conda-forge` or `PyPI`).
- **Describe the selected Python.** `selected` has `kernel`,
  `display_name`, `environment`, `python_version`, `pinned`,
  `omicverse_version`, `compatibility`, `package_versions`,
  `missing_packages` and `omicverse_privacy`. For `compatibility =
  tested`, the version matches 2.4.3. For `untested`, use “Tested with
  OmicVerse 2.4.3; this Python has 2.4.1.” with the actual version.
  For `too_old`, use “OmicVerse 2.3.2 is older than the guided analysis
  needs (2.4 or newer).” with the actual version and offer the pin.
  For `missing`, name OmicVerse. For `unchecked`, the selected interpreter
  could not be read before it starts. Show “Missing Python packages: …”
  for the packages a step needs. The R and Python cards already have
  wording for the four privacy values (`reviewed`, `not_reviewed`,
  `not_installed`, `protection_not_confirmed`). See
  [the readiness types](../../crates/proto/src/guided.rs) and
  [the privacy wording](../decisions/editor-and-kernels.md#kernels-and-the-console).
- **Review and make the environment.** Use `PlanRuntime` with
  `NewRuntime::GuidedOmicverse` (`kind: guided_omicverse`). The
  `RuntimePlan` includes `tool`, `folder`, `command`, `download_mb`,
  `refused` and `refused_fix`. Its `details` has the two `commands` in
  order, `packages`, `measurements`, live `free_mb`, `reason` and the
  approved `privacy` line. Show the review, then use `RunRuntime` with
  the same runtime when the user clicks Make. It returns `QuickInstalling`
  with the job and its log. See [the install types](../../crates/proto/src/install.rs).
- **Run Your samples.** Start the selected kernel with `StartSession`
  (pass the project as the working directory and project). Pass its ID
  to `QuickRun` with `QuickRequest::ScRead { samples }` and
  `guided_step: samples`. The usual session `stream` events carry
  “Reading ‹sample›…”. `QuickResult.problem` has `message` and
  `missing_packages` on a stopped Python run. It also has
  `python_compatibility` if the step stops because OmicVerse is
  `too_old`, `missing` or `unchecked`. Use those values to offer the
  pinned environment even for a wrapper. The same first two fields carry
  missing R packages in the Guide, and `facts.integration_suggested`
  is the R Clusters flag for “Correct for Sample Differences”.
  A successful Python read gives `sentence`, `facts.samples[]`
  (`sample`, `cells`, `genes`, `raw`, `mito_genes`,
  `antibody_rows_set_aside`, `other_feature_rows_set_aside`),
  `facts.organism` (`human`, `mouse` or absent), `facts.methods`
  and `facts.python` (`environment`, `pinned`, `python_version`,
  `omicverse_version`, `compatibility`, `omicverse_privacy` and
  `mode: cpu`). The version and wrapper checks come ready to show in
  `facts.checks[]`, each with `outcome` and `text`. The pin says
  “OmicVerse 2.4.3 in sandhill-omicverse, the version Sandhill tested.”
  A wrapper says “Protection not confirmed for this kernel (…): its
  launcher may drop Sandhill's OmicVerse block. The methods will say so.”
  The tool checks the standard Cell Ranger raw matrix names and any
  explicit unfiltered barcode mask. A renamed raw matrix without either
  marker can be indistinguishable from a filtered matrix. Conditions are
  on the existing project card. See [the requests and results](../../crates/proto/src/quick.rs).
- **Report and GEO.** See the phase 6 and 7 handoff below.
  The existing GEO download can create a Python record for a
  10x study. Phase 7 covers the full GEO workflow. An unchecked wrapper's
  package versions are only known once its Python runs. Sample sheets
  still go through the existing table tools.

### Phase 1 handoff for the screens

- **Run and save.** Use the same project Python session as Your samples.
  Send `Call::QuickRun` with `guided_step: quality` and
  `QuickRequest::ScQualityPython` (`action: sc_quality_python`), defined
  in [quick.rs](../../crates/proto/src/quick.rs). Pass `samples` as for
  Your samples, including `condition` where set, `cutoffs`, and `output`
  as `results/sc_filtered.h5ad` or omit it for the same default. Store the
  request, the result and its figures with the existing `GuidedSave`.
- **Change Cutoffs….** `ScPythonCutoffs` and `ScPythonQualityMode` in
  [guided.rs](../../crates/proto/src/guided.rs) carry `mode` (`fixed`,
  “Fixed cutoffs”, or `mads`, “Deviations in each sample”), `min_counts`
  (“Fewest counts”, default 500), `min_genes` (“Fewest genes”, default 250),
  `max_mito` (“Most % mitochondrial”, 0–100, default 20), and `doublets`
  (“Remove doublets”, default on). Counts and genes take nonnegative
  numbers. The five deviations and the final 200 genes and three cells
  are fixed. “% hemoglobin and % ribosomal are shown for each sample;
  OmicVerse removes neither.”
- **While it runs.** The session's `stream` messages carry “Checking
  cell quality…” with the optional suffixes `reading <sample>`, `finding
  doublets in <sample>`, `finding doublets with Scrublet`, or `drawing
  figures`. Follow the normal Guide run events for completion.
- **Tiles, summary and files.** `QuickResult.facts.cells`, `.kept`,
  and `.removed` are “Cells read”, “Cells kept” and “Cells removed”.
  `facts.doublets` is the number called or null when off. `sentence`
  is the plain summary. `facts.methods` is ready for Methods, and
  `facts.python` has the same version and privacy fields as Your samples.
  `facts.outputs` is `["results/sc_filtered.h5ad"]` when saved or `[]`
  when a sample kept no cells. `QuickResult.figures[].file` and `.label`
  name `results/figures/quality-check-cell-quality-metrics.png` (“Cell
  quality metrics”) and `results/figures/quality-check-filter-outcomes.png`
  (“Quality check outcomes”). `plot_run` points to the same run in Plots.
- **Per-sample table.** `facts.samples[]` carries `sample`, `cells`,
  `kept`, `removed`, `low_counts` with `min_counts`, `low_genes` with
  `min_genes`, and `high_mito` with `max_mito` in percent. In `mads`, it
  also gives `high_counts` with `max_counts` and `high_genes` with
  `max_genes`. These four fields are null in `fixed` mode. Show
  `below_final_min_genes` under “Fewer than 200 genes after the first
  checks” when positive. `doublets` and `cells_scored` are null when
  off. `median_hb` and `median_ribo` are the raw read shares in percent
  (null if unavailable). `high_hb` counts cells above `max_hb` (5%) for
  display, and `high_hb_kept` counts how many of those cells were kept.
  Use “Not filtered” for ribosomal share and “A cell can be counted
  under more than one reason.” under the table.
- **Checks and failures.** `facts.doublet_method` is `scdblfinder`,
  `scrublet` or `off`; `facts.doublet_method_label` gives “scDblFinder
  (Python)”, “Scrublet” or “Not checked”. `facts.doublets_per_sample`
  is true for verified scDblFinder calls and null otherwise.
  `facts.doublet_fallback` is the reason for choosing Scrublet or null.
  `facts.checks[]` supplies `outcome` (`pass`, `warning`, `fail`) and
  ready-to-show text, including “Doublets found with scDblFinder (Python),
  the method asked for.” and “Every sample kept more than half of its
  cells.” A different accepted version says “Tested with OmicVerse
  2.4.3; this Python has 2.4.1. The methods say which version ran.” with
  the actual version in place of 2.4.1. A stopped run uses
  `QuickResult.problem.message`, with existing `missing_packages` and
  `python_compatibility` fields where relevant. The new optional
  `QuickProblem.doublet_fallback` is the reason a pinned run was stopped
  when OmicVerse selected Scrublet. See the [result types](../../crates/proto/src/quick.rs)
  and the [runner fields](../../crates/daemon/assets/quick/python_quality.py).
- **Remaining.** The Quality check drawings can use these fields as
  soon as the screens are wired. The pinned fallback can lead to the
  Check and Repair review described below.

### Check and Repair handoff

- **Check.** Read `GuidedPythonReadiness.pinned.problems`. Each entry in
  `GuidedPythonPinProblem` gives `package`, `expected`, `installed` (null for
  “Not installed”), and the optional `expected_build` and `installed_build`
  for conda. Use `pinned.can_repair` to offer repair. An existing Python can
  show the version and package information in `selected`, as in phase 0.
  See [guided.rs](../../crates/proto/src/guided.rs).
- **Review and run.** Use `PlanRuntime` with `NewRuntime::GuidedOmicverseRepair`
  (`kind: guided_omicverse_repair`). Its `RuntimePlan` supplies `folder`, `tool`,
  `download_mb`, `refused` and `refused_fix`. `details` supplies `reason`,
  `packages`, `measurements`, live `free_mb`, `privacy`, and `commands` in conda
  then pip order. Show both commands before “Repair”. Click runs `RunRuntime`
  with the same kind, which returns the usual `QuickInstalling` job and log.
  Refresh `GuidedPythonReadiness` after the job. See [install.rs](../../crates/proto/src/install.rs).

### Phase 2 handoff for the screens

- **Run Normalise.** `QuickRun` with `guided_step: normalise` and
  `ScNormalisePython` (`action: sc_normalise_python`) takes `input` and
  `output`; omit them for `results/sc_filtered.h5ad` and
  `results/sc_normalised.h5ad`. `settings` is `ScPythonNormalisation`.
  `variable_genes` is “Variable genes” (2,000) and `dims` is “PCA
  dimensions” (50). Both take positive whole numbers. `integrate` is
  “Correct for Sample Differences” (false). Run with “Normalise Cells”.
  `facts.variable_genes`, `.dims`, `.genes` are the “Variable genes”,
  “Dimensions”, and “Genes kept” tiles. `facts.cells`, `.target_sum`,
  `.raw_counts_kept`, `.integrated`, `.harmony_key` and `.pca_variance_ratio`
  give the cell count, target 500,000, whether counts were kept, whether
  Harmony ran, its coordinate name (`X_pca_harmony` or `X_harmony`, else
  null), and one proportion of variance per returned PCA dimension.
  Checks include “Raw counts kept for all ‹count› genes in layers['counts'].
  Compare conditions reads them.” Figures use prefix `normalise-` with
  `variable-genes.png` (“Variable genes”) and `pca-elbow.png` (“PCA elbow
  plot”). Progress starts with “Normalising cells…” and adds `finding
  variable genes`, `calculating PCA`, `correcting for sample differences
  with Harmony`, and `saving results`.
- **Run Clusters.** `QuickRun` with `guided_step: clusters` and
  `ScClusterPython` (`action: sc_cluster_python`) defaults to reading
  `results/sc_normalised.h5ad` and writing `results/sc_clustered.h5ad`.
  `settings` is `ScPythonClustering`, `mode: automatic` (“Choose
  Automatically”, default), or `mode: fixed` with positive `resolution`
  (“Set It”, the drawing starts at 1.0). Run with “Find Clusters”.
  `facts.cluster_count`, `.cells`, `.resolution` are the tiles. Use
  “Resolution, chosen” when `facts.resolution_mode` is `automatic`.
  `facts.clusters[]` shares the R fields `cluster` (a string from “1”),
  `cells`, and `samples` (sample name to count). `facts.dims`, `.neighbors`,
  `.embedding` and `.integrated` give the graph's settings and whether it
  used Harmony. `facts.stability[]` has `resolution`, `n_clusters`,
  `stability_real`, `stability_null`, `excess_stability`, and `std_real`.
  It is empty in fixed mode. `facts.integration_suggested` is the R flag
  for “Correct for Sample Differences may help”. `facts.cell_cycle_scored`
  is a boolean and `facts.cell_cycle` maps the observed phases `G1`, `S`,
  `G2M` or `Unscored` to cell counts.
- **Clusters figures and progress.** Files under `results/figures/`
  start with `clusters-`. `resolution-stability.png` (“Resolution
  stability”) is for automatic mode. `umap-by-cluster.png` is “UMAP by
  cluster”, and `umap-by-cell-cycle.png` is “UMAP by cell-cycle phase”.
  `umap-by-sample.png` and `umap-by-condition.png` are present for several
  samples or conditions, respectively. The stream sends “Finding
  clusters…” with `finding neighbours`, `Leiden at resolution <n>`,
  `drawing the UMAP`, `scoring cell-cycle phase`, or `saving results`.
  Automatic mode sends “Choosing a resolution: ‹n› of 14 tried…” and
  “Checking shuffled data: ‹n› of 14 tried…”.
- **Shared result fields.** Both return `sentence`, `facts.methods`,
  `facts.python`, `facts.checks[]`, `facts.outputs`, `figures[]` and
  `plot_run` as for Quality check. A stop uses `QuickResult.problem`.
  Save the requests and facts through `GuidedSave`. The wire types are in
  [guided.rs](../../crates/proto/src/guided.rs) and [quick.rs](../../crates/proto/src/quick.rs).
  The result fields are in the [Normalise runner](../../crates/daemon/assets/quick/python_normalise.py)
  and the [Clusters runner](../../crates/daemon/assets/quick/python_clusters.py).

### Phase 3 handoff for the screens

- **Marker genes.** `QuickRun` with `guided_step: markers` and
  `ScMarkersPython` (`action: sc_markers_python`) takes `input`, which
  defaults to `results/sc_clustered.h5ad`. `facts.rows` is the “Marker
  rows” tile. `facts.genes_tested` is the number used in each test (0 if
  none could run), `facts.method` is `wilcoxon` and `facts.exploratory`
  is true. `facts.top[]` gives the `cluster` as a string and up to five
  `genes`. The caution reads “Markers describe clusters. They aren’t
  evidence that a condition changed a gene.” `table` describes
  `results/sc_markers.csv` with `cluster`, `gene`, `avg_log2FC`, `pct.1`,
  `pct.2`, `p_val` and `p_val_adj`. `figures[]` includes “Top cluster
  marker genes” when there are markers to plot. The stream says
  “Finding marker genes…” and “Finding marker genes… testing ‹n› genes
  with Wilcoxon”.
- **Suggest Names with SCSA.** `QuickRun` with `guided_step: names` and
  `ScSuggestScsa` (`action: sc_suggest_scsa`) takes the same `input`
  and optional `species` (`human`, `mouse`). By default it chooses mouse
  if `mt-` gene names outnumber `MT-` names. Otherwise it uses human.
  `facts.species` and `facts.database` give the species used and relative
  database path. `facts.suggestions[]` has `cluster`, `name`, `score`
  (SCSA's Z-score), `markers` (supporting gene names) and `source: scsa`.
  Use “SCSA suggests ‹name› (score ‹score›), from ‹markers›” and a “Use”
  button. A cluster with no match has a warning in `facts.checks[]`.
  The stream says “Checking the local SCSA database…” and “Matching
  marker genes with SCSA… cluster ‹id›”. A suggestion run leaves the
  Names step's saved record alone.
- **Suggest Names with AI.** Use the existing signed-in helper, `quick_state`
  (`clusters[]` with `cluster`, `cells`, `top_markers` and the current
  `name`) and `quick_suggest.cluster_names` (`cluster`, `name`, `markers`).
  The existing rule uses at least two distinct top markers. Show “AI
  suggests ‹name›, from ‹markers›” with its own “Use” button, beside SCSA.
  Cluster sizes come from the finished Clusters step's `facts.clusters[]`.
- **Save Names.** `QuickRun` with `guided_step: names` and `ScNamesPython`
  (`action: sc_names_python`) takes `input`, `output` (defaults to
  `results/sc_named.h5ad`) and one `names[]` entry per cluster. Each
  `ScClusterName` has `cluster`, `name` and optional `markers`.
  Blank names save as “Unknown”. `facts.names[]` has `cluster`, `name`,
  `cells` and `markers`, `facts.named` and `facts.unknown` give the counts.
  `table` describes `results/sc_cluster_names.csv` (“Cluster names”). The
  figure is “UMAP by named cluster”. The stream says “Saving cluster names…”.
- **Get the Database.** `PlanScsaDownload { project }` (`plan_scsa_download`)
  returns `ScsaDownloadPlan`: `state` (`missing`, `ready`, `invalid`),
  `what`, `reason`, full destination `file`, `source`, `bytes`, `sha256`,
  optional `free_mb` and optional `refused`. Show the review for a missing
  or invalid file. It has the real size (14.8 MB), destination folder,
  source, purpose and free space. On approval call `RunScsaDownload`
  (`run_scsa_download`) for the same project. The usual `QuickInstalling`
  has `job` and `log`. Refresh the plan when the job finishes. “SCSA’s
  marker database is ready. It works offline.” is the `ready` reason.
- **Shared fields.** Marker genes and Save Names use `sentence`,
  `facts.checks[]`, `facts.methods`, `facts.outputs`, `facts.python`,
  `figures[]` and `plot_run` as in phase 2. Save their requests and results
  through `GuidedSave`. A stop uses `QuickResult.problem`. SCSA suggestions
  also have `sentence`, `facts.checks[]`, `facts.methods` and `facts.python`.
  The screens keep the two pending suggestions and apply one only on “Use”.
  The types are in [quick.rs](../../crates/proto/src/quick.rs),
  [guided.rs](../../crates/proto/src/guided.rs) and
  [lib.rs](../../crates/proto/src/lib.rs).

### Phase 4 handoff for the screens

- **Compare Conditions.** Call `QuickRun` with `guided_step: compare` and
  `ScComparePython` (`action: sc_compare_python`) in the analysis's Python
  session. `input` defaults to `results/sc_named.h5ad` and `directory`
  to `results/pseudobulk`. Supply `samples[]` with `path`, `name`, and
  optional `condition`, and `conditions[]` in the order set in Your samples.
  The first is the reference. `settings: ScPythonCompareSettings` has
  `min_cells` (“Fewest cells of a cell type in a sample”, default 10) and
  `cutoffs: QuickCutoffs` with `padj` (“Adjusted p below”, default 0.05)
  and `lfc` (“|log2 fold change| above”, default 1). The method line is
  “PyDESeq2 (DESeq2 in Python, through OmicVerse), ~ condition”. With the
  defaults, “Changed: adjusted p below 0.05 and more than 2-fold (|log2
  fold change| above 1).”
- **Comparison results.** `table` is “Comparison summary”
  (`results/pseudobulk/summary.csv`). `tables[]` holds “Changed genes”
  for the tested comparisons. `facts.cell_types[]` has `cell_type`,
  `folder`, `compared`, `reason` (null for eligible types), `cells`,
  `samples` (retained counts keyed by condition), `left_out` (sample names),
  and `comparisons[]` with `higher`, `lower`, `table`, `file`, `tested`,
  `up` (“Higher”) and `down` (“Lower”). The standard result fields include
  `sentence`, `facts.checks`, `facts.methods`, `facts.python`, `facts.outputs`,
  `figures[]` (`label` and `file`), `plot_run`, and `problem`.
  `facts.checks[]` contains `outcome` (`pass`, `warning`, or `fail`) and
  `text`. Every result reports
  `facts.method: pydeseq2`, `design: "~ condition"`, `min_cells`,
  `min_samples: 2`, and `cutoffs`. Save the finished result through `GuidedSave`.
- **Figures.** “Genes higher and lower by cell type”, “Volcano: ‹cell type›:
  ‹higher› vs ‹lower›”, and “Each sample’s share of each cell type”.
  Display `facts.shares_note` with the figure. For a descriptive run it
  says “The figure shows each sample’s share of each cell type, without
  a test.” The scCODA fields below supply the tested result.
- **When it can't test.** `facts.status` is `compared`, `shares_only`
  (fewer than 2 samples in a condition), `no_eligible_cell_types` (enough
  assigned samples, but all types fall below the rule), or `skipped` (fewer
  than two assigned conditions). `facts.reason` is the ready-to-show
  reason or null when compared. `shares_only` offers just the shares
  figure and the descriptive summary. Its sentence names the conditions
  that are short and explains “With one sample, a difference between
  conditions can't be told apart from a difference between samples.”
  `no_eligible_cell_types` also
  reports each type's reason. `skipped` returns no figures or tables and
  explains “Your samples are all in one condition, so there is nothing to
  compare. Give each sample its condition in Your samples to compare them.”
  A skipped run has `facts.shares_note: null`.
- **Progress.** The session stream sends “Checking which samples can be
  compared…”, “Adding up raw counts by sample and cell type…” and
  “Comparing ‹cell type›… ‹higher› vs ‹lower›”. See [the requests and
  results](../../crates/proto/src/quick.rs), [the settings](../../crates/proto/src/guided.rs),
  and [the runner](../../crates/daemon/assets/quick/python_compare.py).

### scCODA handoff for the screens

- **Add-on availability.** `GuidedPythonReadiness.pinned.sccoda` in
  [the record types](../../crates/proto/src/guided.rs) is `not_installed`,
  `ready`, `needs_attention` or `unavailable`. Offer “Add scCODA…”
  for `not_installed` with `pinned.can_repair`. For `needs_attention`,
  Check and Repair lists the missing or different add-on versions in
  the existing `pinned.problems[]`. Before adding, a ready base remains
  ready for the rest of the Guide.
- **Review.** Use `PlanRuntime { runtime: { kind: "guided_omicverse_sccoda" } }`
  and `RunRuntime` with the same runtime after the click. The existing
  `RuntimePlan` provides `tool`, `folder`, `command`, `download_mb`,
  `refused`, `refused_fix`, and `details` with the two `commands`, exact `packages`,
  `measurements`, `free_mb`, `reason`, and `privacy`. Read the exact
  measured bytes in `details.measurements`. The install returns
  `QuickInstalling { job, log }`. Refresh readiness on completion.
  The usual `guided_omicverse_repair` plan includes the add-on once
  installation was approved. These are [existing install types](../../crates/proto/src/install.rs).
- **Results.** The unchanged `ScComparePython` request now returns
  `facts.sccoda`. Its `status` is `tested`, `partial` (some pairs
  ran), `not_installed`, `unavailable`, `needs_attention`,
  `one_condition`, `too_few_samples`, or `could_not_test`. It has
  `rows[]`, `skipped[] { higher, lower, reason }`, optional `seed`
  (42 when tried), and optional `file`
  (`results/pseudobulk/shares.csv` when any pair ran).
  Show those results when `facts.shares_tested` is true. The R-style
  `facts.shares` stays empty in Python. Use `facts.shares_note` and
  the existing `facts.checks[]` for the ready-to-show message.
- **Changes in cell type shares.** Each `rows[]` entry has
  `cell_type`, `higher`, `lower`, `reference`, `outcome`, and
  nullable `log2_fold_change`. Display `credible_change` as
  “Credible change · log2 fold change ‹value›”, `no_credible_change`
  as “No credible change”, and `reference` as “Reference cell type”.
  Use `file` for the CSV. The stream says “Testing cell type shares
  with scCODA… ‹higher› vs ‹lower›”. The report shows the same saved
  composition table.

### Phase 5 handoff for the screens

- **Choose Pathways settings.** From `crates/proto/src/guided.rs`, use
  `ScPythonPathwaysSettings` with `method` (`ora` for
  “Over-representation”, the default, or `gsea` for “GSEA”),
  `library` (default `go_bp_2021`), `term_padj` (“Term adjusted p
  below”, default 0.05), `min_size` (“Smallest gene set”, default 10),
  and `max_size` (“Largest gene set”, default 500). The term cutoff
  can be above zero through one. The sizes are positive whole numbers
  with the smallest at most the largest. ORA uses the saved Compare
  conditions cutoffs. GSEA uses a ranking of all tested genes.
- **Library choices.** `PathwayLibraries { project, organism }` in
  `crates/proto/src/lib.rs` returns `ScPathwayLibraries` without a
  download. Use its `libraries[]` in order and display each `label`.
  For `human` the IDs are `go_bp_2021`, `go_cc_2021`, `go_mf_2021`,
  `reactome_2022`, `wikipathways_human_2021`, and `kegg_human_2021`.
  For `mouse` they are `go_bp_2021`, `reactome_2022`, and
  `wikipathways_mouse_2019`. Show `mouse_note` above the choices
  when present. It explains mouse spelling, gives ISG15 as the
  example, and identifies the native mouse set.
- **Download review.** On “Download and Find Pathways”, call
  `PlanPathwayDownload { project, library }`. Its
  `ScGeneSetDownloadPlan` fields, also used by each library choice, are
  `library`, `label`, `year`, `native_species` (`human` or
  `mouse`), `sources[] { name, url }` (primary first),
  `bytes`, `sha256`, `file` (absolute, show the parent folder),
  `state` (`missing`, `invalid` or `ready`), `reason` (ready
  to show), `free_mb` (or null), and `refused` (or null).
  A ready library can use “Find Pathways”. For a missing or invalid
  library with no refusal, show the review first. Call
  `RunPathwayDownload { project, library }` only after approval. It
  requires the matching review and returns `QuickInstalling`; wait
  for the job to succeed before running Pathways.
- **Find Pathways.** Send `QuickRun` with `guided_step = pathways` and
  `ScPathwaysPython` (`action = sc_pathways_python` in
  `crates/proto/src/quick.rs`) in the analysis's Python session.
  It takes `organism`, `settings`, and `directory` (defaults to
  `results/pathways`). Save Compare conditions via `GuidedSave` first.
  Pathways reads that step's recorded comparisons and its changed-gene
  tables. Progress is “Finding pathways for ‹cell type›: ‹higher› vs
  ‹lower›…”.
- **Results.** `QuickResult` has `sentence`, `problem`, `tables[]`,
  `figures[] { label, file }`, and `plot_run`. In `facts`,
  `status` is `tested`, `no_changed_genes`, `no_usable_ranking`
  or `no_comparisons`. `pathways[]` holds `cell_type`, `folder`,
  `higher`, `lower`, `tested_genes`, `up` and `down` (passing
  terms), and `tables[] { direction, table, file }`. `direction` gives
  `up` (“Higher terms”), `down` (“Lower terms”), or `gsea` (“Gene
  set enrichment”). Figures are “Pathway enrichment: ‹cell type›:
  ‹higher› vs ‹lower›” for ORA and “Gene set enrichment: …” for GSEA.
  `facts.library` is the display label. `facts.gene_set_origin` is
  `native_human`, `native_mouse` or `human_spelling`.
  `facts.organism`, `mouse_note`, `settings`, `checks` and
  `methods` explain what ran. `facts.genesets[]` and
  `facts.outputs[]` list project-relative files. Save the result through
  `GuidedSave`. Report reads the saved requests and tables.
- **Saved CSVs.** Under `results/pathways/<cell type>/`, the filenames
  use the same stems as Compare conditions, followed by `_up.csv`,
  `_down.csv` or `_gsea.csv`. The shared columns are `term_id`,
  `term_name`, `pvalue`, `p.adjust`, `Groups`, `Database` and
  `Version`. ORA also has `GeneRatio`, `BgRatio`, `FoldEnrichment`,
  `geneID` and `Count`. GSEA also has `setSize`, `enrichmentScore`,
  `NES` and `core_enrichment`. Display significance from `p.adjust`.

### Phase 6 and 7 handoff for the screens

- **Report.** Call `GuidedReport { project, render }` in
  [the daemon calls](../../crates/proto/src/lib.rs). `render: false`
  writes the source. `render: true` also makes HTML through Quarto.
  [`GuidedReportWritten`](../../crates/proto/src/guided.rs) gives the
  project-relative `file` (`report.qmd` or `report-N.qmd`) and
  optional `rendered` (the matching `.html`). Read `GuidedRead` for
  the Report step's `status: done`, `outputs` and optional `methods`.
  Show the same report actions as R. Use the methods from the record,
  including the version, CPU mode, pin and saved privacy wording.
  If Quarto is missing or rendering fails, the daemon sends the error
  and the record still contains the source. There is no separate report
  progress or comparison score to display.
- **GEO.** Use the existing `GeoLookup` and
  `GuidedCreateGeo { language: python, source: { kind: tenx }, … }`.
  `GuidedPythonReadiness` gives the readiness wording from phase 0.
  The project follows the same Python Guide requests through Report.
  The record keeps the GEO files and their source details, and the
  report includes the accession and download checksums.

## 11. Settled decisions this touches

Written into `docs/decisions/window.md`, with the date, once approved:
- **Python packages** (2026-11-19 and 2026-11-20 say conda-forge only,
  and conda-forge and bioconda for Sandhill's folder): "…except the
  pinned OmicVerse environment for guided single-cell analyses in
  Python, whose OmicVerse and a few packages come from PyPI with pip, at
  exact versions, shown and asked first like every install."
- **The single-cell analysis** (its eight steps, scop, the 2.5 and 5
  deviations, Remove red blood cells, propeller): begins "In R: …", and
  a paragraph for Python follows: OmicVerse's nine steps and defaults,
  the choice of language once at the start, tables shared and objects
  not.

## 12. Risks, and what is left out

- **OmicVerse changes fast and has one main group behind it:** about 27
  releases in a year, four in five days this month. Sandhill stays
  behind on purpose, and every move costs a round of pin tests.
- **PyDESeq2 release check.** The same-count comparison above shows
  close agreement in direction and fold change and more changed genes
  from Python. Juanjose can use the measurements to review the step
  before it ships. If the differences are too large, hold the step back.
- **scCODA** in OmicVerse expects the column named `condition`, and the
  wrapper's condition filter does not reach the model. Sandhill passes
  an object holding just the two conditions and checks the resulting
  sample rows, treatment indicator and cell counts before fitting.
- **Gene sets come from websites** (Stanford's repository, figshare,
  Enrichr) that can change or vanish. Phase 5 checks the reviewed file's
  size and hash, and keeps it in the project for future offline runs.
  A missing or different copy asks for a fresh review. GO is from 2021.
- **Two versions to keep in step.** Every later change to the
  single-cell steps is made twice, and the languages answer differently
  by design.

Left out: trajectories, RNA velocity, cell communication, metacells,
CITE-seq and multiome, spatial data, scVI and other deep-learning
correction, GPU modes, ambient-RNA removal, paired or multi-factor
designs, converting between `.rds` and `.h5ad`, and whole-study `.h5ad`
files from GEO as input (worth its own plan).

## 13. Juanjose's answers (2026-11-26)

1. **Package:** OmicVerse.
2. **Steps:** OmicVerse's own workflow and defaults, not R's eight.
3. **Doublets:** OmicVerse's default finder (its Python copy of
   scDblFinder).
4. **Compare conditions:** PyDESeq2, measured against R's DESeq2 before
   it ships.
5. **Choosing the language:** once, when the analysis starts, with
   "Start Again in…".
6. **Results across languages:** tables interchangeable, objects not,
   no conversion.
7. **Plot style:** OmicVerse's default look; nothing built here.
8. **The agents' guide:** stays "OmicVerse first", aligned with the
   guided steps.
9. **When:** after the look refresh.

## Questions for Juanjose, new with OmicVerse

1. **Where OmicVerse's own defaults pull apart.** Its functions, its
   tutorials and Sandhill's rules disagree in five places. For each, my
   recommendation:
   - Mitochondrial cutoff: 20%, as its tutorial (and R) uses, not its
     function's 15%.
   - Resolution: its tutorial's automatic chooser, shown with its curve
     and changeable, not a fixed 1.0.
   - Marker method: Wilcoxon, its tutorial's first call, with p-values;
     not COSG, its function's default, which in 2.4.3 has no p-values
     and ignores the choice of genes.
   - Changed genes: Sandhill's settled cutoffs, said before the test
     runs; not pyDEG's automatic fold-change cutoff, which depends on
     each cell type's data.
   - Pathways: only adjusted p-values, and the genes tested as the
     background; not OmicVerse's switch to raw p-values when 100 or fewer
     terms come back, nor all genes in the gene sets as the background.
2. **OmicVerse's usage report.** Recommended: stop it in the guided
   analysis's kernel by putting a do-nothing stand-in for that one module
   in place before OmicVerse loads, say so in R and Python and in the
   methods, and ask OmicVerse's authors for an off switch. Also: should
   Sandhill stop it in every Python kernel it starts, which would protect
   your own notebooks too? I recommend yes, with a line in R and Python
   saying so. Worth knowing now: Sandhill's existing OmicVerse test
   (`real_omicverse_all_stages…`) runs `ov.pp` in your own "omicverse"
   kernel, so if your version has this code, running Sandhill's tests
   already sends the report.
3. **Which Python runs a guided analysis, and pip in it.** Recommended:
   a separate, pinned `sandhill-omicverse` environment made on request,
   with OmicVerse and a few packages from PyPI through pip (the change to
   the conda-only rule in section 11). Your own "omicverse" environment
   can be chosen instead, with the version warning, and is never changed.
   The other choice, OmicVerse added to `sandhill-python`, would hold
   that Python's pandas and anndata back.
4. **Automatic cell type suggestions.** Recommended: OmicVerse's SCSA
   beside the signed-in AI helper's suggestions. It works offline after a
   one-time database download, knows human and mouse, needs no key, and
   its names take a click like the AI's. Not OmicVerse's AI annotators
   (gptcelltype, CellVote): they need a separate key and send the markers
   to outside AI services (Qwen by default).
5. **Testing whether cell-type shares changed.** Recommended: OmicVerse's
   default, scCODA, in its own part of phase 4 once its install size is
   known; until then, the shares figure only. scCODA reports credible
   changes rather than p-values, and brings pertpy and JAX.

## Juanjose's answers to the new questions (2026-11-26)

1. **Defaults that pull apart:** the recommended set (20% mitochondrial;
   the automatic resolution chooser, shown and changeable; Wilcoxon
   markers; Sandhill's settled cutoffs for changed genes; adjusted
   p-values with the tested genes as background).
2. **The usage report:** stop it in every Python session Sandhill starts
   (the Console, notebooks, guided analyses, agents' sessions), say so on
   R and Python and in a guided analysis's methods. Built now, ahead of
   the rest, since it reaches Juanjose's own OmicVerse use in Sandhill
   today. Asking OmicVerse's authors for an off switch: Juanjose writes to
   the author privately; Sandhill's side posts nothing (Juanjose,
   2026-11-26).
3. **Which Python:** a separate pinned `sandhill-omicverse` environment,
   with pip allowed for OmicVerse there (an exception to conda-only);
   Juanjose's own environment can be chosen instead, with a version warning,
   and is never changed.
4. **Name suggestions:** SCSA beside the AI helper's suggestions.
5. **Cell-type shares:** scCODA, in its own later part once its install
   size is measured; the shares figure only until then.
6. **The plan:** approved. Building starts after the look refresh.

## Screens (drawn 2026-11-27)

Section 9's screens, drawn in the built app's look (the look refresh as
built, the Guide and Welcome as they are in `app/src`), at real size, in
dark and light: `docs/design/ui/single-cell-python/screens-page.html`.
What each drawing settles:

1. **Choosing the language:** recommended, its own step in Start an
   Analysis after Single-cell RNA-seq ("Work in R or Python?"), two
   choices built like the page's others, each with one line saying what
   it needs (Python: sandhill-omicverse ready, not made yet with its
   size, or the person's own OmicVerse and its version), and a row that
   opens the plan's comparison. This changes sections 5 and 9, which put
   a "Work in: R / Python" row under the Single-cell RNA-seq choice; that
   row is drawn too, as the other answer (page question A). A GEO study
   asks with a "Work in: R / Python" row, built like its "Download on:"
   row. "Start Again in R…" (or Python) is a ☰ menu row, asked in a
   card; nothing is removed.
2. **Getting ready:** sandhill-omicverse is offered as its own row on
   R and Python, with "Make…"; the ask-first review shows what, why,
   size, free space, time, the tool and both commands (conda, then pip
   for OmicVerse), and the privacy line, before anything installs. Once
   made, its card reads "Ready for single-cell in Python", lists the
   pinned versions under its Ready for line and says they move only
   after Sandhill's tests. A person's own OmicVerse: 2.4.x runs with a
   note; older is refused with the reason and the pinned environment
   offered; a missing package is named; a wrapper kernel gets the
   settled "Protection not confirmed…" line word for word. The Single-cell
   in Python kit stays Scanpy for notebooks, with one line pointing to
   the guided analysis's own environment. Sizes, times and the tested
   list are placeholders until phase 0.
3. **The Guide:** the same Guide (rail, step page, footer, tiles,
   figures, buttons), nine steps, the header reading "Single-cell RNA-seq
   · Python, OmicVerse 2.4.3 · …". No new marks or colours: running is
   the footer's busy line, a failure is the reason in red, as in R.
4. **Quality check, Change...:** "Fixed cutoffs" (OmicVerse's own) or
   "Deviations in each sample" as pills; fewest counts 500, fewest genes
   250, most % mitochondrial 20; Remove doublets; no Remove red blood
   cells (% hemoglobin and % ribosomal shown, never used); the table
   names the doublet method that ran, "scDblFinder (Python)".
5. **Normalise:** variable genes 2,000, PCA dimensions 50, Correct for
   Sample Differences off at first; the result says every gene and its
   raw counts are kept, and shows the variable genes (each gene's mean
   against its residual variance) and the PCA elbow plot.
6. **Clusters:** "Choose Automatically" or "Set It" as pills; after a
   run, the chosen resolution as a tile, the stability curve (your cells
   against OmicVerse's null, the same data with each gene's values
   shuffled across cells, 0.2 to 1.5) as a figure, and a cell-cycle map.
   Clusters are numbered from 1, as in R.
7. **Marker genes:** Wilcoxon, so no method to choose; OmicVerse's dot
   plot; the "exploratory" wording kept.
8. **Name the clusters:** SCSA's suggestion and the AI helper's, each
   marked with where it comes from and taking a click; SCSA's database
   fetched once, asked first (its size is a placeholder until phase 0).
   (Page question B: both shown, or one at a
   time.)
9. **Compare conditions, Change...:** no method choice; PyDESeq2 is a
   line of text. Until scCODA is added, the shares figure says it has no
   test; with scCODA, "credible change" in its own words, no p-values.
10. **Pathways:** gene sets named with their year; the one-time download
    said before Run (the button reads "Download and Find Pathways"; the
    size is a placeholder until phase 0); for
    mouse, the limitation said plainly above the choices.
11. **Report:** as in R, in Python; the methods name OmicVerse, the
    environment, CPU mode and the privacy block.
12. **Figures:** UMAP, quality violins, the stability curve, the marker
    dot plot, volcano and shares drawn as OmicVerse 2.4.3 draws them,
    beside scop's R map: the reports will differ.

Python wordings to read before they ship (all on the page): the
language step's lines; "Starting Python…", "Checking cell quality…
finding doublets in stim1", "Choosing a resolution: 6 of 14 tried…",
"Waiting for Python."; "Missing Python packages: …"; "OmicVerse 2.3.2
is older than the guided analysis needs (2.4 or newer)."; "Tested with
OmicVerse 2.4.3; this Python has 2.4.1."; on Your samples, "OmicVerse
2.4.3 in sandhill-omicverse, the version Sandhill tested."; and the
Guide's check for a wrapper kernel, "Protection not confirmed for this
kernel (…): its launcher may drop Sandhill's OmicVerse block. The
methods will say so." (`docs/decisions/editor-and-kernels.md` settles
only the card's line and the methods lines, so the Guide's wording is
new); each step's explanation. The gene set sizes still need their phase.

## Juanjose's answers on the screens (2026-11-27)

1. **Where the language is chosen:** its own step in Start an Analysis,
   after Single-cell RNA-seq (sections 5 and 9 now say so).
2. **SCSA and the AI helper's name suggestions:** both shown, each marked
   with where it comes from.
3. **The screens:** build them as drawn.
4. **The two new Guide lines:** approved as worded: "OmicVerse 2.4.3 in
   sandhill-omicverse, the version Sandhill tested." on Your samples, and
   "Protection not confirmed for this kernel (…): its launcher may drop
   Sandhill's OmicVerse block. The methods will say so." for a wrapper
   kernel.
