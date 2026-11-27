# Visible OmicVerse-first Python workflow

Revision 2026-11-27.1; Sandhill contributors (AI-assisted); **awaiting human domain review; reviewer/date none**. These are user-visible analysis cells, not code that guide discovery runs. Use actual project paths/session IDs; obtain authorization before executing analyses, creating raw snapshots or downloading anything. No data-download or environment-install call is included.

## Continue a Guide analysis

Read `.sandhill/analysis.json` and reopen the last completed step's saved output. For a clustered or named object the checker accepts `layers['counts']` for declared raw counts, `X` for log expression, `obs['cluster']` for clusters, and `obsm['X_umap']` for embeddings. The Guide's marker CSV supplies exploratory Wilcoxon summaries. Independently checking marker p-values also needs the full ranked family and measured expression evidence described below. Missing evidence remains `not_checked`. Never add invented runtime metadata to a saved object.

## 1. Input and record

For an existing raw AnnData `.h5ad`, read it with `anndata.read_h5ad` and inspect its documented counts layer. Do not assume `X` or `.raw` is counts. The example requires a real `counts` layer and human-symbol human PBMC data. For local authorized 10x input, use `scanpy.read_10x_mtx` or `read_10x_h5` in a visible import cell, explicitly declare the source provenance, put the raw sparse matrix in `layers['counts']`, and save a **new** raw `.h5ad` before the input checkpoint. Retain the original 10x files as source files too. This is a local format conversion, not independent proof of upstream provenance. Preserve metadata before writing the raw snapshot; source correspondence compares it with the live object.

10x symbols can be duplicated. If symbols are the chosen labels, import with `make_unique=False`, preserve `adata.var['original_symbol'] = adata.var_names.astype(str)` and the supplied `gene_ids`, then explicitly approve and record `adata.var_names_make_unique()` as **label disambiguation**, not new genes. Keep the mapping in the raw snapshot before baseline creation. Alternatively retain stable gene IDs as the index and use a reviewed symbol mapping for markers/mitochondrial genes. Never silently deduplicate, aggregate or discard features.

```python
from pathlib import Path
from importlib.metadata import version
import anndata as ad
import numpy as np
import pandas as pd
from scipy import sparse
import omicverse as ov
import scanpy as sc

# Use the current project's actual authorized raw_file path, not a tutorial download.
adata = ad.read_h5ad(raw_file)
if 'counts' not in adata.layers:
    raise ValueError('Declare and preserve the actual raw count layer before proceeding')
if not sparse.issparse(adata.layers['counts']):
    raise ValueError('This example requires sparse counts; inspect storage without densifying')
if not adata.obs_names.is_unique or not adata.var_names.is_unique:
    raise ValueError('Resolve identifier correspondence with source; do not silently rename IDs')
versions = {p: version(p) for p in ('omicverse', 'scanpy', 'anndata', 'numpy', 'scipy')}
print(versions)
print(adata.shape, list(adata.layers), list(adata.obs.columns))
```

`raw_file`, `project`, `session`, `documents` and `goal` below are actual values obtained from the current project. `design` contains donor/sample/condition declarations and biological replication; use the study-design guide to draft it. No expression is accepted as the `object`: it is exactly `adata`. Use the pinned OmicVerse 2.4.3 calls. Record the version actually used.

```text
guide = get_bio_guide({"id":"scrna-scanpy"})
spec = {
  "workflow":"scrna", "guide_id":"scrna-scanpy",
  "guide_digest":guide.digest, "checker_digest":guide.checker_digest,
  "goal":goal, "session":session, "object":"adata",
  "source_files":[raw_file], "documents":documents,
  "species":"human", "gene_id_type":"symbol",
  "counts_source":{"kind":"raw_counts","processing_state":"raw","layer":"counts",
                   "provenance":raw_count_provenance},
  "design":design,
  "parameters":{"seed":42}
}
# For these actual human PBMC data, design must explicitly include tissue:'PBMC'.
# Do not add that declaration for other tissues merely to enable named annotations.
record = begin_analysis({"project":project,"spec":spec}).analysis
check_analysis({"project":project,"analysis":record.id,"checkpoint":"input","details":{}})
```

If source counts live in `X`, declare `details.source_counts_layer: "X"` for the input check; do not use this to hide a mismatch. For Ensembl IDs supply actual input `details.mito_gene_ids` with nonempty `details.mito_source` from a verified species-specific mapping and preserve versioned IDs. This mapping overrides prefixes and is persisted in the authoritative baseline for QC/result. Absence of mapping is a stop/unknown condition for mitochondrial QC.

## 2. QC with explicit human decisions

