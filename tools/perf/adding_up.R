# Times the quick count's adding up (transcripts to genes) by itself: the
# `tximport_counts` function taken out of a copy of Sandhill's quick.R and
# run on one Salmon result with its annotation, as the counting job runs it.
#
#   Rscript --vanilla tools/perf/adding_up.R <quick.R> <quant.sf> <annotation.gtf.gz> <output folder> [runs]
#
# Prints each run's seconds (R already started; the first run also loads
# tximport) and the SHA-256 of the three tables, so two copies of quick.R
# can be compared: the same tables give the same lines.
args <- commandArgs(TRUE)
if (length(args) < 4L) stop("usage: adding_up.R <quick.R> <quant.sf> <annotation> <output folder> [runs]")
source_file <- args[1]; quant <- normalizePath(args[2]); annotation <- normalizePath(args[3])
out <- args[4]; runs <- if (length(args) > 4L) as.integer(args[5]) else 3L
dir.create(out, recursive = TRUE, showWarnings = FALSE)
lines <- readLines(source_file, warn = FALSE)
from <- grep("^  tximport_counts <- function\\(request\\) \\{$", lines)
stopifnot(length(from) == 1L)
to <- from + which(lines[(from + 1L):length(lines)] == "  }")[1L]
fail <- function(message) stop(message, call. = FALSE)
need_packages <- function(packages) for (p in packages) loadNamespace(p)
eval(parse(text = lines[from:to]))
samples <- file.path(out, "samples.tsv")
write.table(data.frame(sample = "ERR188297", quant = quant), samples, sep = "\t", quote = FALSE, row.names = FALSE)
request <- list(samples = samples, annotation = annotation, directory = out)
for (i in seq_len(runs)) {
  seconds <- system.time(tximport_counts(request))[["elapsed"]]
  cat(sprintf("run %d: %.1f s\n", i, seconds))
}
for (name in c("gene_counts.tsv", "gene_tpm.tsv", "gene_lengths.tsv")) {
  file <- file.path(out, name)
  cat(sprintf("%s  %s  %d rows\n", unname(tools::sha256sum(file)), name, length(readLines(file)) - 1L))
}
