//! Motifs against the genome in real R (Juanjose, 2026-12-07, Q903-Q908;
//! `docs/design/motifs-against-the-genome-plan.md`): on a made-up genome
//! with one motif planted in every open region and another only where
//! regions opened, the check against the genome finds the first and the
//! bins the second, its table and figure are written, the same every
//! time, and the Report's script draws the figure again from the table.
//! Skips (and says so) without R or monaLisa.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn rscript() -> PathBuf {
    std::env::var_os("SANDHILL_TEST_RSCRIPT").map_or_else(
        || {
            if Path::new("/opt/homebrew/bin/Rscript").is_file() {
                PathBuf::from("/opt/homebrew/bin/Rscript")
            } else {
                PathBuf::from("Rscript")
            }
        },
        PathBuf::from,
    )
}

/// Runs `code` after the templates are defined, in `folder`; `None` with
/// a message when R or a package is missing.
fn run_r(folder: &Path, code: &str, packages: &[&str], test: &str) -> Option<String> {
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let needed = packages
        .iter()
        .map(|p| format!("\"{p}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let script = format!(
        "missing <- Filter(function(p) !requireNamespace(p, quietly = TRUE), c({needed}))\n\
         if (length(missing)) {{ cat('MISSING', missing, '\\n'); quit(status = 0) }}\n\
         source('quick.R')\n{code}\ncat('DONE\\n')\n"
    );
    std::fs::write(folder.join("test.R"), script).unwrap();
    let out = match Command::new(rscript())
        .arg("--vanilla")
        .arg("test.R")
        .current_dir(folder)
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            eprintln!("skipping {test}: R is needed ({err})");
            return None;
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if let Some(line) = stdout.lines().find(|l| l.starts_with("MISSING")) {
        eprintln!("skipping {test}: R lacks{}", &line["MISSING".len()..]);
        return None;
    }
    assert!(
        out.status.success() && stdout.contains("DONE"),
        "{test} failed:\n{stdout}\n{stderr}"
    );
    Some(stdout)
}

/// Two groups of one family among the rows shown get two names, so the
/// figure's rows stay apart (HOX twice on GSE252993, 2026-12-11: "factor
/// level [9] is duplicated").
#[test]
fn two_rows_of_one_family_get_two_names() {
    let dir = common::tempdir().unwrap();
    let code = r##"
label <- environment(sandhill_quick)$motif_row_label
hox <- c("HOXA13", "HOXB13", "HOXC13", "HOXD13", "CDX1", "CDX2", "CDX4", "HOXC12")
other <- c("HOXA9", "HOXB9", "HOXC9", "HOXD9", "HOXA10", "HOXC10", "HOXD10", "HOXA11")
first <- label(hox, "HOX", character())
second <- label(other, "HOX", first)
stopifnot(identical(first, "HOX: 8 factors"),
          identical(second, "HOXA9, HOXB9, HOXC9 and 5 alike"))
third <- label(other, "HOX", c(first, second))
stopifnot(identical(third, "HOXA9, HOXB9, HOXC9 and 5 alike (2)"))
stopifnot(identical(label(c("AR", "PGR"), "Steroid hormone receptors", first), "AR, PGR"))
"##;
    run_r(dir.path(), code, &["jsonlite"], "two rows of one family");
}

#[test]
fn motifs_against_the_genome_finds_the_motif_open_everywhere() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{SETUP}{}",
        r##"
run <- function(folder) {
  s <- list(gene = "region_id", fc = "log2FoldChange", padj = "padj", cutoffs = list(padj = 0.05, lfc = 1),
            per_bin = 2000, genome_regions = 20000, seed = 1, width = 200, cores = 2, output = "motifs_t",
            regions = file.path(getwd(), "regions.bed"), genome = file.path(getwd(), "genome.fa"),
            directory = file.path(getwd(), folder), pwms = motifs)
  sandhill_quick(list(action = "atac_motifs", table = "changed", settings = s,
                      figure_directory = file.path(getwd(), folder), figure_prefix = "motifs",
                      figure_relative = folder, figure_quiet = TRUE))
}
a <- run("one")
lines <- strsplit(a$sentence, "\n", fixed = TRUE)[[1L]]
# The bins find the motif of the opened regions; the genome, the one
# open everywhere first.
stopifnot(startsWith(lines[1L], "Most opened: PLANTED"))
stopifnot(identical(lines[3L], "Across all open regions: EVERYWHERE and PLANTED motifs stand out against the genome"))
g <- utils::read.csv(file.path("one", "motifs_vs_genome.csv"), stringsAsFactors = FALSE)
stopifnot(identical(g$transcription_factor[1L], "EVERYWHERE"), g$figure_order[1L] == 1L, g$times_more_common[1L] > 5)
stopifnot(all(c("times_more_common_opened", "adjusted_p_opened", "times_more_common_unchanged",
                "times_more_common_closed") %in% names(g)))
# EVERYWHERE is common in the unchanged regions too, PLANTED only in the opened.
stopifnot(g$times_more_common_unchanged[g$transcription_factor == "EVERYWHERE"] > 5,
          g$times_more_common_unchanged[g$transcription_factor == "PLANTED"] < 2,
          g$times_more_common_opened[g$transcription_factor == "PLANTED"] > 3)
stopifnot(identical(a$genome_table$name, "motifs_t_vs_genome"), a$facts$genome$regions == 600L,
          identical(as.character(a$facts$genome$top), c("EVERYWHERE", "PLANTED")))
files <- vapply(a$figures, function(f) f$file, "")
stopifnot(identical(files, c("one/motifs-heatmap-motifs_t.png", "one/motifs-bins-motifs_t.png",
                             "one/motifs-genome-motifs_t.png")))
stopifnot(all(file.exists(files)), grepl("monaLisa's genome background", a$facts$methods, fixed = TRUE))
# Motifs loads PubOmixR's style itself (Q910).
stopifnot(isNamespaceLoaded("PubOmixR"))
# The same regions and genome stretches every time.
invisible(run("two"))
stopifnot(identical(unname(tools::md5sum(file.path("one", "motifs_vs_genome.csv"))),
                    unname(tools::md5sum(file.path("two", "motifs_vs_genome.csv")))))
# The Report's script: the figure again from the table, nothing analysed.
dir.create("redrawn")
again <- sandhill_quick(list(action = "atac_motifs_genome_plot", table = file.path("one", "motifs_vs_genome.csv"),
                             settings = list(regions = 600, open_regions = 600),
                             figure_directory = file.path(getwd(), "redrawn"), figure_prefix = "s",
                             figure_name = "figure", figure_label = "Motifs against the genome",
                             figure_relative = "redrawn", figure_quiet = TRUE))
stopifnot(again$facts$rows == 2L, file.exists(file.path("redrawn", "s-figure.png")))
stopifnot(is.null(grDevices::dev.list()))
# Fewer than 10 changed (Q1232): no bins and no bins' table, every region
# against the genome, in a folder not made yet, and the step says why.
strict <- list(gene = "region_id", fc = "log2FoldChange", padj = "padj", cutoffs = list(padj = 1e-300, lfc = 20),
               per_bin = 2000, genome_regions = 20000, seed = 1, width = 200, cores = 2, output = "motifs_none",
               regions = file.path(getwd(), "regions.bed"), genome = file.path(getwd(), "genome.fa"),
               directory = file.path(getwd(), "none"), pwms = motifs)
b <- sandhill_quick(list(action = "atac_motifs", table = "changed", settings = strict,
                         figure_directory = file.path(getwd(), "none"), figure_prefix = "motifs",
                         figure_relative = "none", figure_quiet = TRUE))
stopifnot(isTRUE(b$facts$genome_only), b$facts$changed == 0L, is.null(b$table),
          startsWith(b$sentence, "No regions changed, so the changed regions weren't tested in bins"),
          identical(b$genome_table$name, "motifs_none_vs_genome"),
          file.exists(file.path("none", "motifs_vs_genome.csv")),
          identical(as.character(b$facts$genome$top)[1L], "EVERYWHERE"))
"##
    );
    run_r(
        dir.path(),
        &code,
        &[
            "jsonlite",
            "ggplot2",
            "monaLisa",
            "TFBSTools",
            "Biostrings",
            "Rsamtools",
            "GenomicRanges",
            "SummarizedExperiment",
            "BiocParallel",
            "GenomeInfoDb",
            "PubOmixR",
        ],
        "motifs against the genome",
    );
}

