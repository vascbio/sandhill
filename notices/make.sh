#!/bin/sh
# Writes the third-party notices Sandhill ships into the folder given
# (default: notices/out). Optionally takes a Cargo target triple after it.
#
#   sandhilld.txt     the daemon, for macOS and Linux servers
#   sandhill-app.txt  the app
#
# Needs cargo-about 0.9 (`cargo install cargo-about --locked --features cli`).
# Run before making the app bundle; .github/workflows/mac-app.yml does.
set -eu

repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
out=${1:-"$repo/notices/out"}
target=${2:-}
set --
if [ -n "$target" ]; then
    set -- --target "$target"
fi
mkdir -p "$out"
for pair in "Cargo.toml:sandhilld.txt" "app/Cargo.toml:sandhill-app.txt"; do
    manifest=${pair%%:*}
    cargo about generate --locked --fail "$@" \
        --config "$repo/notices/about.toml" \
        --manifest-path "$repo/$manifest" \
        --output-file "$out/${pair#*:}" \
        "$repo/notices/about.hbs"
done

# Artwork is not a Cargo dependency. Include the Tux device icon credit
# and license in the app notice.
tux="$repo/docs/design/ui/icons/vendor/simple-icons"
printf '\n--------------------------------------------------------------------------------\n' >> "$out/sandhill-app.txt"
cat "$tux/NOTICE.txt" "$tux/LICENSE" >> "$out/sandhill-app.txt"

# libdeflate-sys builds libdeflate's C code (the Signal tab's bigWig
# reader), whose MIT notice cargo-about doesn't find; the app links the
# daemon's library, so both notices carry it.
for notices in sandhilld.txt sandhill-app.txt; do
    printf '\n--------------------------------------------------------------------------------\n' >> "$out/$notices"
    cat "$repo/notices/libdeflate-MIT.txt" >> "$out/$notices"
done
# The run pages' metro maps are made from nf-core/rnaseq's own map file
# and, for Bulk ATAC-seq, ChIP-seq and CUT&RUN and CUT&Tag, from
# nf-core/atacseq's, nf-core/chipseq's and nf-core/cutandrun's step names
# (crates/daemon/assets/quick/metro/): the daemon and the app both carry
# them, so both notices carry their MIT notices
# (docs/design/metro-map-plan.md, section 9 and phases 3 to 5).
for notices in sandhilld.txt sandhill-app.txt; do
    for map in nf-core-rnaseq-MIT.txt nf-core-atacseq-MIT.txt nf-core-chipseq-MIT.txt nf-core-cutandrun-MIT.txt; do
        printf '\n--------------------------------------------------------------------------------\n' >> "$out/$notices"
        cat "$repo/notices/$map" >> "$out/$notices"
    done
done
# The AI pane's look is redrawn after KokonutUI's free AI components (MIT;
# docs/design/ai-pane-kokonut-plan.md): only the app carries it.
printf '\n--------------------------------------------------------------------------------\n' >> "$out/sandhill-app.txt"
cat "$repo/notices/kokonutui-MIT.txt" >> "$out/sandhill-app.txt"
# The single-cell caller includes code ported from these sources.
for licence in STAR-MIT.txt SimpleGoodTuring-BSD.txt; do
    printf '\n--------------------------------------------------------------------------------\n' >> "$out/sandhilld.txt"
    cat "$repo/notices/$licence" >> "$out/sandhilld.txt"
done

echo "notices written to $out"
