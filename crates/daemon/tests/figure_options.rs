//! A Guide figure's options in real R (`docs/design/figure-options-plan.md`):
//! the volcano drawn with each option from a made-up human table, its
//! labels, colours, axes and size as asked, unknown names said, and the
//! picture with Sandhill's options the same as with none. Skips (and says
//! so) without R or the packages the figures use.

use crate::common;

use sandhill_daemon::quick::read_quality_figures;
use sandhill_proto::skips;
use std::io::Read as _;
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
pub fn run_r(folder: &Path, code: &str, packages: &[&str], test: &str) -> Option<String> {
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let needed = packages
        .iter()
        .map(|p| format!("\"{p}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let script = format!(
        "missing <- Filter(function(p) !requireNamespace(p, quietly = TRUE), c({needed}))\n\
         if (length(missing)) {{ cat('MISSING', paste(missing, collapse = ', '), '\\n'); quit(status = 0) }}\n\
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
        Err(_) => {
            skips::test(skips::r());
            return None;
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if common::r_said_missing(&stdout) {
        return None;
    }
    assert!(
        out.status.success() && stdout.contains("DONE"),
        "{test} failed:\n{stdout}\n{stderr}"
    );
    Some(stdout)
}

/// A made-up human DESeq2 table: 600 genes, symbols in `gene_symbol`,
/// 30 higher and 30 lower (the most significant first), TMPRSS2 unchanged.
pub const TABLE: &str = r#"
set.seed(7)
named <- c("KLK3", "FKBP5", "NKX3-1", "KLK2", "STEAP4", "ZBTB16", "TMPRSS2", "AR", "MYC", "CXCR7",
           "UGT2B17", "DDC", "SGK1", "ELL2", "ACSL3", "PMEPA1", "ABCC4", "HPGD", "NDRG1", "SLC45A3")
symbols <- c(named, sprintf("LNC%03d", seq_len(580L)))
n <- length(symbols)
fc <- c(seq(4, 2.6, length.out = 6), 0.1, seq(2.5, 1.5, length.out = 23), stats::rnorm(n - 30L, 0, 0.3))
fc[31:60] <- -seq(3.5, 1.4, length.out = 30)
padj <- c(10^-seq(40, 12, length.out = 6), 0.8, 10^-seq(11, 4, length.out = 23), stats::runif(n - 30L, 0.2, 1))
padj[31:60] <- 10^-seq(30, 3, length.out = 30)
res <- data.frame(gene_id = sprintf("ENSG%011d", seq_len(n)), gene_symbol = symbols,
                  baseMean = round(exp(stats::runif(n, log(20), log(9000)))), log2FoldChange = fc,
                  padj = padj)
utils::write.csv(res, "res.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "res.csv"), name = "res")))
# The ggplot each volcano drew, to look inside.
drawn <- new.env()
trace(PubOmixR::vizVolcano, exit = quote(assign("plot", returnValue(), envir = drawn)),
      print = FALSE, where = asNamespace("PubOmixR"))
settings <- list(gene = "gene_id", label = "gene_symbol", fc = "log2FoldChange", padj = "padj",
                 mean = "baseMean", comparison = list(higher = "R1881", lower = "Vehicle"),
                 cutoffs = list(padj = 0.05, lfc = 1))
dir.create("preview", showWarnings = FALSE)
volcano <- function(figure = NULL, colours = NULL, name = "volcano") {
  s <- settings
  s$figure <- figure
  s$colours <- colours
  set.seed(1)
  sandhill_quick(list(action = "plot", plot = "volcano", table = "res", settings = s,
                      figure_directory = file.path(getwd(), "preview"), figure_prefix = "t",
                      figure_name = name, figure_label = "Volcano",
                      figure_relative = ".sandhill/figure-preview", figure_quiet = TRUE))
}
labels_of <- function(p) {
  layer <- Filter(function(l) inherits(l$geom, "GeomTextRepel") || inherits(l$geom, "GeomText"),
                  p$layers)
  layer <- Filter(function(l) is.data.frame(l$data) && "symbol" %in% names(l$data), layer)
  if (!length(layer)) return(character())
  sort(unique(as.character(layer[[1L]]$data$symbol)))
}
"#;

#[test]
fn the_volcano_takes_each_option() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{}",
        r##"
# No options: Sandhill's 10 on each side, by average expression.
plain <- volcano()
stopifnot(identical(plain$figures[[1]]$file, ".sandhill/figure-preview/t-volcano.png"))
p <- drawn$plot
up <- res$gene_symbol[order(res$padj)][res$log2FoldChange[order(res$padj)] > 1 & sort(res$padj) < 0.05]
down <- res$gene_symbol[order(res$padj)][res$log2FoldChange[order(res$padj)] < -1 & sort(res$padj) < 0.05]
stopifnot(identical(labels_of(p), sort(c(head(up, 10), head(down, 10)))))
# Each option.
kept <- volcano(list(labelled = 5, label_genes = list("tmprss2", "KLK33", "ENSG00000000002"),
                     text_size = 16, dots = "large", fold_change_limit = 3, significance_limit = 20,
                     group_titles = list("R1881 10 nM", "Vehicle"), title = "Prostate cells"),
                list(scheme = "colour_blind", higher = "#D55E00", higher_light = "#E8A673",
                     lower = "#0072B2", lower_light = "#73B1D5", unchanged = "grey70"))
p <- drawn$plot
# Five on each side, and the typed ones found by symbol or ID, ignoring case.
stopifnot(identical(labels_of(p), sort(unique(c(head(up, 5), head(down, 5), "TMPRSS2", "FKBP5")))))
stopifnot(identical(as.character(kept$facts$not_found), "KLK33"))
point_at <- which(vapply(p$layers, function(l) inherits(l$geom, "GeomPoint"), logical(1)))[1L]
used <- unique(ggplot2::ggplot_build(p)$data[[point_at]]$colour)
stopifnot(all(c("#D55E00", "#0072B2") %in% used), !any(c("#E41A1C", "#1F78B4") %in% used))
stopifnot(identical(p$coordinates$limits$x, c(-3, 3)), identical(p$coordinates$limits$y, c(0, 20)))
stopifnot(identical(p$labels$title, "Prostate cells"))
texts <- unlist(lapply(p$layers, function(l) l$aes_params$label))
stopifnot("R1881 10 nM" %in% texts)
titles <- Filter(function(l) inherits(l$geom, "GeomText") && length(l$data$y) &&
                 all(l$data$y == Inf), p$layers)[[1L]]
stopifnot(identical(unname(titles$aes_params$colour), c("#0072B2", "#D55E00")))
# Large dots, not sized by average expression.
points <- Filter(function(l) inherits(l$geom, "GeomPoint"), p$layers)[[1L]]
stopifnot(identical(points$aes_params$size, 2), is.null(points$mapping$size))
# Labels sized with the text: 4 at 13 points.
repel <- Filter(function(l) inherits(l$geom, "GeomTextRepel"), p$layers)[[1L]]
stopifnot(isTRUE(all.equal(repel$aes_params$size, 4 * 16 / 13)))
if ("base_size" %in% names(formals(PubOmixR::vizVolcano))) {
  stopifnot(identical(p$theme$axis.text$size, 16))
  cat("BASE_SIZE\n")
}
size <- dim(png::readPNG(file.path("preview", "t-volcano.png")))
stopifnot(identical(size[1:2], c(1200L, 1600L)))
# Sandhill's options, written out, draw the same picture as none.
volcano(name = "none")
volcano(list(labelled = 10, text_size = 13, dots = "by_average",
             group_titles = list("R1881", "Vehicle")),
        list(scheme = "sandhill", higher = "#E41A1C", higher_light = "#FB9A99", lower = "#1F78B4",
             lower_light = "#A6CEE3", unchanged = "grey70"), name = "sandhill")
stopifnot(identical(unname(tools::md5sum(file.path("preview", "t-none.png"))),
                    unname(tools::md5sum(file.path("preview", "t-sandhill.png")))))
# Nothing is drawn but the files: no plot reached a device.
stopifnot(is.null(grDevices::dev.list()))
"##
    );
    let Some(out) = run_r(
        dir.path(),
        &code,
        &["jsonlite", "ggplot2", "ggrepel", "PubOmixR", "png"],
        "the volcano's options",
    ) else {
        return;
    };
    if !out.contains("BASE_SIZE") {
        eprintln!("PubOmixR before 0.3.0: the volcano's text size reaches its labels only");
    }
}

#[test]
fn a_regions_volcano_labels_typed_genes_only_at_changed_regions() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{}",
        r##"
# Regions: each gene's nearest regions; KLK3 has two changed regions,
# TMPRSS2 only unchanged ones.
regions <- data.frame(region = sprintf("chr21:%d-%d", 1:200 * 1000, 1:200 * 1000 + 500),
                      nearest_gene_id = sprintf("ENSG%011d", c(1, 1, 7, 7, 3:198)),
                      nearest_gene = c("KLK3", "KLK3", "TMPRSS2", "TMPRSS2", sprintf("REG%03d", 3:198)),
                      log2FoldChange = c(2.5, 3, 0.2, -0.1, seq(4, -4, length.out = 196)),
                      padj = c(1e-5, 1e-9, 0.6, 0.9, 10^-seq(12, 0.1, length.out = 196)))
utils::write.csv(regions, "regions.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "regions.csv"), name = "regions")))
s <- list(gene = "nearest_gene_id", label = "nearest_gene", fc = "log2FoldChange", padj = "padj",
          regions = TRUE, comparison = list(higher = "R1881", lower = "Vehicle"),
          cutoffs = list(padj = 0.05, lfc = 1),
          figure = list(labelled = 0, label_genes = list("KLK3", "TMPRSS2", "KLK33")))
set.seed(1)
out <- sandhill_quick(list(action = "plot", plot = "volcano", table = "regions", settings = s,
                           figure_directory = file.path(getwd(), "preview"), figure_prefix = "t",
                           figure_name = "regions", figure_label = "Volcano",
                           figure_relative = ".sandhill/figure-preview", figure_quiet = TRUE))
stopifnot(identical(as.character(out$facts$labels), "KLK3"))
stopifnot(identical(as.character(out$facts$no_changed_region), "TMPRSS2"))
stopifnot(identical(as.character(out$facts$not_found), "KLK33"))
# KLK3 at its most significant changed region only.
p <- drawn$plot
layer <- Filter(function(l) inherits(l$geom, "GeomTextRepel"), p$layers)[[1L]]
stopifnot(nrow(layer$data) == 1L, isTRUE(all.equal(layer$data$log2FoldChange, 3)))
select <- environment(sandhill_quick)$volcano_region_labels
stopifnot(identical(select(c("ENSG00000000001", "KLK3", "chr21:1-2", "FKBP5"),
                          c(4, 2, -4, -2), c(1e-9, 1e-3, 1e-9, 1e-3), .05, 1, 1),
                    c("", "KLK3", "", "FKBP5")))
"##
    );
    run_r(
        dir.path(),
        &code,
        &["jsonlite", "ggplot2", "ggrepel", "PubOmixR", "png"],
        "the regions volcano's typed genes",
    );
}

#[test]
fn the_ma_plot_and_heatmap_take_the_change_colours() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{}",
        r##"
s <- settings
s$colours <- list(scheme = "colour_blind", higher = "#D55E00", higher_light = "#E8A673",
                  lower = "#0072B2", lower_light = "#73B1D5", unchanged = "grey70")
# The templates' own drawing code, with a render that keeps the plot.
q <- environment(sandhill_quick)
captured <- NULL
q$de_plots("ma", get("res", envir = globalenv()), s, NULL, function(plot, ...) captured <<- plot)
built <- ggplot2::ggplot_build(captured)
point_at <- which(vapply(captured$layers, function(l) inherits(l$geom, "GeomPoint"), logical(1)))[1L]
used <- unique(built$data[[point_at]]$colour)
stopifnot(all(c("#D55E00", "#0072B2", "grey70") %in% used), !any(c("#E41A1C", "#1F78B4") %in% used))
set.seed(1)
out <- sandhill_quick(list(action = "plot", plot = "ma", table = "res", settings = s,
                           figure_directory = file.path(getwd(), "preview"), figure_prefix = "t",
                           figure_name = "ma", figure_label = "MA plot",
                           figure_relative = ".sandhill/figure-preview", figure_quiet = TRUE))
stopifnot(file.exists(file.path("preview", "t-ma.png")))
"##
    );
    run_r(
        dir.path(),
        &code,
        &["jsonlite", "ggplot2", "ggrepel", "PubOmixR", "png"],
        "the MA plot's colours",
    );
}

