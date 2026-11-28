# Single-cell RNA-seq from FASTQ files

Juanjose asked on 2026-11-28: "add support for single cell fastq files".
Juanjose approved the plan on 2026-11-28. The phase 1 gate missed the
gene-family check (measurements in section 10); Juanjose accepted the
result the same day and building carries on, with no ambient RNA removal
(see "After the phase 1 gate" at the end).
This plan builds on the approved
[Bulk RNA-seq from FASTQ files](fastq-bulk-plan.md) (phases 1 to
3 built), which named single-cell reads "a plan of its own", and on the
approved [full pipeline on servers](fastq-nfcore-plan.md), and keeps their
answers unless a question below asks to change one.

**Read** marks what was read on the web on 2026-11-28 (section 14).
**Search** marks what came only through a search engine's summary of a
page that couldn't be opened: 10x Genomics' own pages refused automated
reading, so several 10x facts are of that kind and are read again on
10x's pages in phase 1. Other sizes and times are **estimates** until
phase 1 measures them, as the bulk plan's were.

## Why

Today a guided single-cell analysis starts from Cell Ranger's output, one
folder per sample, or from a GEO study's filtered 10x files
(`docs/decisions/window.md`). But a sequencing facility that runs a 10x
Chromium experiment often hands over the FASTQ files only: the reads,
before anyone has found the cells or counted their genes. Turning them
into a matrix today means installing Cell Ranger or a tool like it on a
big Linux computer, learning its options and choosing a reference, which
is exactly the work a biologist new to the command line can't do alone.

This plan adds that front: from a folder of 10x FASTQ files to the
filtered matrices the single-cell steps already read, with the bulk
plan's manners: every step shown before it runs, said in plain words on
the person's own data, asked before anything installs or downloads, and
working without an AI account.

**A few words used below.** A 10x library is made in droplets. Each
droplet's bead carries a **cell barcode** (16 letters naming the droplet),
and every molecule gets a **UMI** (10 or 12 random letters, so copies made
while amplifying are counted once). Read 1 holds the barcode and the UMI;
read 2 holds the RNA. 10x keeps a **barcode list** of every barcode its
beads carry (10x calls it a whitelist, now an inclusion list); a read
whose barcode isn't on it, even after fixing one letter, is dropped. Most
droplets hold no cell, only RNA floating in the liquid (**ambient RNA**),
and their barcodes still show up with a few reads: telling cells from
those **empty droplets** is called **cell calling**, here "finding the
cells". The **kit** (10x says chemistry) decides read 1's layout and the
barcode list: 3′ v2, v3, v4, 5′ and others.

## What exists today that this builds on

Read in the code and the decision files, not assumed:

- **Bulk FASTQ, phases 1 to 3 built** (`crates/daemon/src/quick/reads/`,
  the "Bulk RNA-seq from FASTQ" section of `docs/protocol.md`, the pages
  in `app/src/quick/guided/reads/` and
  `app/src/welcome/start_analysis/reads.rs`):
  - `find.rs` reads Illumina's names (`_S7`, `_L001`, `_R1`/`_R2`,
    `_001`), joins a sample's lanes, sets aside index reads (`_I1`,
    `_I2`), `Undetermined` files and alignments, and reads two kinds of
    sample sheet; `data/reads.csv` is written in nf-core's columns and the
    reads are linked into `data/reads/`, never copied.
  - `reference.rs` keeps one folder per release (`human-50`, `mouse-M39`,
    the Ensembl 116 species, a person's own files) with checked downloads
    in `sources/` (GENCODE's transcripts, its all-regions GTF and, for the
    full index, the primary-assembly genome), one build lock per release,
    a shared lease per index while a job uses it, the Change… folder per
    device, Storage rows with Remove, and Download on This Mac and Send
    for a server without internet.
  - `plan.rs` is the review: the device's cores (4 at least), memory (16
    GB at least; the full index from 32 GB), a space row per disk with the
    settled reserve, and the login-node line and its tick.
  - `run.rs` and `count-reads.sh` run one job with a progress file the
    page is rebuilt from, Stop, Continue Counting (finished samples are
    skipped), the quick check, the failures in plain words, Clean Up and
    the notices. `summary.rs` and `read-quality.R` make Read quality,
    whose figures the counting environment's own R draws.
  - `tools.rs` makes **`sandhill-rnaseq`** with Sandhill's micromamba from
    conda-forge and bioconda, pinned per platform (Salmon 2.12.0, fastp
    1.4.0, MultiQC 1.35, R 4.5.3 with tximport 1.38.2): 462.30 MB to
    download and 2.11 GB installed on a Mac.
- **The full pipeline on servers** (phase 4; its background work is being
  finished): `sandhill-nextflow`, a container system found on the server,
  and the STAR index kept in the reference folder.
- **The single-cell analysis.** Start an Analysis asks the kind, then
  "Work in R or Python?", then Add Samples… for each sample's `outs`
  folder, `filtered_feature_bc_matrix` folder or `.h5`
  (`app/src/welcome/start_analysis/mod.rs`). `cell_ranger.rs` links only
  the filtered matrix into `data/<sample>/`, refuses a raw matrix (by its
  name, or by having more than 100,000 barcodes) and names the sample
  after the folder Cell Ranger wrote. R (`sc_mex` and `sc_input` in
  `quick.R`) and Python (`read_mex` and `sample_matrix` in `quick.py`)
  read the three files, gzipped or not, or the `.h5`. They keep the "Gene
  Expression" rows (antibody rows are set aside and counted), need unique
  gene IDs, take the second column as the gene's name and keep the ID
  beside it. **The Quality check refuses counts that aren't whole
  numbers**, in both languages ("needs finite, whole, nonnegative raw
  counts"). The steps after it are Clusters, Marker genes, Name the
  clusters, Compare conditions (pseudobulk: each sample's cells of a type
  added up), Pathways and Report in R, with Normalise before Clusters in
  Python.
- **Single-cell studies from GEO** download each sample's filtered files
  into `data/<sample>/` as files the analysis owns; Start Again in the
  other language copies such files and links the rest.

**What this means for the hand-over** (section 6): whatever counts the
reads must give, per sample, a filtered matrix of whole numbers, with at
most 100,000 barcodes, gene IDs and names, in the folder layout both
languages already read. Then Your samples, the Quality check and every
step after it stay as they are.

## The short answer

1. **Count with simpleaf** (alevin-fry with its mapper piscem), from the
   lab that makes Salmon, on bioconda for Apple-silicon Macs and Linux. By
   its authors' figures its human index is under 2 GB and counting needs
   at most 3 GB of memory, so a 16 GB Mac can do it. Independent
   comparisons put it beside STARsolo as the closest to Cell Ranger, but
   they tested an older version, so **phase 1 checks it against Cell
   Ranger's own results first**, with the pass line written below.
   STARsolo, the closest of all, needs 32 GB (16 GB with a slower index);
   Cell Ranger can't be installed by Sandhill and runs only on Linux.
2. **Find the cells the way Cell Ranger does,** with STAR's copy of Cell
   Ranger's method run on simpleaf's table: no mapping, little memory.
   *(Changed 2026-11-28: simpleaf only; Sandhill's own port of that
   method finds the cells, and STAR isn't installed. See "simpleaf only"
   at the end.)*
3. **10x Chromium 3′ kits first (v2, v3, v3.1, v4), the kit found from the
   reads,** as Cell Ranger's "auto" does; 5′ in phase 2; other platforms
   out.
4. **The same reference folder** (GENCODE 50 and M39, Ensembl 116, own
   files), with a single-cell index built once per device beside the bulk
   ones, from the genome and the annotation filtered the way 10x filters
   its own references.
5. **10x's barcode lists are downloaded, never shipped,** each from a
   pinned address and checked against a pinned checksum, asked first.
6. **The hand-over is each sample's `filtered_feature_bc_matrix` folder:**
   whole numbers, intronic reads counted as Cell Ranger 7 and later count
   them, so Your samples, the Quality check and everything after are
   unchanged, in R and in Python. Ambient RNA is left in, as Cell Ranger
   leaves it; a person removes it later in R or Python if they want
   (Juanjose, 2026-11-28).
7. **Three steps in front, as in bulk:** Your reads, Count the reads, Read
   quality (cells found, reads per cell, genes per cell, the knee plot,
   saturation). The language is still asked at the start; counting is the
   same for both.
8. **Left out:** antibodies and hashtags, multiome, immune receptors,
   spatial, Flex, other platforms, Cell Ranger itself, and nf-core/scrnaseq
   (later, on servers).

## 1. Which tool counts the cells

### What the tool must do

For each library: read the barcode and UMI from read 1; fix barcodes one
letter off the list and drop the rest; place read 2 on a gene; count each
molecule once (reads with the same barcode, UMI and gene are copies); and
tell cells from empty droplets. For Sandhill it must also give whole
numbers (the Quality check refuses fractions), run on Apple-silicon Macs
and on Intel/AMD Linux without an administrator, install from the
channels Sandhill already uses, and be something Sandhill may install for
the person.

### The candidates

**simpleaf, with alevin-fry and piscem** (the COMBINE lab, Salmon's
makers). simpleaf runs piscem, which places reads on an index, then
alevin-fry, which fixes barcodes and counts molecules. Newest (**read**):
simpleaf 0.32.0 of 2026-10-26 (bioconda has 0.31.0 of the same day),
alevin-fry 0.19.0, piscem 0.25.0, all BSD-3-Clause, all on bioconda for
Intel/AMD Linux, ARM Linux, Intel Macs and Apple-silicon Macs. Its
install page says "Apple-silicon and ARM users need no special handling"
(**read**).
- **Memory and disk** (**read**, from its authors): the piscem index "is
  <2GB for human and mouse" and mapping takes "≤3GB" (a 2023 preprint by
  the same lab, Europe PMC PMC9881993), and their tutorial gives 1.8 GB for
  such an index of 10x's human reference. The index build is capped
  at 8 GiB of memory by default (`--ram-limit-gib`), after builds were
  seen using 22 and 42 GB without the cap, and needs about 2.7 GB of
  temporary disk for a human genome. No build or counting time is
  published.
- **Agreement with Cell Ranger:** two independent comparisons, both
  testing alevin-fry 0.4.0 with Salmon as its mapper (**read**): "the most
  concordant results with the least variation when compared against the
  Cell Ranger results" (Genome Biology, 2021, "Benchmarking UMI-based
  single-cell RNA-seq preprocessing workflows"); "the highest correlation
  can be observed in STARsolo and Alevin-fry", and "we generally recommend
  STARsolo or Alevin-fry for most end-users as an alternative to Cell
  Ranger" (GigaScience, 2022, "Comparative analysis of common alignment
  tools for single-cell RNA sequencing"). On simulated reads its own paper
  measured a Spearman correlation of 0.992 with the truth, against
  STARsolo's 0.997 and kallisto|bustools' 0.864 of that time (Nature
  Methods, 2022, **read**). **But** today's simpleaf maps with piscem, not
  Salmon, and a 2025 preprint found that "Simpleaf showed variable
  performance" while STARsolo was the most stable (DOI
  10.1101/2025.11.12.688141, abstract only, not peer-reviewed). Hence the
  phase 1 gate (section 10).
- **What it doesn't do** (**read**): it doesn't find the kit
  (`--chemistry` is required); it doesn't find cells the way Cell Ranger
  does (its options are a knee cut, a given number of cells, or every
  barcode with at least 10 reads, and its tutorial loads every barcode);
  it writes its own matrix files, not Cell Ranger's folder; and it no
  longer maps with Salmon, so the bulk Salmon index isn't reused (the
  genome and annotation are). Whole numbers: its `cr-like` rule gives each
  molecule to one gene or drops it, which should give whole numbers; the
  documentation doesn't say so outright, so phase 1 checks it.
