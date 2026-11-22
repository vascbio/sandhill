# Single-cell analysis with scop

Juanjose, 2026-11-22. Status: approved by Juanjose (2026-11-22), with these
answers to the questions at the end: scop in every step where it has a
function (1); scop's own outlier rule with a fixed 20% mitochondrial
cutoff, plus doublets (2); scop's figures in D3 colours (3); scop's
`RunEnrichment` for Pathways (4); propeller tests the shares (5).

Settled while writing the contract (2026-11-22, from scop 0.9.2's code):
- Quality check: `RunCellQC` with `split.by = "sample"`, scop's outlier
  rules (log10 counts and genes 2.5 deviations below or 5 above each
  sample's median, and its genes-for-counts rule), percent mitochondrial
  above 20, and doublets by scDblFinder. Change Cutoffs… can change the
  2.5, the 5, the 20, turn doublets off, and set a fewest genes or counts;
  scop's fixed 3000 counts and 1000 genes are never used.
- Compare conditions: scop's DESeq2 has no apeglm shrinking and its limma
  no quality weights, so Change… offers the method (DESeq2, edgeR, limma)
  and the cutoffs only. It saves `results/sc_compared.rds`, with scop's
  results inside, which Pathways reads.
- Pathways: `RunEnrichment` (over-representation) or `RunGSEA` per cell
  type and comparison, the genes higher and lower apart, with scop's gene
  sets (GO BP first; GO CC, GO MF, KEGG, Reactome, WikiPathways, TRRUST).
  The sets used are saved in `results/genesets/`, as bulk does, so the
  report can be run again without downloading.
- The shares: `RunProportionTest` with propeller when every condition
  has 2 samples; otherwise the shares figure only, as before.

Built on 2026-11-22. Getting Ready installs thisutils (0.5.4, commit
6a1fc8e) and thisplot (0.4.7, fe560df) pinned, then scop (b889fd7)
without moving them: scop's own GitHub Remotes are unpinned and would
otherwise install whatever is newest. scop's GSEA needs enrichit 0.2.7 or
newer (Juanjose's R has 0.2.0); the step says so when it is older. Results:
PBMC3k kept 2,419 of 2,700 cells, 101 of them doublets (3.7%; scop's
rate 2.7%); Kang et al. 2018 CD14+ monocytes, 1,137 genes higher and 882
lower when stimulated, ISG15 log2 fold change 7.18 and IFI6 4.52,
propeller no clear change in their share (adjusted p 0.93), and GO BP's
top term higher "defense response to virus".

Juanjose asked (2026-11-22): "For the single cell analysis, use scop"
(<https://github.com/mengxu98/scop>).

## What scop is

An R package for single-cell and spatial analysis by Meng Xu and others,
built on Hao Zhang's SCP, for Seurat v5 objects. GPL-3, as Sandhill is.
It is installed from GitHub; there are no numbered releases. Juanjose's R has
0.9.2 at commit b889fd7 (2026-11-21), the newest.

Checked on this Mac (scop 0.9.2), the functions a guided analysis would
use:
- `RunCellQC`: doublets (scDblFinder by default, or scds), outliers by
  median absolute deviations, and cutoffs on counts, genes,
  mitochondrial and ribosomal percent, per sample with `split.by`.
- `RunStandardWorkflow`: normalising, variable genes, PCA, neighbours,
  clusters and UMAP, with a seed.
- `RunIntegration`: joining samples, Harmony among a dozen methods.
- `RunDEtest`: marker genes (Wilcoxon), and, with `sample_col` and
  `condition_col`, the test per cell type on each sample's summed counts
  (DESeq2, edgeR, limma or dream). It leaves out samples with fewer than
  10 cells and skips a cell type without 2 samples per condition: the
  same rules as Compare conditions.
- `RunProportionTest`: whether a cell type's share changed between
  conditions (propeller, scCODA, Milo or a permutation test).
- Figures: `CellDimPlot` (UMAP), `CellStatPlot` (shares),
  `FeatureStatPlot` (violins), `GroupHeatmap`, `VolcanoPlot`; its 229
  palettes include D3's.

## What it changes

The steps, the files between them (`results/*.rds`), the checks, the
sentences and what the app shows stay. Inside each step, scop's
functions replace Sandhill's own Seurat code, so the report's code
becomes a few scop calls:

| Step | Now | With scop |
|---|---|---|
| Your samples | Seurat reads each matrix | the same (scop has no reader of its own) |
| Quality check | Sandhill's 3-MAD cutoffs; doublets not checked | `RunCellQC` per sample: doublets found with scDblFinder and removed, the cutoffs of question 2 |
| Clusters | Seurat calls; Harmony through `IntegrateLayers` | `RunStandardWorkflow`, or `RunIntegration` with Harmony; the same 30 dimensions, resolution 0.5 and seed recorded |
| Marker genes | `FindAllMarkers` | `RunDEtest` with the same rules (positive, 25% of cells, log2 fold change 0.25) |
| Name the clusters | the user's names and the AI's suggestions | unchanged |
| Compare conditions | Sandhill sums the counts, then the bulk template | `RunDEtest` per cell type with DESeq2 (or edgeR, limma), the same 10-cell and 2-sample rules |
| Pathways | PubOmixR | question 4 |

- The Quality check's table gains a Doublets column, and the "Doublets
  weren't checked" warning goes away. Doublets are found in each sample
  on its own, before any other cell is removed, as scDblFinder's authors
  advise.
- Getting Ready offers scop, pinned to a commit as PubOmixR is, and
  scDblFinder (Bioconductor), which Juanjose's R lacks. Sandhill never calls
  scop's `PrepareEnv`: nothing here needs its Python environment.
- The methods name scop and its commit, with R's `citation("scop")`
  (Meng X, Zhu H, Li Y, Zhang H, 2026), scDblFinder (Germain et al.
  2021, F1000Research 10, 979) and the others used.

## What could make this wrong

- **scop's default cutoffs would remove most cells.** `RunCellQC` keeps
  only cells with at least 3000 counts and 1000 genes unless told
  otherwise. PBMC3k's median cell has 2197 counts and 817 genes: only
  534 of its 2700 cells have 1000 genes. Sandhill always sets these
  cutoffs (question 2) and never runs `RunCellQC` with its defaults.
- **scop changes fast.** Eight changes from 2026-11-11 to 2026-11-21, two
  of them reorganising its code, and no numbered releases. Sandhill pins
  a commit, moves to a newer one only on purpose, and checks it with the
  real-R tests (the made-up data, PBMC3k and Kang et al. 2018).
- **Its many methods aren't all tested,** as its own README says ("a
  successful package check does not establish that every backend has
  executed"). Sandhill uses a few, each covered by its tests.
- **Results will move a little,** with doublets removed and scop's
  normalising and clustering defaults. The tests check what matters (the
  planted genes, ISG15 and IFI6 in stimulated monocytes), not exact
  numbers.

## How it is built

- `crates/daemon/assets/quick/quick.R`: the `sc_*` templates call scop;
  the checks, facts and sentences stay as they are.
- `crates/proto/src/guided.rs`: `ScCutoffs` gains whether to remove
  doublets, and the Quality facts their number per sample.
- `crates/daemon/src/quick/setup.rs`, `crates/proto/src/install.rs`:
  scop pinned and scDblFinder in Getting Ready.
- `app/`: the Doublets column and the "Remove doublets" choice in Change
  Cutoffs….
- Tests: the existing real-R single-cell tests, run again with scop; on
  PBMC3k, the share of doublets found is close to the rate scop gives
  scDblFinder (`db_rate`: 1% per 1000 cells in a sample).

## Not included

- scop's automatic cell type naming (SingleR, CellTypist, KNNPredict):
  each needs a reference dataset to download, and CellTypist needs
  Python. Names stay the user's, with the AI's suggestions.
- Anything that needs scop's Python environment (RNA velocity, PAGA,
  CellRank, scVI).
- Bulk RNA-seq, which stays as it is.

## Questions for Juanjose

1. **How far scop goes:** every step where scop has a function, as in the
   table (recommended), or only the doublets in the Quality check, with
   Sandhill's own code elsewhere.
2. **Quality cutoffs:** Sandhill's (3 median absolute deviations below
   each sample's median genes and counts, above for mitochondrial
   percent) given to `RunCellQC`, plus its doublets (recommended); or
   scop's own outlier rule (2.5 deviations below, 5 above, on counts and
   genes) with a fixed 20% mitochondrial cutoff.
3. **The figures:** scop's own (`CellDimPlot`, `CellStatPlot` and the
   others) in D3 colours (recommended), or Sandhill's figures in the bulk
   look as now.
4. **Pathways:** PubOmixR, as in bulk (recommended), or scop's
   `RunEnrichment`.
5. **Test whether shares changed:** add `RunProportionTest` with
   propeller (Phipson et al. 2022, Bioinformatics 38, 4720) to Compare
   conditions when each condition has 2 samples (recommended), or keep
   the shares figure only, as decided on 2026-11-22.