Inspect the sample QC distributions from raw counts. If the mitochondrial mapping is unknown, record that. Use the chosen OmicVerse settings on a copy with `obs['sample']` and raw counts in `X` and `layers['counts']`. The Guide's defaults are below. The alternate `mode='mads'` uses five median absolute deviations per sample. Keep the actual doublet calls and scores before filtering and check the recorded method. The Guide stops for a fallback in the pin and warns of the actual method in a person's own Python.

```python
ov.settings.mode = 'cpu'
ov.plot_set(verbosity=3, dpi=80, facecolor='white', ipython_format='retina',
            dpi_save=300, scanpy=True, fontsize=14, show_monitor=False)
filtered = ov.pp.qc(
    adata.copy(), mode='seurat', min_cells=3, min_genes=200, nmads=5,
    max_cells_ratio=1, max_genes_ratio=1, batch_key='sample', doublets=True,
    doublets_method='scdblfinder', filter_doublets=True, path_viz=None,
    tresh={'nUMIs': 500, 'detected_genes': 250, 'mito_perc': 0.20},
    mt_startswith='auto', mt_genes=None, ribo_startswith=('RPS', 'RPL'),
    ribo_genes=None, hb_startswith='^HB[^(P)]', hb_genes=None, use_gpu=False,
    batch_wise_mad=None, backend='cpp')
```

For the independent QC checkpoint, compare the source and retained raw counts and record exact removed identifiers and reasons. The example below shows how to record an explicitly requested manual threshold, separate from the OmicVerse filtering above. Scanpy's `calculate_qc_metrics` with `layer='counts'`, `percent_top=None`, `log1p=False` and the reviewed `qc_vars=['mt']` supplies the checker's percentage-scale columns if needed. OmicVerse's `mito_perc` is a fraction.

Use a reviewed threshold list with canonical metrics `total_counts`, `n_genes`, `pct_mito`, numeric `min`/`max` bounds and nonempty `reason`. Values are project decisions, not generated to reproduce a tutorial cell count. The function keeps exact exclusion identities and reasons; it performs no gene filtering beyond the explicit zero-detection rule.

```python
def apply_qc(adata, thresholds, exclusion_file):
    cols = {'total_counts':'total_counts', 'n_genes':'n_genes_by_counts',
            'pct_mito':'pct_counts_mt'}
    keep = np.ones(adata.n_obs, dtype=bool)
    rows = []
    reasons = [[] for _ in range(adata.n_obs)]
    for rule in thresholds:
        values = adata.obs[cols[rule['metric']]].to_numpy()
        ok = np.isfinite(values)
        if 'min' in rule:
            ok &= values >= rule['min']
        if 'max' in rule:
            ok &= values <= rule['max']
        for i in np.flatnonzero(~ok):
            reasons[i].append(rule['reason'])
        keep &= ok
    for i in np.flatnonzero(~keep):
        rows.append({'axis':'cell', 'id':str(adata.obs_names[i]), 'reason':'; '.join(reasons[i])})
    adata = adata[keep].copy()
    keep_gene = np.asarray((adata.layers['counts'] > 0).sum(axis=0)).ravel() > 0
    rows.extend({'axis':'gene', 'id':str(g), 'reason':'No detected counts after cell QC'}
                for g in adata.var_names[~keep_gene])
    adata = adata[:, keep_gene].copy()
    # Recompute after gene filtering: denominators now refer to retained genes.
    sc.pp.calculate_qc_metrics(adata, qc_vars=['mt'], layer='counts',
                               percent_top=None, log1p=False, inplace=True)
    pd.DataFrame(rows, columns=['axis','id','reason']).to_csv(exclusion_file, index=False, mode='x')
    return adata

# thresholds are the explicit reviewed rules; exclusion_file is a new absolute CSV path.
adata = apply_qc(adata, thresholds, exclusion_file)
```

```text
qc_details = {
  "qc_metrics":{"total_counts":"total_counts","n_genes":"n_genes_by_counts","pct_mito":"pct_counts_mt"},
  "qc_thresholds":thresholds, "qc_exclusions_file":exclusion_file,
  "doublets":{"status":"not_performed","reason":"No authorized doublet method has been executed; high-count filtering does not exclude all doublets."}
}
check_analysis({"project":project,"analysis":record.id,"checkpoint":"qc","details":qc_details})
```

If a doublet method is actually run, replace the declaration with its method, parameters and evidence; do not mark doublets excluded just to silence a warning. Stop on failed retained-count/source correspondence.

## 3. Normalization, HVGs, PCA and graph

Use the Guide's Normalise step when it is available. For a manual workflow use the same CPU calls and keep every kept gene in the output. The following are the calls on the working objects. Use the recorded species, use up to 2,000 available variable genes and reduce dimensions if there are too few variable genes or cells.

