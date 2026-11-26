#!/bin/sh
# Puts together app/target/release/Sandhill Next.app from the release builds,
# beside Sandhill.app (CLAUDE.md: the build exception for the move to nsh,
# Juanjose, 2026-11-24). Like builds of main in .github/workflows/mac-app.yml,
# local bundles are full (docs/design/server-files-plan.md).
#
# Build first, from the repository's root:
#   (cd app-next && cargo build --release)
#   cargo build --release -p sandhill-daemon
# Needs cargo-about 0.9 for the notices (`cargo install cargo-about --locked
# --features cli`).
# The Linux server build needs cargo-zigbuild, Zig and the Rust target
# x86_64-unknown-linux-musl. Fetching Ark needs curl, jq and unzip.
set -eu

repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo"
app="app/target/release/Sandhill Next.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app-next/Cargo.toml | head -1)
commit=$(git rev-parse --short=7 HEAD)

rm -rf 'app/target/release/Sandhill Next.app'
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses/icons"
cp app/target/release/sandhill-next "$app/Contents/MacOS/"
# The app finds sandhilld next to itself.
cp target/release/sandhilld "$app/Contents/MacOS/"
# Use the resource name and plist keys emitted by Xcode's asset compiler.
# macOS chooses the Dock appearance from the catalog.
cp app/assets/icon/Assets.car "$app/Contents/Resources/"
cp app/assets/icon/icon.icns "$app/Contents/Resources/Sandhill.icns"

# Share the release workflow's Linux daemon build and its pinned ty and
# Ruff downloads, including the Apple silicon builds used on this Mac.
daemons="$app/Contents/Resources/daemons"
sh app/build-server-daemons.sh "$daemons"

# Same Ark release and asset names as the Mac workflow. Ark links glibc
# on Linux, so its targets use -gnu while the other Linux builds use musl.
(
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    curl --fail --location --silent --show-error --connect-timeout 15 --max-time 90 \
        'https://api.github.com/repos/posit-dev/ark/releases?per_page=30' > "$work/releases.json"
    jq -e '[.[] | select(.draft | not)] | (map(select(.prerelease | not)) + .)[0]' \
        "$work/releases.json" > "$work/release.json"
    tag=$(jq -er '.tag_name' "$work/release.json")
    archive="ark-$tag-linux-x64.zip"
    url=$(jq -r --arg name "$archive" '.assets[] | select(.name == $name) | .browser_download_url' \
        "$work/release.json")
    if [ -z "$url" ]; then
        echo "Ark $tag has no Linux x64 build" >&2
        exit 1
    fi
    curl --fail --location --silent --show-error --connect-timeout 15 --max-time 180 \
        "$url" -o "$work/$archive"
    unzip -q "$work/$archive" -d "$work/x64"
    ark=$(find "$work/x64" -type f -name ark | head -1)
    payload="$daemons/ark-x86_64-unknown-linux-gnu"
    cp "$ark" "$payload"
    chmod 755 "$payload"
    mkdir "$payload.notices"
    cp "$work/x64/LICENSE" "$work/x64/NOTICE" "$payload.notices/"
)

# Licences: Sandhill's own, the icons', and the Rust libraries built into the
# app (nsh and its libraries) and the daemon, as cargo-about lists them.
cp LICENSE "$app/Contents/Resources/licenses/Sandhill-LICENSE"
icons=docs/design/ui/icons/vendor
cp "$icons/NOTICE.txt" "$app/Contents/Resources/licenses/icons/"
cp "$icons/gruvbox/LICENSE" "$app/Contents/Resources/licenses/icons/Gruvbox-Material-LICENSE"
cp "$icons/lucide/LICENSE" "$app/Contents/Resources/licenses/icons/Lucide-LICENSE"
cp "$icons/developer/LICENSE" "$app/Contents/Resources/licenses/icons/Developer-Icons-LICENSE"
cp "$icons/brands/oh-my-pi.LICENSE" "$app/Contents/Resources/licenses/icons/Oh-My-Pi-LICENSE"
cp "$icons/brands/pi.LICENSE" "$app/Contents/Resources/licenses/icons/pi-LICENSE"
for pair in "app-next/Cargo.toml:sandhill-next.txt" "Cargo.toml:sandhilld.txt"; do
    cargo about generate --locked --fail \
        --config notices/about.toml \
        --manifest-path "${pair%%:*}" \
        --output-file "$app/Contents/Resources/licenses/${pair#*:}" \
        notices/about.hbs
done

# The editor's colouring queries taken from GPUI Component keep its licence.
mkdir -p "$app/Contents/Resources/licenses/editor-queries"
cp app-next/src/editor/queries/LICENSE-APACHE app-next/src/editor/queries/README.md \
    "$app/Contents/Resources/licenses/editor-queries/"

# The terminal: the Ghostty engine's C/C++/Zig libraries (libghostty-vt),
# and gpui-cn's two licences, which go with the code the terminal adapts from
# it (app-next/terminal/README.md; docs/decisions/licences.md).
mkdir -p "$app/Contents/Resources/licenses/libghostty-vt" "$app/Contents/Resources/licenses/gpui-cn"
cp notices/libghostty-vt/*-LICENSE* "$app/Contents/Resources/licenses/libghostty-vt/"
cp app-next/terminal/LICENSE-APACHE app-next/terminal/LICENSE-MUXY \
    "$app/Contents/Resources/licenses/gpui-cn/"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Sandhill Next</string>
  <key>CFBundleDisplayName</key><string>Sandhill Next</string>
  <key>CFBundleIdentifier</key><string>dev.sandhill.ide.next</string>
  <key>CFBundleExecutable</key><string>sandhill-next</string>
  <key>CFBundleIconFile</key><string>Sandhill</string>
  <key>CFBundleIconName</key><string>Sandhill</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$commit</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
echo "made $app"
