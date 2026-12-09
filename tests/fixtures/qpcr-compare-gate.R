# The gate for moving RT-qPCR's and Western blot's Compare groups onto the
# engine (docs/design/stats-graphs-plan.md, phase 2; Q1073, Q1085, Q1149).
# Sourced after quick.R (with qpcr.R and stats.R) in a fresh folder;
# writes every case's rows to the file named by `gate_out`. The tables are
# made up, the same as crates/daemon/tests/qpcr_r.rs's, with a blot table
# whose blots hold uneven numbers of each group's samples.

q <- function(request) sandhill_quick(request)
write_table <- function(text, file) writeLines(text, file)
write_table(c(
  "sample\tgroup\tblock\ttarget\trelative_log2",
  "V1\tVehicle\t1\tKLK3\t-5.1", "V2\tVehicle\t2\tKLK3\t-4.9", "V3\tVehicle\t3\tKLK3\t-5.0",
  "R1\tR1881\t1\tKLK3\t0.05", "R2\tR1881\t2\tKLK3\t-0.1", "R3\tR1881\t3\tKLK3\t0.08",
  "V1\tVehicle\t1\tFKBP5\t-8.0", "V2\tVehicle\t2\tFKBP5\t-8.3", "V3\tVehicle\t3\tFKBP5\t-7.7",
  "R1\tR1881\t1\tFKBP5\t-4.8", "R2\tR1881\t2\tFKBP5\t-4.6", "R3\tR1881\t3\tFKBP5\t-5.0",
  "E1\tEnza\t1\tFKBP5\t-6.9", "E2\tEnza\t2\tFKBP5\t-7.4", "E3\tEnza\t3\tFKBP5\t-6.6",
  "E1\tEnza\t1\tTMPRSS2\t-3.0", "E2\tEnza\t2\tTMPRSS2\t-2.7", "E3\tEnza\t3\tTMPRSS2\t-3.1",
  "V1\tVehicle\t1\tTMPRSS2\t-4.0", "V2\tVehicle\t2\tTMPRSS2\t-3.9", "V3\tVehicle\t3\tTMPRSS2\t-4.2",
  "R1\tR1881\t1\tTMPRSS2\t-1.0", "R2\tR1881\t2\tTMPRSS2\t-1.2", "R3\tR1881\t3\tTMPRSS2\t-0.9"), "qpcr.tsv")
write_table(c(
  "sample\tgroup\tblock\ttarget\trelative_log2",
  "a1\tVehicle\tx\tKLK3\t-5.1", "a2\tVehicle\ty\tKLK3\t-4.9", "a3\tVehicle\tz\tKLK3\t-5.0",
  "b1\tR1881\tx\tKLK3\t-4.0", "b2\tR1881\ty\tKLK3\t-3.7", "b3\tR1881\tz\tKLK3\t-4.1"), "paired.tsv")
blot <- c(
  "sample\tgroup\tblock\tblot\ttarget\trelative_log2\tlanes",
  "V1\tVehicle\t1\tblot 1\tPSA\t-5.0\t1", "R1\tR1881\t1\tblot 1\tPSA\t-2.1\t1", "E1\tEnza\t1\tblot 1\tPSA\t-4.0\t1",
  "V2\tVehicle\t2\tblot 2\tPSA\t-2.0\t1", "R2\tR1881\t2\tblot 2\tPSA\t1.0\t1", "E2\tEnza\t2\tblot 2\tPSA\t-0.9\t1",
  "V3\tVehicle\t3\tblot 3\tPSA\t-7.1\t2", "R3\tR1881\t3\tblot 3\tPSA\t-4.0\t2", "E3\tEnza\t3\tblot 3\tPSA\t-6.0\t2")
write_table(blot, "blot.tsv")
write_table(c(blot, "V4\tVehicle\t1\tblot 1\tPSA\t-4.7\t1", "R5\tR1881\t2\tblot 2\tPSA\t1.3\t1",
              "E6\tEnza\t3\tblot 3\tPSA\t-5.7\t2", "V7\tVehicle\t3\tblot 3\tPSA\t-7.4\t1"), "uneven.tsv")
write_table(blot[!startsWith(blot, "E")], "two.tsv")
for (name in c("qpcr", "paired", "blot", "uneven", "two")) {
  invisible(q(list(action = "load", file = paste0(name, ".tsv"), name = paste0("g_", name))))
}
run <- function(table, test, blots = FALSE, pairs = list()) {
  r <- q(list(action = "qpcr_compare", table = paste0("g_", table),
              settings = list(output = "gate_rows", file = file.path(getwd(), "results", "compare.tsv"), blots = blots,
                              comparison = list(test = test, reference = "Vehicle", pairs = pairs, adjustment = "holm"),
                              group_levels = list("Vehicle", "R1881", "Enza"))))
  rows <- r$facts$rows
  lapply(seq_len(nrow(rows)), function(i) as.list(rows[i, c("target", "group", "reference", "test", "doublings",
                                                            "doublings_low", "doublings_high", "p", "p_adjusted")]))
}
gate <- list(
  `qpcr-automatic` = run("qpcr", "automatic"),
  `qpcr-pairs` = run("qpcr", "automatic", pairs = list(list("Vehicle", "R1881"), list("R1881", "Enza"))),
  `qpcr-blocked` = run("qpcr", "blocked"),
  `qpcr-paired` = run("paired", "paired"),
  `blots-blocked` = run("blot", "blocked", TRUE),
  `blots-automatic` = run("blot", "automatic", TRUE),
  `blots-fixed` = run("blot", "fixed", TRUE),
  `blots-uneven` = run("uneven", "blocked", TRUE),
  `blots-two` = run("two", "blocked", TRUE))
writeLines(jsonlite::toJSON(gate, auto_unbox = TRUE, digits = NA, na = "null"), gate_out)
