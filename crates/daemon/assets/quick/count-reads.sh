#!/bin/bash
# Sandhill writes the paths, settings and sample calls below. Once the
# reviewed tools and index are ready, this script also runs from a terminal.
set -eu
set -o pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
export LC_ALL=C
export PYTHONDONTWRITEBYTECODE=1
unset R_HOME R_LIBS R_LIBS_USER R_LIBS_SITE R_ENVIRON_USER R_PROFILE_USER
system=$(uname -s)
if [ "$system" = Linux ]; then
    # Leave room for other people working on the same computer.
    lower_priority=(nice -n 10)
else
    lower_priority=(/usr/bin/env)
fi

# SANDHILL_SETTINGS

# R's temporary folder cannot contain spaces, even when the project does.
scratch_parent="${TMPDIR:-/tmp}"
if [[ "$scratch_parent" = *[[:space:]]* || ! -d "$scratch_parent" || ! -w "$scratch_parent" ]]; then
    scratch_parent=/tmp
fi
scratch=$(mktemp -d "$scratch_parent/sandhill-reads.XXXXXXXX")
export TMPDIR="$scratch"
trap 'rm -rf -- "$scratch"' EXIT
out=results/reads
samples="$out/samples"
work="$out/work"
logs="$out/logs"
progress=.sandhill/reads/progress.tsv
quant_list=.sandhill/reads/quant.tsv
skip_samples=.sandhill/reads/skip-samples.txt
leave_out=.sandhill/reads/leave-out.tsv
mkdir -p "$samples" "$work" "$logs"

event() {
    printf '%s\t%s\t%s\t%s\n' "$(date +%s)" "$1" "${2:-}" "${3:-}" >> "$progress"
}

checksum() {
    if command -v sha256sum >/dev/null; then
        sha256sum < "$1"
    else
        /usr/bin/shasum -a 256 < "$1"
    fi
}

# Compare the file before and after the tools read it. The third field is
# its size, recorded together with its SHA-256.
snapshot() {
    if [[ "$system" = Darwin ]]; then
        /usr/bin/stat -L -f '%d:%i:%z:%m:%c' "$1"
    else
        stat -Lc '%d:%i:%s:%y:%z' -- "$1"
    fi
}

check_space() {
    local blocks
    blocks=$(df -Pk "$out" | awk 'END {print $4}')
    free_bytes=0
    [[ "$blocks" =~ ^[0-9]+$ ]] || return 1
    free_bytes=$((blocks * 1024))
    (( free_bytes >= reserve + $1 ))
}

fail_sample() {
    if [[ -n "${3:-}" ]]; then event failed_file "$1" "$3"; fi
    event sample "$1" "failed:$2"
    printf '%s: %s\n' "$1" "$2"
}

left_out() {
    local excluded reason
    [[ -f "$leave_out" ]] || return 1
    while IFS=$'\t' read -r excluded reason; do
        [[ "$1" != "$excluded" ]] || return 0
    done < "$leave_out"
    return 1
}

discard_if_left_out() {
    left_out "$1" || return 1
    rm -rf -- "$2"
    printf 'Leaving out %s.\n' "$1"
}

# The sample tool execs in this shell's job group, so Stop still reaches it.
# Leaving out a sample sends a signal only to the running tool in this shell.
sample_tool() {
    local name="$1"
    shift
    if [[ "$mode" != --samples-only ]]; then
        "$@"
        return
    fi
    if left_out "$name"; then return 0; fi
    "$@" &
    local tool=$!
    while kill -0 "$tool" 2>/dev/null; do
        if left_out "$name"; then
            kill %% 2>/dev/null || :
            break
        fi
        sleep .1
    done
    wait "$tool"
}

