---
name: scrna-scanpy
description: Continue a Sandhill Python single-cell analysis from saved Guide files, or use the same OmicVerse 2.4.3 methods in visible code with preserved raw counts and human-reviewed names.
license: GPL-3.0-or-later
metadata:
  author: Sandhill contributors (AI-assisted original text)
  revision: "2026-11-27.1"
  review-status: awaiting_human_domain_review
  reviewer: none
  review-date: none
---

# Python scRNA-seq: OmicVerse first

**Awaiting human domain review. Not a default recommended guide.** AI review is not independent biological validation. The stable discovery ID remains `scrna-scanpy`; it does not mean Scanpy takes priority over OmicVerse.

## Scope and prerequisites

Read `.sandhill/analysis.json` first. If it records a Python single-cell analysis, read the status, methods and output files of the last completed Guide step. Continue from those files with the selected Python kernel. The Guide saves `results/sc_filtered.h5ad`, `results/sc_normalised.h5ad`, `results/sc_clustered.h5ad`, `results/sc_markers.csv` and `results/sc_named.h5ad` in order. The clustered and named objects have raw counts in `layers['counts']`, log expression for all kept genes in `X`, cluster IDs in `obs['cluster']`, and the UMAP in `obsm['X_umap']`. Leave the Guide's results in place.

For requested work by hand, start with **OmicVerse 2.4.3**, the version in `sandhill-omicverse`, with the same methods as the Guide. Use the user's selected Python kernel and inspect what it has. Ask before any install or download. Use Scanpy for 10x input or an explicit interface that OmicVerse lacks. Record actual versions and CPU mode. PBMC references apply to appropriate human PBMC data.

Use authorized read-only source data, unique cell and gene IDs, known species and ID type, and documented raw counts. Keep a separate source `.h5ad` when the checker needs source-backed retained-count checks. Save new files for completed work by hand.

## Required questions

What is the descriptive question? Which file/device/session/object? Which counts layer, and how do we know it is raw? Has it been normalized/logged? What species, ID mapping, chemistry, samples, donors, conditions and biological replication? What QC decisions are justified by distributions? Is mitochondrial mapping known? What doublet/ambient-RNA assessment is feasible? What output and independent validation are available? Inspect project facts first; do not infer provenance from integer-looking values.

## Workflow

Read [references/workflow.md](references/workflow.md) for visible code and exact checkpoint calls. Retrieve `bio-results-review` resources `references/pbmc-markers.md` and `references/checkpoints.md` for evidence tables and the shared contract.

1. Record study design, inputs/processing history and limitations; PBMC3k is one healthy donor, not treatment evidence. Inspect source, dimensions, IDs, sparse counts, metadata and actual versions. Declare `counts_source.kind: raw_counts`, `processing_state: raw`, layer and provenance. Keep counts unchanged; `.raw` is not automatically raw counts.
2. Create the analysis with this guide/current digests, actual session, object and absolute document/input paths. Request `input` before filtering. If raw counts are missing/contradictory or matrix/metadata mapping fails, stop this workflow. Technical failure cannot be fixed by relabeling normalized values as counts.
3. Use OmicVerse Quality check with the chosen cutoffs. The Guide starts at 500 counts, 250 genes and 20% mitochondrial, with Python scDblFinder per sample. Record the reasons for exclusions and request `qc` before normalizing. Keep hemoglobin and ribosomal shares descriptive.
4. Use OmicVerse preprocess, scale, PCA, neighbors, Leiden and UMAP as shown in the reference. Preserve sparse counts and full log expression, and scale a bounded copy of the variable genes. Harmony starts off. Report the chosen resolution, including the stability comparison if it was automatic.
5. Use OmicVerse's Wilcoxon markers on the log values of every kept gene. Use adjusted p-values and reproducible detection fractions for each cluster. Markers found after clustering are exploratory.
6. Send name suggestions through Sandhill's `quick_suggest` with `cluster_names`. Use at least two actual top markers per named cluster from `quick_state`, or use Unknown. Local SCSA is a separate Guide suggestion. Wait for the person to accept either suggestion. Keep uncertain and conflicting evidence visible.
7. Save a new `.h5ad`, marker and annotation tables, QC/UMAP/marker figures, visible code, versions, parameters, seeds and rationale. Request `result`; inspect the actual program report and required failures/not_checked items. Reopened-object consistency is required, not just an in-memory success.

## Checkpoints and prohibited claims

`input`, `qc`, `result` are explicit checks in the selected idle session; reading a guide does not execute them. Ask/Plan may only read guides/history. Keep scientific judgment pending after technical pass. No single-donor disease/treatment inference, cell-as-donor pseudoreplication, UMAP-distance-as-lineage proof, universal QC cutoffs, automatic cluster-number labels, unsupported accuracy claim or fabricated runtime provenance. Do not write fake `uns` metadata to satisfy checks. Missing recorded runtime evidence must remain `not_checked`. Later runs/files/kernel changes require fresh checks; exports are not authoritative pass evidence.

Use the Guide's **Compare conditions** step for changes within a cell type. It uses named cell types, sample-level counts and PyDESeq2 with biological replicates. For shares, report scCODA's reference and credible changes when the optional add-on ran. Otherwise describe the figure as an untested summary. Keep `ov.single.DEG` and OmicVerse's external AI annotators out of this workflow.

## Sources, revision and authorship

Original text, **2026-11-27.1**, **Sandhill contributors (AI-assisted)**. Human domain review remains pending. The [OmicVerse 2.4.3 release](https://pypi.org/project/omicverse/2.4.3/), the installed pin and Sandhill's tested Guide steps define the Python calls.