/// Made-up human counts: six samples in two groups (Vehicle, R1881), with
/// the results of comparing them.
const COUNTS: &str = r#"
set.seed(11)
n <- 400L
genes <- sprintf("ENSG%011d", seq_len(n))
samples <- c("Vehicle_1", "Vehicle_2", "Vehicle_3", "R1881_1", "R1881_2", "R1881_3")
base <- round(exp(stats::runif(n, log(50), log(5000))))
counts <- sapply(seq_along(samples), function(j) stats::rpois(n, base * if (j > 3L) c(rep(4, 30), rep(0.25, 30), rep(1, n - 60L)) else 1))
colnames(counts) <- samples
utils::write.csv(data.frame(gene_id = genes, gene_symbol = c("KLK3", "TMPRSS2", sprintf("LNC%03d", 3:n)), counts,
                            check.names = FALSE), "counts.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "counts.csv"), name = "counts")))
groups <- lapply(samples, function(x) list(x, sub("_[0-9]$", "", x)))
quality <- list(gene = "gene_id", label = "gene_symbol", samples = as.list(samples), values = "counts",
                groups = groups, group_levels = list("Vehicle", "R1881"), group_name = "Group")
q <- environment(sandhill_quick)
capture <- function(f) { kept <- NULL; f(function(plot, ...) kept <<- plot); kept }
colour_of <- function(p, aesthetic) {
  built <- ggplot2::ggplot_build(p)
  layer <- Filter(function(d) aesthetic %in% names(d) && "group" %in% names(d), built$data)[[1L]]
  # ggsci can append an alpha channel to its colour codes.
  unique(toupper(substr(layer[[aesthetic]], 1L, 7L)))
}
"#;

#[test]
fn a_group_keeps_its_colour_across_the_quality_figures_and_the_heatmap() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{COUNTS}{}",
        r##"
s <- quality
s$colours <- list(scheme = "colour_blind", higher = "#D55E00", higher_light = "#E8A673",
                  lower = "#0072B2", lower_light = "#73B1D5", unchanged = "grey70")
tab <- get("counts", envir = globalenv())
pca <- capture(function(render) q$expression_plots("pca", tab, s, render))
sizes <- capture(function(render) q$expression_plots("library_sizes", tab, s, render))
# Okabe and Ito's: Vehicle blue, R1881 vermillion, in the PCA and the bars.
stopifnot(identical(sort(colour_of(pca, "colour")), sort(c("#0072B2", "#D55E00"))))
stopifnot(identical(sort(colour_of(sizes, "fill")), sort(c("#0072B2", "#D55E00"))))
# The heatmap's band.
bands <- NULL
trace(pheatmap::pheatmap, tracer = quote(assign("bands", annotation_colors, envir = globalenv())),
      print = FALSE, where = asNamespace("pheatmap"))
q$expression_plots("correlation", tab, s, function(...) NULL)
stopifnot(identical(unname(bands$Group[c("Vehicle", "R1881")]), c("#0072B2", "#D55E00")))
# Your own colour for one group; the other keeps the scheme's.
s$colours$scheme <- "own"
s$colours$groups <- list(list("R1881", "#7B3294"))
pca <- capture(function(render) q$expression_plots("pca", tab, s, render))
stopifnot(identical(sort(colour_of(pca, "colour")), sort(c("#E64B35", "#7B3294"))))
# A script's named colours read the same.
s$colours$groups <- list(R1881 = "#7B3294", Vehicle = "#009E73")
sizes <- capture(function(render) q$expression_plots("library_sizes", tab, s, render))
stopifnot(identical(sort(colour_of(sizes, "fill")), sort(c("#009E73", "#7B3294"))))
# None: Sandhill's NPG colours, with the same cutoff for colour and fill.
pca <- capture(function(render) q$expression_plots("pca", tab, quality, render))
stopifnot(identical(sort(colour_of(pca, "colour")), sort(c("#E64B35", "#4DBBD5"))))
npg <- ggsci::pal_npg("nrc")(10L)
d3 <- ggsci::pal_d3("category20")(20L)
for (expected in list(npg, d3[1:11], c(d3, grDevices::hcl.colors(2L, "Dark 3")))) {
  groups <- factor(sprintf("Group %02d", seq_along(expected)))
  stopifnot(identical(unname(q$group_palette(groups)), expected))
  for (aesthetic in c("colour", "fill")) {
    scale <- q$plot_scale(aesthetic, groups)
    scale$train(groups)
    stopifnot(identical(scale$map(groups), expected))
  }
}
# The heatmap of changed genes: 10 on each side, no gene names, the
# project's colours for its scale and its band.
utils::write.csv(data.frame(gene_id = genes, gene_symbol = c("KLK3", "TMPRSS2", sprintf("LNC%03d", 3:n)),
                            log2FoldChange = c(rep(2, 30), rep(-2, 30), rep(0, n - 60L)),
                            padj = c(10^-(30:1), 10^-(30:1), rep(0.9, n - 60L))), "res.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "res.csv"), name = "res")))
h <- c(quality, list(fc = "log2FoldChange", padj = "padj", expression_table = "counts",
                     comparison = list(higher = "R1881", lower = "Vehicle"), cutoffs = list(padj = 0.05, lfc = 1)))
h$colours <- list(scheme = "colour_blind", higher = "#D55E00", higher_light = "#E8A673",
                  lower = "#0072B2", lower_light = "#73B1D5", unchanged = "grey70")
h$figure <- list(genes_shown = 10, gene_names = FALSE, title = "Androgen response")
drawn_args <- NULL
trace(pheatmap::pheatmap, tracer = quote(assign("drawn_args", list(n = nrow(mat), names = show_rownames,
      main = main, colours = color, bands = annotation_colors), envir = globalenv())),
      print = FALSE, where = asNamespace("pheatmap"))
q$de_plots("results_heatmap", get("res", envir = globalenv()), h, NULL, function(...) NULL)
stopifnot(identical(drawn_args$n, 20L), isFALSE(drawn_args$names), identical(drawn_args$main, "Androgen response"))
stopifnot(identical(toupper(drawn_args$colours[1L]), "#0072B2"), identical(toupper(drawn_args$colours[100L]), "#D55E00"))
stopifnot(identical(unname(drawn_args$bands$Group[c("Vehicle", "R1881")]), c("#0072B2", "#D55E00")))
# The PCA's own options: large dots, no names, a title, 16-point text.
s <- quality
s$figure <- list(dots = "large", sample_names = FALSE, title = "Prostate cells", text_size = 16)
pca <- capture(function(render) q$expression_plots("pca", tab, s, render))
points <- Filter(function(l) inherits(l$geom, "GeomPoint"), pca$layers)[[1L]]
stopifnot(identical(points$aes_params$size, 4))
stopifnot(!any(vapply(pca$layers, function(l) inherits(l$geom, "GeomTextRepel"), logical(1))))
stopifnot(identical(pca$labels$title, "Prostate cells"))
stopifnot(identical(pca$coordinates$limits$x, pca$coordinates$limits$y))
stopifnot(identical(pca$coordinates$ratio, 1))
themed <- pca + q$plot_theme(s = s)
stopifnot(identical(themed$theme$axis.text$size, 16))
"##
    );
    run_r(
        dir.path(),
        &code,
        &[
            "jsonlite", "ggplot2", "ggrepel", "ggsci", "pheatmap", "PubOmixR",
        ],
        "the groups' colours",
    );
}

/// Q1363: the PCA coloured by one factor and its dots shaped by another,
/// each told apart in its own legend, the colour-blind colours kept; no
/// shapes: one shape, as before.
#[test]
fn the_pca_is_coloured_by_one_factor_and_shaped_by_another() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{COUNTS}{}",
        r##"
s <- quality
s$shapes <- lapply(seq_along(samples), function(i) list(samples[i], if (i %% 2L) "day 1" else "day 2"))
s$shape_levels <- list("day 1", "day 2")
s$shape_name <- "batch"
s$figure <- list(colour_by = "Group", shape_by = "batch")
s$colours <- list(scheme = "colour_blind", higher = "#D55E00", higher_light = "#E8A673",
                  lower = "#0072B2", lower_light = "#73B1D5", unchanged = "grey70")
tab <- get("counts", envir = globalenv())
pca <- capture(function(render) q$expression_plots("pca", tab, s, render))
built <- ggplot2::ggplot_build(pca)
points <- Filter(function(d) "shape" %in% names(d) && "colour" %in% names(d), built$data)[[1L]]
# Two shapes, by batch: samples 1, 3 and 5 one, 2, 4 and 6 the other.
stopifnot(identical(length(unique(points$shape)), 2L))
stopifnot(identical(points$shape[c(1L, 3L, 5L)], rep(points$shape[1L], 3L)))
stopifnot(!identical(points$shape[1L], points$shape[2L]))
# The colours still the groups', Okabe and Ito's.
stopifnot(identical(sort(unique(toupper(substr(points$colour, 1L, 7L)))), sort(c("#0072B2", "#D55E00"))))
# Each in its own legend, named for its factor.
scales <- vapply(built$plot$scales$scales, function(sc) sc$aesthetics[1L], character(1))
stopifnot(all(c("colour", "shape") %in% scales))
shape_scale <- built$plot$scales$get_scales("shape")
stopifnot(identical(shape_scale$name, "batch"))
# A factor of more levels than the twelve shapes takes them again.
many <- factor(sprintf("L%02d", 1:14))
scale <- q$shape_scale(many, list(shape_name = "lane"))
stopifnot(identical(length(scale$palette(14L)), 14L), identical(unname(scale$palette(14L)[13L]), 16))
# No shapes: one shape, no shape legend.
plain <- capture(function(render) q$expression_plots("pca", tab, quality, render))
stopifnot(is.null(ggplot2::ggplot_build(plain)$plot$scales$get_scales("shape")))
"##
    );
    run_r(
        dir.path(),
        &code,
        &[
            "jsonlite", "ggplot2", "ggrepel", "ggsci", "pheatmap", "PubOmixR",
        ],
        "the PCA's colour and shape",
    );
}

#[test]
fn the_ma_plot_sizes_points_by_fdr_and_keeps_its_options() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{}",
        r##"
q <- environment(sandhill_quick)
s <- settings
s$figure <- list(dots = "small", fold_change_limit = 2, text_size = 18)
captured <- NULL
q$de_plots("ma", get("res", envir = globalenv()), s, NULL, function(plot, ...) captured <<- plot)
stopifnot(identical(captured$coordinates$limits$y, c(-2, 2)))
built <- ggplot2::ggplot_build(captured)
point_layer <- which(vapply(captured$layers, function(l) inherits(l$geom, "GeomPoint"), logical(1)))
stopifnot(length(point_layer) == 1L)
points <- built$data[[point_layer]]
# Small limits the size range. Within it, lower FDR gives larger dots.
significance <- -log10(captured$data$padj)
sizes <- points$size[order(significance)]
stopifnot(all(diff(sizes) >= 0), min(sizes) < max(sizes),
          isTRUE(all.equal(max(sizes), 1.6)))
stopifnot(max(abs(points$y)) <= 2)
stopifnot(identical(captured$theme$axis.text$size, 18))
"##
    );
    run_r(
        dir.path(),
        &code,
        &["jsonlite", "ggplot2", "ggrepel", "PubOmixR"],
        "the MA plot's options",
    );
}

/// Made-up human pathway results, offline: Find enriched pathways' kinds
/// of results from a made-up gene set file, as the pathway tests make
/// them (no internet).
const PATHWAYS: &str = r##"
set.seed(5)
known <- c("KLK3", "TMPRSS2", "FKBP5", "NKX3-1", "KLK2", "AR", "PMEPA1", "STEAP2", "HOXB13", "FOLH1")
genes <- c(known, sprintf("LNC%04d", seq_len(990L)))
n <- length(genes)
de <- data.frame(symbol = genes, baseMean = 10^stats::runif(n, 1, 4),
                 log2FoldChange = c(seq(4, 2, length.out = 10), stats::rnorm(n - 10L, 0, 1.2)))
de$pvalue <- 2 * stats::pnorm(-abs(de$log2FoldChange) * 2.5)
de$padj <- stats::p.adjust(de$pvalue, "BH")
ranked <- de[order(-de$log2FoldChange), ]
sets <- c(lapply(1:8, function(i) c(utils::head(ranked$symbol, 60)[sample(60, 30)], sample(genes, 10))),
          lapply(1:8, function(i) c(utils::tail(ranked$symbol, 60)[sample(60, 30)], sample(genes, 10))),
          lapply(1:6, function(i) sample(genes, 40)))
names(sets) <- c(sprintf("ANDROGEN_RESPONSE_%d", 1:8), sprintf("CELL_CYCLE_%d", 1:8), sprintf("BACKGROUND_%d", 1:6))
gmt <- file.path(getwd(), "sets.gmt")
writeLines(vapply(names(sets), function(s) paste(c(s, "made up", unique(sets[[s]])), collapse = "\t"), ""), gmt)
ora <- suppressMessages(suppressWarnings(PubOmixR::runEnrichment(de, method = "clusterProfiler", gmt_file = gmt,
  minGSSize = 10, maxGSSize = 500, enrichment_p_cutoff = 0.05)))
gsea <- suppressMessages(suppressWarnings(PubOmixR::runEnrichment(de, method = "fgsea", gmt_file = gmt,
  minGSSize = 10, maxGSSize = 500, enrichment_p_cutoff = 0.05)))
assign("pw_ora", ora, envir = globalenv())
assign("pw_gsea", gsea, envir = globalenv())
# R has its own only from 4.4 on.
`%||%` <- function(a, b) if (is.null(a)) b else a
q <- environment(sandhill_quick)
capture <- function(plot, name, s) { kept <- NULL; out <- q$enrichment_plots(plot, name, s, function(p, ...) kept <<- p); list(plot = kept, facts = out$facts) }
new_pubomixr <- "base_size" %in% names(formals(PubOmixR::vizEnrichment))
cb <- list(scheme = "colour_blind", higher = "#D55E00", higher_light = "#E8A673",
           lower = "#0072B2", lower_light = "#73B1D5", unchanged = "grey70")
compared <- list(comparison = list(higher = "R1881", lower = "Vehicle"))
"##;

#[test]
fn the_pathway_plots_take_their_options() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{PATHWAYS}{}",
        r##"