- **Counts spliced and unspliced RNA apart** (**read**): spliced,
  unspliced and ambiguous, which is how introns can be counted the way
  Cell Ranger counts them (section 6).

**STARsolo** (inside STAR, the aligner nf-core uses). STAR 2.7.11b of
2024-01-26 is the newest, and STAR's code hasn't changed since 2024-01-25
(**read**). Licence: MIT in its repository (bioconda's record says GPL-3;
either fits Sandhill's GPL-3). On bioconda for all four platforms; the
Apple-silicon build exists since 2025-04-27 and only build 9, of
2026-10-28, reads gzipped FASTQ files on Apple silicon (a bioconda fix,
**read**). No STARsolo run on Apple silicon was found, and its Cell Ranger
4 clipping uses processor-specific code with an open "Illegal instruction"
report.
- **Agreement with Cell Ranger:** the best of all. Its cell finding,
  EmptyDrops_CR, is "nearly identical to that of CellRanger 3 and 4"; in
  its preprint the counts differed "by one count in 85 gene/cell matrix
  elements (~0.0005%)" (bioRxiv, 2021, "STARsolo: accurate, fast and
  versatile mapping/quantification of single-cell and single-nucleus
  RNA-seq data", **read** through a summary); the GigaScience comparison
  found "Cell Ranger and STARsolo had almost identical results regarding
  the cell count and the genes per cell" (**read**).
- **Memory:** "32 GiB" with the full human index, "16 GiB" with the sparse
  one at 1.7 times slower (its preprint); building needs about 31 GB by
  default, and its manual asks for "at least 100GB of disk space" for a
  mammal (**read**).
- Writes Cell Ranger's folder itself (plain text), whole numbers by
  default; doesn't find the kit.

**kallisto | bustools, through kb-python** (Caltech). Newest (**read**):
kb-python 0.31.0 of 2026-11-11 (BSD-2-Clause), kallisto 0.52.0, bustools
0.45.1, both programs on bioconda for Apple-silicon Macs. The lightest: a
median of 3.6 GB of memory over 20 data sets, against Cell Ranger's 25 GB
and STARsolo's 27 GB, and 816 seconds on one 357-million-read library
where Cell Ranger took 32,274 (its 2021 paper's supplementary table,
Nature Biotechnology, versions of that time, **read**). Independent
comparisons of those versions found it furthest from Cell Ranger: the
most cells "however… overrepresentation of cells with low gene content",
and genes of the Vmn and Olfr families that are "likely mapping
artefacts" (GigaScience, 2022, **read**); 0.864 on simulated reads
against 0.992 and 0.997 (Nature Methods, 2022). Its authors changed the
index in 2023 to address this (on simulated reads that include introns,
0.742 before and 0.973 after, Nucleic Acids Research, 2025, **read**),
and a 2023 comparison by alevin-fry's authors on single-nucleus data
found the three tools agreeing closely (cell-wise correlation "0.98 or
above", **read**). What it lacks for Sandhill (**read**, its code): its
cell filter keeps barcodes above a fixed share of the ten busiest
barcodes' reads, neither a knee nor EmptyDrops; it has no 5′ setting and
no kit finding; and on a Mac its packaged bustools is an Intel program,
so Sandhill would wire in bioconda's builds itself. It does write Cell
Ranger's folder (`--cellranger`, with `genes.tsv` and the `-1` endings),
and whole numbers by default ("UMIs assigned to multiple genes after
collapsing are discarded"). Its helper package carries 10x's barcode
lists inside, under an MIT licence that says nothing about 10x's own
terms (**read**).

**Cell Ranger** (10x Genomics). Newest 11.0.0, dated 2026-11-23
(**search**; 10.1.0 is the newest public source, **read**). It is the
reference everyone compares with, finds the kit and the cells itself, and
writes the folder the Guide reads. But:
- **Sandhill may not install it.** Its source licence grants use "solely
  for your internal use", "only in connection with a 10x Genomics
  Product… or data generated using such a 10x Genomics Product", and says
  "You agree not to redistribute or sublicense the Software" (**read**,
  the licence file in 10x's public source). The download comes after the
  person agrees to 10x's licence on 10x's page, through links that expire
  (**search**); Sandhill can't agree for them.
- **Linux only**, with 64 GB of memory (128 recommended), 8 cores (64
  recommended) and 1.5 TB of free disk in 10x's own requirements
  (**search**); its memory grows "14.6 GiB of RAM for every 4 threads"
  (STARsolo's preprint). No Mac.

**nf-core/scrnaseq** on servers (4.2.0 of 2026-07-04, **read**). It runs
any of simpleaf (its default), STARsolo, kallisto or Cell Ranger, in
containers, with CellBender's ambient-RNA removal on by default. It belongs
with the bulk plan's full pipeline (containers, Nextflow, servers only),
not with the light way; question 10.

### Side by side

| | simpleaf | STARsolo | kb-python | Cell Ranger |
|---|---|---|---|---|
| Apple-silicon Mac | yes | built; unverified | yes, with bioconda's builds | no |
| Memory, human | ≤3 GB to count, ≤8 GiB to build | 32 GiB (16 slower) | median 3.6 GB | 64 GB |
| Closest to Cell Ranger | close (older version tested) | closest | furthest (2021 versions) | is it |
| Finds cells like Cell Ranger | no; Sandhill adds it | yes | no | yes |
| Whole numbers | yes (to check) | yes | yes | yes |
| Writes Cell Ranger's folder | no; Sandhill writes it | yes | yes | yes |
| 5′ kits | yes | yes | no | yes |
| Finds the kit | no | no | no | yes |
| Maintained | releases in Oct 2026 | no change since Jan 2024 | releases in Nov 2026 | yes |
| Sandhill may install it | yes (BSD-3) | yes (MIT) | yes (BSD-2) | no |

### Recommendation

**simpleaf for counting, everywhere, as one pinned tool; Sandhill adds the
three things it lacks: the kit found from the reads (section 2), the cells
found the way Cell Ranger finds them (section 6), and Cell Ranger's
folder for the hand-over (section 6).**

Reasons:
- **It runs where Juanjose's colleagues are,** as the bulk count does: a
  16 GB Mac, a modest server, no administrator. STARsolo would refuse
  every Mac under 32 GB and isn't proven on Apple silicon; Cell Ranger
  can't be offered at all.
- **It is close to Cell Ranger** in both independent comparisons, second
  only to STARsolo, and far ahead of kallisto|bustools of that time.
  Because those comparisons are of an older version, phase 1 starts by
  checking it on 10x's own public data against Cell Ranger's results,
  with a pass line agreed beforehand (section 10); if it fails, the plan
  comes back to Juanjose with STARsolo on 32 GB machines as the fallback.
  *(Changed 2026-11-28: simpleaf only, no fallback tool; a failure comes
  back to Juanjose. See "simpleaf only" at the end.)*
- **It fits what Sandhill has:** the same channel (bioconda) and lab as
  the bulk count's Salmon, an active project (all three of its programs
  had new releases in October 2026), a small index that sits in the same
  reference folder.
- **One tool, one answer:** the same reads give the same cells on a Mac
  and on a server, which a split by memory (STARsolo above 32 GB, simpleaf
  below) would not; that split stays as question 1's second choice.

## 2. Which kits, and the barcode lists

### 10x Chromium kits

Read 1 always starts with the 16-letter barcode, then the UMI; read 2 is
the RNA (**read**, Cell Ranger's chemistry definitions in its public
source, version 10.1.0):

| Kit | Read 1 | Barcode list | simpleaf's name | Phase |
|---|---|---|---|---|
| 3′ v2 | 16 + 10 (26 letters) | 737K-august-2016 | `10xv2` | 1 |
| 3′ v3 and v3.1 (also HT) | 16 + 12 (28) | 3M-february-2018 | `10xv3` | 1 |
| 3′ v4 (GEM-X) | 16 + 12 (28) | 3M-3pgex-may-2023 | `10xv4-3p` | 1 |
| 5′ v1 and v2, gene expression | 16 + 10 (26) | 737K-august-2016 | `10xv2-5p` | 2 |
| 5′ v3 (GEM-X), gene expression | 16 + 12 (28) | 3M-5pgex-jan-2023 | `10xv3-5p` | 2 |

Sandhill checks for at least 26 or 28 letters in read 1, depending on the
kit, and 25 in read 2. Simpleaf uses the same 3′ preset for v3 and v3.1.
Its `10xv2-5p` preset uses the 737K list and 16 barcode plus 10 UMI
letters shared by 5′ v1 and v2. The 5′ presets handle both short read 1,
where read 2 supplies the sequence, and long read 1 with a second mappable
segment. [Simpleaf chemistry registry](https://raw.githubusercontent.com/COMBINE-lab/simpleaf/dev/resources/chemistries.json)
· [Simpleaf's orientation notes](https://combine-lab.github.io/simpleaf/chemistry-command/)

**Recommended for phase 1: 3′ v2, v3, v3.1 and v4.** They differ only in
the UMI's length and the list, so one counting rule covers all four, and
together they are every 3′ kit 10x has sold since the first one. **5′
gene expression in phase 2:** its read 2 lies the other way round on the
genes, which needs its own settings and test; 5′ kits are mostly chosen
for immune-receptor libraries, which this plan leaves out. If Juanjose's
lab uses 5′, it moves into phase 1 (question 3).

**Out:** 3′ v1 (2016, rare now), 3′ v3.1 LT (its list is gone from Cell
Ranger 10.1.0's definitions, **read**), multiome's RNA half, Flex (fixed
RNA, counted against 10x's probes) and everything in section 13.

### Finding the kit from the reads

**Recommended: Sandhill finds it, in the quick check, and asks only when
it can't tell.** Cell Ranger's own "auto" works this way (**read**, its
public source): at least 10,000 reads; a length check; then the share of
reads whose barcode is on each list (at least 10%, keeping kits within
three quarters of the best match); then which way read 2 lies on the genes
to tell 3′ from 5′. Sandhill writes its own check on the same idea (Cell
Ranger's code may not be reused, section 12), on the first 100,000 read
pairs of each library:
- **read 1's length:** 26 letters allows 3′ v2 or 5′ v1/v2. The 3′ v3,
  3′ v4 and 5′ v3 lists need at least 28 letters. Longer reads still
  carry their barcode and UMI at the start;
- **which list** the barcodes are on, after fixing one letter;
- **3′ or 5′**, once the index exists. If the 737K list fits, the quick
  check tries both presets and uses the one that places distinctly more
  reads on genes. Two strong, similar matches ask for the kit.

Each library's kit shows in Your reads ("10x 3′ v3.1 · 94% of barcodes on
its list"). When no list reaches a clear share, or two do, the step asks
instead of guessing (screen 6 in section 9). Sandhill then passes the kit
to simpleaf by name.

### The barcode lists

They are 10x's files, but 10x no longer publishes them on its own: the
old links into 10x's GitHub repository answer "not found", and the lists
now come only inside the Cell Ranger download, behind 10x's licence
(**read**). No 10x wording about the lists on their own was found. The
tools' makers pass copies on: simpleaf fetches its lists from the
University of Maryland's file storage (**read**, its
`permit_list_info.json`), the STAR authors' lab server keeps v2 and v3,
and kallisto's helper package ships v2, v3 and v4 inside itself (**read**).

**Recommended:**
- **Downloaded once per device, never shipped.** Each list Sandhill uses
  is pinned with its address, size and checksum (the addresses simpleaf
  itself uses), downloaded into the reference folder the first time a kit
  needs it, checked, and handed to simpleaf as a file
  (`--unfiltered-pl <file>`), never fetched by simpleaf on its own (its
  documents disagree on which kits it fetches by itself, **read**). The
  review lists each with its size.
- **Never in the app or the repository:** Sandhill is GPL-3 and can't
  carry files under 10x's terms. Sandhill's checks use a made-up list
  (section 11).
- **Download on This Mac and Send** carries the lists to a server without
  internet, as it carries the reference.
- **Asked of 10x, once:** before phase 1 ships, Juanjose (or the builder,
  with Juanjose's approval) asks 10x support whether fetching the lists
  this way is fine (question 9).

### Other platforms

**Recommended: out of this plan,** named in Your reads' one line ("For 10x
Chromium libraries; other platforms aren't counted yet."):
- **Parse Biosciences (Evercode):** Parse's own pipeline is "only
  available after a purchase"; a 2024 study recommends STARsolo instead,
  which on two billion reads took about 5 hours and "293 Gb" of memory,
  where alevin-fry took about 8 hours and 12 GB (BMC Genomics, 2024,
  **read**).
- **BD Rhapsody:** BD's own pipeline (version 4.0) is free in BD's cloud
  or to install (**read**).
- **Drop-seq:** simpleaf, STARsolo and kallisto can count it (**read**);
  it would need its own layout and test.
- **Smart-seq2 and 3** (plates, one file per cell): STARsolo and kallisto
  can (**read**); a different input, closer to bulk.
- **10x Flex:** since version 0.27.0 simpleaf counts it too (**read**), so
  it is a likely later addition, after the kits above.

## 3. The reference and the single-cell index

**Recommended: the same release folders, one more index in each.** The
single-cell index is built from the genome and the annotation, both
already pinned for bulk: GENCODE 50 for human, M39 for mouse, Ensembl 116
for zebrafish and rat. A device that only built bulk's small index never
downloaded the genome; the review adds it (845.64 MB human, 774.68 MB
mouse, the bulk plan's pins).

**The annotation, filtered as 10x filters its own** (recommended,
question 5). Two filters, both written into the methods:
- **To the genome's sequences:** bulk pins GENCODE's all-regions GTF
  (patches, alternative loci and scaffolds included), but the
  single-cell index is built from the primary-assembly genome, so genes on
  sequences it doesn't have are dropped, as nf-core does. (GENCODE also
  publishes the primary-assembly GTF, 119 MB for release 50, **read**;
  filtering the file already downloaded saves that download.)
- **To 10x's gene types:** 10x's 2024-A references keep protein-coding
  genes, lncRNA genes and the immunoglobulin and T-cell receptor genes and
  pseudogenes, and drop readthrough transcripts (**search**, 10x's build
  notes). Readthrough transcripts and pseudogenes overlap real genes, so
  reads falling on both can be dropped as belonging to no single gene;
  Cell Ranger's own counts are made this way, and STARsolo's page says "to
  match CellRanger counts CellRanger annotations have to be used"
  (**read**). The cost: roughly half of GENCODE's genes are not counted
  (small RNAs, most pseudogenes; **estimate**, counted when building), and
  a 2022 comparison saw "up to 10% more cells per sample" with the full
  annotation (GigaScience, **read**). The mitochondrial protein genes the
  Quality check measures (`MT-ND1`, `MT-CO1`…) are kept.

For the pinned Ensembl 116 zebrafish and rat references, the genome is the
published toplevel FASTA. Sandhill keeps models on its sequences and reads
`gene_biotype` and `transcript_biotype` in addition to the GENCODE spellings
`gene_type` and `transcript_type`. The 10x gene selection also recognizes
Ensembl's long noncoding labels `lincRNA`, `antisense`, `antisense_RNA`,
`3prime_overlapping_ncRNA`, `sense_intronic`, `sense_overlapping`,
`macro_lncRNA` and `bidirectional_promoter_lncRNA`. An absent transcript
type uses the gene's type. As with the 10x filter, a gene can qualify via
one eligible transcript. Sandhill keeps its other annotated transcripts
with exons except those tagged as readthrough. The human GRCh38 rule
for duplicate pseudoautosomal models on Y applies to the pinned human
GENCODE reference. [10x's 2024-A selection](https://www.10xgenomics.com/support/software/cell-ranger/downloads/cr-ref-build-steps) · [Ensembl biotypes](https://static.ensembl.org/info/genome/genebuild/biotypes.html)

For a person's own reference, choose a genome FASTA and a GTF on the
counting device. Either can be gzip-compressed. The same type selection
applies where the annotation gives a type. A gene with no declared type
can qualify if its exons are on a sequence in the FASTA, have valid
coordinates and carry gene and transcript IDs. This also supports GTFs
made of exon rows. The review checks whether at least one gene qualifies
before saving the choice or copying the files.

The review's Change… chooses where the counting device keeps its source
files, index and barcode lists. Old reference folders remain in Storage.
When a server cannot fetch its published reference or barcode lists,
Download on This Mac and Send reviews the space on both devices and
carries the missing files. The server checks each file against its
pinned checksum and builds the index there. Barcode lists also travel
for a custom reference whose genome and GTF are already on the server.

**The index:** simpleaf's index of each gene's spliced and unspliced forms
(its `spliced+unspliced` kind; its default kind depends on the read
length, so one shared index would fit some studies' reads better than
others), built with piscem.

| | Human | Mouse |
|---|---|---|
| Sources (already pinned) | genome 845.64 MB, GTF 128.72 MB | genome 774.68 MB, GTF 91.74 MB |
| Index on disk | about 1.8 GB (**read**, a tutorial's index of 10x's human reference) | under 2 GB (**read**) |
| Memory to build | at most 8 GiB, simpleaf's default cap (**read**) | the same |
| Temporary disk while building | about 2.7 GB (**read**) | less |
| Time to build | not published; under an hour (**estimate**) | less |

**Where it is kept:** a new entry in the release folder,
`singlecell-piscem-<version>/`, with its receipt (simpleaf's, piscem's
and alevin-fry's versions, the two filters, the filtered annotation's
checksum), under the release's build lock and a shared lease while a job
uses it, listed in Sandhill's Files with Remove, moved by Change… like the
bulk indexes. The barcode lists, which don't depend on the organism, sit
in a `barcodes/` folder at the top of the reference folder, shared by
every release, with a small lock of their own, so two first counts of
different organisms never fetch the same list at once; they are listed and
removed like the indexes. One build per device, shared by every analysis;
two analyses that ask at once wait for one build.

**On an Apple-silicon Mac** piscem's own page asks for no more threads
than the Mac's performance cores while building, as the slower cores
"severely degrade performance" (**read**); Sandhill follows it.

## 4. Finding the reads: Your reads

**What a facility hands over.** Illumina's BCL Convert and 10x's own
tools name the files `<library>_S1_L001_R1_001.fastq.gz` (Cell Ranger's
pattern, **read**), with `R1`, `R2` and one or two index reads (`I1`,
`I2`) per lane, often one folder per library, sometimes several sequencing
runs in several folders. The bulk finder already reads these names. What
changes for single-cell:

- **Both reads are needed.** Read 1 holds the barcode and the UMI, read 2
  the RNA. A library with only one of them is set aside: "Read 1 holds
  each read's cell barcode, so both files are needed." There is no
  single-end 10x library.
- **Index reads** (`I1`, `I2`) stay set aside, as in bulk: they named the
  library on the sequencer and aren't needed to count.
- **Lanes** of one library are counted together, as in bulk.
- **Several runs of one library** (a top-up run in a second folder, with
  the same library name): counted together, as Cell Ranger does when given
  both folders (**read**, its code takes several folders; **search**,
  10x's FASTQ page). The row says "2 runs" and its ⋯ menu can split them.
  This differs from bulk, which makes two samples of two folders.
- **Several libraries of one sample** (two channels, or "GEM wells", of the
  same cells or the same mouse): **never counted together.** Their
  barcodes come from the same list, so two different cells would merge
  into one. In Your reads, choose **Sample Name…** for each library and
  give both the same sample name. Sandhill counts libraries independently
  and joins their filtered and raw tables by assigning a different barcode
  suffix to each library. The Guide uses one row for the joined sample.
- **Read 1 and read 2 swapped** (common in files re-downloaded from a
  public archive): the quick check sees which file carries the barcodes
  and offers to swap them (section 7).
- **A library that isn't gene expression** (antibodies, hashtags, CRISPR
  guides, an immune-receptor library from the same experiment) looks the
  same by name. The quick check finds it (barcodes on the list, almost no
  read 2 on any gene) and sets it aside with the reason (section 13).
- **How deep:** facilities sometimes deliver 10x's own demultiplexing
  folders, with the files several folders down. Your reads looks four
  folders down for a single-cell analysis (two for bulk), still showing
  what it found before anything is counted.

**The table.** One row per library, as in bulk: a Count tick, the name
(editable: the library's name without `_S1`, lane, read and ending, made
safe and unique), its runs and lanes, its files and their size, and, once
the quick check has run, the kit found. Above it one line: "8 libraries,
412 GB, in /data/run42". Files set aside are listed with their reasons.

**A sample sheet** can be chosen as in bulk (CSV, TSV, TXT, Excel), of two
kinds:
- the kind the single-cell analysis already reads (a sample column and one
  column per condition), matched to the libraries by exact name first,
  guesses confirmed as in GEO's matching table; its conditions go on to
  Your samples;
- an nf-core/scrnaseq sheet (`sample`, `fastq_1`, `fastq_2` and its
  optional `expected_cells`, **read**), used as written.

Sandhill writes `data/reads.csv` in nf-core/scrnaseq's columns either way,
so a core facility's nf-core run, or a later nf-core choice in Sandhill,
can start from the same file.

**Conditions** are named in Your samples, which opens for naming while the
reads are counted, as approved for bulk (its answer 6).

**Organism.** Human and mouse as two pills, as in bulk, and the same
other choices: the pinned Ensembl species and the person's own reference.

**The kit is never asked** unless Sandhill can't tell (section 2). It
shows per library after the quick check, with Change Kit… in the row's ⋯
menu for the rare wrong guess.

**The number of cells** isn't asked: the cell finding works it out
(section 6).

## 5. Where it runs

**Recommended: as for bulk, on a connected server or this Mac, whichever
holds the reads,** with the same "Count on:" row and the same review.
Reads are never copied between devices (section 13).

**What a device must have** (checked before anything starts, from numbers
the background program already reports):

| | Least | Comfortable |
|---|---|---|
| System | Intel/AMD Linux server, or an Apple-silicon Mac on macOS 14 | the same |
| Cores | 4 | 8 to 16 |
| Memory | Mac: 16 GB to build the single-cell index, 8 GB to count with one already built. Linux: 24 GB to build, 16 GB to count. | 32 GB |
| Free disk | about 6 GB once for the genome, annotation and index (more while building), plus the mapping files of one library and the results (section 7) | 100 GB |
| Network | conda-forge, bioconda, GENCODE or Ensembl, and the barcode lists' home, once | the same |
| Rights | an ordinary account; no administrator password | the same |

**What a server does not need:** Docker, Singularity, Java, Nextflow, a
scheduler, an administrator, an R or Python of the person's own.

**On a shared server** the run is polite as in bulk: all but two cores, up
to 16, at low priority, with Cores to use behind Change….

**On a Mac:**
- **16 GB:** build with up to four threads and a 1 GiB sort limit. The
  review estimates about 12 minutes for a fresh index. The measurement
  below covers a 64 GiB Mac using the same settings.
- **8 GB:** count with a prepared index, with four threads and a 1 GiB
  collation buffer. A fresh build offers the memory refusal and Use a
  Server….
- **32 GB and more:** the same, faster.
- **Time** (**estimates**, measured in phase 1 on Juanjose's Mac and a
  server): minutes for a small library like 10x's 1k PBMCs (67 million read
  pairs); an hour or two for a deep 10,000-cell library of 400 million
  pairs; the index once, under an hour.

**A cluster's login node** gets bulk's line and tick ("I'm allowed to run
this here"), unchanged.

## 6. Finding the cells, and what is handed over

### Finding the cells

A 10x library has hundreds of thousands of barcodes with at least one
read; a few thousand are cells. The rest are empty droplets carrying a
little of the floating RNA. Cell Ranger finds cells in two steps
(**read**, its public source): first the barcodes with clearly many
molecules ("ordmag"); then the EmptyDrops test (Genome Biology, 2019),
which compares each remaining barcode with the mix of RNA seen in empty
droplets and keeps those that differ from it. The second step rescues
small cells, such as quiet T cells or neutrophils, that a plain cut would
lose.

**Sandhill runs the two steps itself.** The code follows the implementation
in STAR 2.7.11b under its MIT licence and keeps its notice. The phase 1
gate compared the calls with 10x's published filtered matrix.

**How it runs per library.** Simpleaf counts with a threshold of one
observed read for a listed barcode. Sandhill adds the spliced, unspliced
and ambiguous counts by gene, applies ordmag, and tests borderline
barcodes against the mix found in droplets ranked 45,000 to 90,000 when
that range is available. Sandhill writes the raw and filtered matrices
described below.

**What the person sees:** nothing to choose. Count the reads' first page
says "Finds the cells the way Cell Ranger does", and Read quality shows
the knee plot with the cells found. "Cells loaded" behind Change… is for a
library loaded far above the kit's usual: the first step's guess starts
from 3,000 expected cells (**read**, STAR's default), and the second step
mostly corrects it.

### What is handed over

**One folder per library, in Cell Ranger's layout:**
`results/reads/<sample>/filtered_feature_bc_matrix/` with
`barcodes.tsv.gz`, `features.tsv.gz` and `matrix.mtx.gz`, as Cell Ranger 3
and later write it (**read**, its outputs) and as both languages already
read it. In it:
- **the cells found only** (at most 100,000 barcodes, the existing limit);
- **whole numbers:** each molecule counted once, for one gene, so the
  Quality check's "whole, nonnegative raw counts" holds. A molecule whose
  reads fall on several genes goes to the gene with most reads or is
  dropped (`cr-like`), never split into fractions. Bulk's "estimated
  counts are rounded" doesn't apply and isn't needed. That `cr-like`
  gives whole numbers is read from its description, not stated, so phase 1
  and the checks test it;
- **genes in rows** with GENCODE's ID (`ENSG00000141510.17`), the symbol
  (`TP53`) and `Gene Expression`: the symbols come from the annotation the
  counts were made with, as in bulk;
- **barcodes** written as Cell Ranger writes them (`AAACCCAAGAAACACT-1`),
  so a person who compares with a facility's Cell Ranger output finds the
  same names.

Beside it, `raw_feature_bc_matrix/` keeps every barcode for the knee plot
and to estimate the RNA found in empty droplets. The readers already
refuse this folder as a sample. simpleaf's own files
(spliced, unspliced and ambiguous kept apart) and the logs go beside them.

**Then nothing after it changes.** The record gains each sample's matrix
as a Cell Ranger input when its library finishes (section 10), and Your
samples opens on them exactly as on a facility's Cell Ranger folders:
cells, genes, the organism from `MT-`/`mt-` names, conditions. The Quality
check, Clusters and every step after them run as today, in R or Python.

### Introns

**Recommended: count reads in a gene's introns too, as Cell Ranger does
by default since version 7** for both cells and nuclei ("introns will be
included in the analysis by default", 10x's release notes, **search**).
simpleaf counts each molecule as spliced, unspliced or ambiguous
(**read**); Sandhill adds the three. So nobody is asked whether they have
cells or nuclei, single-nucleus libraries keep most of their reads, and
the counts match what a facility's current Cell Ranger gives. simpleaf's
authors suggest spliced plus ambiguous for whole cells and all three for
nuclei (**read**); question 4 offers that instead.

### Ambient RNA

Juanjose decided on 2026-11-28 to keep the counted molecules as they
are. `raw_feature_bc_matrix/` retains every counted droplet beside the
filtered cell table so people can estimate and remove floating RNA in
R or Python after preprocessing.

## 7. While it runs, and when it ends

### While it runs

**Everything the bulk count promises holds,** because it is the same kind
of job run by the same worker: it goes on when the Mac sleeps, when
Sandhill quits (Keep Running and Quit), when the connection drops and when
the background program restarts; it shows in the Jobs tab with its log;
the Mac stays awake while it runs.

**The quick check, before the long part.** For each library Sandhill reads
its first 100,000 read pairs (seconds each) and, once the index exists,
places them (about a minute each, **estimate**). It finds, before hours
are spent:
- **the kit** (section 2);
- **read 1 and read 2 swapped:** the barcodes are in the "read 2" file;
  Sandhill offers Swap the Files for that library;
- **not a 10x gene expression library:** barcodes on no list prompt for
  the kit. When almost no reads map to genes and the library's name
  identifies it as antibody, hashtag or another feature library, the
  quick check offers Leave Out. With no clue in the name, poor mapping
  also fits the wrong organism, so the quick check offers a review;
- **the wrong organism,** as in bulk ("Only 3% of KO_2's reads match the
  human reference. Is this mouse?");
- **a damaged or cut file,** with a facility's checksum list beside the
  reads compared first, as in bulk.

A library that looks wrong stops the run before the long part, with Don't
Count KO_2 or Go On, as the bulk drawings settled.

**Progress the person can follow,** in Count the reads, in the bulk page's
words and the settled time format:
- the top line: "Library 3 of 8 · finding cells · 42m so far", and, once
  the first library is done, the time left worked out from the finished
  ones, never promised before;
- the reference's line when it is new: "Building the single-cell index
  (once on this Mac)", "Getting 10x's barcode list for 3′ v3";
- a row per library: Waiting, Checking the reads, Counting, Finding cells,
  Done ("5,212 cells · 2,140 genes per cell"), or Failed with the reason.
  No bar, as settled for bulk.

**Stop and Continue Counting** as in bulk: Stop is asked in the footer's
row ("Stop counting? Finished libraries are kept."); Continue Counting
runs the same script again and skips the libraries marked done, also
after a restart of the server or a Mac that was shut down.

**One library's failure doesn't stop the others;** the step ends as "7 of
8 libraries counted", with the failed one named, as in bulk.

**Telling the person:** the existing notice, Recent's line ("Counting:
library 3 of 8", "Cells ready", "Stopped: no space left") and the approved
macOS notification ("Tumour vs normal: cells ready, 8 samples, 41,233
cells").

### When it fails

Each failure in one or two plain sentences with one way forward; the
tool's own words stay behind Show Log. The bulk table's rows hold (memory,
disk, a cut or damaged file, a missing tool, no network, a download that
doesn't match its checksum, the reference folder, the device restarted).
New for single-cell:

| What happened | What Sandhill says | What it offers |
|---|---|---|
| No barcode list fits | "Only 2% of KO_2's barcodes are on any 10x list Sandhill knows. Is this a 10x Chromium library?" | Choose the Kit…; Leave Out |
| Read 1 and read 2 swapped | "KO_2's barcodes are in the file named R2." | Swap the Files |
| Read 1 too short | "KO_2's read 1 is 24 letters; its kit needs 28 (16 for the barcode, 12 for the UMI)." | Leave Out; what to ask the facility |
| Not gene expression | "KO_2_ADT carries cell barcodes, but almost none of its reads match genes. It looks like an antibody or hashtag library." | Set aside (section 13) |
| Kits differ between libraries | "KO_1 to KO_4 are 3′ v3.1; KO_5 is 3′ v4." | Go On (each library counted with its own kit; the methods say so) |
| Very few cells | "Sandhill found 63 cells in KO_2, where thousands are usual." | Leave Out a Sample…; Go On |
| No clear cliff in the knee plot | "In KO_2, cells and empty droplets don't separate well: the cells found may include empty droplets." | Look at Read quality; Leave Out a Sample…; Go On |
| A barcode list can't be fetched | "This server couldn't reach the barcode list's home (…)." | Try Again; Download on This Mac and Send |

### When it ends: Read quality

**Read quality** is the same step as in bulk, with single-cell's numbers.
On top, a sentence made from them ("8 libraries, 3′ v3.1; 3,900 to 6,100
cells each, 41,233 in all; 2,000 to 2,400 genes per cell; 91% to 95% of
barcodes on 10x's list."), then tiles, then a table per library:
- **read pairs**;
- **valid barcodes:** the share of reads whose barcode is on the list,
  after fixing one letter;
- **placed on genes:** the share of reads counted for a gene, introns
  included;
- **cells found**;
- **mean reads per cell, median genes per cell, median molecules (UMIs)
  per cell**;
- **reads in cells:** the share of placed reads that belong to the cells
  found rather than to empty droplets;
- **sequencing saturation:** how many reads were copies of a molecule
  already seen; high means deeper sequencing would add few new molecules;
- **the kit** found.

These come from simpleaf's own summary files where they give them, and
from the matrices otherwise (checked when building). These are Cell
Ranger's own headline numbers, so a person can set them beside a
facility's web summary.

**Figures:** the **knee plot** (10x calls it the barcode rank plot) per
library: every barcode by its molecules, highest first, with the cells
found coloured; a good library falls off a steep cliff between cells and
empty droplets. And **cells found per library** beside **median genes per
cell**, like the bulk step's two figures. The tool set's R draws them, as
it draws bulk's.

**What to look at,** in the step's own words, with cutoffs proposed for
Juanjose to judge before phase 2 ships, as for bulk:
- **Valid barcodes:** usually above 75% (10x's technical note on web
  summaries, **search**); a warning below.
- **Reads in cells:** usually above 70% (**proposed**); a warning below
  ("much of the sequencing went to empty droplets: often many dead or
  broken cells").
- **Cells found:** a warning under 500 or far above what the kit loads
  (10x calls 500 to 10,000 the usual range, **search**): a clog, a wetting
  failure, or many empty droplets called cells.
- **Mean reads per cell:** shown beside 10x's recommendation of 20,000
  read pairs per cell for new Universal 3′ and 5′ samples. This is a note.
  [10x sequencing depth](https://kb.10xgenomics.com/s/article/115002022743-What-is-the-recommended-sequencing-depth-for-Single-Cell-3-and-5-Gene-Expression-libraries)
- **The knee plot's cliff:** a warning when there is none.
- **Median genes per cell** and **saturation** are shown with one line
  each and are never warnings by themselves (they depend on the cells).

Each warning names the library and offers Leave Out a Sample….

**No MultiQC page in phase 1:** Sandhill's table and figures are the
step's report; whether MultiQC reads simpleaf's summaries is checked when
building.

**Read quality and the Quality check are different steps,** and each page
says so in one line: Read quality judges each library and how its cells
were found; the Quality check (unchanged) judges each cell (its genes,
molecules, % mitochondrial and doublets) and removes the poor ones.

**The report** gains a methods paragraph made from the record: the tools
and their versions, the kit found per library, the barcode lists, the
reference (GENCODE release and genome, the annotation's two filters), how
cells were found, that intronic reads count, the per-library numbers, the
libraries left out and why; with the tools' citations.

**What is kept, and cleaning:**
- Kept: per library, the filtered and unfiltered matrices, simpleaf's
  summary files and the logs (`results/reads/<sample>/`), Read quality's
  table and figures, and the script.
- Not kept: the mapping files simpleaf writes between placing and counting
  (alevin-fry's "RAD" files), deleted as each library finishes; "Keep the
  mapping files" behind Change…, with their size said. Until phase 1
  measures them, the review reserves as much space as the largest
  library's FASTQ files.
- Never touched: the person's FASTQ files; `data/reads/` holds links.
- The reference, its single-cell index and the barcode lists stay for the
  next analysis, listed in Sandhill's Files and removed there, asked first.
- A stopped or failed run can leave part of a library behind; the step
  says how much and offers Clean Up, asked first, as in bulk.

## 8. R or Python

**Recommended: asked at the start, as today; counting is the same for
both.**

- **Where it comes:** Start an Analysis → "What did you sequence?"
  Single-cell RNA-seq → **"What do you start from?"** ("Cell Ranger output
  (one folder per sample)" or "FASTQ files (reads from the sequencer)",
  bulk's step with single-cell words) → **"Work in R or Python?"** (today's
  step, unchanged) → Your reads ("Count on:", the folder, an optional
  sheet) → Name and place. The language comes before the reads because
  the settled rule records it once at the start and the Guide's steps
  depend on it.
- **Counting doesn't depend on it.** The counting tools and their own R
  (for writing the matrices and drawing Read quality's figures) live in
  the reviewed tool set, never in the analysis's R or Python, as the bulk
  count leaves the person's R alone. A person who works in Python needs no
  R of their own, and the other way round.
- **The Guide's rail:** in R, eleven steps (Your reads, Count the reads,
  Read quality, Your samples, Quality check, Clusters, Marker genes, Name
  the clusters, Compare conditions, Pathways, Report); in Python, twelve
  (Normalise after Quality check). The header reads "Single-cell RNA-seq ·
  human, GENCODE 50 · 8 samples", with one chip for the reads folder.
- **Start Again in the other language** makes the new analysis beside the
  first, as today, and **does not count again:** the counted matrices
  belong to the first analysis, so they are copied, as GEO downloads are,
  and the new analysis's three reads steps show as done with the first
  one's Read quality. While a count runs, the menu row says to wait for it.
- **Both languages read the same files,** so their results on one count
  can be compared, as the Python plan's measurements did on its two test
  studies.

## 9. The screens

For a designer to draw later. Nothing is drawn here. They follow the bulk
FASTQ drawings (`docs/design/ui/fastq-bulk/screens-page.html`, built as
drawn) wherever a single-cell screen has a bulk twin.

**New**
1. **Start an Analysis, single-cell's "What do you start from?":** two
   choices, "Cell Ranger output (one folder per sample)" and "FASTQ files
   (reads from the sequencer)", each with one line on what it needs; the
   Single-cell RNA-seq line in "What did you sequence?" names both starts.
2. **Your reads** (Guide step 1) for single-cell: the summary line,
   Organism, the library table (Count tick, name, runs and lanes, files,
   size, kit once known, ⋯ with Change Files…, Rename…, Split Runs and
   Change Kit…), the files set aside with their reasons (index reads, a
   library without read 1, an antibody library after the quick check), and
   the sample sheet card.
3. **The review before counting** (under Count the reads' button, as for
   bulk): the device's lines, the tools and their pins, the reference with
   the single-cell index ("built once on this Mac"), the barcode lists to
   download with their sizes, the total download, free space and time, and
   the script behind Show the Script; a refusal with its numbers and its
   way out.
4. **Count the reads** (Guide step 2): before (three lines: what will
   happen, that the kit is found from the reads, that cells are found the
   way Cell Ranger finds them; Change… with Cores to use, Cells loaded and
   Keep the mapping files), the setting-up lines, the quick check and its
   pause, running (top line, reference line, a row per library), stopped,
   failed, done, and done with 7 of 8.
5. **Read quality** (Guide step 3) for single-cell: the summary sentence,
   tiles, the per-library table, the knee plots, the checks with Leave Out
   a Sample… beside a warning, and What to look at.
6. **The kit question,** when the quick check can't tell: the library,
   what it found ("Read 1 is 28 letters; 2% of barcodes are on any 10x
   list"), the kits to pick from, and Leave Out.

**Changed**
7. **The Guide's header and rail** for a single-cell FASTQ analysis, in R
   (eleven steps) and in Python (twelve).
8. **Your samples** for single-cell: open for naming conditions while
   counting runs, with one line that its cell and gene numbers wait for the
   counts; once counted, as today.
9. **R and Python:** the read-counting tools' card gains the single-cell
   add-on's row (question 2), like the scCODA add-on's row on
   `sandhill-omicverse`'s card: Add…, its review, ready with its pins.
10. **Sandhill's Files:** under References, the single-cell index rows
    (organism, release, tool and version, size, built, analyses using it,
    Remove) and the barcode lists.
11. **Recent and the notification:** "Counting: library 3 of 8", "Cells
    ready: 8 samples, 41,233 cells", "Stopped: no space left".
12. **The report:** the single-cell reads paragraph of the methods.
13. **Start Again in R… / Python…** in a single-cell FASTQ analysis: the
    card's line that the counted cells are copied, not counted again.

## 10. How it is built, and the phases

### How it is built

- **The tools:** an approved add-on to `sandhill-rnaseq` with simpleaf,
  alevin-fry, piscem and R's Matrix package. R draws the figures and
  Sandhill writes the matrices and calls cells. The review gives the
  pins, sizes and commands. Solving the add-on for Apple-silicon Mac and
  Intel/AMD Linux preserved every bulk package pin.
- **Daemon:** the bulk module grows a single-cell side rather than a copy
  of itself (`crates/daemon/src/quick/reads/`):
  - `find.rs`: section 4's rules (both reads, runs of one library joined,
    four folders deep, nf-core/scrnaseq's sheet), by the analysis's kind;
  - `kit.rs` (new): the kits of section 2, the pinned barcode lists, and
    the quick check's kit finding;
  - `reference.rs`: the single-cell index as a new kind of entry in the
    release folder, with its receipt, lock and lease; the filtered
    annotation; the barcode lists as checked downloads in their shared
    folder, under their own lock;
  - `plan.rs`: the device's lines with the single-cell rules;
  - `run.rs` and a second script template beside `count-reads.sh`:
    counting, writing the plain table, finding cells and writing the
    hand-over per library, with the same progress file, Stop, Continue and
    Clean Up;
  - `summary.rs`: Read quality's numbers and checks, and a small R script
    beside `read-quality.R` for the knee plots;
  - `failure.rs`: section 7's new rows.
- **The record:** a single-cell analysis gains the optional `reads` field
  the bulk record has (selection, reference, tools, and now each library's
  kit). Its step order puts Reads, Count the reads and Read quality in
  front of R's eight steps and Python's nine. When a library finishes, the
  record gains its sample's input with the Cell Ranger role at
  `results/reads/<sample>/filtered_feature_bc_matrix`, the way the bulk
  count table became the `counts` input at
  `results/reads/gene_counts.tsv` (the input check that wants inputs under
  `data/` learns this one exception too). Start Again copies these inputs.
- **Protocol** (`crates/proto`, `docs/protocol.md`): the reads methods
  take a single-cell analysis; the review and state gain the kit, the
  barcode lists and each library's cell numbers; `read_quality` gains
  single-cell's fields.
- **App:** single-cell's "What do you start from?" before the language
  step; the reads pages in `app/src/quick/guided/reads/` with single-cell
  words and rows; Read quality's single-cell table and figures; the
  Storage and R and Python rows.

### Phases

Each ends with something Juanjose opens on real data.

1. **Reads to cells on one device, 10x 3′ kits, human and mouse, both
   languages.** First of all, the two checks the plan rests on, on 10x's
   public "1k PBMCs from a Healthy Donor (v3 chemistry)" set (FASTQ files
   5.55 GB, 66,601,887 reads, 1,222 cells by 10x's own count, CC BY 4.0;
   **read** and **search**). Juanjose accepted the gate on 2026-11-28
   after seeing the comparison with 10x's published counts. Then Start an Analysis
   from a FASTQ folder, Your reads with section 4's rules, the review, the
   add-on, the single-cell index, the barcode lists, the kit found from
   read 1's length and the lists, Count the reads with progress, Stop and
   Continue, cells found, the hand-over to Your samples and on through the
   Guide in R and in Python, Start Again copying the cells, and the
   measurements that replace this plan's estimates (index memory, time and
   disk; time, memory and mapping files per library; on Juanjose's Mac and
   on a server).
   *Juanjose opens:* the 1k PBMCs on a Mac, beside 10x's own results for
   the same set, through to named clusters in R and in Python; then a
   study of the lab's own on the lab server.
2. **Read quality and failures.** The Read quality step with its checks
   and knee plots, the quick check (swapped reads, antibody libraries, the
   wrong organism), section 7's failures, Clean Up, the notification, the
   Storage and R and Python rows, Your samples open during the run; 5′
   kits; joining two libraries of one sample (if question 6 says so).
   *Juanjose opens:* that study's Read quality, and a copy with a cut file
   and an antibody library among the others.
3. **More references and getting them there.** Ensembl's species and own
   files, Download on This Mac and Send with the barcode lists, the index
   on another disk.
   *Juanjose opens:* a study of an organism the lab's colleagues use.

Later plans, not phases of this one: nf-core/scrnaseq on servers
(question 10), the libraries and
platforms in section 13, and public single-cell FASTQ from SRA or ENA.

### The phase 1 gate

Written now, so the result can't move the line. On the 1k PBMC set,
against 10x's own filtered matrix for it:
- **Like with like.** That matrix sits in 10x's `3.0.0` folder (**read**),
  so it was most likely made by Cell Ranger 3.0, which counted exons only
  (only Cell Ranger 5 and later could count introns, **search**), with a
  reference of its time. Sandhill's spliced-plus-ambiguous sum is the
  nearest to an exons-only count, so for the gate the cells are found on
  that sum too, and that sum is what is compared, on the genes both
  references have, matched by their IDs. Sandhill's usual count, introns
  included, is expected to show more molecules and genes per cell and
  somewhat more cells; the builder measures it too and writes both results
  into this plan, as phase 1 of the bulk plan did, so the difference isn't
  taken for a fault.
- **Cells:** at least 95% of Cell Ranger's cells also found by Sandhill,
  and Sandhill's own extra cells under 5% of its total (**proposed**; the
  2021 comparison saw "less than 5%" of cells found by only some tools,
  **read**).
- **Genes:** the counts of the cells both found agree, with a median
  per-cell correlation of 0.95 or more (**proposed**; that comparison
  found it "consistently above 0.95", **read**), and no gene families
  appearing in one and not the other, like the Vmn and Olfr artefacts of
  2021.
- **Whole numbers:** every count in every hand-over is whole.
- **Biology:** the same cell types come out of the Guide with the same
  marker genes (Juanjose judges).

If simpleaf fails the gate, building stops and the plan comes back to
Juanjose with STARsolo on devices with 32 GB or more as the first choice.
*(Changed 2026-11-28: there is no other tool to fall back on; a failure
comes back to Juanjose with the numbers. The gate also writes down
simpleaf's own knee cut beside Sandhill's cell finding.)*

### Phase 1 gate measurements (2026-11-28)

**Phase 1 stopped at the gene-family check** *(Juanjose accepted the
result on 2026-11-28 and building carries on)*. The port passed the cell
overlap, extra cells, count correlation and whole-number checks. The
built-in knee cut also fell below the 95% cell overlap mark.

The run used 10x Genomics' public 1k PBMCs v3 library (CC BY 4.0) on a
64 GiB Apple-silicon Mac. Both lanes, all 66,601,887 read pairs, went
through simpleaf 0.31.0, piscem 0.25.0 and alevin-fry 0.19.0. The
reference was GENCODE 50 on the GRCh38 primary assembly with 10x's
gene-type selection. The annotation filter also removed readthrough
transcripts and chrY copies tagged as pseudoautosomal. The Rust port used
ordmag followed by EmptyDrops_CR with the written defaults, including
3,000 expected cells. 10x recorded 1,000 expected
cells for its Cell Ranger 3.0.0 run. The knee used simpleaf's built-in
filter on the same FASTQs and mapping settings. [10x dataset](https://www.10xgenomics.com/datasets/1-k-pbm-cs-from-a-healthy-donor-v-3-chemistry-3-standard-3-0-0) ·
[10x published results](https://cf.10xgenomics.com/samples/cell-exp/3.0.0/pbmc_1k_v3/pbmc_1k_v3_web_summary.html) ·
[Reference gene selection](https://www.10xgenomics.com/support/software/cell-ranger/downloads/cr-ref-build-steps)

| Measure | 10x published | Port, spliced + ambiguous | Port, introns included | Knee, spliced + ambiguous | Knee, introns included |
|---|---:|---:|---:|---:|---:|
| Cells found | 1,222 | 1,227 | 1,226 | 1,150 | 1,150 |
| 10x cells recovered | — | 1,217 (99.59%) | 1,209 (98.94%) | 1,139 (93.21%) | 1,139 (93.21%) |
| Extra cells as share of calls | — | 10 (0.81%) | 17 (1.39%) | 11 (0.96%) | 11 (0.96%) |
| Median per-cell count correlation | — | 0.99086 | 0.97076 | 0.99054 | 0.97063 |
| Median genes per cell | 1,919 | 2,142 | 3,404.5 | 2,196.5 | 3,466 |
| Median molecules per cell | 6,628 | 7,290 | 10,492 | 7,686.5 | 10,922 |
| Genes detected overall | 18,391 | 24,610 | 33,732 | 24,615 | 33,799 |

Correlations use Pearson's measure on the 31,735 shared stable Ensembl
gene IDs in cells found by both methods. The headline gene and molecule
counts use each table's full set of genes. All matrix entries checked were
finite, nonnegative whole numbers. The spliced-plus-ambiguous table had
226,526 barcodes with at least one molecule. Both port runs used 45,000
background droplets. EmptyDrops added 87 cells in the comparison run
and 74 with introns included.

Of 2,226 HGNC groups represented among shared genes, 25 had expression
in only one table in the spliced-plus-ambiguous comparison. For example,
10x recorded 20 molecules across eight clustered protocadherin genes in
the shared cells. simpleaf counted zero for that family in those cells. The
olfactory receptor family 8 showed two molecules in simpleaf and zero
in 10x. Separately, 10x recorded 11,545 molecules across 16 genes in
the pseudoautosomal region 1 group, which had zero in simpleaf's
spliced-plus-ambiguous counts. The other gene-family differences and the
Guide's cell types and marker genes remain unverified. [HGNC gene groups](https://hgnc.genenames.org/download/statistics-and-files/)

**PAR1 follow-up (2026-11-28).** GENCODE 50 gives the X and Y copies
different IDs. The Y copy of CD99 (`ENSG00000292348.3`) has no PAR tag,
so the tag-based filter left both copies in the index. Reads shared by
the two copies lost their gene assignment. The human reference filter
now drops gene models overlapping either GRCh38 pseudoautosomal region
on chrY and keeps the chrX models. The corrected index excluded the Y
copy of CD99. One recount of both FASTQ lanes measured these molecules
in the same 1,217 barcodes shared in the original gate. No cells were
called again for this check. [GRCh38 pseudoautosomal coordinates](https://useast.ensembl.org/info/genome/genebuild/human_PARS.html)

| Molecules in the shared barcodes | 10x published | Original spliced + ambiguous | Corrected spliced + ambiguous | Corrected with introns |
|---|---:|---:|---:|---:|
| All PAR1 genes | 11,545 | 0 | 12,667 | 21,817 |
| CD99 | 2,538 | 0 | 2,796 | 3,409 |

The corrected reference build on disk took 5m 38s and peaked at 17.08 GB
across the builder's processes (16.77 GB for one process). The direct
simpleaf recount took 1m 35s and peaked at 4.76 GB across its processes.
The review asks for at least 24 GB of memory to build a fresh index and
16 GB to count with an existing index. The index's scratch estimate in
the review is 45 GB. The largest library reserves up to 2.5 times its
compressed input size for temporary mapping files.

The exact add-on solver preserved every base package build on both
platforms. The Mac add-on fetched 31.27 MB of archives, added about
186 MB of files, and installed in about 5 seconds after the base install.
The Linux pins add 35.99 MB of archives. The installed tools reported simpleaf 0.31.0, alevin-fry 0.19.0,
piscem 0.25.0 and Matrix 1.7-6 on the Mac.

Preparing the spliced and unspliced reference took about 74 seconds
after annotation filtering. An earlier combined run reached 14.18 GB of
process memory before the index finished. The completed index build
used eight threads, took 4m 15s and reached 14.79 GB of process memory.
The finished index took 4.45 GB and the peak scratch use was about
33.46 GB. The 8 GiB setting limits one sort step. An earlier attempt
briefly reached 49.45 GB of free disk. The completed build used a
memory-backed scratch disk.

Both counts used 16 threads and memory-backed scratch space. The
unfiltered count took 77.98 seconds, reached 4.76 GB of process memory
and used up to 11.81 GB of temporary files. The knee run took 77.80
seconds, reached 4.76 GB and used 11.58 GB of temporary files. Cell
finding in the Rust port took 1.1 seconds on the comparison table and
1.5 seconds with introns. Small Macs and servers still need their own
measurements.

### Phase 2 memory measurements (2026-11-28)

The runs used the same human GENCODE 50 reference as the corrected phase
1 count on the 64 GiB Apple-silicon Mac. The sort setting applies to
piscem's minimizer sort. Other stages have their own memory costs.

| Index build | Time | Peak memory |
|---|---:|---:|
| Phase 1, 8 threads, 8 GiB sort limit, disk | 5m 38s | 17.08 GB across processes |
| 4 threads, 2 GiB sort limit, memory-backed scratch | 7m 32s | 14.88 GB for the largest process |
| 2 threads, 1 GiB sort limit, disk | 14m 43s | 20.95 GB across processes |
| Compact annotation, 4 threads, 1 GiB sort limit, disk | 7m 7s | 11.19 GB physical footprint, 22.03 GB summed resident memory |

The two-thread disk run used the complete selected GTF. The later index
steps overlapped with memory still held by simpleaf's reference builder.

The compact input gives simpleaf the 5,027,718 exon rows it uses to make
transcripts and gene spans. The complete selected GTF stays beside the
index. The comparison checked the sequence of every one of the 675,515
reference entries, their transcript-to-gene assignments, and all 54,859
gene names. They all matched the complete-GTF build. Making the compact
file for the benchmark took 57 seconds. The compact build used four
threads in Rayon and Polars and immediate release of unused mimalloc
pages. Its scratch was on ordinary disk, which stayed at or above 55.67 GB
free during the run.

The physical footprint is the sum of the memory macOS charges to each
running tool, sampled with `proc_pid_rusage`. Summed resident memory also
includes file-backed pages the system can reclaim. The 11.19 GB footprint
supports the 16 GB Mac review limit. Timing and completion on physical
16 GB hardware remain to be checked. [Apple on measuring memory](https://developer.apple.com/videos/play/wwdc2022/10106/)

Counting both lanes of the 1k PBMC library with **four threads and a
1 GiB collation buffer** took **4m 55s** and peaked at **4.60 GB** across
processes. The 16-thread phase 1 recount took 1m 35s and reached 4.76 GB.
Both read 66,601,887 pairs and mapped 58,629,415 (88.03%). The review now
allows 8 GB Macs with a prepared index and caps counting at four
threads below 16 GB. This measurement covers the small PBMC library.
Linux uses a 24 GB minimum to build and 16 GB to count until it has
measurements of its own.

### Phase 3 Ensembl index measurement (2026-11-28)

The pinned Ensembl 116 zebrafish reference (GRCz11) built on an Apple M1
Ultra with 64 GiB installed. The run used simpleaf 0.31.0 and piscem
0.25.0, with four threads, a 1 GiB sort limit and scratch on the internal
disk. It timed Sandhill's gene selection, exon preparation and index
build together, from the checked downloads. It kept 32,543 of 37,241
annotated genes on the genome sequences. The index included 60,498
transcripts and the unspliced gene models.

| Measurement | Zebrafish |
|---|---:|
| Elapsed | 2 min 55 s |
| Peak physical memory charged by macOS, across the process group | 4.89 GB (4.55 GiB) |
| Peak summed resident memory, including shared pages | 7.76 GB (7.23 GiB) |
| Peak working files on disk, including the index in progress | 6.12 GB |
| Finished index on disk | 1.67 GB |
| Lowest free disk space during the run | 62.63 GB |

The zebrafish review allows about five minutes and 12 GB for the build,
plus any missing source files. The run measured an index build on this
Mac. Rat, real zebrafish reads and the server's memory use remain to be
measured.

## 11. Checks

Following `CLAUDE.md`: every daemon feature gets an integration test with
the real tools, skipping with a message when one is missing, with
temporary folders from `tests/common`. Nothing in the checks downloads a
genome, 10x's barcode lists or public reads.

- **A tiny made-up single-cell read set, kept in the repo**
  (`tests/fixtures/cells/`, a few MB), with the small script that made it
  beside it, like `tests/fixtures/reads/make_reads.py`:
  - a made-up "genome" of about 100,000 letters with a dozen made-up
    genes (exons and introns, both strands), some named like the genes the
    Quality check looks for (`MT-…`, `RPL…`, `HB…`), and its GTF, with a
    readthrough transcript and a pseudogene for the annotation filter;
  - a **made-up barcode list** of a few thousand 16-letter barcodes (never
    10x's), and a second made-up list in v2's shape for the kit check;
  - two libraries in the 3′ v3 shape (read 1 of 28 letters, read 2 of
    90), one split over two lanes and one over two "runs": about 300 cells
    of three made-up cell types, each with known molecules per gene, some
    reads from introns, about 3,000 empty droplets carrying a few molecules
    of the shared floating mix, barcodes one letter off the list, and
    copies of the same molecule;
  - one library in the v2 shape (26 letters), one whose read 1 and read 2
    are swapped, one "antibody" library whose read 2 matches no gene, and
    one with read 2 cut short;
  - `expected.tsv`: which barcodes are cells, and each cell's true counts.
- **Daemon tests with the real tools** (skipped with a message when
  missing): the names become the right libraries, runs and lanes; each
  library's kit is found, and the swapped and antibody libraries are
  caught; the annotation filter keeps and drops the right genes; the
  single-cell index builds on the made-up genome; the run counts; the
  cells found are the planted cells within a stated margin (the test
  passes STAR's ten cell-finding settings scaled to the fixture's size,
  learning the empty-droplet mix from barcodes ranked about 400 to 3,000
  instead of 45,000 to 90,000, and expecting about 300 cells instead of
  3,000; real libraries keep STAR's defaults); **every count is whole**
  and close to the truth; the hand-over folder has the three
  files in the shape both readers take, and the unfiltered one can't be
  chosen as a sample; the progress file passes through the right states; a
  run stopped half-way and continued counts only the libraries left; a
  file cut short names its library and the others finish.
- **With real R and Python** (skipped when Seurat or the pinned OmicVerse
  environment is missing): the counted matrices go through Your samples and
  the Quality check in both languages, and Start Again in the other
  language opens the same cells without counting again.
- **File names:** the single-cell patterns join
  `tests/fixtures/reads-names.json` (10x's demultiplexing folders, runs,
  two libraries of one sample, swapped reads).
- **Downloads:** a local web server stands in for the barcode lists' home
  and for GENCODE, as the bulk tests do: progress, a wrong checksum thrown
  away, two analyses sharing one build of the single-cell index.
- **More references and sending:** Check the pinned Ensembl genome and
  GTF choices in the review without downloading them. Build a custom
  index from the made-up genome and GTF in the chosen folder. Check
  Ensembl and untyped gene selection with made-up annotations, and check
  a resumed transfer and a rejected checksum with a made-up barcode
  list. Test the choice and review lines without a window.
- **Failures:** each row of section 7's table from a saved log or a
  made-up case.
- **App tests without a window:** Start an Analysis's single-cell order
  (kind, start, language, reads, place), the pages' states, the device
  verdicts for 8, 16, 32 and 64 GB, and the texts.
- **Never in the checks:** a real genome, 10x's own barcode lists, Cell
  Ranger, public reads. Those are Juanjose's real-data openings.
- The pins move only after these tests pass with the new versions, as
  `sandhill-rnaseq`'s do.

## 12. Settled decisions this touches

Written into the decision files, with the date, once approved.

- **`docs/decisions/window.md`, Start an Analysis:** single-cell RNA-seq
  starts from Cell Ranger output **or from FASTQ files**; "What do you
  start from?" comes before "Work in R or Python?"; a FASTQ analysis has
  Your reads, Count the reads and Read quality before Your samples, in
  both languages; Your samples may open while counting runs; Start Again
  in the other language copies the counted cells instead of counting
  again.
- **The single-cell input rules** (`window.md`): "a raw matrix is refused"
  holds: the hand-over is the filtered matrix, and the raw one stays in the
  results, never an input. "Names each sample after the folder Cell Ranger
  wrote" becomes "after the library" for counted samples. The
  100,000-barcode limit stays.
- **"Estimated counts are rounded and reported"** (2026-11-23) does not
  apply: these counts are whole numbers from the start.
- **`docs/decisions/devices.md`, FASTQ reference storage:** the release
  folder also holds single-cell indexes and the filtered annotation, under
  the same lock, leases, Change… and Remove; 10x's barcode lists sit in a
  `barcodes/` folder at the top of the reference folder, shared by every
  release, with a lock of their own, listed and removed the same way.
- **What Sandhill installed:** the add-on's pins are recorded and removed
  the same way.
- **`docs/decisions/licences.md`** *(changed 2026-11-28: STAR isn't
  installed; Sandhill's port of its cell finding keeps STAR's MIT
  notice)*: simpleaf, alevin-fry and piscem
  (BSD-3-Clause), STAR (MIT in its repository; bioconda's record says
  GPL-3), R's Matrix package (GPL-2 or later), installed into the reviewed
  environment. 10x's barcode lists are downloaded from their pinned homes
  at the person's request, checked against pinned checksums, never shipped
  in the app or the repository. Sandhill's kit check is its own code: Cell
  Ranger's source may be read but not reused ("You agree not to
  redistribute or sublicense the Software"). A port of STAR's cell finding,
  if needed, keeps STAR's MIT notice.
- **Inputs are linked, never copied** (2026-11-22): holds for the FASTQ
  files. The counted matrices are made by the analysis, so they belong to
  it, like GEO downloads.
- **Quitting** (2026-11-08), **folder trust and the lock**, **the
  free-space reserve** (2026-11-26), **ARM Linux refused at Connect:**
  unchanged; a count is a job like any other.
- **The single-cell Quality check** (scop's and OmicVerse's rules, the
  doublet finders, red blood cells): unchanged. It runs on Sandhill's
  counts as on Cell Ranger's.
- **`docs/decisions/agents.md`:** a conversation in a single-cell FASTQ
  analysis starts with Read quality's table as an @ chip beside the
  others, as for bulk.
- **Notifications** (bulk's answer 8): the same macOS notification, with
  single-cell words.

## 13. Risks and what is left out

**Risks**
- **"Like Cell Ranger" is close, not identical.** Another tool finds a
  slightly different set of cells and counts. The evidence for simpleaf is
  of an older version, and one 2025 preprint calls it "variable"; the
  phase 1 gate is the answer, with STARsolo as the fallback. The methods
  name the tools, and Read quality never claims Cell Ranger's numbers.
- **STAR's cell finding on Apple silicon** is unproven (STAR's
  Apple-silicon build only learned to read gzipped files on 2026-10-28,
  and STAR itself hasn't changed since January 2024). It is phase 1's
  first check, with a named fallback (section 6). *(Changed 2026-11-28:
  gone with STAR. The risk now is Sandhill's port of the method, which
  the gate checks against 10x's own cells. With simpleaf only, a gate
  failure has no fallback tool.)*
- **The kit found wrongly** would count with the wrong UMI length or list.
  The quick check's evidence is shown, a doubtful case asks, Change Kit…
  exists, and the checks include each kit's shape.
- **The barcode lists' home** is outside Sandhill's control, and 10x has
  said nothing about the lists on their own (section 2). Their checksums
  are pinned; a Sandhill update can point elsewhere; Download on This Mac
  and Send covers servers that can't reach them; 10x is asked once.
- **simpleaf moves fast** (versions 0.27 to 0.32 between August and
  October 2026, and bioconda one release behind). The pins and the checks
  guard it, as for Salmon.
- **Memory on small Macs** (section 5): the tools' own figures, until
  phase 1 measures on Juanjose's Mac.
- **Big inputs:** a 10x study is often hundreds of GB of reads; the tools
  read them in place, but time grows with them. The review gives the
  expected time from the input size, and the time left once libraries
  finish.
- **Ambient RNA estimates** can be unreliable for small or uniform
  libraries. Read quality records the choice and the original table is
  kept (section 6).
- **10x's facts read through search summaries** (Cell Ranger 11, the
  reference build notes, the web-summary numbers): read again on 10x's
  pages in phase 1.
- **The explanations and cutoffs must be right.** Juanjose reads every
  step text, What to look at and warning before phases 1 and 2 ship, as
  before.

**Left out** (each could be a plan of its own later):
- **Antibodies with RNA (CITE-seq, TotalSeq), cell hashing and CellPlex**
  (several samples in one library, told apart by tags or genotype): the
  hand-over already sets antibody rows aside; counting them needs a
  feature list per experiment and a second matrix.
- **Multiome (RNA with ATAC):** the RNA half is a 3′ library with its own
  list; the ATAC half needs other tools.
- **Immune receptors (TCR, BCR; 10x V(D)J):** a different kind of library
  and analysis.
- **Spatial (Visium, Visium HD, Xenium):** images and spots, another kind
  of analysis.
- **10x Flex (fixed RNA, probes):** simpleaf counts it since 0.27.0; a
  likely next addition once the 3′ kits are solid.
- **Other platforms** (section 2): Parse, BD Rhapsody, Drop-seq,
  Smart-seq plates, and others.
- **RNA velocity** (the spliced and unspliced counts
  are kept but not used), **BAM files** and a genome browser.
- **Public single-cell FASTQ from SRA or ENA:** the next plan after this
  one, as for bulk; GEO's filtered files already work.
- **Cell Ranger itself** (section 1), and the tools already on a server in
  place of Sandhill's pinned set.
- **Clusters with a scheduler:** the login-node line and its tick, as for
  bulk; the cluster plan covers both.
- **Copying reads from the Mac to a server.**

## 14. What was read on the web, and what wasn't

Read on 2026-11-28 through a page reader, web searches and the public
package records; no browser was started.

- **simpleaf, alevin-fry, piscem:** GitHub's release records and
  bioconda's package records (versions, dates, platforms, licences);
  simpleaf's current documentation pages (installation, index and quant
  commands, chemistries), its `chemistries.json` and
  `permit_list_info.json`; alevin-fry's documentation (permit lists,
  resolution rules, output files); piscem's README; fishpond's and pyroe's
  reader pages; the 2022 Nature Methods paper and the 2023 preprint
  (Europe PMC copies). **Not found:** build and counting times, a
  recommended read length, a statement that `cr-like` gives whole
  numbers, any licence words on the barcode lists, whether `10xv3` names
  v3.1 and `10xv2-5p` names 5′ v1.
- **STAR and STARsolo:** GitHub's releases, the licence file,
  `docs/STARsolo.md`, `parametersDefault` and the code that re-finds cells
  from a counted table; the manual's source; bioconda's record and its
  change that made STAR read gzipped files on Apple silicon; the 2021
  preprint (version 1, through a summary; no journal version found).
  **Not found:** a human index's size on disk, any STARsolo run on Apple
  silicon, which full-gene counting matches Cell Ranger 7's introns.
- **kallisto | bustools:** PyPI's record and the source archive of
  kb-python 0.31.0 (its code, licence and packaged programs), the release
  records of kallisto and bustools and bustools' cell filter code,
  bioconda's records, kallisto's documentation pages, the prebuilt indexes'
  release record, the 2024 protocol preprint and the 2025 Nucleic Acids
  Research paper (Europe PMC copies), and the 2021 Nature Biotechnology
  paper's supplementary table. **Not read:** the protocol's journal version
  and the 2021 paper's main text (behind a paywall); memory, disk or time
  to build a human index; any 5′ setting.
- **Cell Ranger and 10x:** 10x's public source repository at
  `cellranger-10.1.0` (licence, chemistry definitions, kit detection, cell
  calling, outputs, the FASTQ name pattern) and its GitHub release record;
  the reference and dataset files' sizes from 10x's download server
  without a login. **10x's own web pages answered "too many requests",
  "forbidden" or "unauthorised":** Cell Ranger 11's date and contents, the
  system requirements, the download licence and form, the reference build
  notes, the intron default, the FASTQ page, the web-summary guide and the
  datasets' licence came through search summaries only. The licence text
  shown with the download wasn't read (only an undated copy kept by
  another site).
- **nf-core/scrnaseq:** 4.2.0's release record, `nextflow.config`,
  `conf/base.config`, the parameters, usage and output pages, the
  changelog and the code that runs STARsolo and CellBender; nf-core's
  Cell Ranger module README.
- **Comparisons:** GigaScience 2022 and Genome Biology 2021 in full
  (Europe PMC copies; their per-tool memory and time are in figures that
  weren't read); the 2025 preprint's abstract only.
- **Ambient RNA and empty droplets:** DropletUtils' release page and its
  `emptyDropsCellRanger`, `emptyDrops` and `write10xCounts` pages; the
  OSCA book's droplet chapter (release 3.22); SoupX on CRAN (GPL-2) and on
  GitHub (GPL-3), which disagree; CellBender's pages; decontX's page; the
  2023 Genome Biology comparison of background removal.
- **Other platforms:** Parse's data-analysis page, a 2024 BMC Genomics
  study of Parse data, BD's pipeline page, kallisto's SPLiT-seq page.
- **GENCODE:** the human release 50 folder (it has
  `gencode.v50.primary_assembly.annotation.gtf.gz`, 119 MB, beside the
  all-regions GTF Sandhill pins; dated 2026-06-09).
- **bioconda's records for R packages:** DropletUtils (1.30.0, no
  Apple-silicon build), its dependencies (`beachmat.hdf5` also without
  one), SingleCellExperiment and fishpond (for any system).

## Questions for Juanjose

Each with the choices, what each costs, and a recommendation.

1. **Which tool counts the cells?**
   - **Recommended: simpleaf everywhere, with the cells found by STAR's
     copy of Cell Ranger's method, after it passes the phase 1 gate
     against Cell Ranger's own results.** Costs: close to Cell Ranger but
     not identical; the proof of that is phase 1's first work. Gives: a 16
     GB Mac and any modest server can count; one tool, one answer.
   - STARsolo on devices with 32 GB or more, simpleaf below. Costs: two
     tools to pin, test and explain, and the same reads give slightly
     different cells on two devices. Gives: the closest match to Cell
     Ranger where memory allows.
   - STARsolo only. Costs: every Mac under 32 GB refused; STARsolo on
     Apple silicon unproven; a tool unchanged since January 2024. Gives:
     the closest match to Cell Ranger.

2. **Where do the single-cell tools go?**
   - **Recommended: an add-on to Sandhill's read-counting tools
     (`sandhill-rnaseq`), added the first time a single-cell count is
     planned, reviewed first,** as the scCODA add-on joins
     `sandhill-omicverse`. Costs: one more row of pins to keep in step
     with the bulk ones. Gives: one tool set and one R on the device, and
     nothing new for people who only count bulk reads.
   - A second tool set of its own. Costs: a second R on the device (the
     bulk set measured 2.11 GB in all on a Mac) and a second card in R and
     Python. Gives: bulk and single-cell pins move apart.

3. **Which kits in the first phase? Which kit does your lab use?**
   - **Recommended: 10x 3′ v2, v3, v3.1 and v4 in phase 1, found from the
     reads; 5′ gene expression in phase 2.** Costs: a 5′ study waits for
     phase 2. If your lab's own libraries are 5′, say so and 5′ moves into
     phase 1.
   - 3′ v3.1 and v4 only. Costs: older v2 and v3 studies can't be counted.
     Gives: a slightly shorter phase 1.

4. **Count reads that fall in introns?**
   - **Recommended: yes, always, as Cell Ranger does by default since
     version 7.** Costs: counts differ a little from studies counted with
     Cell Ranger 6 or older (more molecules and genes per cell). Gives: one
     rule for cells and nuclei, so nobody is asked which they have, and
     counts like a facility's current Cell Ranger.
   - simpleaf's authors' advice: spliced plus ambiguous for whole cells,
     all three for nuclei, asked per analysis ("Cells or nuclei?"). Costs:
     a question beginners may not know how to answer, and counts unlike
     current Cell Ranger's.
   - Exons only. Costs: single-nucleus libraries lose most of their reads.

5. **Which genes are counted?**
   - **Recommended: 10x's selection (protein-coding, lncRNA, immunoglobulin
     and T-cell receptor genes; readthrough transcripts dropped), applied to
     GENCODE 50, as Cell Ranger's own references are made.** Costs: about
     half of GENCODE's genes (small RNAs, most pseudogenes) aren't counted.
     Gives: counts made the way Cell Ranger's are, so a facility's output
     and Sandhill's agree.
   - Every gene in GENCODE's annotation, as bulk counts them. Costs:
     overlapping readthrough transcripts and pseudogenes take reads from
     real genes; unlike Cell Ranger. Gives: up to 10% more cells per sample
     in a 2022 comparison, and the same genes as a bulk count.

6. **Two libraries of one sample (two channels of the same cells or the
   same mouse)?**
   - **Recommended: each library counted alone, then joined into one
     sample when you give them the same sample name in Your reads, their
     barcodes marked -1 and -2 as Cell Ranger does; in phase 2.** Costs:
     one more thing to build and explain. Gives: Compare conditions counts
     that mouse once, as it should.
   - Each library always its own sample. Costs: two channels of one mouse
     would count as two mice in Compare conditions, which makes results
     look surer than they are; Your samples would warn.
   - Out for now. Costs: such studies can't be counted.

7. **Ambient RNA (floating RNA from broken cells)?**
   - **Recommended: left in, as Cell Ranger leaves it, with one line in
     Read quality and the unfiltered matrix kept for a later step.** Costs:
     tissues with many broken cells keep a faint haze of other cells'
     genes.
   - Removed with SoupX by default. Costs: it needs clusters before the
     Quality check, so the steps' order changes; counts no longer match
     Cell Ranger's; another tool to pin and test.
   - Removed with CellBender. Costs: many hours per library without a
     graphics card; PyTorch in the tool set.

8. **May an 8 GB Mac count single-cell reads?**
   - **Recommended: refused until phase 1 measures, then offered if the
     human index builds within about 5 GB with a lower memory cap.** Costs:
     8 GB Macs wait, and may still be refused. Gives: no Mac is sent into a
     run that swaps for hours.
   - Never, as for bulk. Costs: the smallest Macs never count single-cell
     reads, even if they could.
   - Always allowed, with a warning. Costs: a run may crawl or fail after
     a long wait.

9. **10x's barcode lists?**
   - **Recommended: downloaded once per device from the copies simpleaf's
     makers host, each checked against a pinned checksum and listed in the
     review; and 10x support asked once, before phase 1 ships, whether
     this is fine.** Costs: depends on a site outside Sandhill; a short
     email from you or, with your approval, from the builder.
   - Shipped inside Sandhill. Costs: 10x's licence forbids passing on its
     software and the lists come only inside it; Sandhill is GPL-3 and
     can't carry them.
   - Taken from the person's own Cell Ranger. Costs: most people have none;
     Cell Ranger runs only on Linux.

10. **Cell Ranger itself, and nf-core/scrnaseq?**
    - **Recommended: Sandhill neither installs nor runs Cell Ranger; Cell
      Ranger output stays a start of its own. nf-core/scrnaseq becomes a
      later choice on servers, like the full bulk pipeline.** Costs:
      someone who must write "Cell Ranger" in a paper runs it outside
      Sandhill; no alignments (BAM files) for single-cell yet.
    - Sandhill runs a Cell Ranger the person installed on a server. Costs:
      Linux only, 64 GB of memory, the person downloads it from 10x by
      hand; one more tool whose versions and options Sandhill follows.
    - nf-core/scrnaseq as phase 4 of this plan. Costs: containers on the
      server, CellBender's hours unless turned off, and the side-by-side
      work again.

11. **Which reads do you open at the end of phase 1?**
    - **Recommended: 10x's public "1k PBMCs" set (3′ v3, 5.55 GB of FASTQ
      files) on your Mac, beside 10x's own results for it, then a study of
      your own on the lab server.** Costs: one download by hand; you pick
      your study.
    - Only a study of your own. Costs: no published answer to compare
      with.

12. **The names of the three new steps:** "Your reads", "Count the reads"
    and "Read quality", as in bulk.
    - **Recommended: the same three names.** Costs: "Count the reads" also
      finds the cells, which its first line says.
    - "Find the cells" for the second step. Costs: two names for the same
      step in bulk and single-cell.

## Juanjose's answers (2026-11-28)

Approved, with every recommended answer except ambient RNA:

1. **Counting tool:** simpleaf (alevin-fry) everywhere, with STAR's copy of Cell Ranger's cell finding, once it passes phase 1's check against 10x's own results. *Changed the same day: simpleaf only, the cells found by Sandhill's own port of that method, no STAR (see "simpleaf only" below).*
2. **Where the tools go:** an add-on to `sandhill-rnaseq`, asked first.
3. **Kits:** 10x 3′ v2, v3, v3.1 and v4 in phase 1; 5′ in phase 2.
4. **Introns:** always counted, as Cell Ranger 7 and later do.
5. **Genes:** 10x's selection applied to GENCODE 50, to match Cell Ranger.
6. **Two libraries from one sample:** each counted alone, then joined when given the same name in Your reads (phase 2).
7. **Ambient RNA: removed by default, and a person can choose not to** (his note: "default to remove, but can choose not to."). This replaces the plan's recommendation to leave it in: phase 1 or 2 must pick the removal tool, say what it costs, and keep the unremoved table. *Withdrawn the same day: no ambient RNA removal in single-cell FASTQ; people remove it later in R or Python (see "After the phase 1 gate" below).*
8. **8 GB Macs:** refused until phase 1 measures memory.
9. **Barcode lists:** downloaded from the copies simpleaf's makers host, checked against pinned fingerprints; ask 10x support once before phase 1 ships.
10. **Cell Ranger and nf-core/scrnaseq:** never run Cell Ranger; nf-core/scrnaseq later, on servers.
11. **Phase 1's real data:** 10x's public 1k PBMCs on this Mac beside 10x's own results, then one of the lab's studies on the lab server.
12. **Step names:** the bulk names, "Your reads", "Count the reads", "Read quality".

His note on who builds it: "Let codex TZ account to do this job."

### simpleaf only (Juanjose, 2026-11-28)

His words: "only support simpleaf, no other tools like cellranger or star". This changes answer 1 and the sections that lean on STAR:
- **simpleaf is the only program that counts single-cell reads.** No STAR or STARsolo, no Cell Ranger, no kallisto. STAR isn't installed in the add-on, even for finding cells.
- **The cells are found by Sandhill's own code,** a port of the same Cell Ranger method (the first cut, then EmptyDrops_CR) from STAR's MIT-licensed code, keeping its notice. This was section 6's written backup; it is now the method. It is checked against 10x's own filtered matrix in the phase 1 gate, not against STAR.
- **No fallback tool.** If simpleaf fails the phase 1 gate, building stops and the result comes back to Juanjose.
- **The phase 1 gate also measures simpleaf's own knee cut** on the 1k PBMCs, beside Sandhill's port, so Juanjose can see what the simpler route would give.
- **Cell Ranger's folder layout stays** for the hand-over: the rule is about programs, not the files the Guide reads.
- **Ambient RNA removal** (answer 7) needs a program or code beyond simpleaf. The builder proposes it first (name, licence, memory, Apple-silicon build, time) for Juanjose's word before anything is installed.
- **nf-core/scrnaseq,** if it comes later on servers, runs only with its simpleaf route.
- **The nf-core bulk pipeline isn't affected:** nf-core/rnaseq's STAR stays.

The sections above keep their wording as history where they name STAR; this section wins where they differ.

### After the phase 1 gate (Juanjose, 2026-11-28)

- **The gate is accepted; building carries on** (question 270: "Accept and carry on"). The port passed cells (99.59%, 0.81% extra), counts (median correlation 0.991) and whole numbers; it missed the gene-family line (25 of 2,226 families in one table only). Juanjose accepted that. Fixing a mistake in Sandhill's own reference preparation is still ordinary work: the PAR1 genes (CD99 and the others shared by X and Y), counted by 10x and absent from Sandhill's table, are checked and fixed if the annotation filter dropped them.
- **No ambient RNA removal in single-cell FASTQ.** His words: "remove the ambient RNA removal plan for single cell FASTQ. User can do it after preprocessing in python or R." This replaces answer 7 and the SoupX proposal in section 6: Count the reads has no "Remove floating RNA" choice, installs no SoupX or Seurat, and writes no `filtered_feature_bc_matrix_uncorrected/`. The hand-over is the counted table as found, as Cell Ranger leaves it. `raw_feature_bc_matrix/` stays beside it, with every droplet, so a person can remove ambient RNA later in R or Python.

This section wins where the sections above differ.

### After phase 1 was built (Juanjose, 2026-11-28)

Questions 280 to 283:
- **The screens' wording is fine:** every line in [fastq-singlecell-words.md](fastq-singlecell-words.md), as built.
- **The email to 10x Genomics support is approved as drafted** ([fastq-singlecell-barcode-email.md](fastq-singlecell-barcode-email.md)). Juanjose sends it himself, from his own email; no thread sends it.
- **Lower the memory minimums.** Phase 1 measured 17.1 GB at the peak of the human index build (8 threads) and 4.8 GB counting one library, and set 24 GB to build and 16 GB to count. Phase 2 measures the index build with fewer threads and the tools' memory settings so it fits a 16 GB Mac, and lets an 8 GB Mac count once the index exists if counting stays near 5 GB; the review's minimums follow the measurements.
- **Phase 2 starts now,** before Juanjose tries phase 1 on real data.

### After phase 2 was built (Juanjose, 2026-11-28)

Questions 285 and 286: **phase 2's new wording is fine** (the "Phase 2 wording for approval" section of [fastq-singlecell-words.md](fastq-singlecell-words.md)), and **phase 3 starts now.**

### After phase 3 was built (Juanjose, 2026-11-28)

Question 295: **phase 3's new wording is fine** (the "Phase 3 wording for approval" section of [fastq-singlecell-words.md](fastq-singlecell-words.md)). All three phases of this plan are built; the later plans named in section 10 (nf-core/scrnaseq on servers, other libraries and platforms, public single-cell FASTQ from SRA or ENA) wait for their own plans.
