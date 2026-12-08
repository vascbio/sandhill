# Signal test files

Small human files for the Signal tab's reader and gene file
(`docs/design/done/genome-browser-plan.md`, phase 0). Tests in
`crates/daemon/tests/signal.rs`.

## `k562-chrX-48-50Mb.bigWig` and `.bedGraph.gz`

Two million bases of ENCODE's K562 ATAC-seq signal, GRCh38 chrX
48,000,000–50,000,000 (0-based, end excluded), around GATA1.

- Source: [ENCFF600FDO](https://www.encodeproject.org/files/ENCFF600FDO/),
  signal p-value, experiment
  [ENCSR483RKN](https://www.encodeproject.org/experiments/ENCSR483RKN/),
  downloaded on 2026-12-07 (MD5 `044f8568fb4c7735cf01e4f8d0d3e5b9`, as
  ENCODE lists it). ENCODE's data are free to download, analyse and
  publish without restrictions.
- Cut with bigtools 0.5.8's `bigwigtobedgraph --chrom chrX --start
  48000000 --end 50000000`: 139,672 stretches covering every base of the
  two million, 217 of them (70,608 bases) at 0.
- `.bedGraph.gz` is those stretches as text (`gzip -9 -n`); the tests
  work out the true columns from it, base by base.
- `.bigWig` was written from it by bigtools 0.5.8's `bedgraphtobigwig`
  with chrX's length, 156,040,895. Its summary levels are 160, 640,
  2,560, 10,240, 40,960, 163,840, 655,360 and 2,621,440 bases a record.
  Outside the two million bases chrX has no data.
- The zero stretches stay in. With them left out (as nf-core's tracks
  leave out bases no read covers), bigtools' writer gave the stretch
  after each gap the gap's bases in its summary records (seen on
  2026-12-07, e.g. at 48,886,880). Sandhill uses bigtools' reader only,
  and nf-core writes its tracks with UCSC's `bedGraphToBigWig`; the test
  `the_test_files_summaries_agree_with_its_text` checks every record of
  this file against its text. Gaps are checked in the property tests and
  on real nf-core tracks against rtracklayer (the plan's phase 0).

## `gencode50-klk3-klk2-nkx3-1.gtf.gz`

The first five lines of GENCODE 50's annotation
(`gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz`, kept to the
assembly's sequences as the Bulk ATAC-seq run keeps it) and every line of
KLK3, KLK2 and NKX3-1: 461 lines, `gzip -9 -n`. GENCODE's data are open
access (<https://www.gencodegenes.org/pages/data_access.html>).
