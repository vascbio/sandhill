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