# The dot plot: 5 terms a side, names wrapped at 30, its panels' titles,
# and with PubOmixR 0.3.0 the project's colours and 16-point text.
s <- c(compared, list(figure = list(terms = 5, wrap = 30, panel_titles = list("Up in R1881", "Down in R1881"),
                                     text_size = 16), colours = cb))
dot <- capture("enrichment_dot", "pw_ora", s)$plot
up <- dot[[1L]]
stopifnot(nrow(up$data) <= 5L, identical(up$labels$title, "Up in R1881"))
stopifnot(all(nchar(unlist(strsplit(as.character(up$data$term_name), "\n"))) <= 30L))
if (new_pubomixr) {
  stopifnot(identical(up$theme$plot.title$colour, "#D55E00"))
  stopifnot(identical(dot[[2L]]$theme$plot.title$colour, "#0072B2"))
  stopifnot(identical(up$theme$axis.text$size, 16))
  fills <- ggplot2::ggplot_build(up)$plot$scales$get_scales("fill")
  stopifnot(identical(toupper(fills$palette.cache[1L] %||% fills$palette(0)[1L]), "#D55E00") ||
            "#D55E00" %in% toupper(environment(fills$palette)$colours))
  cat("NEW_PUBOMIXR\n")
}
# The bar plot: 5 terms a side.
bar <- capture("enrichment_bar", "pw_ora", c(compared, list(figure = list(terms = 5))))$plot
stopifnot(nrow(bar$data) <= 10L)
# The GSEA volcano: 3 sets labelled a side, one set by name, one unknown.
v <- capture("gsea_volcano", "pw_gsea", c(compared, list(figure = list(labelled = 3,
  label_genes = list("androgen_response_1", "CELL_CYCLE_2", "NO_SUCH_SET")), colours = cb)))
stopifnot(identical(as.character(v$facts$not_found), "NO_SUCH_SET"))
# The labelled sets: 3 on each side at most, and the two typed.
shown <- v$plot$data$term_name[!is.na(v$plot$data$label)]
stopifnot(all(c("Androgen_response_1", "Cell_cycle_2") %in% shown), length(shown) <= 8L)
if (new_pubomixr) {
  used <- unique(ggplot2::ggplot_build(v$plot)$data[[3L]]$fill)
  stopifnot(any(c("#D55E00", "#0072B2") %in% toupper(used)))
}
# The GSEA ridge and bar plots: 5 sets a side.
for (plot in c("gsea_ridge", "gsea_bar")) {
  p <- capture(plot, "pw_gsea", c(compared, list(figure = list(terms = 5))))$plot
  stopifnot(length(unique(p$data$y_pos %||% p$data$term_name)) <= 10L)
}
# From PubOmixR 0.3.4 (Q930) the GSEA bars and ridges take the project's
# colours by direction: an FDR shade bar each, the up colour for positive
# NES and the down colour for negative, the strongest at the full colour.
if (utils::packageVersion("PubOmixR") >= "0.3.4") {
  for (plot in c("gsea_ridge", "gsea_bar")) {
    p <- capture(plot, "pw_gsea", c(compared, list(colours = cb)))$plot
    scales <- ggplot2::ggplot_build(p)$plot$scales
    stopifnot(identical(toupper(scales$get_scales("colour")$palette(0)), "#D55E00"),
              identical(toupper(scales$get_scales("fill")$palette(0)), "#0072B2"))
  }
  cat("DIRECTION_COLOURS\n")
}
# None: as before.
plain <- capture("enrichment_dot", "pw_ora", compared)$plot
stopifnot(identical(plain[[1L]]$labels$title, "Higher in R1881"))
# The gene sets in words on the bar plot (Juanjose, 2026-12-16, P4): the
# name saved with the result, else the source column's code in words; a
# GMT file's "custom" names nothing.
named <- ora
attr(named, "sets_words") <- "GO biological process"
assign("pw_named", named, envir = globalenv())
stopifnot(identical(capture("enrichment_bar", "pw_named", compared)$plot$labels$y, "GO biological process"))
# runEnrichment's sides are tables, or lists holding one as `result`.
side_df <- function(x, change) if (is.data.frame(x)) change(x) else { x$result <- change(x$result); x }
coded <- ora
coded$up <- side_df(coded$up, function(df) { df$source <- "GO:BP"; df })
stopifnot(identical(q$sets_words_of(coded), "GO biological process"), is.null(q$sets_words_of(ora)))
# A bar plot is 6 inches tall, taller with more rows and two-line names.
stopifnot(q$bar_height(capture("enrichment_bar", "pw_ora", compared)$plot) >= 1200L)
long <- ggplot2::ggplot(data.frame(term_name = c(rep("one line", 20), "two\nlines")))
stopifnot(q$bar_height(long) == round(200 * (1.5 + 0.3 * 21 + 0.2)))
# From PubOmixR 0.3.9 (P4): a dot plot with no terms on one side is the
# other side's panel alone, its title in that side's colour; the bar plot
# names its sides in a key.
if (utils::packageVersion("PubOmixR") >= "0.3.9") {
  one <- ora
  one$down <- side_df(one$down, function(df) df[0, , drop = FALSE])
  assign("pw_one", one, envir = globalenv())
  single <- capture("enrichment_dot", "pw_one", c(compared, list(colours = cb)))$plot
  stopifnot(!inherits(single, "patchwork"), identical(single$labels$title, "Higher in R1881"),
            identical(single$theme$plot.title$colour, "#D55E00"))
  sides <- capture("enrichment_bar", "pw_ora", compared)$plot$scales$get_scales("fill")
  stopifnot(identical(unname(sides$get_labels(c("Up", "Down"))), c("Higher in R1881", "Higher in Vehicle")))
  cat("ONE_SIDE_ALONE\n")
}
"##
    );
    let Some(out) = run_r(
        dir.path(),
        &code,
        &[
            "jsonlite",
            "ggplot2",
            "ggrepel",
            "patchwork",
            "ggridges",
            "clusterProfiler",
            "fgsea",
            "PubOmixR",
        ],
        "the pathway plots' options",
    ) else {
        return;
    };
    if !out.contains("NEW_PUBOMIXR") {
        eprintln!("PubOmixR before 0.3.0: the pathway plots' colours and text size wait for it");
    }
    if !out.contains("DIRECTION_COLOURS") {
        eprintln!(
            "PubOmixR before 0.3.4: the GSEA bars' and ridges' colours by direction wait for it"
        );
    }
    if !out.contains("ONE_SIDE_ALONE") {
        eprintln!(
            "PubOmixR before 0.3.9: a one-sided dot plot's single panel and the bar plot's key wait for it"
        );
    }
}

#[test]
fn a_copy_for_a_paper_is_drawn_in_each_format_at_its_size() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{}",
        r##"
dir.create("export", showWarnings = FALSE)
paper <- function(format) {
  set.seed(1)
  sandhill_quick(list(action = "plot", plot = "volcano", table = "res", settings = settings,
                      figure_directory = file.path(getwd(), "export"), figure_prefix = "t",
                      figure_name = "volcano", figure_label = "Volcano",
                      figure_relative = ".sandhill/figure-preview/export", figure_quiet = TRUE,
                      figure_format = format, figure_width = 3.5, figure_height = 2.6, figure_dpi = 300))
}
# PNG: 3.5 by 2.6 inches at 300 dpi.
out <- paper("png")
stopifnot(identical(out$figures[[1]]$file, ".sandhill/figure-preview/export/t-volcano.png"))
stopifnot(identical(dim(png::readPNG(file.path("export", "t-volcano.png")))[1:2], c(780L, 1050L)))
# PDF: its page 3.5 by 2.6 inches (252 by 187.2 points).
out <- paper("pdf")
# R's own PDF writes "/MediaBox [0 0 w h]" in plain text; Cairo's (used
# when R has Cairo, so Greek letters are kept) "[ 0 0 w h ]" inside
# compressed object streams, inflated here.
box_of <- function(text) regmatches(text, regexpr("/MediaBox \\[ ?0 0 [0-9.]+ [0-9.]+ ?\\]", text, useBytes = TRUE))
pdf <- readBin(file.path("export", "t-volcano.pdf"), "raw", 1e7)
box <- box_of(rawToChar(pdf[pdf != as.raw(0)]))
for (at in if (!length(box)) grepRaw("stream\r?\n", pdf, all = TRUE) else integer()) {
  from <- at + if (pdf[at + 6L] == as.raw(13)) 8L else 7L
  end <- grepRaw("endstream", pdf, offset = from)
  inflated <- if (length(end)) tryCatch(memDecompress(pdf[from:(end - 1L)], "gzip"), error = function(e) NULL)
  if (!is.null(inflated)) box <- box_of(rawToChar(inflated[inflated != as.raw(0)]))
  if (length(box)) break
}
size <- as.numeric(strsplit(gsub("[^0-9. ]", "", box), " +")[[1L]])
size <- size[!is.na(size)]
stopifnot(abs(size[3L] - 252) < 0.5, abs(size[4L] - 187.2) < 0.5)
# SVG: 252 by 187.2 points.
out <- paper("svg")
svg <- paste(readLines(file.path("export", "t-volcano.svg"), warn = FALSE), collapse = " ")
points <- function(what) as.numeric(sub(paste0('.*', what, '="([0-9.]+)pt".*'), "\\1", svg))
stopifnot(abs(points("width") - 252) < 0.5, abs(points("height") - 187.2) < 0.5)
# Nothing reached a device.
stopifnot(is.null(grDevices::dev.list()))
"##
    );
    run_r(
        dir.path(),
        &code,
        &["jsonlite", "ggplot2", "ggrepel", "PubOmixR", "png"],
        "a copy for a paper",
    );
}

#[test]
fn sandhills_colours_written_out_draw_the_same_pictures_as_none() {
    // A script names every colour, Sandhill's included (group_colours
    // too); its MA plot and PCA must match the step's, drawn with none.
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{COUNTS}{}",
        r##"
dir.create("same", showWarnings = FALSE)
draw <- function(plot, table, s, name) {
  set.seed(1)
  sandhill_quick(list(action = "plot", plot = plot, table = table, settings = s,
                      figure_directory = file.path(getwd(), "same"), figure_prefix = "t",
                      figure_name = name, figure_label = name,
                      figure_relative = ".sandhill/figure-preview", figure_quiet = TRUE))
}
written <- c(higher = "#E41A1C", higher_light = "#FB9A99", lower = "#1F78B4",
             lower_light = "#A6CEE3", unchanged = "grey70")
same <- function(a, b) identical(unname(tools::md5sum(file.path("same", paste0("t-", a, ".png")))),
                                 unname(tools::md5sum(file.path("same", paste0("t-", b, ".png")))))
draw("ma", "res", settings, "ma-none")
s <- settings
s$colours <- as.list(written)
draw("ma", "res", s, "ma-written")
stopifnot(same("ma-none", "ma-written"))
for (plot in c("pca", "library_sizes")) {
  draw(plot, "counts", quality, paste0(plot, "-none"))
  s <- quality
  s$colours <- as.list(written)
  s$colours$groups <- list(Vehicle = "#E64B35", R1881 = "#4DBBD5")
  draw(plot, "counts", s, paste0(plot, "-written"))
  stopifnot(same(paste0(plot, "-none"), paste0(plot, "-written")))
}
"##
    );
    run_r(
        dir.path(),
        &code,
        &["jsonlite", "ggplot2", "ggrepel", "ggsci", "PubOmixR", "png"],
        "Sandhill's colours written out",
    );
}

/// Every Guide's figure in R goes through one function. With Chinese names
/// it asks its device for a font that has them, and says when there is none;
/// with plain English for the usual one (Juanjose, 2026-12-29).
#[test]
fn a_guides_figure_with_chinese_names_takes_a_font_that_has_them() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{COUNTS}{}",
        r##"
dir.create("names", showWarnings = FALSE)
asked <- NULL
trace("cairo_pdf", quote(assign("asked", c(get("asked", .GlobalEnv), family), .GlobalEnv)), where = asNamespace("grDevices"), print = FALSE)
draw <- function(plot, table, s) {
  asked <<- NULL
  out <- sandhill_quick(list(action = "plot", plot = plot, table = table, settings = s, figure_directory = file.path(getwd(), "names"),
                             figure_prefix = "t", figure_name = plot, figure_label = plot, figure_relative = "names", figure_quiet = TRUE, figure_format = "pdf"))
  # Those that only measured or looked for letters come before.
  list(font = asked[length(asked)], note = out$plot_style_note)
}
groups <- c("\u5bf9\u7167", "\u96c4\u6fc0\u7d20")
s <- quality
s$group_levels <- as.list(groups)
s$groups <- lapply(s$groups, function(g) list(g[[1L]], groups[match(g[[2L]], unlist(quality$group_levels))]))
found <- sandhill_font$font_for(groups)
font <- if (nzchar(found$family)) found$family else sandhill_font$USUAL
for (plot in c("pca", "library_sizes", "correlation")) {
  plain <- draw(plot, "counts", quality); other <- draw(plot, "counts", s)
  if (plain$font != sandhill_font$USUAL || other$font != font) stop(plot, ": ", plain$font, " and ", other$font)
  if (any(grepl("no font", plain$note)) || any(grepl("no font", other$note)) != (length(found$lacks) > 0L)) stop(plot, ": ", plain$note, other$note)
}
if (!sandhill_font$shows(substr(groups[1L], 1L, 1L), "")) {
  assign("families", "", envir = environment(sandhill_font$shows))
  other <- draw("library_sizes", "counts", s)
  if (!grepl("R finds no font for .* on this computer: the figure has an empty box for each.", other$note)) stop(other$note)
}
"##
    );
    run_r(
        dir.path(),
        &code,
        &[
            "jsonlite", "ggplot2", "ggrepel", "ggsci", "PubOmixR", "pheatmap",
        ],
        "a Guide's figure with Chinese names",
    );
}