/// A made-up genome, its 600 open regions and their changes: four 1.2 Mb
/// chromosomes of random letters at 42% GC; every region carries
/// EVERYWHERE near its summit, four in five of the 150 opened ones
/// PLANTED too; 60 regions closed.
const SETUP: &str = r##"
set.seed(903)
# A made-up genome: four 1.2 Mb chromosomes of random letters, 42% GC.
chroms <- paste0("chr", 1:4)
letters_of <- function(n) paste(sample(c("A", "C", "G", "T"), n, replace = TRUE, prob = c(0.29, 0.21, 0.21, 0.29)), collapse = "")
genome <- vapply(chroms, function(c) letters_of(1.2e6), "")
# 600 open regions of 400 bases; every one carries EVERYWHERE near its
# summit, the opened ones PLANTED too.
n <- 600
chr <- sample(chroms, n, replace = TRUE)
start <- integer(n)
for (c in chroms) {
  k <- sum(chr == c)
  start[chr == c] <- sort(sample(seq(1000L, 1.19e6L, by = 1000L), k))
}
end <- start + 400L
summit <- start + 200L
fc <- c(seq(4, 2, length.out = 150), -seq(3, 1.5, length.out = 60), stats::rnorm(n - 210, 0, 0.3))
padj <- c(10^-seq(20, 3, length.out = 210), stats::runif(n - 210, 0.2, 1))
put <- function(s, at, word) paste0(substr(s, 1, at - 1), word, substr(s, at + nchar(word), nchar(s)))
for (i in seq_len(n)) {
  g <- genome[[chr[i]]]
  g <- put(g, summit[i] - 30L, "GTAAACAAGT")
  if (i <= 150 && i %% 5 != 0) g <- put(g, summit[i] + 10L, "TGTTCTAGAACA")
  genome[[chr[i]]] <- g
}
writeLines(unlist(Map(function(c, s) c(paste0(">", c), substring(s, seq(1, nchar(s), 60), pmin(seq(60, nchar(s) + 59, 60), nchar(s)))), chroms, genome)), "genome.fa")
ids <- sprintf("%s:%d-%d", chr, start + 1L, end)
bed <- data.frame(chr, start, end, ids, 0, ".", summit, summit + 1L)
utils::write.table(bed, "regions.bed", sep = "\t", quote = FALSE, row.names = FALSE, col.names = FALSE)
utils::write.csv(data.frame(region_id = ids, log2FoldChange = fc, padj = padj), "changed.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "changed.csv"), name = "changed")))
matrix_of <- function(word) lapply(c("A", "C", "G", "T"), function(b) as.list(ifelse(strsplit(word, "")[[1]] == b, 97, 1)))
motifs <- list(list(id = "T1", name = "PLANTED", matrix = matrix_of("TGTTCTAGAACA")),
               list(id = "T2", name = "EVERYWHERE", matrix = matrix_of("GTAAACAAGT")),
               list(id = "T3", name = "DECOY_GC", matrix = matrix_of("GGGCGGGGC")),
               list(id = "T4", name = "DECOY_AT", matrix = matrix_of("TTAATTAAT")))
run <- function(folder) {
  drawn <- character()
  s <- list(gene = "region_id", fc = "log2FoldChange", padj = "padj", cutoffs = list(padj = 0.05, lfc = 1),
            per_bin = 2000, genome_regions = 20000, seed = 1, width = 200, cores = 2, output = "motifs_t",
            regions = file.path(getwd(), "regions.bed"), genome = file.path(getwd(), "genome.fa"),
            directory = file.path(getwd(), folder), pwms = motifs)
  out <- sandhill_quick(list(action = "atac_motifs", table = "changed", settings = s,
                             figure_directory = file.path(getwd(), folder), figure_prefix = "motifs",
                             figure_relative = folder, figure_quiet = TRUE))
  out
}
"##;

/// ChIP-seq's Motifs (`docs/design/chip-cut-plan.md`, section 10): the
/// same made-up genome read as peaks, its lines, table and figure say
/// peaks, gained and lost, and the Report's script draws it again from
/// its table.
#[test]
fn chipseqs_motifs_say_peaks_gained_and_lost() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{SETUP}{}",
        r##"
s <- list(gene = "region_id", fc = "log2FoldChange", padj = "padj", cutoffs = list(padj = 0.05, lfc = 1),
          per_bin = 2000, genome_regions = 20000, seed = 1, width = 200, cores = 2, output = "motifs_t",
          regions = file.path(getwd(), "regions.bed"), genome = file.path(getwd(), "genome.fa"),
          directory = file.path(getwd(), "chip"), pwms = motifs, chip = TRUE)
a <- sandhill_quick(list(action = "atac_motifs", table = "changed", settings = s,
                         figure_directory = file.path(getwd(), "chip"), figure_prefix = "motifs",
                         figure_relative = "chip", figure_quiet = TRUE))
lines <- strsplit(a$sentence, "\n", fixed = TRUE)[[1L]]
stopifnot(startsWith(lines[1L], "Most gained: PLANTED"), startsWith(lines[2L], "No motif stands out in the most lost bin") ||
            startsWith(lines[2L], "Most lost:"))
stopifnot(identical(lines[3L], "Across all peaks: EVERYWHERE and PLANTED motifs stand out against the genome"))
g <- utils::read.csv(file.path("chip", "motifs_vs_genome.csv"), stringsAsFactors = FALSE)
stopifnot(all(c("share_of_peaks", "times_more_common_gained", "adjusted_p_gained", "times_more_common_lost")
              %in% names(g)), !any(grepl("open|opened|closed", names(g))))
stopifnot(grepl("gained", a$facts$methods, fixed = TRUE), !grepl("opened|closed|open regions", a$facts$methods))
dir.create("redrawn")
again <- sandhill_quick(list(action = "atac_motifs_genome_plot", table = file.path("chip", "motifs_vs_genome.csv"),
                             settings = list(regions = 600, open_regions = 600),
                             figure_directory = file.path(getwd(), "redrawn"), figure_prefix = "s",
                             figure_name = "figure", figure_label = "Motifs against the genome",
                             figure_relative = "redrawn", figure_quiet = TRUE))
stopifnot(again$facts$rows == 2L, file.exists(file.path("redrawn", "s-figure.png")))
"##
    );
    run_r(
        dir.path(),
        &code,
        &[
            "jsonlite",
            "ggplot2",
            "monaLisa",
            "TFBSTools",
            "Biostrings",
            "Rsamtools",
            "GenomicRanges",
            "SummarizedExperiment",
            "BiocParallel",
            "GenomeInfoDb",
            "PubOmixR",
        ],
        "ChIP-seq's motifs",
    );
}

