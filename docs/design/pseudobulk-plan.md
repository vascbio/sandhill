# Compare conditions in a single-cell analysis (pseudobulk)

Juanjose, 2026-11-22. Status: approved by Juanjose (2026-11-22) with the
recommended answers to section 6: cells grouped by their names, Pathways
for every compared cell type with changed genes, one sample in a
condition explained with the shares figure only, and the real-data check
on Kang et al. 2018.
Built on 2026-11-22. The Kang et al. 2018 check: 16 samples (8 people,
stimulated or not), 24,679 cells; in stimulated CD14+ monocytes ISG15 was
higher by log2 fold change 7.14 (adjusted p 2e-48) and IFI6 by 4.44
(2e-22); CD8 T cells were not compared, only one control sample having 10
of them. ScCompare's facts also list the files it wrote (`outputs`).

Follows `docs/design/guided-analysis-plan.md`, section 8, where this was
left for after phase 3: "Comparing conditions within single-cell
clusters (pseudobulk). It needs at least two samples per condition."

## Why

After naming the clusters, the next question in most single-cell
experiments is "what changed in each cell type between my conditions?",
for example "which genes go up in monocytes after treatment". Testing
cell against cell answers it wrongly: the cells of one person are not
independent, so such tests call thousands of genes changed that are not
(Squair et al. 2021, Nature Communications 12, 5692). The accepted way
is to add up each sample's cells of a cell type into one column of
counts, then compare the samples as a bulk RNA-seq analysis does. The
bulk analysis is built and tested, so this reuses it.

## Words

- **Pseudobulk:** the counts of all of one sample's cells of a cell type,
  added up into one column, as if that cell type had been sequenced in
  bulk. The word appears only in the methods paragraph and the code;
  the Guide says "Compare conditions".
- **Cell type:** a name given in Name the clusters.

## 1. What the user sees

Two new steps in a single-cell analysis, after Name the clusters and
before the Report: **Compare conditions** and **Pathways**.

### 1.1 Compare conditions
- **When it can't run:**
  - All samples are in one condition, or have none: "Your samples are all
    in one condition, so there is nothing to compare. Give each sample
    its condition in Your samples to compare them." The analysis goes on
    to the Report without this step and Pathways.
  - A condition has one sample: what happens is question 3.
- **Before it runs,** it says what it compares, as bulk does: "Compares
  treated vs control in each cell type." With three or more conditions,
  each against the reference (the first condition in Your samples).
- **How it works,** in the step's explanation: "Each sample's cells of a
  cell type are added up, so each sample counts once. The test compares
  samples, not cells, because cells from one person are not
  independent."
- **The rules, each said in the result:**
  - cells are grouped by question 1's choice;
  - a sample with fewer than 10 cells of a cell type is left out of that
    cell type (10 is the default of `min_cells` in muscat's `pbDS`,
    Crowell et al. 2020, Nature Communications 11, 6077);
  - a cell type is compared only when every condition still has at
    least 2 samples; the others are listed as not compared, with the
    reason ("B cells: only 1 treated sample has 10 or more of them").
- **The test:** Find Changed Genes on each cell type's summed counts,
  with its defaults: DESeq2, design `~ condition`, the cutoffs and the
  "greater than" fold-change rule of the bulk analysis. Change… opens the
  same choices as bulk's step 3 (method and cutoffs). Its code is the
  bulk template's, unchanged.
- **The result:**
  - a sentence from the numbers: "In 5 of 7 cell types: most changed in
    CD14 monocytes (312 genes higher, 198 lower in treated)";
  - a summary table, opened in the Data Explorer: per cell type and
    comparison, the samples in each condition, the cells, genes tested,
    genes higher and lower, or why it wasn't compared;
  - each cell type's table of changed genes, a click away from its row;
  - figures:
    - genes higher and lower per cell type, as bars;
    - a volcano per cell type and comparison, in the bulk look ("Higher
      in treated" over each half);
    - a PCA of the summed samples, one panel per cell type, coloured by
      condition: do the samples group by condition?
    - each sample's share of each cell type, as stacked bars (to look
      at only, no test).
- **Checks,** warnings, never a stop:
  - cell types not compared, and why;
  - in a cell type, a sample more like the other condition than its
    own (the bulk Quality check, on its summed counts);
  - always: "Genes changed in a cell type say what changed inside those
    cells. A change in how many cells there are of a type is not tested
    here; the shares figure only shows it."