#[test]
fn a_base_r_figure_is_drawn_at_a_papers_size_when_asked() {
    // Read quality's and the countings' files draw their own PNG as
    // before, and with SANDHILL_FIGURE_DEVICE a copy for a paper.
    let rscript = rscript();
    let dir = common::tempdir().unwrap();
    let at = dir.path();
    let script = at.join("compare-counts.R");
    std::fs::write(&script, include_str!("../assets/quick/compare-counts.R")).unwrap();
    let mut genes = String::from(
        "gene_id\tgene_name\tin_quick\tin_pipeline\tmean_quick\tmean_pipeline\tdiffers_most\n",
    );
    for (i, name) in ["KLK3", "TMPRSS2", "FKBP5", "NKX3-1", "MYC", "AR"]
        .iter()
        .enumerate()
    {
        genes.push_str(&format!(
            "ENSG{:011}\t{name}\ttrue\ttrue\t{}\t{}\t{}\n",
            i + 1,
            100 * (i + 1),
            90 * (i + 1),
            if i == 0 { "true" } else { "false" }
        ));
    }
    std::fs::write(at.join("genes.tsv"), genes).unwrap();
    let draw = |out: &str, device: Option<&str>| {
        let mut command = Command::new(rscript.clone());
        command
            .args(["--vanilla"])
            .arg(&script)
            .arg(at.join("genes.tsv"))
            .arg(at.join(out))
            .env("R_PROFILE_USER", "/dev/null")
            .env("R_ENVIRON_USER", "/dev/null")
            .env_remove("SANDHILL_FIGURE_DEVICE");
        if let Some(device) = device {
            command.env("SANDHILL_FIGURE_DEVICE", device);
        }
        command.output()
    };
    let Ok(out) = draw("plain.png", None) else {
        skips::test(skips::r());
        return;
    };
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let png = std::fs::read(at.join("plain.png")).unwrap();
    assert_eq!(
        &png[16..24],
        &[0, 0, 4, 176, 0, 0, 4, 26],
        "1200 by 1050, as before"
    );
    let out = draw("paper.svg", Some("svg 3.5 3 300")).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let svg = std::fs::read_to_string(at.join("paper.svg")).unwrap();
    assert_eq!(
        svg_size(&svg),
        Some((252.0, 216.0)),
        "{}",
        &svg[..svg.len().min(300)]
    );
}

/// The width and height in points on an SVG's root element. Cairo writes
/// them as `252pt` on macOS and as plain `252` (which is points) on
/// Linux.
fn svg_size(svg: &str) -> Option<(f64, f64)> {
    let start = svg.find("<svg")?;
    let tag = &svg[start..start + svg[start..].find('>')?];
    let attribute = |name: &str| -> Option<f64> {
        let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        let value = &tag[at..at + tag[at..].find('"')?];
        value.strip_suffix("pt").unwrap_or(value).parse().ok()
    };
    Some((attribute("width")?, attribute("height")?))
}

#[test]
fn an_svgs_size_reads_in_points_with_or_without_the_unit() {
    let mac = r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="252pt" height="216pt" viewBox="0 0 252 216">"#;
    let linux = r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="252" height="216" viewBox="0 0 252 216">"#;
    assert_eq!(svg_size(mac), Some((252.0, 216.0)));
    assert_eq!(svg_size(linux), Some((252.0, 216.0)));
    // A child's size is not the picture's.
    assert_eq!(
        svg_size(r#"<svg viewBox="0 0 9 9"><rect width="5" height="5"/></svg>"#),
        None
    );
    assert_eq!(svg_size("<svg width=\"3in\" height=\"2in\">"), None);
}

/// A PDF's page width and height in points. R's own `pdf()` writes
/// `/MediaBox [0 0 504 216]` in plain text; Cairo's `cairo_pdf()`, which
/// Sandhill draws with wherever R has Cairo (Linux's R, Homebrew's),
/// writes `/MediaBox [ 0 0 504 216 ]` inside a compressed object stream.
fn pdf_size(pdf: &[u8]) -> Option<(f64, f64)> {
    fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).position(|w| w == needle)
    }
    fn page_box(text: &[u8]) -> Option<(f64, f64)> {
        let text = String::from_utf8_lossy(text);
        let at = text.find("/MediaBox")? + "/MediaBox".len();
        let inside = text[at..]
            .trim_start()
            .strip_prefix('[')?
            .split(']')
            .next()?;
        let n: Vec<f64> = inside
            .split_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        (n.len() == 4).then(|| (n[2] - n[0], n[3] - n[1]))
    }
    if let Some(size) = page_box(pdf) {
        return Some(size);
    }
    let mut at = 0;
    while let Some(i) = find(&pdf[at..], b"stream") {
        let mut start = at + i + b"stream".len();
        if pdf.get(start) == Some(&b'\r') {
            start += 1;
        }
        if pdf.get(start) == Some(&b'\n') {
            start += 1;
        }
        let len = find(&pdf[start..], b"endstream")?;
        let mut inflated = Vec::new();
        let _ = flate2::read::ZlibDecoder::new(&pdf[start..start + len]).read_to_end(&mut inflated);
        if let Some(size) = page_box(&inflated) {
            return Some(size);
        }
        at = start + len + b"endstream".len();
    }
    None
}

#[test]
fn a_pdfs_size_reads_from_rs_own_pdf_and_from_cairos() {
    // Cairo's page, as its object stream holds it.
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(
        &mut packed,
        b"3 0 4 61 << /Type /Pages /Kids [ 4 0 R ] /Count 1 >> << /Type /Page /MediaBox [ 0 0 504 216 ] /Parent 3 0 R >>",
    )
    .unwrap();
    let mut cairo =
        b"%PDF-1.7\n5 0 obj\n<< /Type /ObjStm /N 2 /First 8 /Filter /FlateDecode >>\nstream\n"
            .to_vec();
    cairo.extend(packed.finish().unwrap());
    cairo.extend(b"\nendstream\nendobj\n%%EOF\n");
    assert_eq!(pdf_size(&cairo), Some((504.0, 216.0)));
    assert_eq!(
        pdf_size(b"%PDF-1.4\n3 0 obj\n<< /Type /Page /MediaBox [0 0 504 216] >>\nendobj\n"),
        Some((504.0, 216.0))
    );
    assert_eq!(pdf_size(b"%PDF-1.4\nno page here\n"), None);
    // And as R draws them, 7 by 3 inches, with Cairo where R has it.
    let dir = common::tempdir().unwrap();
    let code = r#"
grDevices::pdf("own.pdf", width = 7, height = 3); plot(1); invisible(grDevices::dev.off())
if (capabilities("cairo")) { grDevices::cairo_pdf("cairo.pdf", width = 7, height = 3); plot(1); invisible(grDevices::dev.off()) }
"#;
    if run_r(dir.path(), code, &[], "a PDF's size").is_none() {
        return;
    }
    for name in ["own.pdf", "cairo.pdf"] {
        let Ok(pdf) = std::fs::read(dir.path().join(name)) else {
            skips::part(name, "R lacks Cairo");
            continue;
        };
        assert_eq!(pdf_size(&pdf), Some((504.0, 216.0)), "{name}");
    }
}

#[test]
fn read_qualitys_margins_keep_the_names_inside_the_picture() {
    // Juanjose, 2026-12-07, Q877, Q879 and Q887: under the bars, room for
    // the longest sample name, never more than half of the page, and on
    // RNA-seq's never less than a quarter (its 6-inch picture keeps its 7.5
    // lines); ATAC-seq's has no floor. On the right, room for the last
    // names, which lean past the frame.
    let rscript = rscript();
    let dir = common::tempdir().unwrap();
    for (name, source, uses, least) in [
        (
            "read-quality.R",
            include_str!("../assets/quick/read-quality.R"),
            "par(mar = c(bottom_margin(sample), 5, 2.5, right_margin(sample, 5, 1)),",
            1.0,
        ),
        (
            "pipeline-read-quality.R",
            include_str!("../assets/quick/pipeline-read-quality.R"),
            "par(mar = c(bottom_margin(sample), 5, 2.5, right_margin(sample, 5, 1)),",
            1.0,
        ),
        (
            "atac-read-quality.R",
            include_str!("../assets/quick/atac-read-quality.R"),
            "right_margin(samples$sample, 5, 1.5)), mgp",
            1.5,
        ),
    ] {
        // The bars use them, and the file's own helpers are checked as it
        // draws, its names placed as `text()` places them.
        assert!(source.contains(uses), "{name}");
        if name == "atac-read-quality.R" {
            assert_eq!(
                source
                    .matches("par(mar = c(bottom_margin(samples$sample), 5,")
                    .count(),
                2,
                "both of ATAC's bar figures"
            );
        }
        let start = source.find("name_cex <- ").expect(name);
        let from = start
            + source[start..]
                .find("right_margin <- function")
                .expect(name);
        let end = from + source[from..].find("\n}\n").expect(name) + 3;
        let helper = dir.path().join(format!("helper-{name}"));
        std::fs::write(&helper, &source[start..end]).unwrap();
        let code = r#"source(commandArgs(TRUE)[1])
least <- as.numeric(commandArgs(TRUE)[2])
ordinary <- paste0(rep(c("Vehicle", "R1881", "DHT"), each = 3), "_", 1:3)
long <- paste0(rep(c("LNCaP_vehicle_ethanol_24h_replicate_", "LNCaP_R1881_1nM_24h_replicate_",
                     "LNCaP_DHT_10nM_24h_replicate_"), each = 3), 1:3)
endless <- strrep("LNCaP_R1881_", 12)
at <- function(width, height, sample) {
    pdf(NULL, width = width, height = height)
    on.exit(dev.off())
    bottom <- bottom_margin(sample)
    right <- right_margin(sample, 5, least)
    par(mar = c(bottom, 5, 2.5, right))
    plot.new()
    plot.window(xlim = c(.4, length(sample) + .6), ylim = c(0, 1), xaxs = "i", yaxs = "i")
    ends <- grconvertX(seq_along(sample), "user", "inches") +
        strwidth(sample, "inches", cex = name_cex) * cos(name_slant)
    c(bottom * par("csi"), right, max(ends) - par("din")[1L])
}
cat(at(8, 6, ordinary), at(7, 3, ordinary), at(8, 6, long), at(7, 3, endless))"#;
        let out = match Command::new(&rscript)
            .args(["--vanilla", "-e", code])
            .arg(&helper)
            .arg(least.to_string())
            .env("R_PROFILE_USER", "/dev/null")
            .env("R_ENVIRON_USER", "/dev/null")
            .output()
        {
            Ok(out) => out,
            Err(_) => {
                skips::test(skips::r());
                return;
            }
        };
        assert!(
            out.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let got: Vec<f64> = String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        // Each case: the bottom in inches, the right in lines, and how far
        // the last name ends past the picture's right edge, in inches.
        let [
            step,
            step_right,
            step_past,
            paper,
            _,
            paper_past,
            long,
            long_right,
            long_past,
            endless,
            ..,
        ] = got[..]
        else {
            panic!("{name}: {got:?}");
        };
        if name == "atac-read-quality.R" {
            // The names alone, the same on any page: below a quarter even of
            // 3 in, where Q879's floor gave 1.5 in and 0.75 in.
            assert!((step - paper).abs() < 1e-9, "{name}: {step} {paper}");
            assert!(step > 0.5 && step < 0.75, "{name}: {step}");
        } else {
            assert!(
                (step - 1.5).abs() < 1e-9,
                "{name}: a quarter of 6 in: {step}"
            );
            // On 7 by 3 in the bottom takes a quarter, where it took 1.5 in
            // (Q877: a third of the height for the frame, now 58%).
            assert!((paper - 0.75).abs() < 0.01, "{name}: {paper}");
        }
        assert!(
            (step_right - least).abs() < 1e-9,
            "{name}: ordinary names keep the right margin"
        );
        assert!(
            step_past <= 0.0 && paper_past <= 0.0,
            "{name}: {step_past} {paper_past}"
        );
        assert!(
            long > 1.9,
            "{name}: long names get the room they need: {long}"
        );
        assert!(long_right > least, "{name}: {long_right}");
        assert!(
            long_past <= 0.0,
            "{name}: the last long name ends {long_past} in past the edge"
        );
        assert!(
            (endless - 1.5).abs() < 1e-9,
            "{name}: at most half the page: {endless}"
        );
    }
}

#[test]
fn whole_number_aligned_shares_keep_the_pipelines_read_pairs_bars() {
    // Q879: with every aligned share a whole number, R read the column as
    // integers and kept × share overflowed, so the read-pairs figure was
    // drawn without its bars.
    let rscript = rscript();
    let dir = common::tempdir().unwrap();
    let at = dir.path();
    let script = at.join("pipeline-read-quality.R");
    std::fs::write(&script, read_quality_figures::PIPELINE.as_str()).unwrap();
    let mut table = String::from(
        "sample\tgroup\tpaired\treads\tkept\tpercent_aligned\tpercent_ribosomal\tlibrary_type\n",
    );
    for (i, sample) in ["Vehicle_1", "Vehicle_2", "Vehicle_3"].iter().enumerate() {
        // 30 million kept at 90% is past 2^31.
        table.push_str(&format!(
            "{sample}\tVehicle\ttrue\t{}\t{}\t{}\t2.5\tISR\n",
            31_000_000 + i * 500_000,
            30_000_000 + i * 500_000,
            88 + i
        ));
    }
    std::fs::write(at.join("read_quality.tsv"), table).unwrap();
    let out = match Command::new(&rscript)
        .args(["--vanilla"])
        .arg(&script)
        .arg(at.join("read_quality.tsv"))
        .arg(at.join("no-coverage.tsv"))
        .arg(at)
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .env("SANDHILL_FIGURE_DEVICE", "svg 7 3 72")
        .output()
    {
        Ok(out) => out,
        Err(_) => {
            skips::test(skips::r());
            return;
        }
    };
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let svg = std::fs::read_to_string(at.join("read-pairs-per-sample.png")).unwrap();
    // NPG's first colour fills the legend key and each of the three bars.
    let fills = svg
        .matches("fill=\"rgb(90.196078%, 29.411765%, 20.784314%)\"")
        .count();
    assert_eq!(fills, 4, "{}", String::from_utf8_lossy(&out.stderr));
}

/// The legends of Read quality's figures name the groups, Chinese ones as
/// empty boxes until 2026-12-29 (Juanjose): any two names of as many letters
/// then gave the same picture, to the byte.
#[test]
fn read_qualitys_figures_show_chinese_group_names() {
    let rscript = rscript();
    if Command::new(&rscript).arg("--version").output().is_err() {
        skips::test(skips::r());
        return;
    }
    let dir = common::tempdir().unwrap();
    let r = |out: &Path, args: &[&Path]| {
        let drawn = Command::new(&rscript)
            .arg("--vanilla")
            .args(args)
            .env("R_PROFILE_USER", "/dev/null")
            .env("R_ENVIRON_USER", "/dev/null")
            .env("SANDHILL_FIGURE_DEVICE", "svg 7 3 72")
            .env("SANDHILL_FIGURE_NOTES", out.join("notes.txt"))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&drawn.stderr).into_owned();
        assert!(drawn.status.success(), "{said}");
        said
    };
    // The pictures of one of the scripts for two groups, and what it says of
    // letters that no font here has.
    let draw = |name: &str, script: &str, groups: [&str; 2]| {
        let at = dir.path().join(format!("{name}-{}", groups[0]));
        let out = at.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let program = at.join("draw.R");
        std::fs::write(&program, script).unwrap();
        let mut table = String::from(
            "sample\tgroup\tpaired\tpaired_end\treads\tkept\tcounted\tpercent_aligned\tpercent_ribosomal\tlibrary_type\tusable_fragments\tfrip\n",
        );
        for (i, sample) in ["Vehicle_1", "Vehicle_2", "R1881_1", "R1881_2"]
            .iter()
            .enumerate()
        {
            table.push_str(&format!(
                "{sample}\t{}\ttrue\ttrue\t31000000\t30000000\t25000000\t88\t2.5\tISR\t{}\t0.3\n",
                groups[i / 2],
                20_000_000 + i * 1_000_000,
            ));
        }
        std::fs::write(at.join("samples.tsv"), table).unwrap();
        let samples = at.join("samples.tsv");
        let args: Vec<&Path> = match name {
            "atac" => vec![&program, &at, &out],
            "pipeline" => vec![&program, &samples, &samples, &out],
            _ => vec![&program, &samples, &out],
        };
        let said = r(&out, &args);
        let mut pictures = std::collections::BTreeMap::new();
        for file in std::fs::read_dir(&out).unwrap().flatten() {
            if file.path().extension().is_some_and(|kind| kind == "png") {
                let picture = std::fs::read_to_string(file.path()).unwrap();
                pictures.insert(file.file_name(), picture);
            }
        }
        assert_eq!(pictures.len(), 2, "{name}: {said}");
        (
            pictures,
            std::fs::read_to_string(out.join("notes.txt")).ok(),
        )
    };
    std::thread::scope(|scope| {
        for (name, script) in [
            ("quick", &*read_quality_figures::QUICK),
            ("pipeline", &*read_quality_figures::PIPELINE),
            ("atac", &*read_quality_figures::ATAC),
        ] {
            scope.spawn(move || {
                let (some, note) = draw(name, script, ["对照组", "雄激素"]);
                let (others, _) = draw(name, script, ["安慰剂", "处理后"]);
                for (file, picture) in &some {
                    // A computer without such a font says so.
                    let shown = *picture != others[file];
                    assert!(shown || note.is_some(), "{name}: boxes in {file:?}");
                }
                assert!(note.is_none() || !cfg!(target_os = "macos"), "{note:?}");
            });
        }
        // With no font for them: said in the picture's last line and in the
        // note. (R's own font shows them where R has Pango and they a font.)
        scope.spawn(|| {
            let at = dir.path().join("none");
            std::fs::create_dir_all(&at).unwrap();
            let program = at.join("draw.R");
            let code = r#"
if (!sandhill_font$shows("\u5bf9", "")) {
  assign("families", "", envir = environment(sandhill_font$shows))
  lines <- NULL
  mtext <- function(text, ...) { lines <<- c(lines, text); graphics::mtext(text, ...) }
  samples <- data.frame(sample = c("A_1", "B_1"), group = c("\u5bf9\u7167", "R1881"), paired_end = "true", usable_fragments = 3e7, frip = .3)
  usable_fragments_plot(samples, file.path(commandArgs(TRUE)[1], "picture.png"))
  stopifnot(identical(lines, "Each empty box is a letter that R finds no font for on this computer."))
} else writeLines("R finds no font for \u5bf9 and \u7167 on this computer: the figure has an empty box for each.", Sys.getenv("SANDHILL_FIGURE_NOTES"), useBytes = TRUE)
"#;
            std::fs::write(&program, format!("{}\n{code}", *read_quality_figures::ATAC)).unwrap();
            r(&at, &[&program, &at]);
            assert_eq!(
                std::fs::read_to_string(at.join("notes.txt")).unwrap().trim(),
                "R finds no font for 对 and 照 on this computer: the figure has an empty box for each."
            );
        });
    });
}

