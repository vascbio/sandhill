# Licences

Settled decisions about Sandhill's licence and code taken from elsewhere.
Moved here unchanged from `CLAUDE.md` on 2026-11-15. Brand marks and fonts
are in `look.md`.

- Positron and Kallichore are Elastic License 2.0: do not copy their code.
  Ark and Air are MIT and may be used.
- Open source and non-commercial (Juanjose, 2026-11-06): Sandhill is under
  GPL-3.0-or-later (`LICENSE`, and `license` in Sandhill's own `Cargo.toml`
  files), with no paid version. Code taken from elsewhere must be under a
  GPL-3.0-compatible licence; vendored dependencies retain their own licences.
  Sandhill.app carries every component's notices in `Resources/licenses`
  and beside each bundled program (2026-11-14): `notices/make.sh`
  (cargo-about) lists the Rust libraries of the app and the daemon, and a
  library under a licence not accepted in `notices/about.toml` fails the
  build; `notices/libghostty-vt/` holds the terminal engine's C/C++/Zig
  libraries' licences; Ark, ruff and ty keep theirs in `daemons/*.notices`.
  At the nsh switch (Juanjose, 2026-11-26), nsh (Apache-2.0) and its libraries
  are listed by cargo-about. Code reused from gpui-cn keeps its
  `LICENSE-APACHE` and `LICENSE-MUXY`, and the colouring queries from
  GPUI Component keep their Apache-2.0 licence. Sandhill colours code with
  tree-sitter.