```python
work = ov.pp.preprocess(
    working_counts, mode='shiftlog|pearson', target_sum=500_000, n_HVGs=features,
    organism=species, no_cc=False, batch_key=None, identify_robust=True,
    exclude_highly_expressed=True, backend='cpp')
ov.pp.scale(part, max_value=10, layers_add='scaled', to_sparse=False,
            use_implicit_centering=False, backend='cpp', zero_center=True)
ov.pp.pca(part, n_pcs=dims, layer='scaled', inplace=True, random_state=42,
          backend='cpp', zero_center=True, svd_solver='covariance_eigh',
          mask_var=None, dtype='float32', chunked=False, chunk_size=None,
          key_added=None, copy=False, return_info=False)
```

`working_counts` is a copy of raw counts. Preprocess can omit rare genes. Record its per-cell size factors and apply the same log1p(counts / factor) to the full sparse matrix. Keep the original `layers['counts']`. The object `part` is a copy limited to the variable genes in the log expression. Confirm that scaling produced the `scaled` layer. Copy `X_pca`, PCA variance and the corresponding loadings back. The Guide starts at 50 dimensions. Correct for Sample Differences starts off. If requested, use `ov.single.batch_correction` with `methods='harmony'`, `batch_key='sample'`, `use_rep='X_pca'`, `device='cpu'`, `random_state=42` and verify the saved corrected embedding before using it.

For clustering, use the saved PCA or Harmony embedding as `basis`. The graph can be made on an empty expression matrix for a fixed resolution. Automatic resolution needs the scaled variable genes in `graph.X` for OmicVerse's gene-shuffled comparison.

```python
ov.pp.neighbors(graph, n_neighbors=min(15, graph.n_obs - 1), n_pcs=dims,
                use_rep=basis, knn=True, random_state=42, n_jobs=1, method='umap',
                transformer=None, metric='euclidean', metric_kwds={},
                key_added=None, copy=False, backend='cpp')
# Use this for a requested fixed resolution.
ov.pp.leiden(graph, resolution=resolution, random_state=42, key_added='cluster',
             local_iterations=100, max_levels=10, device=None, symmetrize=None,
             backend='cpp')
# Or use this to choose the resolution and report the stability curve.
graph, resolution, curve = ov.single.auto_resolution(
    graph, resolutions=[r / 10 for r in range(2, 16)], method='bootstrap-ari',
    n_subsamples=5, subsample_frac=0.8, use_null_correction=True,
    n_null_subsamples=3, null_seed=42, null_layer=None, gamma_min=0.05,
    gamma_max=3.0, n_partitions=30, min_clusters=3, key_added='cluster',
    random_state=42, verbose=True)
ov.pp.umap(graph, min_dist=0.5, spread=1.0, n_components=2, maxiter=None,
           alpha=1.0, gamma=1.0, negative_sample_rate=5,
           init_pos='random' if graph.n_obs == 3 else None, random_state=42,
           a=None, b=None, method=None, key_added=None, neighbors_key='neighbors',
           copy=False, backend='cpp')
```

Pick one resolution route. Start cluster IDs at 1 and copy cluster IDs, `X_umap` and graph results back to the full object in cell-ID order. Score cell-cycle phase with `ov.pp.score_genes_cell_cycle(adata, species=species, s_genes=None, g2m_genes=None)` and show it on UMAP. Keep the cells.

These choices are illustrative, not universal optimal parameters. Inspect PCA variance/marker/QC sensitivity and donor/sample mixing before settling them. UMAP coordinates and cluster IDs need not match R or tutorials. Save actual settings, versions and code/output in the project document. Never construct fake `uns` provenance. When a library omits a seed, the checker can attribute a recorded seed to backend-fetched successful executed code via `execution_run_ids`; this does not prove an unrecorded internal RNG state or scientific correctness. Missing trustworthy evidence remains `not_checked`.

## 4. Markers and annotation evidence

