# GEO bulk RNA-seq fixtures

The source files were retrieved from NCBI GEO and BioSample on 2026-11-22.
The HTTP test server gzips the records and tables when serving a `.gz` URL.

| Fixture | Source |
| --- | --- |
| `GSE159851.html` | [GSE159851 download page](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE159851) |
| `GSE159851.soft` | [GSE159851 quick SOFT](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE159851&targ=self&form=text&view=quick) |
| `GSE159851.matrix.txt` | [GSE159851 series matrix](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE159nnn/GSE159851/matrix/GSE159851_series_matrix.txt.gz) |
| `GSE159851.biosample.xml` | [NCBI BioSample EFetch](https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi?db=biosample&id=SAMN16516697,SAMN16516696,SAMN16516695,SAMN16516694,SAMN16516693,SAMN16516692,SAMN16516691,SAMN16516690,SAMN16516689,SAMN16516688,SAMN16516719,SAMN16516718,SAMN16516717,SAMN16516716,SAMN16516715,SAMN16516714,SAMN16516713&retmode=xml) |
| `GSE159851.counts.tsv` | [NCBI-generated counts](https://www.ncbi.nlm.nih.gov/geo/download/?type=rnaseq_counts&acc=GSE159851&format=file&file=GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz), which redirects to the [gzip on GEO FTP](https://ftp.ncbi.nlm.nih.gov/geo/rnaseq_counts/GSE159nnn/GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz) |
| `Human.GRCh38.p13.annot.tsv` | [Human GRCh38.p13 GEO annotation](https://ftp.ncbi.nlm.nih.gov/geo/rnaseq_counts/annot/Human.GRCh38.p13.annot.tsv.gz) |
| `GSE2553.html` | [GSE2553 download page](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE2553) |
| `GSE2553.soft` | [GSE2553 quick SOFT](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE2553&targ=self&form=text&view=quick) |
| `GSE2553.matrix.txt` | [GSE2553 series matrix](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE2nnn/GSE2553/matrix/GSE2553_series_matrix.txt.gz) |
| `GSE10143.html` | [GSE10143 download page](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE10143) |
| `GSE10143.soft` | [GSE10143 quick SOFT](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE10143&targ=self&form=text&view=quick) |
| `GSE10143.matrix.txt` | [GSE10143 series matrix](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE10nnn/GSE10143/matrix/GSE10143_series_matrix.txt.gz) |
| `GSE262128.soft` | [GSE262128 quick SOFT](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE262128&targ=self&form=text&view=quick) |
| `GSE262128.matrix.txt` | [GSE262128 series matrix](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE262nnn/GSE262128/matrix/GSE262128_series_matrix.txt.gz) |
| `GSE262128.counts.tsv` | [GSE262128 submitter's read counts](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE262nnn/GSE262128/suppl/GSE262128_Reads_per_gene.csv.gz), reshaped to the NCBI-generated count table format |
| `GSE262128.mock-listing.html` | Simulated download page based on the [GSE262128 listing](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE262128); its NCBI-generated count and annotation links are for the test only |

GSE159851 is a human bulk RNA-seq study with 17 samples in the matrix and
13 in NCBI's count table. The counts retain the header and first 128 gene
rows; the annotation retains its header and those GeneIDs, all columns
included. The BioSample XML retains those 13 sample accessions and their
original attribute elements; other record fields are omitted. GSE2553 has
no NCBI-generated counts. GSE10143 is a SuperSeries
with GSE10140, GSE10141 and GSE10142 as its parts. Both of those matrices
retain the first four sample columns. The matrices and SOFT omit metadata
unrelated to the lookup and the matrices omit expression rows. The HTML
keeps the download section rather than the surrounding site navigation.

GSE262128 is a mouse bulk RNA-seq study with 16 samples. The fixtures
retain the first eight Series Matrix samples (vehicle and resting platelets).
The counts retain the first 32 protein-coding gene rows with whole counts
and at least one read across those samples. Gene IDs and counts are copied
unchanged; sample headings are replaced with the corresponding GSMs.

GEO's [NCBI-generated counts documentation](https://www.ncbi.nlm.nih.gov/geo/info/rnaseqcounts.html)
describes coverage for historical human runs. The GEO DataSets query
`rnaseq counts[filter] AND Mus musculus[orgn]` returned 752 results; their
download pages listed human counts only. Adding `NOT Homo sapiens[orgn]`
returned no results. The mouse test therefore simulates a generated counts
listing and uses the submitter's data; it is not a live GEO smoke test. Its
annotation responses model what the mouse `Mouse.GRCm38.p6.annot.tsv.gz`
name returned when probed: HTTP 403 on GEO's FTP mirror and an HTTP 200
reCAPTCHA HTML page on the web download endpoint.

## The authors' own count files

Retrieved from NCBI GEO on 2026-11-23, one request at a time with pauses
(GEO answered some requests in a burst with HTTP 403, which went away when
they were repeated later). All of these are real files, trimmed; nothing is
edited except as written here.

| Fixture | Source |
| --- | --- |
| `GSE337220.html` | [GSE337220 download page](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE337220) |
| `GSE337220.soft` | [GSE337220 quick SOFT](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE337220&targ=self&form=text&view=quick) |
| `GSE337220.matrix.txt` | [GSE337220 series matrix](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE337nnn/GSE337220/matrix/GSE337220_series_matrix.txt.gz) |
| `GSE337220.suppl.html` | [GSE337220 `suppl` folder listing](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE337nnn/GSE337220/suppl/), as GEO's FTP mirror lists it |
| `GSE337220_raw.counts.csv` | [GSE337220_raw.counts.csv.gz](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE337nnn/GSE337220/suppl/GSE337220_raw.counts.csv.gz) |
| `GSE196813.{html,soft,matrix.txt}` | The same three pages for [GSE196813](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE196813) |
| `GSE196813_featurecounts_MSKPCa3_KD_gencodev19.txt` | [GSE196813_featurecounts_MSKPCa3_KD_gencodev19.txt.gz](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE196nnn/GSE196813/suppl/GSE196813_featurecounts_MSKPCa3_KD_gencodev19.txt.gz) |
| `GSE196813.counts.tsv` | [NCBI-generated counts](https://ftp.ncbi.nlm.nih.gov/geo/rnaseq_counts/GSE196nnn/GSE196813_raw_counts_GRCh38.p13_NCBI.tsv.gz) |
| `GSE171979.{html,soft,matrix.txt}` | The same three pages for [GSE171979](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE171979) |
| `GSE171979/GSM52393nn_*.genes.results.txt` | Each sample's file under `https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM5239nnn/GSM52393nn/suppl/`, such as [GSM5239329_C2S_1.genes.results.txt.gz](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM5239nnn/GSM5239329/suppl/GSM5239329_C2S_1.genes.results.txt.gz) |
| `GSE159334.{html,soft,matrix.txt}` | The same three pages for [GSE159334](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE159334) |
| `GSE159334/GSM48268nn_*.htcounts.txt` | Each sample's file under `https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM4826nnn/GSM48268nn/suppl/`, such as [GSM4826819_FGG011_CS001_hg19uniqueAligned.genename.htcounts.txt.gz](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM4826nnn/GSM4826819/suppl/GSM4826819_FGG011_CS001_hg19uniqueAligned.genename.htcounts.txt.gz) |
| `GSE159334.counts.tsv` | [NCBI-generated counts](https://ftp.ncbi.nlm.nih.gov/geo/rnaseq_counts/GSE159nnn/GSE159334_raw_counts_GRCh38.p13_NCBI.tsv.gz) |
| `GSE162734.{html,soft,matrix.txt}` | The same three pages for [GSE162734](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE162734) |
| `GSE162734/GSM49586nn_*_FPKM.txt` | Each sample's file under `https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM4958nnn/GSM49586nn/suppl/`, such as [GSM4958651_EV1_FPKM.txt.gz](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM4958nnn/GSM4958651/suppl/GSM4958651_EV1_FPKM.txt.gz) |
| `GSE162734.counts.tsv` | [NCBI-generated counts](https://ftp.ncbi.nlm.nih.gov/geo/rnaseq_counts/GSE162nnn/GSE162734_raw_counts_GRCh38.p13_NCBI.tsv.gz) |

What each study is for, and what is real about it:

- **GSE337220** (human): one table, `GSE337220_raw.counts.csv.gz`, with
  17,301 Ensembl genes and 18 columns of whole numbers; GEO has no counts of
  its own for it. The table's first header cell is empty and its columns
  (`HASMC_Con1A`, `N1_Het_Exp1A`, `WT_Con1A`...) come in a different order
  from GEO's samples, whose titles are `Wildtype_Baseline_Rep1`,
  `NOTCH1_Stretch_Rep1`... Each sample has two `Sample_description` lines
  (`Library name: ...` and the column name `WT_Con1A`); its samples' own
  `Sample_supplementary_file_1` lines say `NONE`. Its `suppl` folder is the
  only one of these whose listing GEO serves.
- **GSE196813** (human): a featureCounts table with its six annotation
  columns (`Geneid`, `Chr`, `Start`, `End`, `Strand`, `Length`; `Chr`,
  `Start`, `End` and `Strand` list one value per exon, joined by `;`) and
  Ensembl IDs with version endings. Columns are `MSKPCa3_siCtrl_1`; GEO's
  titles are `MSKPCa3_siCtrl_Rep1`, and GEO lists `siYAPTAZ` before `siYAP`
  where the file lists `siYAP` first, so position would pair them wrongly.
  GEO also has its own counts for it.
- **GSE171979** (mouse): RSEM `genes.results` files, one per sample, with
  `expected_count` in decimals, and the study's `_RAW.tar`.
- **GSE159334** (human): HTSeq counts per sample: gene symbols, a count, and
  the counter lines (`__no_feature`, `__ambiguous`, `__too_low_aQual`,
  `__not_aligned`, `__alignment_not_unique`) below the genes. GEO supplies
  human and mouse alignment counts for each sample; both show in lookup.
  The test serves the human-aligned files and builds its archive from them.
- **GSE162734** (human): the test reads only the FPKM files (`gene_name`,
  `gene_id`, then the FPKM under the sample's name, with trailing empty
  cells) and assembles a test tar from them. GEO's sample metadata also
  lists a separate raw gene count file per sample.

How they were trimmed (the genes are kept in the file's own order, and
every column of a kept row is kept unchanged):

- `GSE337220_raw.counts.csv`: the header and the 300 of 17,301 genes with the
  most reads in total (every column then adds up to 6.4 to 12.9 million).
- `GSE196813_featurecounts_MSKPCa3_KD_gencodev19.txt`: the header and the 120
  genes with the most reads among those listing at most three exons (the full
  rows of the busiest genes run to many kilobytes).
- `GSE171979/*`: the header and the 100 genes with the most `expected_count`
  over the six samples, the same genes in every file.
- `GSE159334/*`: the 100 genes with the most counts over the six samples and
  the five counter lines, the same in every file.
- `GSE162734/*`: the header and the 100 genes with the highest FPKM in the
  first sample, the same genes in every file, each file in its own order.
- `GSE196813.counts.tsv`, `GSE159334.counts.tsv`, `GSE162734.counts.tsv`: the
  header and the 100 genes with the most reads in total.
- The three pages of each study are trimmed like the earlier ones: the
  download page keeps its download section, and the series matrix keeps the
  series lines, and for each sample its title, accession, source name,
  organism, characteristics, description and supplementary files. It drops
  contact, protocol, BioSample and SRA lines and the expression rows.

The test's local web server answers like GEO's FTP mirror, as checked on
2026-11-23: the `suppl` folder of GSE337220 lists (`GSE337220.suppl.html`);
the `suppl` folders of the other four author studies answer HTTP 403 (except GSE196813's, see the end). A sample's folder
lists its files with their sizes; the test builds that listing in the same
Apache layout as a real one (for example
[GSM5239329's](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM5239nnn/GSM5239329/suppl/)),
with the sizes of the trimmed, gzipped files it serves. The `_RAW.tar` of a
study is built by the test from the trimmed per-sample files (as GEO builds
it, the files inside stay gzipped); the real ones are 1.8 to 7.7 MB. GEO's
size for a series' file comes from the download page ("542.7 Kb" for
GSE337220's table), not from the trimmed copy the server sends.

No real submitter table with GSM numbers as column headings was found in
the searches made. To exercise that layout the test serves
`GSE196813.counts.tsv`, GEO's own ready counts for GSE196813 (header
`GeneID`, then the GSM numbers), byte for byte, also as
`GSE196813_GSM_counts.tsv.gz` in GSE196813's `suppl` folder, with a folder
listing the test writes for it. Only the test's response pretends it is the
authors' file; GEO does not list it, and nothing in it was relabelled.
