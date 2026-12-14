#!/bin/bash
# Compares two finished Bulk ATAC-seq or sharp-peak ChIP-seq analyses' peaks,
# file by file:
#   bash tools/perf/same_peaks.sh <analysis A> <analysis B>
# Every peak file nf-core wrote (each sample's and each group's narrow
# peaks and summits, the merged regions, which samples have each, and
# their counts) and Sandhill's own regions, count table and library sizes
# are compared by their SHA-256. featureCounts's table starts with a line
# naming its program and command, which is left out.
# HOMER's nearest-gene tables are counted apart: HOMER writes their rows
# in no fixed order, and where two genes start equally far from a peak it
# names either, so two runs of the same pipeline differ in a few rows
# (22 to 70 rows of each table, 2026-12-12). Their rows are sorted and the
# rows that differ are counted.
set -euo pipefail
A="$1"; B="$2"
sums() {
  cd "$1"
  find results/pipeline/bwa -type f \( -name '*.narrowPeak' -o -name '*_summits.bed' -o -name 'consensus_peaks.*.bed' \
    -o -name '*.consensus_peaks.bed' \
    -o -name '*.saf' -o -name '*.boolean.txt' -o -name '*.featureCounts.tsv' \) | sort | while read -r f; do
    printf '%s  %s  %s\n' "$(grep -v '^# Program' "$f" | sha256sum | cut -d' ' -f1)" "$(wc -l < "$f")" "$f"
  done
  for f in results/peaks/regions.bed results/peaks/region_counts.tsv results/peaks/library_sizes.tsv; do
    if [ -f "$f" ]; then printf '%s  %s  %s\n' "$(sha256sum < "$f" | cut -d' ' -f1)" "$(wc -l < "$f")" "$f"; fi
  done
}
a=$(sums "$A"); b=$(sums "$B")
files=$(printf '%s\n' "$a" | wc -l)
same=$(comm -12 <(printf '%s\n' "$a" | sort) <(printf '%s\n' "$b" | sort) | wc -l)
echo "peak files in the first: $files; in the second: $(printf '%s\n' "$b" | wc -l); the same, byte for byte: $same"
diff <(printf '%s\n' "$a") <(printf '%s\n' "$b") | head -40 || true
echo "rows in each sample's and each group's peaks, and in the merged regions:"
printf '%s\n' "$a" | awk '{print "  " $2, $3}' | grep -E 'narrowPeak|regions.bed|consensus_peaks.*bed$'
echo "HOMER's nearest-gene tables, rows that differ of all rows (the peaks named in them are the same when the first column agrees):"
( cd "$A" && find results/pipeline/bwa -type f -name '*.annotatePeaks.txt' | sort ) | while read -r f; do
  rows=$(($(wc -l < "$A/$f") - 1))
  differ=$(comm -3 <(tail -n +2 "$A/$f" | sort) <(tail -n +2 "$B/$f" | sort) | wc -l)
  peaks=$(comm -3 <(tail -n +2 "$A/$f" | cut -f1-5 | sort) <(tail -n +2 "$B/$f" | cut -f1-5 | sort) | wc -l)
  echo "  $((differ / 2)) of $rows rows; peaks not in both: $peaks  $(basename "$f")"
done
