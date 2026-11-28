#!/bin/bash
set -euo pipefail
export PATH=/usr/bin:/bin
export ALEVIN_FRY_HOME=.sandhill/reads/simpleaf
export TMPDIR="$ALEVIN_FRY_HOME"

# SANDHILL_SETTINGS

if [[ $# == 1 && "$1" == setup ]]; then
    mkdir -p "$ALEVIN_FRY_HOME"
    exec "$simpleaf" set-paths --piscem "$piscem" --alevin-fry "$alevin_fry"
fi

# The job supplies the kit established by the quick check.
sample=$1
kit=$2
out=$3
case "$kit" in
# SANDHILL_KITS
esac
case "$sample" in
# SANDHILL_SAMPLES
esac

memory=()
if [[ "$threads" -le 4 ]]; then
    memory=(--collate-memory-limit 1GiB)
fi

exec "$simpleaf" quant --threads "$threads" --index "$index" \
    --chemistry "$kit" --expected-ori fw --unfiltered-pl "$barcode_list" \
    --min-reads 1 --resolution cr-like "${memory[@]}" \
    --reads1 "$read1" --reads2 "$read2" --output "$out"