/// A wide mark's Nearby genes (`docs/design/chip-cut-plan.md`, section
/// 10): each peak also names the genes it covers in whole or in part, and
/// says peaks; on the KLK3, KLK2 and NKX3-1 annotation of the Signal's
/// tests.
#[test]
fn a_wide_marks_nearby_genes_says_the_genes_each_peak_covers() {
    let dir = common::tempdir().unwrap();
    let gtf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/signal/gencode50-klk3-klk2-nkx3-1.gtf.gz");
    let code = format!(
        r##"
gtf <- {gtf:?}
# One wide peak over KLK3 and into KLK2, one inside NKX3-1, one between.
writeLines(c("chr19\t50850000\t50865000\tchr19:50850000-50865000\t0\t.\t50857500\t50857501",
             "chr8\t23679000\t23680000\tchr8:23679000-23680000\t0\t.\t23679500\t23679501",
             "chr8\t23000000\t23002000\tchr8:23000000-23002000\t0\t.\t23001000\t23001001"),
           "regions.bed")
counts <- data.frame(region_id = c("chr19:50850000-50865000", "chr8:23679000-23680000", "chr8:23000000-23002000"),
                     a = 1:3, b = 4:6)
assign("counts", counts, envir = .GlobalEnv)
s <- list(gene = "region_id", promoter = 3000, output = "nearby", chip = TRUE, wide = TRUE,
          regions = file.path(getwd(), "regions.bed"), gtf = gtf, gene_table = file.path(getwd(), "genes"),
          directory = file.path(getwd(), "nearby"))
a <- sandhill_quick(list(action = "atac_nearby", table = "counts", settings = s,
                         figure_directory = file.path(getwd(), "nearby"), figure_prefix = "nearby",
                         figure_relative = "nearby", figure_quiet = TRUE))
out <- utils::read.csv(file.path("nearby", "regions_nearby.csv"), stringsAsFactors = FALSE)
covered <- stats::setNames(out$genes_covered, out$region_id)
stopifnot(identical(covered[["chr19:50850000-50865000"]], "KLK3;KLK2") ||
            identical(covered[["chr19:50850000-50865000"]], "KLK2;KLK3"))
stopifnot(identical(covered[["chr8:23679000-23680000"]], "NKX3-1"))
stopifnot(is.na(covered[["chr8:23000000-23002000"]]) || !nzchar(covered[["chr8:23000000-23002000"]]))
stopifnot(a$facts$covering == 2L, grepl("^3 peaks near", a$sentence), grepl("2 cover all or part of a gene", a$sentence))
stopifnot(grepl("Each merged peak's nearest gene", a$facts$methods, fixed = TRUE),
          grepl("findOverlaps", a$facts$methods, fixed = TRUE))
"##,
        gtf = gtf.to_string_lossy()
    );
    run_r(
        dir.path(),
        &code,
        &[
            "jsonlite",
            "ggplot2",
            "ChIPseeker",
            "txdbmaker",
            "rtracklayer",
            "AnnotationDbi",
            "GenomicRanges",
            "GenomicFeatures",
        ],
        "a wide mark's nearby genes",
    );
}