- Sandhill's copies of nsh (Juanjose, 2026-12-04, Q636 B and Q637 not now,
  `docs/design/less-code-plan.md`). The copies in `app/vendor/` keep the
  release's code with Sandhill's changes, what building Sandhill needs,
  and every licence file and notice (`LICENSE-APACHE`,
  `fonts/katex.LICENSE.txt`). The releases' own tests and lock files are
  left out. Offering the changes to nsh's makers waits (Juanjose,
  2026-12-04, Q637: not now). The existing
  [nsh issue #4415](https://github.com/longbridge/nsh/issues/4415) stays as
  filed. A copy is dropped once nsh's release offers the same behaviour.
- Tools used only in checks (Juanjose, 2026-12-05,
  `docs/design/property-tests-plan.md`): proptest (MIT OR Apache-2.0)
  is a test-only dependency; `notices/about.toml` leaves test-only
  dependencies out, since none ships. Kani (MIT OR Apache-2.0) runs
  only in GitHub's weekly checks, with CBMC, whose 4-clause BSD
  licence (it has an advertising clause) isn't GPL-compatible. Neither
  ships, links into Sandhill or leaves code in it, so the rule for code
  taken from elsewhere doesn't reach them.
- File and language logos (Juanjose, 2026-11-26, after reading each owner's
  published rules): Sandhill draws its own icons for Jupyter notebooks,
  Word, PowerPoint, Quarto and Snakemake files, using no part of their
  owners' logos, and its own shell mark (a prompt, >_) in place of
  Bash's logo, whose Developer Icons copy is gone (Juanjose, 2026-11-26);
  Python, R, Git and Markdown keep their marks with the credit their
  owners ask for. `docs/design/ui/icons/vendor/NOTICE.txt`,
  which the app ships in `Resources/licenses/icons/`, credits the R logo
  (© The R Foundation, CC-BY-SA 4.0, modified; Sandhill's adapted R
  artwork is shared under the same licence, chosen over GPL-2-only, which
  doesn't sit with a GPL-3 app) and the Git logo (by Jason Long, CC BY
  3.0, modified), and notes the Python logo under the PSF's trademark
  policy (recoloured file icons that refer to Python are allowed; a
  commercial use would need permission) and the Markdown mark (CC0).
- Agent marks (Juanjose, 2026-11-27, [agent removal](agents.md#the-agents)):
  the removed integrations' artwork and its notices were dropped.
  The notices for Claude Code, Codex and the other icon sources still ship.
- The AI pane's look (Juanjose, 2026-12-18, Q1466–Q1479,
  `docs/design/ai-pane-kokonut-plan.md`) is redrawn after KokonutUI's free
  AI parts (kokonut-labs/kokonutui at commit 0a991d4f, MIT, "Copyright (c)
  2025 kokonutUI"): their sizes, corners, rings, shadows and colours are
  written into Sandhill's own nsh code (`app/src/agents/surfaces.rs` and
  `look.rs`), and none of their React code is used. `notices/kokonutui-MIT.txt`
  carries the notice, and `notices/make.sh` adds it to the app's notices.
  Kokonut UI Pro, a separate paid product whose terms forbid its use in
  open-source projects, is not used, not even its look.
- ComBat-ref (Juanjose, 2026-11-19): the Explore a Table R templates include
  Xiaoyu Zhang's MIT-licensed ComBat-ref code. Keep its copyright and
  permission notice with the code, including in the copy used by `steps.R`.
  `crates/daemon/assets/quick/combat_ref.R` records the pinned upstream
  revision and carries the full notice.
- FASTQ counting (Juanjose, 2026-11-27, Salmon updated 2026-12-14):
  Sandhill's review asks before installing
  [Salmon 1.12.1](https://github.com/COMBINE-lab/salmon/blob/v1.12.1/LICENSE)
  (GPL-3.0), [fastp](https://github.com/OpenGene/fastp/blob/master/LICENSE)
  (MIT), [MultiQC](https://github.com/MultiQC/MultiQC/blob/main/LICENSE)
  (GPL-3.0-or-later) and [tximport](https://bioconductor.org/packages/release/bioc/html/tximport.html)
  (LGPL >= 2). The reference downloads use
  [GENCODE's open-access data](https://www.gencodegenes.org/pages/data_access.html).
  The test fixture keeps short reference fragments and simulated reads.
- The full pipeline (Juanjose, 2026-11-27): Sandhill's review asks before
  installing Nextflow 26.10.7 (Apache-2.0) and OpenJDK 21
  (GPL-2.0-or-later WITH Classpath-exception-2.0) into sandhill-nextflow.
  Nextflow fetches nf-core/rnaseq 3.28.0 (MIT) and the tools' images
  nf-core names, at the person's request; Sandhill ships none of them,
  but for one file made from two of nf-core/rnaseq's own: the metro
  map's stations, lines, names and step patterns (Juanjose, 2026-12-09,
  Q1091; `docs/design/metro-map-plan.md`, section 9), in
  `crates/daemon/assets/quick/metro/` with a `NOTICE` (the source, the
  release and commit, the two files and what was changed), carried by
  the daemon and the app, whose notices carry nf-core/rnaseq's MIT
  licence (`notices/nf-core-rnaseq-MIT.txt`). nf-core's name and logo
  are not drawn. nf-metro (MIT), which laid nf-core's map out, is a tool
  used to make maps and is not shipped. The Bulk ATAC-seq map (phase 3,
  2026-12-09) is Sandhill's own, written from nf-core/atacseq's step
  names and laid out by nf-metro 2.1.0 from its published container on
  the lab server; the same folder's `NOTICE` says how, and both programs'
  notices carry nf-core/atacseq's MIT licence
  (`notices/nf-core-atacseq-MIT.txt`). The ChIP-seq map (phase 4,
  2026-12-09) is made the same way from nf-core/chipseq's step names, in
  the order of the grey picture the release ships; both programs' notices
  carry nf-core/chipseq's MIT licence (`notices/nf-core-chipseq-MIT.txt`). The CUT&RUN and CUT&Tag map (phase 5,
  2026-12-11) is made the same way from nf-core/cutandrun's step names,
  in the order of the flow picture the release ships; both programs'
  notices carry nf-core/cutandrun's MIT licence
  (`notices/nf-core-cutandrun-MIT.txt`). Since 2026-12-13 (Juanjose,
  Q1308) these three of Sandhill's own put three boxes in each row, in the
  pipelines' order, and `tools/metro-map/pack.py` draws each box round its
  stations from nf-metro's layout; Bulk RNA-seq's stays nf-core's.
- Bulk ATAC-seq (Juanjose, 2026-11-29) uses nf-core/atacseq (MIT), fetched
  by Nextflow with the tools' images after review. Sandhill ships two human
  reference files from ENCODE (GRCh38 problem regions and gene starts) and
  the excluderanges GRCm39 problem regions (CC BY 4.0), converted to BED.
  Their credits, sources, checksums and the conversion are in
  `crates/daemon/assets/quick/atac/NOTICE`, carried with the reference
  files and in the app's licence folder.
- CUT&RUN and CUT&Tag (Juanjose, 2026-12-08, Q980; built 2026-12-09) use
  nf-core/cutandrun (MIT), fetched by Nextflow with the tools' images after
  review. Sandhill ships the CUT&RUN suspect lists for hg38 and mm39
  (Nordin and others 2023, CC BY 4.0), unchanged from the copies the pinned
  pipeline bundles; their credit, source and checksums are in
  `crates/daemon/assets/quick/cutandrun/NOTICE`, carried with the reference
  files and in the app's licence folder. The *E. coli* K-12 MG1655 genome
  for a spike-in is not shipped: it is fetched from NCBI's RefSeq only when
  a person names the spike-in, checked against an MD5 Sandhill ships.
  The Guide after the peaks (Juanjose, 2026-12-06) installs into the
  analysis's R on request, as DESeq2 is: ChIPseeker and txdbmaker
  (Artistic-2.0), monaLisa (GPL (>= 3)), TFBSTools (GPL-2) and JASPAR2024
  (GPL-2), whose JASPAR data (CC BY 4.0) are downloaded once into the
  analysis and credited in the report. Sandhill ships none of them.

- The Signal tab's reader (Juanjose, 2026-12-07, Q940,
  `docs/design/done/genome-browser-plan.md`): the daemon reads bigWig tracks
  with [bigtools](https://github.com/jackh726/bigtools) 0.5.8 (MIT), pinned
  exactly, with only its `read` feature: no web client, writer or tools.
  It brings libdeflater and libdeflate-sys (Apache-2.0, building the
  libdeflate C library, MIT) and index_list (MPL-2.0), under licences
  `notices/about.toml` already accepts; cargo-about lists them in the
  notices, and `notices/make.sh` adds libdeflate's own MIT notice
  (`notices/libdeflate-MIT.txt`), which cargo-about doesn't find. The
  tests keep two million bases of an ENCODE human track (free to use
  without restrictions) and a piece of GENCODE 50's annotation (open
  access), credited in `crates/daemon/tests/fixtures/signal/README.md`.
  Copy the Tracks to This Mac (2026-12-08, Q945: A) writes an IGV
  session file in IGV desktop's own format for people who use IGV (MIT);
  Sandhill ships, starts and links to nothing of IGV's, and copies only
  the analysis's own files.

- Immunofluorescence readers (Juanjose, 2026-12-01, questions 472 and 486):
  sandhill-imaging installs tifffile, czifile, liffile, nd2, oirfile and
  imagecodecs (BSD-3-Clause) with their pinned dependencies on request.
  The review shows licences, and the archive list and inventory are in
  `crates/daemon/assets/quick/sandhill-imaging.json` and
  `notices/sandhill-imaging.txt`. Package archives carry their own licences.
  Sandhill distributes the list. PyTorch and InstanSeg have a later review.
  The human test sets are opened by Juanjose. Repository reader tests use
  synthetic images (475).

- Immunofluorescence cell finders (Juanjose, 2026-12-01, questions
  465, 473 and 486). Find the cells offers a separate review for
  conda-forge PyTorch 2.14.1 generic builds (BSD-3-Clause), the
  instanseg-torch 0.1.2 wheel and its fluorescence model 0.1.1
  (Apache-2.0). The model archive identifies CPDMI 2023 (CC BY 4.0) as
  its training source. The classical finder uses the reader
  environment. Cellpose 4.2.1.1 with `cpsam_v2` has its own review
  and is only offered for non-commercial work (CC BY-NC training
  data). The pins, checksums and notices sit beside the reader pins.

- Finder-specific imaging reviews (Juanjose, 2026-12-01, Q503 and Q505).
  Classical shows the scikit-image and Shapely BSD-3-Clause pins and
  their dependencies. Cellpose keeps its separate non-commercial
  review in Find the cells.

- Brightfield (Juanjose, 2026-12-30). Cellpose 4.2.1.1 and `cpsam_v2`
  may be evaluated for non-commercial work. If offered in Brightfield,
  show the separate non-commercial licence notice before installation,
  as in Immunofluorescence. The authors report CC BY-NC training
  data. An existing installation does not count as acceptance.

- Immunofluorescence optional runtimes (Juanjose, 2026-12-02, Q530,
  building Q472 and Q473 from 2026-12-01). Bio-Formats 8.5.0
  (GPL-2.0-or-later) uses the pinned upstream bundle and conda-forge
  OpenJDK 21 (GPL-2.0-or-later with Classpath exception). The NVIDIA
  review names CUDA and cuDNN's terms separately from PyTorch's
  BSD-3-Clause licence. They are fetched directly from their pinned
  sources after review. The archive list and third-party notices are
  in `crates/daemon/assets/quick/sandhill-imaging-*.json` and
  `notices/sandhill-imaging.txt`. Area measurement reuses the
  reader environment's NumPy, SciPy and TIFF packages. QuPath
  geometry export reuses the cell finder's Shapely.

- Immunofluorescence runtime reviews (Juanjose, 2026-12-02, Q546–Q547).
  The NVIDIA review names the separately pinned CUDA 12.9 and cuDNN
  9.28.1.4 builds alongside the device and driver. Bio-Formats keeps
  its separate GPL-2.0-or-later review for fluorescence VSI. Area,
  vessel and coverage measurements use the existing reader environment's
  NumPy, SciPy, TIFF and image packages. QuPath cell geometry export
  uses the classical cell tools' Shapely package.

- RT-qPCR (Juanjose, 2026-12-08, `docs/design/western-qpcr-plan.md`,
  section 18): nothing new ships. The readers, the checks and the
  standard curve are Sandhill's own code; allotropy was read as a
  description of real files, not copied. Test data stays outside the
  repository: the reading gates fetch the public files into a temporary
  folder and delete it after each check (Q1033).

- Statistics and graphs (Juanjose, 2026-12-08, Q1072,
  `docs/design/stats-graphs-plan.md`): nothing new ships inside
  Sandhill. The tests are R's own, and short tests in Sandhill's own R
  (Dunnett's exact distribution, Games–Howell, Dunnett's T3, Dunn's, and
  the rank sums after Friedman's test), checked against published
  answers; Tukey's is R's own `ptukey` (Juanjose, 2026-12-09, Q1097,
  Q1098). Phase 1 installs nothing (Q1084). Sandhill's own install
  list has a "Statistics" kit (emmeans and multcomp, GPL-2 or GPL-3 and
  GPL-2, with mvtnorm), added for the Guides' Compare groups on
  2026-12-09; phase 2 extends that kit with survival and nlme for two
  factors, repeated measures and mixed models, rather than making a
  second one, offered on the R and Python page and in Explore's Getting
  Ready, installed by the rules already settled. Sandhill's own R (conda-forge's `r-base`) is
  built without R's recommended packages, so the kit names survival
  (LGPL >= 2) and nlme (GPL >= 2) itself (found in phase 0,
  2026-12-09). rstatix, ggpubr, PMCMRplus, DescTools and drc are only
  answer keys for the checks, in their own temporary R; none is copied
  into Sandhill.
