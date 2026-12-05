# Start an Analysis from a GEO study (bulk RNA-seq first)

Juanjose, 2026-11-22. Status: approved by Juanjose (2026-11-22) with every
recommended answer: a fourth answer to "What do you have?", only GEO's
ready counts, GEO sample titles as names, and a tick per sample.

## Why

Juanjose, 2026-11-22: let the user type a GEO number and have Sandhill
download the counts and start the analysis. Bulk RNA-seq first;
single-cell later, with its own plan.

## What GEO offers

- **Ready counts made by GEO.** [NCBI's documentation](https://www.ncbi.nlm.nih.gov/geo/info/rnaseqcounts.html)
  says, “Counts have been generated for all historical human RNA-seq runs
  submitted to GEO.” The service is marked beta. It offers a raw count table
  per study, with NCBI gene IDs in rows and GEO sample numbers (GSMs) in
  columns, and a genome-specific annotation with symbols. Sandhill can also
  read a mouse count table if GEO advertises ready counts for it; NCBI does
  not currently document generated mouse counts.
- **Sample information.** Each study's series matrix file lists every
  sample's number, title and labels ("tissue: brain", "treatment: GBM").
- **The authors' own files** (supplementary files): any format, often
  FPKM or TPM rather than counts. Not used in this plan.

## What changes

**Start an Analysis** gets a fourth answer to "What do you have?":
"A study in GEO: type its GSE number; Sandhill downloads its counts and
sets up the analysis."

**1. Find the study.** A field for the number (GSE159851, or a GEO page
address pasted in) and Look Up. Sandhill shows what it found:
- the study's title, organism, and its first lines of summary;
- "Ready counts from GEO: 17 samples, human (GRCh38)";
- or why it can't go on, in plain words:
  - "GEO has no ready counts for this study, so Sandhill can't set it up.
    Its own files are on its GEO page." with Open the GEO Page;
  - "This is a group of studies (a SuperSeries). Choose one:" with its
    parts listed, each with Look Up;
  - "GSE... isn't a GEO study number." or "Sandhill couldn't reach GEO."
    with Try Again.

**2. Choose the samples and groups.** A table of the samples with ready
counts: a tick to keep each one (all ticked at first), its title and its
labels as columns. "Groups come from:" offers labels that vary and have a
repeated value among the samples still ticked. "Title (before the number)"
can group titles such as `control_1` and `control_2` as `control`. The
suggestion favors complete groups with at least two samples each, never a
demographic or identifier label. The user can choose another label, or
None and make the groups in Your samples. A control-like group becomes
the reference group; otherwise the group's order follows the samples.

**Better group names from GEO's source names and SRA's BioSample**
(Juanjose, 2026-11-22: "check the metadata on SRA, if available, to correct
the group names"). GEO's sample "source name" is a label too (for
GSE159851: "human glioblastoma multiforme", "human brain control", "human
brain adenocarcinoma metastasis"). Each sample's BioSample record, linked
from the series matrix, is read in one request to NCBI's E-utilities; its
attributes that GEO doesn't already show are added as labels, and its
harmonized values tidy GEO's ("M" becomes "male"). When a descriptive label
(source name, disease, tissue, cell type, treatment, genotype, condition)
splits the samples exactly as the suggested grouping does, Sandhill uses it
for the group names, with words every group shares at the start or end
removed ("human"), so GSE159851's groups read "glioblastoma multiforme",
"brain control" (the reference) and "brain adenocarcinoma metastasis". A
column in step 2 shows which label the names came from, and the user can
pick another. When BioSample can't be reached, GEO's labels are used and
step 2 says so in one line.

**3. Name and place.** The name starts with the study number and the
first words of its title. The default is the device's Documents folder,
or its home folder when Documents does not exist. Change… picks another
folder.

**4. Create** downloads into the new folder, with progress and Cancel:
- `data/<GSE>_raw_counts.tsv.gz`: GEO's count table, only the chosen
  samples kept;
- `data/<GSE>_samples.tsv`: the samples sheet Sandhill writes (sample
  title, GSM number, the chosen labels);
- `data/<GSE>_series_matrix.txt.gz` and, when available, GEO's gene
  annotation file, kept as downloaded so the sources stay visible.

These are downloads, so they are files in `data/`, not links. Then the
Guide opens on Your samples as for any bulk analysis, with the groups
filled in from the chosen label.

**Sample names** in the analysis are the GEO sample titles (made unique
and safe for R), with the GSM numbers kept as a column of the samples
sheet.

**Gene symbols** come from GEO's annotation for the same genome when
available. Otherwise the analysis still opens. On the first load, Sandhill
uses the installed Bioconductor organism package (`org.Hs.eg.db` for human
or `org.Mm.eg.db` for mouse) to map NCBI gene IDs when possible. If that
package is not installed, the Guide keeps its Add Gene Symbols action.

**The record and the report** remember the source: the GEO number, the
download date, the files' addresses and checksums, and the counts'
genome. The report's Methods say "Raw counts were downloaded from NCBI
GEO (GSE..., NCBI-generated RNA-seq counts, GRCh38.p13) on <date>." It also
names GEO's annotation or the Bioconductor package that supplied the symbols.

**On a server**, the server downloads, so the data never passes through
the Mac.

## Questions for Juanjose

1. Where the GEO choice lives:
   - **Recommended:** a fourth answer to "What do you have?".
   - Or inside Bulk RNA-seq's files stage, beside Choose the Count Table….
2. Studies without GEO's ready counts:
   - **Recommended:** say so and offer the GEO page; nothing else for now.
   - Or also try the authors' files when they look like raw counts (they
     often aren't, and a wrong guess spoils the analysis).
3. Sample names:
   - **Recommended:** GEO sample titles, with the GSM number in the
     samples sheet.
   - Or the GSM numbers.
4. Leaving samples out:
   - **Recommended:** a tick per sample in step 2, all ticked at first.
   - Or always every sample; leaving samples out happens in Your samples.

## How it is built

- **Daemon** (`crates/daemon/src/quick/geo.rs`, new): look up a series
  (series matrix over HTTPS from NCBI, with `ureq` as the daemon's other
  downloads use), check for GEO's ready counts and their genome, list a
  SuperSeries' parts, download with progress and cancel, keep only the
  chosen samples, write the samples sheet, then make the analysis
  through the existing `guided::create` path with these files. Exact
  addresses and how GEO marks a study as having ready counts are checked
  against NCBI's pages while building, not assumed.
- **Protocol** (`crates/proto`): a look-up call returning the study and
  its samples, and a create-from-GEO call that reports download progress.
- **App** (`app/src/welcome/start_screen/start_analysis.rs`): the fourth
  choice and its three stages, using the existing table, Button and
  progress patterns.
- **Record** (`GuidedInput`): the source address and date for downloaded
  inputs; the report's Methods line.
- Docs: the decision in `docs/decisions/window.md` (Start an Analysis),
  and this plan.

### GEO addresses

The daemon uses GEO's [quick SOFT accession record](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE159851&targ=self&form=text&view=quick) for the title, summary and SuperSeries relations. It reads the sample metadata from the Series Matrix on GEO's HTTPS FTP mirror. The [study download listing](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE159851) must advertise an NCBI raw counts link (`type=rnaseq_counts`, `<GSE>_raw_counts_<genome>_NCBI.tsv.gz`). The counts header determines which GSMs can be chosen; the Series Matrix can contain more.

The counts link redirects to `ftp.ncbi.nlm.nih.gov/geo/rnaseq_counts/<GSE bucket>/`. A listed annotation for the same genome is fetched from `/geo/rnaseq_counts/annot/` on that mirror when available, else from GEO's annotation endpoint. If GEO doesn't serve the annotation or sends an HTML browser challenge, Sandhill still creates the analysis from the ready counts. A dropped transfer remains a download error.

## Checks

- Daemon unit tests on saved copies of real GEO files (a small series
  matrix, a SuperSeries, a study without ready counts, a trimmed count
  table): parsing, the suggested label, keeping chosen samples, names.
- A daemon test with a local web server standing in for GEO: download,
  progress, cancel, a dropped connection, and the analysis made.
- One test against the real GEO, run only when asked (it needs the
  network), with a small human study.
- A real-R test that the downloaded counts go through Quality check and
  Find changed genes with symbols.
- **Fixture update, 2026-12-04 (Q644).** Real GEO test fixtures use human
  data only. This replaces the former mouse study excerpts. A made-up
  study covers annotation refusal and the installed mouse symbol package
  with `SANDHILL_GEO_MOUSE=1` for manual runs.
- Workspace and app checks as in `AGENTS.md`; then on Juanjose's screen with
  GSE159851 or another study he picks.
