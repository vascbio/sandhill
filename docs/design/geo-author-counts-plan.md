# GEO studies from the authors' own count files

Juanjose, 2026-11-23. Status: approved by Juanjose (2026-11-23) with every
recommended answer: GEO's ready counts first with "Use the authors' file
instead", estimated counts rounded and reported, the user matches columns
only when not every column matches exactly, AI suggestions accepted with a
click, and per-sample files in this step.
Builds on `docs/design/geo-bulk-plan.md` (approved 2026-11-22), which uses
only GEO's ready counts and stops when a study has none.

## Why

Juanjose, 2026-11-23: GEO's ready counts exist only for human studies GEO has
processed, so many studies stop at "GEO has no ready counts". Their authors
usually upload counts themselves, in many different forms. How can Sandhill
import them?

What one such study looks like (GSE337220, checked 2026-11-23): one file,
`GSE337220_raw.counts.csv.gz`, 17,301 Ensembl genes by 18 columns of whole
numbers. Its columns are named `WT_Con1A`, `N1_Het_Exp1A`, `HASMC_Con1A`...,
while GEO calls the samples `Wildtype_Baseline_Rep1`, `NOTCH1_Stretch_Rep1`,
`HAS..._Baseline_Rep1`..., in a different order. Matching by position would
pair the wrong samples without anyone noticing.

## What changes

After Look Up, when GEO has no ready counts (or the user prefers the
authors' file, see question 1), Sandhill looks at the study's own files.

**1. Find the count files.** From the study's supplementary files and
each sample's own files, Sandhill picks the ones that can hold counts, by
name (count, counts, raw, featureCounts, htseq, readcount, expected_count,
quant) and kind (CSV, TSV, TXT, XLSX, gzipped, or inside a tar archive).
It never downloads reads or alignments (FASTQ, BAM, CRAM, bigWig). Their
names and sizes are listed before anything big is downloaded.

**2. Read the layout.** Two shapes:
- one table for the whole study: a gene column and a column per sample;
- one small file per sample: Sandhill joins them by gene. If GEO lists
  alternatives for a sample, choose one file for it before previewing.
It recognises the common tools' outputs: featureCounts (its 6 annotation
columns), HTSeq (its `__no_feature` and other summary lines are dropped),
RSEM `.genes.results` (`expected_count`), Salmon `quant.sf` (`NumReads`)
and kallisto `abundance.tsv` (`est_counts`). The gene column is found and
named for what it holds: Ensembl (version endings kept as written), symbol
or Entrez. Extra columns such as gene name, length or chromosome are set
aside; a gene name column, when there is one, gives the symbols.
Transcript-level Salmon and kallisto output needs a transcript-to-gene
mapping first. Sandhill does not assume transcript IDs are genes.

**3. Check the numbers are counts.**
- Whole numbers, none negative, column totals in the hundreds of thousands
  or more: raw counts.
- RSEM, Salmon or kallisto estimated counts: rounded to whole numbers, and
  the report says so (see question 2).
- FPKM, RPKM, TPM, CPM, log values or z-scores (decimals, totals near a
  million for TPM, negatives): refused, saying which it looks like and that
  DESeq2 needs raw counts. The GEO page stays offered.

**4. Match columns to samples.** In turn: exact sample title, GSM number,
or the sample's description or source name; then the same ignoring case
and punctuation. A file GEO attaches to a sample can be matched by that
sample's GSM. When every column has one unambiguous match, nothing is asked.
Otherwise a matching table shows each column with a chooser of GEO's
samples (title and labels), filled with Sandhill's best guess from shared
words (for GSE337220: WT and Wildtype, Con and Baseline or No treatment,
Exp and Stretch or Mechanical strain, N1_Het and NOTCH1+/-), each guess
marked as a guess until the user confirms it (see questions 3 and 4).
Columns can also be left out.

**5. Preview, then continue.** "GSE337220_raw.counts.csv.gz: 17,301 genes
by 18 samples, whole numbers, raw counts." Then the same samples and
groups stage, name and place, and Create as for GEO's ready counts. The
samples sheet keeps each column's name beside its GSM number and GEO
title.
The preview is kept on the chosen device; Create uses the same counts
and does not download the authors' files a second time.

**The record and the report** say the counts are the authors' file, with
its address, date and checksum, how the columns were matched, and any
rounding: "Raw counts were downloaded from the authors' file on GEO
(GSE337220_raw.counts.csv.gz) on <date>; columns were matched to GEO's
samples as listed in the samples sheet."
For a set of files the record keeps the address and SHA-256 of each
original download, as well as the SHA-256 of the prepared count table.

**Organisms:** with the authors' files, mouse and other studies become
possible. Gene symbols come from the file's gene name column, else
org.Hs.eg.db or org.Mm.eg.db as today, else Add Gene Symbols.

## Questions for Juanjose

1. A study with both GEO's ready counts and the authors' file:
   - **Recommended:** use GEO's ready counts (processed the same way for
     every study) and offer "Use the authors' file instead".
   - Or ask every time which to use.
2. Estimated counts (RSEM, Salmon, kallisto):
   - **Recommended:** round them and say so in the report.
   - Or refuse them.
3. When are columns matched by the user?
   - **Recommended:** only when not every column matches a sample exactly;
     guesses must be confirmed.
   - Or always show the matching table.
4. An AI helper's suggestions for the matching:
   - **Recommended:** offered when one is signed in, as suggestions the
     user accepts with a click; Sandhill's own word matching works without
     AI.
   - Or no AI here.
5. One file per sample (HTSeq, featureCounts per sample, Salmon folders):
   - **Recommended:** in this step, with the whole-study tables.
   - Or later; whole-study tables first.

## How it is built

- **Daemon** (`crates/daemon/src/quick/geo.rs`,
  `geo/supplementary.rs` and `geo/counts.rs`): list a study's and its
  samples' supplementary files and download the chosen ones with progress,
  Cancel and the existing retry. Read gzip, tar and delimited text on the
  chosen device. Read XLSX using the daemon's ZIP and XML readers, so the
  preview does not need an R session. Recognise the layouts, check the
  numbers, propose the matching and write `data/<GSE>_counts.tsv` (genes by
  matched samples) for the same guided create path.
- **Protocol** (`crates/proto/src/geo.rs`): Look Up also returns the
  candidate files; a new call reads a chosen file and returns its preview,
  verdict and proposed matching; create takes the chosen source and the
  confirmed matching.
- **App** (`app/src/welcome/start_screen/start_analysis/geo.rs` and
  `geo_authors.rs`): the count file choice, preview, matching table and
  "Use the authors' file instead". Optional suggestions use the same
  one-shot helper as notebook suggestions, without passing the counts.
- **Record** (`GuidedInput`): role "author-counts" with source, date,
  checksum and the column matching; the report's Methods line.
- Docs: `docs/decisions/window.md` (the GEO sentence), this plan.

## Checks

- Daemon unit tests on saved, trimmed copies of real GEO files: GSE337220
  (one table, names that need matching), a per-sample HTSeq study, a
  featureCounts study, an RSEM study, an FPKM-only study (refused), and a
  study whose columns are GSM numbers. Their sources go in the fixtures
  README.
- The local stand-in server test: listing, download, a tar of per-sample
  files, Cancel.
- A real-R test: authors' counts go through Quality check and Find changed
  genes.
- A live test behind `SANDHILL_GEO_LIVE=1` with GSE337220.
- Workspace and app checks; then on Juanjose's screen with GSE337220.
