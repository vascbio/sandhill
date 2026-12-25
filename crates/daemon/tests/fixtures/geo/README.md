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

Real fixtures use human data only. The opt-in mouse checks use a made-up
count table and study in `tests/geo.rs`. They simulate an HTTP 403 at the
annotation mirror and a reCAPTCHA page at GEO's web endpoint. The symbol
check uses the installed `org.Mm.eg.db` package, when available.

```sh
SANDHILL_GEO_MOUSE=1 cargo test --test all geo::mouse_geo -- --nocapture
```

## The authors' own count files

Retrieved from NCBI GEO on 2026-11-23 (GSE252513 on 2026-12-04), one request
at a time with pauses. GEO sometimes returned HTTP 403 after bursts. Pausing
before retrying resolved those errors. The fixtures preserve the source
values except for the alternate filenames described below.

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
| `GSE252513.html` | [GSE252513 download page](https://www.ncbi.nlm.nih.gov/geo/download/?acc=GSE252513) |
| `GSE252513.soft` | [GSE252513 quick SOFT](https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE252513&targ=self&form=text&view=quick) |
| `GSE252513.matrix.txt` | [GSE252513 series matrix](https://ftp.ncbi.nlm.nih.gov/geo/series/GSE252nnn/GSE252513/matrix/GSE252513_series_matrix.txt.gz) |
| `GSE252513/GSM80024nn_*.genes.results.txt` | [GSM8002418](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM8002nnn/GSM8002418/suppl/GSM8002418_MN1_UMI_S112.genes.results.txt.gz), [GSM8002419](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM8002nnn/GSM8002419/suppl/GSM8002419_MN2_UMI_S113.genes.results.txt.gz), [GSM8002420](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM8002nnn/GSM8002420/suppl/GSM8002420_MN3_UMI_S114.genes.results.txt.gz), [GSM8002421](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM8002nnn/GSM8002421/suppl/GSM8002421_MN4_UMI_S115.genes.results.txt.gz), [GSM8002422](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM8002nnn/GSM8002422/suppl/GSM8002422_MN5_UMI_S116.genes.results.txt.gz), [GSM8002423](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM8002nnn/GSM8002423/suppl/GSM8002423_MN6_UMI_S117.genes.results.txt.gz) |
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
- **GSE252513** (human): RSEM `genes.results` files, one per sample, with
  fractional `expected_count` values. GEO lists a `_RAW.tar` of 53.8 MB
  and offers no NCBI-generated counts. The matrix and SOFT keep the first
  six of 36 samples (control and BHB-treated astrocytes).
- **GSE159334** (human): HTSeq counts per sample: gene symbols, a count, and
  the counter lines (`__no_feature`, `__ambiguous`, `__too_low_aQual`,
  `__not_aligned`, `__alignment_not_unique`) below the genes. The test serves
  the human-aligned files and builds its archive from them. The matrix's
  second supplementary filename for each sample is an invented alternate
  to exercise ambiguous file selection in lookup.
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
- `GSE252513/*`: the header and three shared Ensembl genes in the source
  order. Estimates for `ENSG00000017260` and `ENSG00000034533` round up and
  down, respectively, in all six samples. `ENSG00000210082` contributes the
  most reads across the six samples and brings each total above 100,000.
- `GSE159334/*`: the 100 genes with the most counts over the six samples and
  the five counter lines, the same in every file.
- `GSE162734/*`: the header and the 100 genes with the highest FPKM in the
  first sample, the same genes in every file, each file in its own order.
- `GSE196813.counts.tsv`, `GSE159334.counts.tsv`, `GSE162734.counts.tsv`: the
  header and the 100 genes with the most reads in total.
- The three pages of each study are trimmed like the earlier ones. The
  download page keeps its download section. The series matrix keeps study
  and sample metadata used in lookup, including sample titles, accessions,
  organisms, characteristics and supplementary filenames. The trim drops
  contact, protocol, BioSample and SRA lines and expression rows.

The local server serves the saved GSE337220 `suppl` listing. It answers HTTP
403 for GSE252513's `suppl` folder to keep testing lookup from the download
page even when the mirror refuses to list a folder. The other series use
the mirror's observed HTTP 403 response or a simulated listing for GSE196813
as described below. The test builds each sample's file listing in the same
Apache layout as a real one (for example
[GSM8002418's](https://ftp.ncbi.nlm.nih.gov/geo/samples/GSM8002nnn/GSM8002418/suppl/)),
with the sizes of the trimmed, gzipped files it serves. The `_RAW.tar` of a
study is built by the test from the trimmed per-sample files, which stay
gzipped inside the archive. GEO's size for a series' file comes from the
download page ("542.7 Kb" for GSE337220's table).

No real submitter table with GSM numbers as column headings was found in
the searches made. To exercise that layout the test serves
`GSE196813.counts.tsv`, GEO's own ready counts for GSE196813 (header
`GeneID`, then the GSM numbers), byte for byte, also as
`GSE196813_GSM_counts.tsv.gz` in GSE196813's `suppl` folder, with a folder
listing the test writes for it. Only the test's response pretends it is the
authors' file; GEO does not list it, and nothing in it was relabelled.