/// Q874 in the daemon with a real IRkernel: the plot window's Save on Read
/// quality's figure draws it again with the project's R, from what the
/// counting measured, at the size and format asked; the step's own
/// picture stays. Then Save on a figure of Explore's, in the same session.
#[tokio::test]
async fn read_qualitys_figure_is_drawn_again_for_a_paper() {
    use sandhill_daemon::{Daemon, StateDir};
    use sandhill_proto::client::Client;
    use sandhill_proto::{
        Call, FigureExport, GuidedAnalysis, GuidedFigure, GuidedKind, GuidedStatus, GuidedStepId,
        QuickResult, SessionInfo,
    };
    if !common::have_kernel("ir").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    let lab = dir.path().join("lab");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::create_dir_all(&lab).unwrap();
    let daemon = Daemon::open(StateDir::new(&state)).await.unwrap();
    let socket = state.join("test.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    tokio::spawn({
        let daemon = daemon.clone();
        async move {
            let _ = daemon.serve(listener).await;
        }
    });
    let client = Client::connect_unix(&socket).await.unwrap();
    let project: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::BulkRnaseq,
            parent: lab.to_string_lossy().into_owned(),
            name: "LNCaP".into(),
        })
        .await
        .unwrap();
    let folder = PathBuf::from(&project);
    // What a counting measured, made up for six human samples.
    std::fs::create_dir_all(folder.join("results/reads")).unwrap();
    std::fs::create_dir_all(folder.join("results/figures")).unwrap();
    let mut measured = String::from("sample\tgroup\tpaired\treads\tcounted\tpercent_ribosomal\n");
    for (i, sample) in [
        "Vehicle_1",
        "Vehicle_2",
        "Vehicle_3",
        "R1881_1",
        "R1881_2",
        "R1881_3",
    ]
    .iter()
    .enumerate()
    {
        let group = if i < 3 { "Vehicle" } else { "R1881" };
        measured.push_str(&format!(
            "{sample}\t{group}\ttrue\t{}\t{}\t{}\n",
            20_000_000 + i * 1_000_000,
            16_000_000 + i * 900_000,
            1.5 + i as f64 / 4.0
        ));
    }
    std::fs::write(folder.join("results/reads/read_quality.tsv"), measured).unwrap();
    let figure = "results/figures/read-pairs-per-sample.png";
    std::fs::write(folder.join(figure), b"the step's picture").unwrap();
    let mut analysis: GuidedAnalysis = serde_json::from_str(
        &std::fs::read_to_string(folder.join(".sandhill/analysis.json")).unwrap(),
    )
    .unwrap();
    let quality = analysis
        .steps
        .iter_mut()
        .find(|s| s.id == GuidedStepId::ReadQuality)
        .unwrap();
    quality.status = GuidedStatus::Done;
    quality.set_figures(vec![GuidedFigure {
        file: figure.into(),
        label: "Read pairs per sample".into(),
        plot: None,
        table: None,
    }]);
    let _: serde_json::Value = client
        .call(Call::GuidedSave {
            project: project.clone(),
            analysis: Box::new(analysis),
        })
        .await
        .unwrap();
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(project.clone()),
            project: Some(project.clone()),
        })
        .await
        .unwrap();
    let paper = dir.path().join("read-pairs.pdf");
    let drawn: QuickResult = client
        .call(Call::GuidedFigureExport {
            session: session.id.clone(),
            project: project.clone(),
            step: GuidedStepId::ReadQuality,
            figure: figure.into(),
            export: FigureExport {
                file: paper.to_string_lossy().into_owned(),
                format: "pdf".into(),
                width: 7.0,
                height: 3.0,
                grows: false,
                dpi: 300,
            },
        })
        .await
        .unwrap();
    assert_eq!(drawn.figures.len(), 1, "{drawn:?}");
    let pdf = std::fs::read(&paper).unwrap();
    assert!(pdf.starts_with(b"%PDF"), "drawn again in R as a PDF");
    // With Cairo where R has it, as on Linux: the page box is packed.
    assert_eq!(pdf_size(&pdf), Some((504.0, 216.0)), "a 7 by 3 inch page");
    // As a TIFF (Q1076, Q1104): R draws a PNG at 600 dots per inch, which
    // the daemon writes again as a TIFF compressed without loss.
    let paper = dir.path().join("read-pairs.tiff");
    let drawn: QuickResult = client
        .call(Call::GuidedFigureExport {
            session: session.id.clone(),
            project: project.clone(),
            step: GuidedStepId::ReadQuality,
            figure: figure.into(),
            export: FigureExport {
                file: paper.to_string_lossy().into_owned(),
                format: "tiff".into(),
                width: 7.0,
                height: 3.0,
                grows: false,
                dpi: 600,
            },
        })
        .await
        .unwrap();
    assert_eq!(drawn.figures.len(), 1, "{drawn:?}");
    let mut tiff =
        tiff::decoder::Decoder::new(std::io::Cursor::new(std::fs::read(&paper).unwrap())).unwrap();
    assert_eq!(tiff.dimensions().unwrap(), (4200, 1800), "7 by 3 inches");
    for tag in [tiff::tags::Tag::XResolution, tiff::tags::Tag::YResolution] {
        assert_eq!(
            tiff.get_tag(tag).unwrap(),
            tiff::decoder::ifd::Value::Rational(600, 1)
        );
    }
    assert_eq!(
        tiff.get_tag_u32(tiff::tags::Tag::ResolutionUnit).unwrap(),
        2,
        "inches"
    );
    assert_eq!(
        tiff.get_tag_u32(tiff::tags::Tag::Compression).unwrap(),
        5,
        "LZW"
    );
    // Drawn on white: RGB, no alpha.
    assert_eq!(tiff.colortype().unwrap(), tiff::ColorType::RGB(8));
    assert_eq!(
        std::fs::read(folder.join(figure)).unwrap(),
        b"the step's picture",
        "the step's own picture stays"
    );
    // The folder's kernels stop with it (`common::tempdir`).
    // Explore's figure the same way: its six measures don't fit in one row at
    // a journal's column, so they take two, and the file is as high as the
    // sentence says; a height that was typed stays (Juanjose, 2026-12-29).
    let mut table = String::from(
        "Group\tExperiment\tIL-6 (pg/ml)\tTNF\tKLK3 mRNA (fold)\tRelative luciferase activity\tFKBP5 mRNA (fold)\tKi-67 positive cells (%)\n",
    );
    for i in 1..=4 {
        for (group, times) in [("Vehicle", 1.0), ("R1881", 4.0), ("Enzalutamide", 1.5)] {
            table.push_str(&format!("{group}\tExp {i}"));
            for (k, base) in [30.0, 11.0, 1.0, 45.0, 1.0, 33.0].iter().enumerate() {
                let noise = 1.0 + f64::from((i * 7 + k as i32 * 3 + i * times as i32) % 5) / 20.0;
                table.push_str(&format!("\t{:.3}", base * times * noise));
            }
            table.push('\n');
        }
    }
    std::fs::write(folder.join("six.tsv"), table).unwrap();
    let measures = [
        "IL-6 (pg/ml)",
        "TNF",
        "KLK3 mRNA (fold)",
        "Relative luciferase activity",
        "FKBP5 mRNA (fold)",
        "Ki-67 positive cells (%)",
    ];
    let spec: sandhill_proto::CompareSpec = serde_json::from_value(serde_json::json!({
        "table": "six.tsv", "groups": ["Vehicle", "R1881", "Enzalutamide"], "row_names": false,
        "one_row_is": "experiment", "compare": "control", "control": "Vehicle",
        "compare_as": "ratios", "measures": measures,
        "group_column": "Group", "block_column": "Experiment",
    }))
    .unwrap();
    for (grows, height) in [(true, 4.0), (false, 5.0)] {
        let paper = dir.path().join(format!("six-{grows}.pdf"));
        let drawn: QuickResult = client
            .call(Call::QuickFigureExport {
                session: session.id.clone(),
                project: project.clone(),
                request: sandhill_proto::QuickRequest::CompareGroups {
                    spec: Box::new(spec.clone()),
                    live: false,
                    record: false,
                },
                export: FigureExport {
                    file: paper.to_string_lossy().into_owned(),
                    format: "pdf".into(),
                    width: 89.0 / 25.4,
                    height,
                    grows,
                    dpi: 300,
                },
            })
            .await
            .unwrap();
        let (_, high) = pdf_size(&std::fs::read(&paper).unwrap()).unwrap();
        let said = drawn.sentence.unwrap_or_default();
        let end = if grows {
            assert!(high > 72.0 * height + 36.0, "{high} points");
            format!(
                "are in two rows, and it is {:.0} mm tall.",
                high / 72.0 * 25.4
            )
        } else {
            assert_eq!(high, 360.0, "the height that was typed");
            "are in two rows.".into()
        };
        assert!(said.ends_with(&end), "{said}, not {end}");
    }
}

