# Single-cell studies from GEO

Juanjose, 2026-11-23. Status: approved by Juanjose (2026-11-23) with every
recommended answer: per-sample 10x files first, single-cell or bulk
decided from GEO's label and the files with a switch, refused only below
10% free space.

## Why

Juanjose, 2026-11-23: a study in GEO should work for single-cell RNA-seq too,
not only bulk.

## Today

- A study in GEO is bulk only (`docs/design/geo-bulk-plan.md`,
  `docs/design/geo-author-counts-plan.md`): GEO's ready counts, else the
  authors' count tables.
- A single-cell analysis starts from one Cell Ranger output per sample on
  the device: a `filtered_feature_bc_matrix` folder (`barcodes`, `features`
  or `genes`, `matrix.mtx`, gzipped or not) or its `.h5`. A raw matrix is
  refused. It does not read `.h5ad`, Seurat `.rds` or plain tables.
- Sandhill already reads GEO's file lists: the series' supplementary
  folder, each sample's folder, and the `filelist.txt` that lists what is
  inside a study's `_RAW.tar`, with sizes.

## How single-cell data sits on GEO

Most studies put each sample's 10x files on its own sample (GSM), with the
sample number in front: `GSM5123456_P1_barcodes.tsv.gz`,
`GSM5123456_P1_features.tsv.gz`, `GSM5123456_P1_matrix.mtx.gz`, or one
`GSM5123456_P1_filtered_feature_bc_matrix.h5`. GEO also packs them all into
`GSE..._RAW.tar`, often many gigabytes. Other studies give one file for the
whole study instead: an `.h5ad`, a Seurat `.rds`, or a big table of genes by
cells with a separate cell table.

## What changes

**Telling single-cell from bulk.** When a GSE number is looked up,
Sandhill looks at GEO's own label for the libraries (each sample's
"library source": `transcriptomic single cell` or `transcriptomic`) and at
the files. A single-cell study says so on the first page: "Single-cell
RNA-seq: 8 samples with 10x files (2.4 GB)". The user can switch between
"Analyse as single-cell" and "Analyse as bulk" when GEO's label is wrong.

**Finding each sample's files.** For each sample, Sandhill finds its three
10x files (by the sample number and the words barcodes, features or genes,
and matrix) or its filtered `.h5`, in the sample's own folder or listed in
`filelist.txt`. It downloads those files one by one from the sample's
folder, never the whole `_RAW.tar`. A sample whose files say `raw` or
whose matrix has more than 100,000 barcodes is a raw matrix (empty
droplets included) and is refused with the reason, as on the device.
Only the gene expression rows are used; antibody or hashtag rows
(CITE-seq) are set aside and the report says so.

**Choosing samples and conditions.** The same page as bulk: the samples
table with Keep, What to compare with Compare and Combine Labels…, and the
size of each kept sample's files. Single-cell compares one condition
(pseudobulk `~ condition`), so Also use is not offered; Combine Labels…
covers two labels at once. A sample without usable 10x files is shown
greyed with why ("only a BAM", "raw matrix only").

**Space and time.** Before downloading: the total size of the kept
samples, the free space on the device, and Create disabled with a
reason when the files would leave less than 10% free (Resources and
Storage can make room). Downloads show progress per file, retry once on
GEO's brief refusals as bulk does, and can be cancelled; a cancelled or
failed analysis leaves nothing half-written.

**The analysis.** Each sample's files go into
`data/<sample>/filtered_feature_bc_matrix/` under the standard names
(`barcodes.tsv.gz`, `features.tsv.gz`, `matrix.mtx.gz`) or as
`data/<sample>/filtered_feature_bc_matrix.h5`, real files with their GEO
address, date and checksum recorded, so the existing single-cell steps
read them unchanged. Samples are named by their GEO titles; the organism
comes from GEO. The report says where the files came from.

**Studies with only whole-study files** (`.h5ad`, `.rds`, big tables):
the first page lists those files with their sizes and says the guided
analysis needs one 10x output per sample for now, with Open GEO Page.

## Questions for Juanjose

1. Formats:
   - **Recommended:** per-sample 10x files (the three files or a filtered
     `.h5`) first; whole-study `.h5ad`, `.rds` and tables are listed and
     explained.
   - Or also whole-study `.h5ad` and Seurat `.rds` now. A bigger job: the
     single-cell steps would need a second way in that splits one object
     into samples by a cell column.
2. Single-cell or bulk:
   - **Recommended:** decided from GEO's library label and the files, with
     a switch for the user.
   - Or always ask the user which it is.
3. Large downloads:
   - **Recommended:** show the total and the free space; refuse only when
     it would leave less than 10% free.
   - Or also ask "This will download 14 GB. Continue?" above a size, such
     as 5 GB.

## How it is built

- `crates/proto/src/geo.rs`: the study's kind (bulk or single-cell), each
  sample's 10x files and sizes, why a sample can't be used.
- `crates/daemon/src/quick/geo.rs` and `geo/supplementary.rs`: reading the
  library source from the series matrix, finding each sample's 10x files
  by name, the raw-matrix check, downloads into the standard layout,
  creating a single-cell guided analysis.
- `crates/daemon/src/quick/cell_ranger.rs`: the same filtered/raw rules for
  downloaded files (barcode count from the `matrix.mtx` header).
- `app/src/welcome/start_screen/start_analysis/geo.rs`: the kind on the
  first page with its switch, the per-sample size, the free space, no
  Also use for single-cell.
- Docs: `docs/decisions/window.md` (A study in GEO).

## Checks

Offline tests with saved GEO pages and small made-up 10x files: finding
the files by sample number, `filelist.txt` inside `_RAW.tar`, a filtered
`.h5`, a raw matrix refused, CITE-seq rows set aside, a study with only an
`.h5ad`, too little space. One live test with a small real study (to be
chosen with Juanjose, a few hundred MB). App and daemon checks, the guided
single-cell tests, then on Juanjose's screen from the GSE number to the
Quality check.