```python
ov.single.find_markers(
    adata, groupby='cluster', method='wilcoxon', n_genes=adata.n_vars,
    key_added='rank_genes_groups', use_raw=False, layer=None, groups=tested_clusters,
    reference='rest', corr_method='benjamini-hochberg', rankby_abs=False,
    tie_correct=False, pts=True, backend='cpp')
# Scanpy reads the existing ranked results to build the independent evidence table.
markers = sc.get.rank_genes_groups_df(adata, group=None, key='rank_genes_groups')
markers = markers.rename(columns={'group':'cluster','names':'gene','pvals':'p_val','pvals_adj':'p_val_adj'})
# Retain the full per-cluster test family in adata.uns['rank_genes_groups'] for BH recomputation.
markers = markers.groupby('cluster', observed=True).head(50).copy()

def expression_summary(adata, cluster, gene, cluster_key='cluster'):
    mask = adata.obs[cluster_key].astype(str).to_numpy() == str(cluster)
    if not mask.any() or gene not in adata.var_names:
        raise ValueError('Unknown cluster or gene in evidence')
    column = adata.X[mask, adata.var_names.get_loc(gene)]
    return float((column > 0).mean()), float(column.mean())

summary = [expression_summary(adata, r.cluster, r.gene) for r in markers.itertuples()]
markers['pct_expr'] = [v[0] for v in summary]
markers['mean_expr'] = [v[1] for v in summary]
markers[['cluster','gene','p_val','p_val_adj','pct_expr','mean_expr']].to_csv(marker_file, index=False, mode='x')
```

Fractions are 0–1, means are arithmetic means of log-expression including zero cells, not exp-transformed means. Retain original statistics and correction method in the visible document; do not call BH-adjusted values independent post-clustering validation.

Name suggestions go through Sandhill's `quick_suggest` with `cluster_names`. Use at least two actual top markers per suggested name from `quick_state`, or Unknown. SCSA is the Guide's separate local suggestion. Only the person can accept a name. Read the PBMC marker reference. Review dot/violin plots of several candidate lineages, not just the top significant gene. Prepare `annotation_rows` as actual scientific review decisions, one row per evidence gene, with `cluster,label,gene,evidence_type,source,status,reason`. Each cluster needs at least two support genes and conflict evidence or an explicit assessed-no-conflict reason. Use `label: unknown`, `status: pending` or `unknown` when uncertain; never generate `confirmed` labels from this example. Support/conflict are human-declared interpretations, not program-measured truth. Missing genes cannot be invented. Fill measured fields from the object:

```python
annotations = pd.DataFrame(annotation_rows)
values = [expression_summary(adata, r.cluster, r.gene) for r in annotations.itertuples()]
annotations['pct_expr'] = [v[0] for v in values]
annotations['mean_expr'] = [v[1] for v in values]
annotations[['cluster','label','gene','pct_expr','mean_expr','evidence_type',
             'source','status','reason']].to_csv(annotation_file, index=False, mode='x')
if Path(result_file).exists():
    raise FileExistsError('Choose a new result filename; never overwrite the input or prior output')
adata.write_h5ad(result_file)
```

All output variables are actual new absolute paths under the selected output directory. Refuse aliases/symlinks/hardlinks to inputs as well as name equality; backend managed-output protection does not sandbox arbitrary notebook writes.

## 5. Result request and handoff

```text
result_details = {
  "result_file":result_file,"cluster_key":"cluster","embedding_key":"X_umap",
  "marker_file":marker_file,"annotation_file":annotation_file,"expression_layer":"X",
  "marker_method":"wilcoxon","p_adjust_method":"benjamini-hochberg","marker_uns_key":"rank_genes_groups",
  "code_files":documents,"execution_run_ids":execution_run_ids,
  "parameter_evidence":parameter_evidence
}
check_analysis({"project":project,"analysis":record.id,"checkpoint":"result","details":result_details})
get_analysis({"project":project,"analysis":record.id})
```

`parameter_evidence` maps `pca`, `neighbors`, `clustering`, `umap` to `{uns_key,parameters,seed}`; use the keys actually written by PCA, neighbors, clustering and UMAP and actual parameter names/values emitted by those calls. Never add `uns` fields to make them match. `execution_run_ids` is a list of at most 32 actual successful completed analysis runs in the bound session, obtained from Sandhill execution results. The backend fetches their authoritative code/status; never send an Agent-authored `execution_evidence` object as proof. See the shared checkpoint reference for limitations. Deliver visible code/figures, result object, QC exclusions, marker/annotation tables and the current program report. Required `not_checked` is not pass; human review remains outstanding after technical success.

## 6. Compare conditions

Use the Guide's Compare conditions step and its saved tables. It adds counts per sample and named cell type, leaves out sample/type pairs with fewer than 10 cells and needs two remaining samples per condition. It runs PyDESeq2 for eligible cell types. If `facts.shares_tested` is true, report scCODA's reference and credible changes from `facts.sccoda` and explain any skipped pairs. Otherwise describe the shares plot as an untested summary. Do not use `ov.single.DEG` to substitute a cell-level comparison or send marker data to OmicVerse's AI annotators.

The calls match the installed [OmicVerse 2.4.3 release](https://pypi.org/project/omicverse/2.4.3/) and the Guide runner. Use the actual session's results and evidence for checks.