/// Motifs by bin (Q897): its rows stay 1.3 times their names' size apart
/// whatever the rows, text size and picture size, the figure growing to a
/// square and then the names shrinking, and at a paper's size only the
/// rows that fit at 5 points are drawn; its colour bar's numbers keep
/// apart. Checked over many made-up layouts, then on drawn heatmaps
/// measured from ggplot's own layout. No monaLisa or genome is needed.
#[test]
fn the_motif_heatmaps_names_and_colour_bar_numbers_keep_apart() {
    let dir = common::tempdir().unwrap();
    let code = r##"
q <- environment(sandhill_quick)
set.seed(897)
# The layout's rule, over many rows, text sizes, margins and sizes.
for (i in seq_len(4000L)) {
  n <- sample(30L, 1L)
  text <- stats::runif(1L, 6, 30)
  fixed <- stats::runif(1L, 0.5, 6)
  paper <- stats::runif(1L) < 0.5
  width <- if (paper) stats::runif(1L, 2, 12) else 8
  height <- if (paper) stats::runif(1L, 1, 12)
  fit <- q$motif_rows(n, text, fixed, width, height)
  room <- (fit$height - fixed) * 72
  stopifnot(fit$rows >= 1L, fit$rows <= n, fit$text <= text + 1e-9)
  stopifnot(fit$rows == 1L || fit$rows * 1.3 * fit$text <= room * (1 + 1e-9))
  stopifnot(fit$rows == n || fit$rows == 1L || fit$text >= 5 - 1e-9)
  if (paper) stopifnot(fit$height == height) else
    stopifnot(fit$height >= 6, fit$height <= max(8, 8 * text / 13) + 1e-9)
}
# The colour bar's numbers: inside the bar, never the same, and their
# gaps wider than the widest number (a digit 0.6 of the text wide). They
# are written as every axis's are (decimal_labels, bar_labels until the
# axes were unified).
for (i in seq_len(4000L)) {
  top <- 10^stats::runif(1L, -1, 6)
  text <- stats::runif(1L, 6, 30)
  length <- text * stats::runif(1L, 6, 14)
  b <- q$colour_bar_breaks(top, length, text)
  labels <- q$decimal_labels(b)
  stopifnot(length(b) >= 2L, all(b >= 0), all(b <= top * (1 + 1e-9)), !anyDuplicated(labels))
  stopifnot(min(diff(b)) * length / top >= 0.6 * text * max(nchar(labels)))
}
# Drawn: 30 names of LNCaP's kind in six bins, as the step draws them.
names <- c("AR", "CTCF", "NR3C1", "NR3C2", "PGR", "Arx", "HOXA10", "HOXD9", "HOXB13", "Alx4", "PRRX2",
           "LHX9", "KLF12", "ZNF135", "KLF14", "SP3", "EMX1", "HOXB2", "HOXB5", "PDX1", "HOXA1", "EMX2",
           "EVX2", "KLF15", "POU6F1", "Lhx4", "Lhx8", "mix-a", "LHX5", "NKX6-1")
bins <- c("-5.0 to -1.5", "-1.5 to -1.0", "unchanged", "1.0 to 1.5", "1.5 to 2.1", "2.1 to 7.0")
values <- matrix(abs(stats::rnorm(180L, 3, 3)), 30L, 6L)
values[1L, 6L] <- 128
for (case in list(list(n = 1L), list(n = 5L), list(n = 12L), list(n = 30L), list(n = 30L, text = 18),
                  list(n = 30L, text = 24), list(n = 30L, paper = c(3.5, 2.6)), list(n = 30L, paper = c(7, 4)),
                  list(n = 30L, paper = c(7.2, 9.7)), list(n = 12L, paper = c(3.5, 4), text = 10))) {
  kept <- NULL
  render <- function(plot, stem, label, draw_live = TRUE, width = 1600L, height = 1200L, ...) {
    kept <<- list(width = width / 200, height = height / 200)
  }
  attr(render, "quiet") <- TRUE
  attr(render, "inches") <- case$paper
  s <- if (!is.null(case$text)) list(figure = list(text_size = case$text))
  out <- q$motif_heatmap(values[seq_len(case$n), , drop = FALSE], names[seq_len(case$n)], bins, render, s, "t")
  size <- if (is.null(case$paper)) c(kept$width, kept$height) else case$paper
  # Measured from ggplot's layout at the picture's size.
  grDevices::pdf(NULL, width = size[1L], height = size[2L])
  g <- ggplot2::ggplotGrob(out$plot)
  panel <- g$layout[g$layout$name == "panel", ]
  others <- setdiff(seq_along(g$heights), panel$t:panel$b)
  room <- size[2L] * 72 - sum(grid::convertHeight(g$heights[others], "pt", valueOnly = TRUE))
  grDevices::dev.off()
  rows <- nlevels(out$plot$data$motif)
  shown <- ggplot2::calc_element("axis.text.y", out$plot$theme)$size
  asked <- if (is.null(case$text)) 13 else case$text
  stopifnot(rows == out$fit$rows, shown <= asked + 1e-9, abs(shown - out$fit$text) < 1e-9)
  stopifnot(rows == 1L || room / rows >= 1.3 * shown - 0.5)
  # The most significant rows are the ones kept.
  stopifnot(identical(rev(levels(out$plot$data$motif)), names[seq_len(rows)]))
  if (rows < case$n) stopifnot(grepl(paste("of", case$n, "motifs"), out$plot$labels$caption))
  fill <- ggplot2::ggplot_build(out$plot)$plot$scales$get_scales("fill")
  stopifnot(!anyDuplicated(fill$get_labels()), length(fill$get_breaks()) >= 2L)
  # A free figure grows with its rows up to a square: LNCaP's 30 names
  # need more than the 6 inches a few rows take.
  if (is.null(case$paper)) {
    stopifnot(kept$width == 8, kept$height >= 6, kept$height <= max(8, 8 * asked / 13) + 0.01)
    if (case$n == 30L) stopifnot(kept$height > 6.5)
  }
}
stopifnot(is.null(grDevices::dev.list()))
"##;
    run_r(
        dir.path(),
        code,
        &["jsonlite", "ggplot2"],
        "the motif heatmap's names and colour bar",
    );
}

/// A p-value colour bar on a log scale never labels two ticks the same
/// (Q897): PubOmixR before 0.3.1 labelled every tick 10^floor(log10(x)),
/// so LNCaP's dot plot read 10⁻⁴, 10⁻³, 10⁻³. Sandhill's own rule checked
/// over many ranges and on Explore's terms dot plot, which Sandhill
/// draws; with PubOmixR 0.3.1, which labels its own (Q916), the pathway
/// dot plot and the GSEA plots too. Adjusted p-values less than two
/// powers of ten apart.
#[test]
fn a_p_value_colour_bar_never_repeats_a_label() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{PATHWAYS}{}",
        r##"
said <- function(labels) vapply(labels, function(e) gsub("[[:space:]]+", "", paste(deparse(e), collapse = "")), "")
set.seed(897)
for (i in seq_len(5000L)) {
  lo <- 10^stats::runif(1L, -300, 0)
  hi <- min(1, lo * 10^stats::runif(1L, 0, 14))
  b <- q$p_value_breaks(c(lo, hi))
  labels <- said(q$p_value_labels(b))
  stopifnot(length(b) >= 1L, all(b >= lo * (1 - 1e-9)), all(b <= hi * (1 + 1e-9)), !anyDuplicated(labels))
  stopifnot(hi == lo || length(b) >= 2L)
}
# LNCaP's dot plot: its two powers of ten, each once; within one power
# of ten, steps written out.
stopifnot(identical(unname(said(q$p_value_labels(q$p_value_breaks(c(5e-5, 8e-3))))), c("10^{-4}", "10^{-3}")))
stopifnot(identical(unname(said(q$p_value_labels(q$p_value_breaks(c(2e-3, 8e-3))))),
                    c("2%*%10^{-3}", "3%*%10^{-3}", "5%*%10^{-3}", "7%*%10^{-3}")))
# The plots, with every adjusted p between 1e-4 and 8e-3.
narrow <- function(x) {
  df <- if (is.data.frame(x)) x else x$result
  if (is.null(df) || !nrow(df)) return(x)
  df$padj <- 10^-seq(4, 2.1, length.out = nrow(df))
  if (is.data.frame(x)) df else { x$result <- df; x }
}
ora_narrow <- pw_ora
ora_narrow$up <- narrow(pw_ora$up)
ora_narrow$down <- narrow(pw_ora$down)
assign("pw_ora_narrow", ora_narrow, envir = globalenv())
gsea_narrow <- pw_gsea
gsea_narrow$result$padj <- 10^-seq(4, 2.1, length.out = nrow(gsea_narrow$result))
assign("pw_gsea_narrow", gsea_narrow, envir = globalenv())
bars <- function(p) {
  plots <- if (inherits(p, "patchwork")) lapply(seq_along(p), function(i) p[[i]]) else list(p)
  unlist(lapply(plots, function(panel) {
    if (!length(panel$scales$scales)) return(list())
    built <- ggplot2::ggplot_build(panel)$plot$scales
    lapply(Filter(function(s) identical(s$get_transformation()$name, "log-10"), built$scales),
           function(s) said(s$get_labels()))
  }), recursive = FALSE)
}
if (utils::packageVersion("PubOmixR") >= "0.3.1") {
  checked <- 0L
  for (plot in c("enrichment_dot", "gsea_volcano", "gsea_ridge", "gsea_bar")) {
    name <- if (startsWith(plot, "gsea")) "pw_gsea_narrow" else "pw_ora_narrow"
    for (labels in bars(capture(plot, name, compared)$plot)) {
      stopifnot(length(labels) >= 2L, !anyDuplicated(labels))
      checked <- checked + 1L
    }
  }
  stopifnot(checked >= 2L)
  cat("PUBOMIXR_0_3_1\n")
}
# Explore's terms dot plot draws its own bar the same way.
terms <- data.frame(term = sprintf("Term %d", 1:8), p.adjust = 10^-seq(4, 2.1, length.out = 8), Count = 8:1)
utils::write.csv(terms, "terms.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "terms.csv"), name = "terms")))
kept <- NULL
q$enrich_plots("enrich_dot", q$get_table("terms"), list(term = "term", padj = "p.adjust", count = "Count"),
               function(p, ...) kept <<- p)
labels <- bars(kept)[[1L]]
stopifnot(length(labels) >= 2L, !anyDuplicated(labels))
"##
    );
    let Some(out) = run_r(
        dir.path(),
        &code,
        &[
            "jsonlite",
            "ggplot2",
            "ggrepel",
            "patchwork",
            "ggridges",
            "clusterProfiler",
            "fgsea",
            "PubOmixR",
        ],
        "a p-value colour bar's labels",
    ) else {
        return;
    };
    if !out.contains("PUBOMIXR_0_3_1") {
        eprintln!("PubOmixR before 0.3.1: the pathway plots' colour bars wait for it");
    }
}

/// Every volcano names its two groups over its two sides (Q897), coloured
/// as the down and up dots; with the cutoff's regions shown it names each
/// once. From PubOmixR 0.3.1 (Q916) also when no gene passes the fold
/// change cutoff, where PubOmixR before it left the names out.
#[test]
fn a_volcano_names_both_groups_when_no_gene_passes_the_fold_change() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{}",
        r##"
q <- environment(sandhill_quick)
cb <- list(scheme = "colour_blind", higher = "#D55E00", higher_light = "#E8A673",
           lower = "#0072B2", lower_light = "#73B1D5", unchanged = "grey70")
