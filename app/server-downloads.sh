#!/bin/sh
# For a release: packs the x86-64 Linux builds in <daemons> (sandhilld,
# Ark, ty, ruff) with gzip into <assets>, to attach to the release page, and
# writes <daemons>/downloads.json, the list the app downloads them by: each
# file's name, SHA-256 and size, unpacked and packed. The small download
# then leaves the Linux builds out; the full one keeps them
# (docs/design/server-files-plan.md).
# Usage: server-downloads.sh <daemons> <assets> <owner/repo> <tag>
set -eu

daemons=$1
assets=$2
repository=$3
tag=$4
mkdir -p "$assets"

files='[]'
for path in "$daemons"/*-x86_64-unknown-linux-musl "$daemons"/*-x86_64-unknown-linux-gnu; do
    [ -f "$path" ] || continue
    name=$(basename "$path")
    gzip -9 -n -c "$path" > "$assets/$name.gz"
    sha256=$(shasum -a 256 "$path")
    files=$(printf '%s' "$files" | jq -c \
        --arg name "$name" \
        --arg sha256 "${sha256%% *}" \
        --argjson bytes "$(wc -c < "$path" | tr -d ' ')" \
        --argjson packed "$(wc -c < "$assets/$name.gz" | tr -d ' ')" \
        '. + [{name: $name, sha256: $sha256, bytes: $bytes, packed_bytes: $packed}]')
done
[ "$files" != '[]' ] || { echo "no Linux builds in $daemons" >&2; exit 1; }

jq -n \
    --arg tag "$tag" \
    --arg site "https://github.com/$repository/releases" \
    --argjson files "$files" \
    '{version: 1, release: $tag, url: "\($site)/download/\($tag)",
      page: "\($site)/tag/\($tag)", files: $files}' \
    > "$daemons/downloads.json"