### 1.2 Pathways
PubOmixR's enrichment, as in bulk step 4, with the same choices (ORA
with GO BP first; KEGG, Reactome, the others, or GSEA). Which cell types
it runs for is question 2. Each cell type and comparison gets its tables
and its dot plot.

### 1.3 Report
- Compare conditions: the summary figure and table, then a heading per
  cell type, with its volcano and the first rows of its table.
- Pathways: a heading per cell type and comparison, as in bulk.
- Methods: the summing, the 10-cell and 2-sample rules, the cell types
  left out, the test and its design, package versions; citations from R
  `citation()` (DESeq2, Seurat, PubOmixR and its methods), plus Crowell
  et al. 2020 for the 10-cell rule.

## 2. How it runs

As the other steps: each reads files, never objects in memory.
- From `results/sc_named.rds`: the raw counts (the `counts` layer, its
  sample layers joined) summed per sample and cell type with a sparse
  matrix product, the same sums as Seurat's `AggregateExpression`.
- Written to `results/pseudobulk/`:
  - per cell type: `<cell type>/counts.csv`, `<cell type>/samples.csv`,
    and the bulk template's outputs (`changed_<comparison>.csv`, the
    normalized values);
  - `summary.csv`, the summary table.
- Each cell type then runs the bulk Find Changed Genes template on its
  own files. Cell type names become folder names with anything other
  than letters, digits, `-` and `_` turned into `_`; two names that end up
  the same get `_2`.
- An analysis made before this change gains the two steps, not run, when
  it opens.
- Renaming clusters makes both steps out of date, as other changes do.

## 3. How it is built

- `crates/proto/src/guided.rs`: `GuidedStepId::Compare` ("Compare
  conditions"); the single-cell steps gain Compare and Pathways.
- `crates/proto/src/quick.rs`: `QuickRequest::ScPseudobulk { input,
  group_by, min_cells, settings, output }`; its facts are the summary rows.
- `crates/daemon/assets/quick/quick.R`: `sc_pseudobulk` (summing,
  rules, the summary, the shares and PCA figures), then the existing
  `differential` per cell type; the volcano and bars from the bulk
  plotting code.
- `crates/daemon/src/quick/guided.rs`: the steps, the out-of-date rules,
  the report sections; adding the steps to older analyses.
- `app/src/quick/single_cell.rs`, `app/src/view/quick/single_cell.rs`:
  the two steps in the Guide, reusing bulk's Change… and Pathways
  choices.
- About eight files, all in places phase 3 already uses.

## 4. Checks

- A daemon test with a real R kernel (skipped, with a message, without R,
  Seurat or DESeq2) on a made-up 10x dataset of two conditions with 2
  samples each, where a few genes are made higher in one cell type of
  the treated samples. It checks:
  - those genes come out higher in that cell type, and not in the
    others;
  - a cell type with too few cells in one sample is listed as not
    compared, with its reason;
  - one sample per condition behaves as question 3 says;
  - PBMC3k, a single sample, says there is nothing to compare;
  - the files, `analysis.json` statuses, and the report sections;
  - Pathways runs for the cell types question 2 says.
- App tests without a window: the steps appear only in single-cell
  analyses, in order; an older analysis gains them; the step stops with
  its reason when it can't run.
- If Juanjose agrees (question 4): a check on real data, Kang et al. 2018
  (Nature Biotechnology 36, 89): blood cells of 8 people, stimulated with
  interferon beta or not. Interferon genes such as ISG15 and IFI6 must
  come out higher in stimulated monocytes. It downloads the data and
  installs nothing into Juanjose's R (a temporary library if a package is
  missing).
- Juanjose reads the step texts before it ships.

## 5. Not included

- **A test of whether a cell type's share changed** between conditions
  (for example propeller or scCODA). The shares figure shows them only.
- **Other factors** such as donor, batch or sex: Your samples records the
  condition alone, so the design is `~ condition`. Paired designs (the
  same person before and after) come later.
- **Subclustering a cell type,** and comparisons between two cell types.

## 6. Questions for Juanjose

1. **Group cells by:** the names from Name the clusters, with clusters of
   the same name added together and each "Unknown" cluster kept apart
   (recommended), or by cluster number.
2. **Pathways runs for:** every compared cell type with changed genes
   (recommended), or only the cell types the user ticks.
3. **With one sample in a condition:** explain why it can't test and
   show only the shares figure (recommended), or also offer a cell
   against cell comparison marked "exploratory, not a test".
4. **A check on real data** (Kang et al. 2018), downloaded once: yes or
   no.