small <- res
small$log2FoldChange <- small$log2FoldChange / 5
utils::write.csv(small, "small.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "small.csv"), name = "small")))
stopifnot(max(abs(small$log2FoldChange)) < 1)
titles_of <- function(table, colours = NULL) {
  kept <- NULL
  s <- settings
  s$colours <- colours
  set.seed(1)
  q$de_plots("volcano", q$get_table(table), s, NULL, function(p, ...) kept <<- p)
  layers <- Filter(function(l) inherits(l$geom, "GeomText") && length(l$data$y) && all(l$data$y == Inf),
                   kept$layers)
  data.frame(label = unlist(lapply(layers, function(l) l$aes_params$label)),
             x = unlist(lapply(layers, function(l) l$data$x)),
             colour = unlist(lapply(layers, function(l) unname(l$aes_params$colour))))
}
palette <- q$change_palette()
whole <- utils::packageVersion("PubOmixR") >= "0.3.1"
for (table in if (whole) c("small", "res") else "res") {
  t <- titles_of(table)
  stopifnot(nrow(t) == 2L, identical(t$label[order(t$x)], c("Vehicle", "R1881")))
  stopifnot(identical(t$colour[order(t$x)], unname(palette[c("down", "up")])))
}
# The project's colours.
t <- titles_of(if (whole) "small" else "res", cb)
stopifnot(identical(t$colour[order(t$x)], c("#0072B2", "#D55E00")))
if (whole) cat("PUBOMIXR_0_3_1\n")
"##
    );
    let Some(out) = run_r(
        dir.path(),
        &code,
        &["jsonlite", "ggplot2", "ggrepel", "PubOmixR"],
        "a volcano's group names",
    ) else {
        return;
    };
    if !out.contains("PUBOMIXR_0_3_1") {
        eprintln!(
            "PubOmixR before 0.3.1: a volcano with no gene past the cutoff waits for its names"
        );
    }
}

/// A volcano's dot-size legend (Q911): "Mean normalized count" for genes,
/// "Mean normalized reads" for an ATAC-seq study's regions, its keys real
/// counts never repeated while the sizes stay on the log scale, from
/// PubOmixR 0.3.1, which takes the title (Q916); Dots other than By
/// average draw no size legend and no error.
#[test]
fn a_volcanos_size_legend_reads_in_real_counts() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{}",
        r##"
q <- environment(sandhill_quick)
drawn_plot <- function(table, s) {
  kept <- NULL
  set.seed(1)
  q$de_plots("volcano", q$get_table(table), s, NULL, function(p, ...) kept <<- p)
  kept
}
legend_of <- function(p) {
  scale <- ggplot2::ggplot_build(p)$plot$scales$get_scales("size")
  if (is.null(scale)) return(NULL)
  list(name = scale$name, labels = scale$get_labels(), breaks = scale$get_breaks())
}
# Dots other than By average: no size legend, no error.
for (dots in c("small", "medium", "large")) {
  s <- settings
  s$figure <- list(dots = dots)
  stopifnot(is.null(legend_of(drawn_plot("res", s))))
}
if ("size_title" %in% names(formals(PubOmixR::vizVolcano))) {
  # Genes: Mean normalized count, keyed 100 and 1,000 (means of 20 to 9,000).
  genes <- legend_of(drawn_plot("res", settings))
  stopifnot(identical(genes$name, "Mean normalized count"), all(c("100", "1,000") %in% genes$labels),
            !anyDuplicated(genes$labels), isTRUE(all.equal(genes$breaks[genes$labels == "1,000"], log10(1001))))
  # Regions: Mean normalized reads.
  regions <- legend_of(drawn_plot("res", c(settings, list(regions = TRUE))))
  stopifnot(identical(regions$name, "Mean normalized reads"))
  # A mean that isn't DESeq2's (Explore's column named mean): Mean expression.
  plain <- res
  names(plain)[names(plain) == "baseMean"] <- "mean"
  utils::write.csv(plain, "plain.csv", row.names = FALSE)
  invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "plain.csv"), name = "plain")))
  s <- settings
  s$mean <- "mean"
  stopifnot(identical(legend_of(drawn_plot("plain", s))$name, "Mean expression"))
  cat("SIZE_TITLE\n")
}
"##
    );
    let Some(out) = run_r(
        dir.path(),
        &code,
        &["jsonlite", "ggplot2", "ggrepel", "PubOmixR"],
        "a volcano's size legend",
    ) else {
        return;
    };
    if !out.contains("SIZE_TITLE") {
        eprintln!("PubOmixR before 0.3.1: the size legend's title and count keys wait for it");
    }
}

/// The single-cell Guide's volcano (scop's) names its two groups over its
/// two halves (Q910), in the colours of its strongest down and up dots,
/// with room above the panel; a half off the plot gets no name.
#[test]
fn the_single_cell_volcano_names_both_groups() {
    let dir = common::tempdir().unwrap();
    let code = r##"
q <- environment(sandhill_quick)
set.seed(910)
n <- 400
r <- data.frame(gene = sprintf("G%d", seq_len(n)), avg_log2FC = stats::rnorm(n, 0, 1.5), p_val = stats::runif(n)^4)
r$p_val_adj <- stats::p.adjust(r$p_val, "BH")
colours <- c("#1F77B4", "#FF7F0E")
volcano <- function(r) {
  suppressMessages(scop::VolcanoPlot(res = r, DE_threshold = "abs(avg_log2FC) > 1 & p_val_adj < 0.05",
                                     x_metric = "avg_log2FC", y_metric = "p_val_adj", xlab = "Log2 fold change",
                                     ylab = "-log10 adjusted p-value", palcolor = c(colours[1L], "grey90", colours[2L]),
                                     verbose = FALSE)) + ggplot2::labs(title = "T cells: Treated vs Control")
}
names_of <- function(p) {
  layers <- Filter(function(l) inherits(l$geom, "GeomText") && is.data.frame(l$data) && length(l$data$y) &&
                     all(l$data$y == Inf), p$layers)
  if (!length(layers)) return(data.frame(label = character(), x = numeric(), colour = character()))
  data.frame(label = layers[[1L]]$aes_params$label, x = layers[[1L]]$data$x,
             colour = unname(layers[[1L]]$aes_params$colour))
}
p <- q$sc_volcano_names(volcano(r), "Control", "Treated", colours)
t <- names_of(p)
stopifnot(identical(t$label[order(t$x)], c("Control", "Treated")), identical(t$colour[order(t$x)], colours))
stopifnot(identical(p$coordinates$clip, "off"))
# scop's strongest dots take those two colours: down on the left, up on the right.
b <- ggplot2::ggplot_build(p)
dots <- do.call(rbind, lapply(b$data, function(d) if (all(c("x", "colour") %in% names(d))) d[c("x", "colour")]))
stopifnot(colours[1L] %in% dots$colour[dots$x < 0], colours[2L] %in% dots$colour[dots$x > 0])
# Drawn without error, the names inside the picture.
grDevices::png("sc-volcano.png", width = 1400, height = 1100, res = 200)
print(p)
grDevices::dev.off()
# An axis without its left half (scop's own is symmetric): no name there.
right <- ggplot2::ggplot(data.frame(x = c(0.5, 3), y = c(1, 4)), ggplot2::aes(x, y)) + ggplot2::geom_point()
t <- names_of(q$sc_volcano_names(right, "Control", "Treated", colours))
stopifnot(identical(t$label, "Treated"), identical(t$colour, colours[2L]))
"##;
    run_r(
        dir.path(),
        code,
        &["jsonlite", "ggplot2", "scop"],
        "the single-cell volcano's group names",
    );
}

/// No figure has bold text (Juanjose, 2026-12-07: "全部不要粗体，任何图都是，
/// 粗体不好放文章里", bold is bad for putting figures in a paper). The Guides'
/// and Explore's figures are drawn as PDFs through the templates' own render,
/// whatever PubOmixR is installed, and a PDF names every font it used, so
/// none may be bold. Figures made bold on purpose (theme, text layers,
/// repelled labels, plotmath, pheatmap's title, a ComplexHeatmap wrapped by
/// patchwork as scop's marker heatmap is) come out plain, a hidden legend
/// title staying hidden.
#[test]
fn no_figure_has_bold_text() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{COUNTS}{PATHWAYS}{}",
        r##"
# Each font's name. Cairo's carry a subset tag ("VMCGMM+Helvetica-Bold"),
# taken off here; R's own pdf() writes the bare name.
fonts_of <- function(file) {
  raw <- readBin(file, "raw", file.size(file))
  text <- rawToChar(raw[raw != as.raw(0)])
  Encoding(text) <- "bytes"
  named <- regmatches(text, gregexpr("/BaseFont /[A-Za-z+-]+", text, useBytes = TRUE))[[1L]]
  unique(sub("^[A-Z]{6}[+]", "", sub("/BaseFont /", "", named)))
}
dir.create("pdfs", showWarnings = FALSE)
checked <- character()
plain <- function(file, what) {
  stopifnot(file.exists(file))
  fonts <- fonts_of(file)
  if (!length(fonts) || any(grepl("Bold", fonts))) stop(what, " drew ", paste(fonts, collapse = ", "))
  checked <<- c(checked, what)
}
# Through the templates' render, as a Guide step or Explore draws.
as_pdf <- function(plot, table, s, name) {
  set.seed(1)
  out <- sandhill_quick(list(action = "plot", plot = plot, table = table, settings = s,
                             figure_directory = file.path(getwd(), "pdfs"), figure_prefix = "t",
                             figure_name = name, figure_label = name, figure_relative = "pdfs",
                             figure_quiet = TRUE, figure_format = "pdf"))
  if (!is.null(out$problem)) stop(out$problem$message)
  plain(file.path("pdfs", paste0("t-", name, ".pdf")), name)
}
as_pdf("volcano", "res", settings, "volcano")
as_pdf("ma", "res", settings, "ma")
# The heatmap of changed genes, from results whose genes are the counts'.
ids <- sprintf("ENSG%011d", seq_len(400L))
utils::write.csv(data.frame(gene_id = ids, gene_symbol = c("KLK3", "TMPRSS2", sprintf("LNC%03d", 3:400)),
                            log2FoldChange = c(rep(2, 30), rep(-2, 30), rep(0, 340)),
                            padj = c(10^-(30:1), 10^-(30:1), rep(0.9, 340))), "heat.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "heat.csv"), name = "heat")))
shown <- c(quality, list(fc = "log2FoldChange", padj = "padj", expression_table = "counts",
                         comparison = list(higher = "R1881", lower = "Vehicle"), cutoffs = list(padj = 0.05, lfc = 1),
                         figure = list(title = "Androgen response")))
as_pdf("results_heatmap", "heat", shown, "results-heatmap")
as_pdf("correlation", "counts", quality, "correlation")
as_pdf("pca", "counts", quality, "pca")
for (plot in c("enrichment_dot", "enrichment_bar", "gsea_volcano", "gsea_ridge", "gsea_bar")) {
  as_pdf(plot, if (startsWith(plot, "gsea")) "pw_gsea" else "pw_ora", compared, plot)
}
terms <- data.frame(term = sprintf("Term %d", 1:8), p.adjust = 10^-seq(8, 2, length.out = 8), Count = 8:1)
utils::write.csv(terms, "terms.csv", row.names = FALSE)
invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "terms.csv"), name = "terms")))
as_pdf("enrich_dot", "terms", list(term = "term", padj = "p.adjust", count = "Count"), "terms-dot")
# The Motifs figures, with a render that writes PDFs as the real one does.
pdf_render <- function(name) {
  r <- function(plot, stem = name, label = name, draw = q$plain_draw, draw_live = TRUE,
                width = 1600L, height = 1200L) {
    file <- file.path("pdfs", paste0(name, ".pdf"))
    grDevices::pdf(file, width = width / 200, height = height / 200)
    tryCatch(draw(plot), finally = grDevices::dev.off())
    plain(file, name)
  }
  attr(r, "quiet") <- TRUE
  r
}
bins <- c("-5.0 to -1.5", "-1.5 to -1.0", "unchanged", "1.0 to 1.5", "1.5 to 2.1", "2.1 to 7.0")
q$motif_heatmap(matrix(abs(stats::rnorm(30L, 3, 3)), 5L, 6L), c("AR", "FOXA1", "CTCF", "NR3C1", "GRHL2"),
                bins, pdf_render("motifs-by-bin"), NULL, "t")
genome <- data.frame(figure_row = c("FOX: 28 factors", "CTCF and CTCFL", "AR"), figure_order = 1:3,
                     share_of_open_regions = c(0.2, 0.12, 0.1), share_of_genome = c(0.08, 0.05, 0.06),
                     times_more_common = c(2.4, 2.3, 1.7), adjusted_p = c(1e-50, 1e-30, 1e-10))
q$motifs_genome_figure(genome, 20000, 205022, pdf_render("motifs-against-the-genome"), NULL, "t")
# Figures made bold on purpose.
d <- data.frame(x = 1:6, y = c(2, 4, 3, 6, 5, 7), g = rep(c("R1881", "Vehicle"), 3),
                lab = c("KLK3", "AR", "FKBP5", "MYC", "TP53", "FOS"))
bold <- ggplot2::ggplot(d, ggplot2::aes(x, y, colour = g, label = lab)) + ggplot2::geom_point() +
  ggplot2::geom_text(fontface = "bold", nudge_y = 0.3) +
  ggrepel::geom_text_repel(fontface = "bold.italic") +
  ggplot2::annotate("text", x = 3, y = 6, label = "bold(NES)~bolditalic(FDR)", parse = TRUE) +
  ggplot2::facet_wrap(~g) + ggplot2::labs(title = quote(bold("Title")), colour = "Hidden title") +
  ggplot2::theme(plot.title = ggplot2::element_text(face = "bold"),
                 axis.title = ggplot2::element_text(face = "bold"),
                 strip.text = ggplot2::element_text(face = "bold.italic"),
                 axis.text = ggplot2::element_text(face = "bold"), legend.title = ggplot2::element_blank())