count_sample() {
    local name="$1" bytes="$2" layout="$3"
    shift 3
    local sample="$samples/$name" temporary="$work/$name"
    if left_out "$name"; then return 0; fi
    if [[ -f "$skip_samples" ]] && grep -Fxq -- "$name" "$skip_samples"; then
        printf 'Skipping %s after the quick check.\n' "$name"
        return
    fi
    if [[ -f "$sample/complete" && -s "$sample/salmon/quant.sf" && -s "$sample/hashes.tsv" ]]; then
        printf 'Keeping the finished counts for %s.\n' "$name"
        return
    fi

    local lane=0 file hash start stamp size pos=0 source_bytes=0
    local -a first=() second=() args=() stamps=()
    for file in "$@"; do
        if ! stamp=$(snapshot "$file" 2>/dev/null); then
            fail_sample "$name" "A FASTQ file for this sample couldn't be opened." "$file"
            return
        fi
        stamps+=("$stamp")
        size="${stamp#*:*:}"
        source_bytes=$((source_bytes + ${size%%:*}))
    done
    if (( source_bytes * 3 / 2 > bytes )); then bytes=$((source_bytes * 3 / 2)); fi
    if left_out "$name"; then return 0; fi
    if ! check_space "$bytes"; then
        if left_out "$name"; then return 0; fi
        event space "$name" "$free_bytes $bytes"
        printf 'There is too little disk space to count %s.\n' "$name"
        exit 1
    fi

    event sample "$name" trimming
    printf '\nTrimming %s.\n' "$name"
    rm -rf -- "$temporary"
    mkdir -- "$temporary"
    start=$(date +%s)
    : > "$logs/$name.fastp.log"
    for file in "$@"; do
        if discard_if_left_out "$name" "$temporary"; then return 0; fi
        if ! hash=$(checksum "$file"); then
            fail_sample "$name" "A FASTQ file for this sample couldn't be read." "$file"
            return
        fi
        size="${stamps[$pos]#*:*:}"
        printf '%s\t%s\t%s\n' "${hash%% *}" "$file" "${size%%:*}" >> "$temporary/hashes.tsv"
        pos=$((pos + 1))
        if [[ "$file" = *.gz ]] && ! gzip -t "$file" 2>> "$logs/$name.fastp.log"; then
            fail_sample "$name" "A compressed FASTQ file ends early or is damaged." "$file"
            return
        fi
    done

    local -a inputs=("$@")
    while (( $# )); do
        lane=$((lane + 1))
        local r1="$temporary/trimmed-L${lane}_R1.fastq.gz"
        first+=("$r1")
        args=(--in1 "$1" --out1 "$r1")
        shift
        if [[ "$layout" = paired ]]; then
            local r2="$temporary/trimmed-L${lane}_R2.fastq.gz"
            second+=("$r2")
            args+=(--in2 "$1" --out2 "$r2" --detect_adapter_for_pe)
            shift
        fi
        local status=0
        sample_tool "$name" "${lower_priority[@]}" "$fastp" "${args[@]}" \
            --thread "$fastp_threads" --json "$temporary/$name-L${lane}.fastp.json" \
            --html "$temporary/$name-L${lane}.fastp.html" >> "$logs/$name.fastp.log" 2>&1 || status=$?
        if discard_if_left_out "$name" "$temporary"; then return 0; fi
        if (( status != 0 )); then
            event tool_exit "$name" "fastp $status"
            fail_sample "$name" "fastp couldn't trim this sample. Open the sample log for details."
            return
        fi
    done

    event sample "$name" counting
    printf 'Counting %s.\n' "$name"
    if [[ "$layout" = paired ]]; then
        args=(--mates1 "${first[@]}" --mates2 "${second[@]}")
    else
        args=(--unmatedReads "${first[@]}")
    fi
    local status=0
    sample_tool "$name" "${lower_priority[@]}" "$salmon" quant --index "$index" --threads "$threads" \
        --libType A --seqBias --gcBias --no-version-check "${args[@]}" \
        --output "$temporary/salmon" > "$logs/$name.salmon.log" 2>&1 || status=$?
    if discard_if_left_out "$name" "$temporary"; then return 0; fi
    if (( status != 0 )); then
        event tool_exit "$name" "Salmon $status"
        fail_sample "$name" "Salmon couldn't count this sample. Open the sample log for details."
        return
    fi
    if [[ ! -s "$temporary/salmon/quant.sf" ]]; then
        fail_sample "$name" "Salmon did not write counts for this sample."
        return
    fi
    pos=0
    for file in "${inputs[@]}"; do
        if [[ "$(snapshot "$file" 2>/dev/null)" != "${stamps[$pos]}" ]]; then
            fail_sample "$name" "A FASTQ file changed while it was being counted." "$file"
            return
        fi
        pos=$((pos + 1))
    done
    if [[ "$keep_trimmed" = no ]]; then
        rm -f -- "${first[@]}"
        if [[ "$layout" = paired ]]; then rm -f -- "${second[@]}"; fi
    fi
    if discard_if_left_out "$name" "$temporary"; then return 0; fi
    printf '%s\n' "$(($(date +%s) - start))" > "$temporary/complete"
    # Publishing one complete directory makes a restart skip only finished samples.
    [[ ! -e "$sample" ]] || mv -- "$sample" "$work/$name.previous"
    mv -- "$temporary" "$sample"
    event sample "$name" done
}

# Run the samples in order. Per-sample results remain in place on Continue.
# SANDHILL_SAMPLES
mode="${1:-}"
if [[ "$mode" != --finish ]]; then
    if [[ "$mode" = --samples-only ]]; then
        event stage counting_samples live_leave_out
    else
        event stage '' counting_samples
    fi
    count_samples
    if [[ "$mode" = --samples-only ]]; then exit 0; fi
fi

printf 'sample\tquant\n' > "$quant_list"
included=()
for name in "${sample_names[@]}"; do
    if left_out "$name"; then continue; fi
    path="$samples/$name/salmon/quant.sf"
    if [[ -f "$samples/$name/complete" && -s "$path" ]]; then
        printf '%s\t%s\n' "$name" "$path" >> "$quant_list"
        included+=("$samples/$name")
    fi
done
if [[ $(wc -l < "$quant_list") -le 1 ]]; then
    event stage '' 'no_counts'
    exit 1
fi

event stage '' adding_up_counts
if "${lower_priority[@]}" "$rscript" --vanilla -e 'args <- commandArgs(TRUE); source(args[1]); invisible(sandhill_quick(list(action = "tximport", annotation = args[2], samples = args[3], directory = args[4])))' \
    .sandhill/quick.R "$annotation" "$quant_list" "$out" > "$logs/tximport.log" 2>&1; then
    cat "$logs/tximport.log"
else
    status=$?
    event tool_exit '' "Rscript $status"
    cat "$logs/tximport.log"
    exit "$status"
fi

event stage '' making_report
# Trim and count timings stay in the sample logs. Use the report from
# completed samples only, even if a different sample failed.
if "${lower_priority[@]}" "$multiqc" --no-ansi --no-version-check --ignore-symlinks --force --module fastp --module salmon \
    --outdir "$out" -- "${included[@]}" > "$logs/multiqc.log" 2>&1; then
    if [[ ! -s "$out/multiqc_report.html" ]]; then
        printf 'MultiQC did not write a report.\n'
        exit 1
    fi
else
    status=$?
    event tool_exit '' "MultiQC $status"
    cat "$logs/multiqc.log"
    exit "$status"
fi
event stage '' report_ready
