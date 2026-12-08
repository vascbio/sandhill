# Enrichment choices and plots with PubOmixR

Juanjose, 2026-11-21. Status: approved by Juanjose (2026-11-21), with "greater
than" as the rule for changed genes in both Sandhill and PubOmixR.

Juanjose asked (2026-11-21) which thresholds the volcano plot and enrichment
use, whether users can change them, which gene sets enrichment uses,
whether GSEA is possible, and to use his R package PubOmixR
(https://github.com/vascbio/PubOmixR, MIT, public). His answers the same
day: he adds a `universe` argument to PubOmixR's over-representation
analysis; GO biological process is the default; g:Profiler is offered.

## What Sandhill does now

- Changed genes: adjusted p below 0.05 and |log2 fold change| at least 1.
  Explore a Table can change these (Cutoffs on the card); a guided
  analysis can't, because the Guide doesn't show that control.
- Pathways: over-representation only, clusterProfiler's `enrichGO` on all
  three GO ontologies together, from org.Hs.eg.db or org.Mm.eg.db
  (offline). Terms pass at adjusted p (Benjamini-Hochberg) below 0.05 and
  q below 0.2, gene sets of 10 to 500 genes. Higher and lower genes are
  tested apart, against every gene with an adjusted p. None of this can
  be changed.

## What the user sees

### Find changed genes (guided step 3)
- A line under the step says the cutoffs: "Changed: adjusted p below
  0.05 and more than 2-fold (|log2 fold change| above 1). Change…".
  Change… shows the two numbers to edit.
- Changing them redraws the volcano plots and makes Pathways out of date
  when it used over-representation (GSEA doesn't use them). DESeq2 isn't
  run again: the cutoffs only decide which genes count as changed.
- The volcano plot is PubOmixR's `vizVolcano`, with the same cutoffs, top
  genes labelled by symbol, and the counts of genes higher and lower.

### Pathways (guided step 4), and Explore a Table's Find Enriched Pathways
Each choice shows its default; a beginner can press Find Enriched
Pathways without changing anything.
- **Method:**
  - Over-representation with clusterProfiler (default). Tests the changed
    genes, higher and lower apart, against the genes tested.
  - Over-representation with g:Profiler. Says under it: "Sends the gene
    lists to the g:Profiler website (biit.cs.ut.ee); needs internet." Its
    background is also the genes tested.
  - GSEA with fgsea. Uses every tested gene, ranked by
    sign(log2 fold change) × -log10(p-value), so the changed-genes
    cutoffs don't apply; the step says so.
- **Gene sets:** GO biological process (default), GO cellular component,
  GO molecular function, KEGG pathways, Reactome, WikiPathways,
  transcription factor targets (TRANSFAC with g:Profiler; with the others
  PubOmixR uses MSigDB's GTRD sets, found while building), or the user's
  own GMT file (Choose a File…). Human and mouse, as now.
- **Cutoffs:** terms with adjusted p below 0.05 (default); gene sets of
  10 to 500 genes (default); "Merge similar GO terms" (PubOmixR's
  `simplify`, off by default, GO only).
- With several comparisons (step 3), it runs for each, as now.
- Plots, from PubOmixR's `vizEnrichment`: over-representation draws the
  side-by-side dot plot (higher and lower genes), with the divergent bar
  plot one click away; GSEA draws the GSEA volcano, with ridge and bar
  plots one click away.
- The step's sentence says what was found per comparison, as now ("GBM vs
  control: 12 terms for the genes higher and 4 for those lower"; for GSEA,
  "18 gene sets higher in GBM and 6 higher in control").

### The report
Its methods say the method, gene sets and where they came from (with the
download date, or the organism package's version), cutoffs, background,
the fgsea seed, and the PubOmixR version and commit. References are added
only for what was used: clusterProfiler, fgsea, g:Profiler, and PubOmixR
(its GitHub address).

## How it runs

- A new `enrich` template calls `PubOmixR::runEnrichment` with the choices
  above, `species` from the card's organism and `gene_col` the symbol
  column (Sandhill adds symbols to Ensembl and Entrez tables first, as it
  does for plots).
- **Background:** over-representation always passes the genes tested
  (those with an adjusted p) as the background. This uses Juanjose's new
  `universe` argument; until it exists, the template passes it through
  `...`, which PubOmixR already forwards to `enrichGO`, `enricher` and
  g:Profiler's `gost` (as `custom_bg`).
- **Same results every time:**
  - fgsea runs after `set.seed(1)`, written into the report's code.
  - Gene sets that are downloaded (KEGG, Reactome, WikiPathways and
    TRANSFAC, and GO for GSEA, through the `geneset` and `msigdbr`
    packages) are saved into the analysis folder as a GMT file of gene
    symbols, `results/genesets/<source>-<date>.gmt`, the first time.
    Later runs and the report use that file, so results don't change
    when the databases do, and they work offline.
  - GO over-representation with clusterProfiler keeps using
    org.Hs.eg.db or org.Mm.eg.db, offline; the report gives its version.
  - g:Profiler can't be saved this way: the report gives its database
    version (from `gost`'s answer) and says results may differ later.
- Results are written as CSV into `results/`, one file per comparison and
  direction (`gbm_vs_control_go_bp_up.csv`) or per comparison for GSEA,
  and recognised as enrichment tables, so Explore can plot them again.
- **Getting PubOmixR:** Getting Ready lists it, pinned to one commit, and
  installs it with `remotes::install_github("vascbio/PubOmixR@<commit>")`
  into the library the user picks, as a recorded job (the rule from
  2026-11-19). The packages it needs for the chosen method install on
  demand the same way: clusterProfiler and org.Hs.eg.db/org.Mm.eg.db as
  now; fgsea, gprofiler2, geneset or msigdbr only when a choice needs
  them, each with the usual "Needs fgsea · Install…" row.
- PubOmixR draws the volcano everywhere (Explore's Make Plots too), so it
  joins the packages for plots of results; Sandhill's own volcano code is
  removed.

## How it is built

- Proto: `QuickEnrichSettings` gains `method`, `sets`, `gmt`,
  `term_padj`, `min_size`, `max_size`, `simplify`; `QuickPackage` says
  where a package comes from (CRAN, Bioconductor or GitHub with a
  commit) instead of a yes/no for Bioconductor.
- Daemon: the `enrich` and `volcano` templates in
  `crates/daemon/assets/quick/quick.R`; gene set saving; recognition of
  PubOmixR's result tables (`recognise.rs`, with cases in
  `tests/fixtures/`); the methods and references in the report
  (`quick/guided.rs`); the GitHub install in the package plans.
- App: the cutoffs line in the Changed genes step; the Pathways choices,
  shared by the Guide and Explore; Getting Ready's PubOmixR row.
- Tests: the real-R guided test runs ORA with clusterProfiler on GO BP,
  and GSEA with fgsea on a small GMT file made in the test (so it needs no
  internet), checking the background used, the saved files, the same
  result on a second run, and the report text. Tests skip with a message
  when PubOmixR or a package is missing. g:Profiler and the downloads
  aren't tested automatically (they need internet); they get a manual
  check before shipping.

## Asked of PubOmixR (Juanjose)
1. A `universe` argument for over-representation, used by every backend
   (`enrichGO`, `enricher`, and `custom_bg` for `gost`). Agreed
   2026-11-21 and added the same day (PubOmixR 83d4c44), with the genes
   tested as its default. In the same commit: GSEA plots colour by the
   run's cutoff, term names keep their capitals ("Type I interferon"),
   and the author name gives "Juanjose".
2. One rule for "changed" (Juanjose, 2026-11-21): adjusted p below the
   cutoff and |log2 fold change| greater than the threshold, as PubOmixR
   already does. Sandhill changes from "at least" to "greater than"
   everywhere it counts or colours changed genes.
3. The volcano uses equal positive and negative log2 fold-change
   ranges by default. Sandhill passes the group names to `vizVolcano()` as
   `title_up` and `title_down` so each appears above its shaded region
   ("GBM", "control"; first "Higher in GBM", without "Higher in" since
   Juanjose, 2026-11-23), wrapped when too long for its region, and keeps the
   axis label "log2 fold change" (Juanjose, 2026-11-23). Sandhill now pins PubOmixR
   0.2.0 at `1e7a62d436b5a05e06d41926a9e14e6f94997f47` (2026-11-26), 0.3.0 at
   `44f1a001d617df233f059cff9b498b7e0af682b2` (2026-12-07; `base_size` and the
   pathway plots' colours, `docs/design/figure-options-plan.md`), 0.3.1 at
   `3a34eab3467e8a726450da69719a2373bfaa34a1` the same day (colour-bar
   labels that never repeat, both group names on every volcano, and the size
   legend's title and count keys; Q916), 0.3.2 at
   `4dc6baad2f52792e798101dec4afa5a4779aa6a6` the same day (the
   volcanoes' up and down counts in plain type, not bold), 0.3.3 at
   `e85496457dc722779acdc8238b7e37dd914d5be1` the same day (no bold text
   in any figure), and 0.3.4 at `f68ddbfc3d6170f86602df5400e0e0707a52255a`
   since the same day (colour bar tick labels that never touch, GSEA bars
   and ridges coloured by direction, Q930, and the ridge plot's names
   whole beside its panel).
   On the R and Python page, choose the R environment, open Updates, and
   select Update for PubOmixR. Restart the R session before drawing again.

## What could make this wrong
- Downloads need internet the first time a database is used; offline, the
  step says so and suggests GO, which works offline.
- KEGG's data have their own terms of use (free for academic use); the
  gene set choice says "KEGG (academic use)".
- PubOmixR is not on CRAN or Bioconductor: a commit Sandhill pins must
  stay on GitHub. Pinning means PubOmixR updates reach Sandhill only when
  the pin moves, which is a Sandhill change.
- fgsea's p-values for very strong gene sets are estimates; the seed
  makes them repeat but not exact.

## Checks before it ships
- The tests above pass.
- A manual run on Juanjose's GBM analysis: ORA with GO BP (offline), GSEA with
  Reactome (downloads once, then offline), and g:Profiler, each giving a
  report that renders.
- Juanjose reads the new texts: choice labels, the g:Profiler warning, the
  sentences and the methods.