pdf_render("bold-ggplot")(bold)
grob <- q$plain_grob(ggplot2::ggplotGrob(bold))
labels <- character()
walk <- function(x) {
  if (inherits(x, "text")) labels <<- c(labels, as.character(x$label))
  for (child in c(x$grobs, x$children)) walk(child)
}
walk(grob)
stopifnot(!"Hidden title" %in% labels)
heatmap <- pheatmap::pheatmap(matrix(stats::rnorm(40), 8L, dimnames = list(paste0("G", 1:8), paste0("S", 1:5))),
                              main = "Top genes", silent = TRUE,
                              annotation_col = data.frame(Group = rep(c("R1881", "Vehicle"), c(2, 3)),
                                                          row.names = paste0("S", 1:5)))
pdf_render("pheatmap")(heatmap$gtable)
tree <- grid::grid.grabExpr(ComplexHeatmap::draw(ComplexHeatmap::Heatmap(
  matrix(stats::rnorm(20), 4L), name = "Mean log-normalized RNA", column_title = "Top cluster marker genes",
  column_title_gp = grid::gpar(fontface = "bold"))))
pdf_render("complexheatmap-in-patchwork")(patchwork::wrap_plots(tree))
pdf_render("two-panels")(patchwork::wrap_plots(bold, bold) +
  patchwork::plot_annotation(title = "Both", theme = ggplot2::theme(plot.title = ggplot2::element_text(face = "bold"))))
# A cell map labelled by cluster, as scop's CellDimPlot draws it: its
# labels are bold, made by ggrepel as it draws.
if (requireNamespace("thisplot", quietly = TRUE)) {
  cells <- data.frame(UMAP_1 = c(stats::rnorm(40, 0), stats::rnorm(30, 5)),
                      UMAP_2 = c(stats::rnorm(40, 0), stats::rnorm(30, 5)),
                      cell_type = rep(c("Luminal", "Basal"), c(40, 30)))
  pdf_render("scop-cell-map")(thisplot::DimDataPlot(cells, x = "UMAP_1", y = "UMAP_2", group.by = "cell_type",
                                                    label = TRUE))
}
cat("CHECKED", length(checked), "\n")
"##
    );
    let Some(out) = run_r(
        dir.path(),
        &code,
        &[
            "jsonlite",
            "ggplot2",
            "ggrepel",
            "ggsci",
            "patchwork",
            "ggridges",
            "clusterProfiler",
            "fgsea",
            "pheatmap",
            "ComplexHeatmap",
            "png",
            "PubOmixR",
        ],
        "no bold text",
    ) else {
        return;
    };
    if out.contains("CHECKED 17") {
        eprintln!("thisplot is missing: scop's cell map labels wait for it");
    } else {
        assert!(out.contains("CHECKED 18"), "{out}");
    }
}

/// The Python Guide's figures (OmicVerse's, scanpy's) have no bold text
/// either: before a figure is saved every text in it is set to normal
/// weight, and bold mathtext becomes upright. Checked with stand-ins for
/// matplotlib's artists, since the test Python has no matplotlib.
#[test]
fn a_python_guide_figure_writes_no_text_in_bold() {
    let Some(python) = common::python() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    std::fs::write(
        dir.path().join("python_figures.py"),
        include_str!("../assets/quick/python_figures.py"),
    )
    .unwrap();
    let code = r##"
import contextlib
namespace = {"contextlib": contextlib, "__name__": "python_figures"}
with open("python_figures.py", encoding="utf-8") as file:
    exec(compile(file.read(), "python_figures.py", "exec"), namespace)


class Text:
    def __init__(self, text, weight):
        self.text, self.weight = text, weight

    def set_fontweight(self, weight):
        self.weight = weight

    def get_text(self):
        return self.text

    def set_text(self, text):
        self.text = text


class Line:
    pass


class Figure:
    def __init__(self, artists):
        self.artists = artists

    def findobj(self, match):
        return [artist for artist in self.artists if match(artist)]


texts = [Text("Volcano: R1881 vs Vehicle", "bold"), Text("KLK3", "heavy"), Text("up:553", 700),
         Text(r"$\mathbf{FDR}$ and $\bf x$", "normal"), Text("Plain", "normal")]
namespace["plain_figure_text"](Figure(texts + [Line()]))
assert all(text.weight == "normal" for text in texts), [text.weight for text in texts]
assert texts[3].text == r"$\mathrm{FDR}$ and $\rm x$", texts[3].text
assert texts[4].text == "Plain"
assert "font.weight" in namespace["PLAIN_WEIGHTS"]
print("PLAIN_OK")
"##;
    let out = common::python_command(&python)
        .arg("-c")
        .arg(code)
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("PLAIN_OK"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A p-value colour bar's tick labels never touch (Juanjose, 2026-12-07):
/// round 5's GO dot plot read 7 × 10⁻⁵ over 10⁻⁴. Neighbouring ticks stay
/// at least `bar_gap` of the bar apart at a figure's text size, the powers
/// of ten that fit are still marked and a bar keeps two labels: checked over
/// 5,000 random ranges and text sizes, then on Explore's terms dot plot as
/// drawn, by measuring its bar.
#[test]
fn a_p_value_colour_bars_labels_never_touch() {
    let dir = common::tempdir().unwrap();
    let code = r##"
q <- environment(sandhill_quick)
said <- function(labels) vapply(labels, function(e) gsub("[[:space:]]+", "", paste(deparse(e), collapse = "")), "")
set.seed(934)
broken <- character()
for (i in seq_len(5000L)) {
  lo <- 10^stats::runif(1L, -300, 0)
  hi <- min(1, lo * 10^stats::runif(1L, 0, 14))
  base <- stats::runif(1L, 8, 30)
  gap <- q$bar_gap(base)
  b <- q$bar_breaks(base)(c(lo, hi))
  span <- log10(hi) - log10(lo)
  at <- if (span > 0) (log10(b) - log10(lo)) / span else 0
  powers <- 10^seq(ceiling(log10(lo) - 1e-9), floor(log10(hi) + 1e-9))
  powers <- powers[powers >= lo * (1 - 1e-9) & powers <= hi * (1 + 1e-9)]
  marked <- vapply(powers, function(p) any(abs(b / p - 1) < 1e-9), TRUE)
  fits <- length(powers) >= 2L && length(powers) <= 6L && span > 0 && 1 / span >= gap - 1e-9
  # As many powers as fit: the step between those marked is 1, or one less
  # would put them under `gap` apart or make more than six labels.
  step_ok <- TRUE
  if (length(powers) >= 2L && span > 0) {
    e <- round(log10(powers[marked]))
    n <- length(powers)
    step <- if (length(e) >= 2L) min(diff(e)) else n
    smaller <- step - 1L
    step_ok <- step == 1L || (smaller / span < gap - 1e-9) || (floor((n - 1) / smaller) + 1 > 6)
  }
  ok <- all(b >= lo * (1 - 1e-9) & b <= hi * (1 + 1e-9)) && !anyDuplicated(said(q$p_value_labels(b))) &&
    (span <= 0 || (length(b) >= 2L && all(diff(at) >= gap - 1e-9))) &&
    (!length(powers) || any(marked)) && (!fits || all(marked)) && step_ok
  if (!ok) broken <- c(broken, sprintf("lo %g, hi %g, base %.1f: %s", lo, hi, base, paste(signif(b, 3), collapse = " ")))
}
if (length(broken)) stop(paste(utils::head(broken, 5L), collapse = "\n"))
# Round 5's range: 2 and 5 x 10^-5, 10^-4 and 2 x 10^-4 at 13 points.
stopifnot(isTRUE(all.equal(q$bar_breaks(13)(c(1.5e-5, 2.3e-4)), c(2e-5, 5e-5, 1e-4, 2e-4))))
# Sixteen powers of ten: every fourth fits at 13 points.
stopifnot(isTRUE(all.equal(q$bar_breaks(13)(c(10^-20.6, 10^-4.6)), 10^-c(17, 13, 9, 5))))
# Without a gap, the ticks are as before.
stopifnot(identical(unname(said(q$p_value_labels(q$p_value_breaks(c(2e-3, 8e-3))))),
                    c("2%*%10^{-3}", "3%*%10^{-3}", "5%*%10^{-3}", "7%*%10^{-3}")))
# Explore's terms dot plot as drawn: its bar measured, ticks 1.5 text
# heights apart or more.
bar_of <- function(plot) {
  find <- function(g) {
    if (!inherits(g, "gtable")) return(NULL)
    hit <- which(g$layout$name == "bar")
    if (length(hit)) {
      row <- g$layout[hit[1L], ]
      return(sum(grid::convertHeight(g$heights[row$t:row$b], "pt", valueOnly = TRUE)))
    }
    for (child in g$grobs) {
      found <- find(child)
      if (!is.null(found)) return(found)
    }
    NULL
  }
  grob <- ggplot2::ggplotGrob(plot)
  unlist(lapply(grob$grobs[grepl("guide-box", grob$layout$name)], find))[1L]
}
grDevices::pdf(NULL, width = 8, height = 6)
for (range in list(c(4.82, 3.64), c(7.4, 6.2), c(9, 2.1), c(2.6, 2.05))) {
  terms <- data.frame(term = sprintf("Term %d", 1:8), p.adjust = 10^-seq(range[1L], range[2L], length.out = 8),
                      Count = 8:1)
  utils::write.csv(terms, "terms.csv", row.names = FALSE)
  invisible(sandhill_quick(list(action = "load", file = file.path(getwd(), "terms.csv"), name = "terms")))
  kept <- NULL
  q$enrich_plots("enrich_dot", q$get_table("terms"), list(term = "term", padj = "p.adjust", count = "Count"),
                 function(p, ...) kept <<- p)
  plot <- kept + q$plot_theme(legend = "right")
  scale <- ggplot2::ggplot_build(plot)$plot$scales$get_scales("fill")
  limits <- scale$get_limits()
  at <- sort(scale$get_breaks()[is.finite(scale$get_breaks())])
  size <- ggplot2::calc_element("legend.text", ggplot2::complete_theme(plot$theme))$size
  apart <- diff((at - limits[1L]) / diff(limits)) * bar_of(plot)
  if (length(at) < 2L || any(apart < 1.5 * size)) {
    stop("10^-", range[1L], " to 10^-", range[2L], ": ticks ", paste(round(apart, 1), collapse = " "), " pt apart")
  }
}
grDevices::dev.off()
"##;
    run_r(
        dir.path(),
        code,
        &["jsonlite", "ggplot2", "ggrepel", "scales", "PubOmixR"],
        "a p-value colour bar's labels never touch",
    );
}

/// The GSEA ridge plot names every set whole (2026-12-07): round 6's
/// picture cut off "Primary alcohol metabolic process" at the panel's left
/// edge. From PubOmixR 0.3.4 the names stand beside the panel, and Sandhill
/// wraps them to the width drawn at, so at a single column's 3.5 inches,
/// 5, 7 and the Guide's 8 a long name and an underscored one are whole
/// among the axis's labels and the panel keeps half an inch or more.
#[test]
fn a_gsea_ridge_plot_names_every_set_whole_at_any_width() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{TABLE}{PATHWAYS}{}",
        r##"
stopifnot(q$ridge_names_wrap() == 40L, q$ridge_names_wrap(8) == 40L, q$ridge_names_wrap(3.5) == 10L)
long <- "Negative regulation of viral genome replication and of the primary alcohol metabolic process"
underscored <- "Hallmark_epithelial_mesenchymal_transition_and_cholesterol_homeostasis"
named <- pw_gsea
up <- which(named$result$NES > 0 & named$result$padj < 0.05)
down <- which(named$result$NES < 0 & named$result$padj < 0.05)
stopifnot(length(up) >= 1L, length(down) >= 1L)
named$result$term_name[up[1L]] <- long
named$result$term_name[down[1L]] <- underscored
assign("pw_gsea_named", named, envir = globalenv())
if (utils::packageVersion("PubOmixR") >= "0.3.4") {
  for (width in c(3.5, 5, 7, 8)) {
    kept <- NULL
    render <- function(p, ...) kept <<- p
    attr(render, "inches") <- c(width, 6)
    q$enrichment_plots("gsea_ridge", "pw_gsea_named", compared, render)
    stopifnot(!any(vapply(kept$layers, function(l) inherits(l$geom, "GeomText"), TRUE)))
    grDevices::pdf(NULL, width = width, height = 6)
    labels <- ggplot2::ggplot_build(kept)$layout$panel_params[[1L]]$y$get_labels()
    grob <- ggplot2::ggplotGrob(kept)
    panel <- grob$layout[grob$layout$name == "panel", ]
    beside <- setdiff(seq_along(grob$widths), panel$l:panel$r)
    room <- width * 72 - sum(grid::convertWidth(grob$widths[beside], "pt", valueOnly = TRUE))
    grDevices::dev.off()
    joined <- gsub("\n", " ", labels)
    stopifnot(long %in% joined, underscored %in% gsub("\n", "", labels))
    if (room < 36) stop(width, " inches: ", round(room), " pt left for the panel")
  }
  cat("RIDGE_NAMES\n")
}
"##
    );
    let Some(out) = run_r(
        dir.path(),
        &code,
        &[
            "jsonlite",
            "ggplot2",
            "ggrepel",
            "patchwork",
            "ggridges",
            "clusterProfiler",
            "fgsea",
            "PubOmixR",
        ],
        "a GSEA ridge plot's names",
    ) else {
        return;
    };
    if !out.contains("RIDGE_NAMES") {
        eprintln!("PubOmixR before 0.3.4: the ridge plot's names wait for it");
    }
}
