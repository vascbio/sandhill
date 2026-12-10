#!/bin/sh
# Puts together app/target/release/Sandhill.app from the release builds.
# Local bundles include all server tools, like GitHub builds of main.
#
# Build first, from the repository's root. RUSTFLAGS keeps this Mac's home
# folder out of the programs: their panic messages name the source files
# they come from, and those sit in the home folder (cargo's and rustup's
# downloads, and this repository).
#   export RUSTFLAGS="--remap-path-prefix=$HOME=~"
#   (cd app && MACOSX_DEPLOYMENT_TARGET=14.0 GHOSTTY_VT_FROM_SOURCE=1 cargo build --locked --release)
#   MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --locked --release -p sandhill-daemon
# Needs cargo-about 0.9 for the notices (`cargo install cargo-about --locked
# --features cli`).
# The Linux server build needs cargo-zigbuild, Zig and the Rust target
# x86_64-unknown-linux-musl. Fetching Ark needs curl, jq and unzip.
set -eu

repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo"
app="app/target/release/Sandhill.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
commit=$(git rev-parse --short=7 HEAD)

# Refuse a program built without the RUSTFLAGS above, before the old bundle
# is replaced.
refuse_home() {
    if LC_ALL=C grep -q -F "$HOME/" "$1"; then
        echo "$1 names $HOME: build it again with the RUSTFLAGS at the top of this script" >&2
        exit 1
    fi
}
refuse_home app/target/release/sandhill
refuse_home target/release/sandhilld

rm -rf 'app/target/release/Sandhill.app'
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses/icons"
cp app/target/release/sandhill "$app/Contents/MacOS/"
# The app finds sandhilld next to itself.
cp target/release/sandhilld "$app/Contents/MacOS/"
# Use the resource name and plist keys emitted by Xcode's asset compiler.
# macOS chooses the Dock appearance from the catalog.
cp app/assets/icon/Assets.car "$app/Contents/Resources/"
cp app/assets/icon/icon.icns "$app/Contents/Resources/Sandhill.icns"
# The icon of a session saved as one file (CFBundleTypeIconFile, Q1220).
cp app/assets/icon/session.icns "$app/Contents/Resources/SandhillSession.icns"

# Share the release workflow's Linux daemon build and its pinned ty and
# Ruff downloads, including the Apple silicon builds used on this Mac.
daemons="$app/Contents/Resources/daemons"
sh app/build-server-daemons.sh "$daemons"
refuse_home "$daemons/sandhilld-x86_64-unknown-linux-musl"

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
sh notices/make.sh "$app/Contents/Resources/licenses"

# The editor's colouring queries taken from GPUI Component keep its licence.
mkdir -p "$app/Contents/Resources/licenses/editor-queries"
cp app/src/editor/queries/LICENSE-APACHE app/src/editor/queries/README.md \
    "$app/Contents/Resources/licenses/editor-queries/"

# The terminal: the Ghostty engine's C/C++/Zig libraries (libghostty-vt),
# and gpui-cn's two licences, which go with the code the terminal adapts from
# it (app/terminal/README.md; docs/decisions/licences.md).
mkdir -p "$app/Contents/Resources/licenses/libghostty-vt" "$app/Contents/Resources/licenses/gpui-cn"
cp notices/libghostty-vt/*-LICENSE* "$app/Contents/Resources/licenses/libghostty-vt/"
cp app/terminal/LICENSE-APACHE app/terminal/LICENSE-MUXY \
    "$app/Contents/Resources/licenses/gpui-cn/"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Sandhill</string>
  <key>CFBundleDisplayName</key><string>Sandhill</string>
  <key>CFBundleIdentifier</key><string>dev.sandhill.ide</string>
  <key>CFBundleExecutable</key><string>sandhill</string>
  <key>CFBundleIconFile</key><string>Sandhill</string>
  <key>CFBundleIconName</key><string>Sandhill</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$commit</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <!-- A session saved as one file (.sandhill-session, Q1220): Sandhill
       opens it, and Finder shows its icon. Kept in step with
       .github/workflows/mac-app.yml. -->
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Sandhill Session</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>Owner</string>
      <key>CFBundleTypeIconFile</key><string>SandhillSession</string>
      <key>LSItemContentTypes</key><array><string>dev.sandhill.session</string></array>
    </dict>
  </array>
  <key>UTExportedTypeDeclarations</key>
  <array>
    <dict>
      <key>UTTypeIdentifier</key><string>dev.sandhill.session</string>
      <key>UTTypeDescription</key><string>Sandhill Session</string>
      <key>UTTypeIconFile</key><string>SandhillSession</string>
      <key>UTTypeConformsTo</key><array><string>public.data</string></array>
      <key>UTTypeTagSpecification</key>
      <dict>
        <key>public.filename-extension</key><array><string>sandhill-session</string></array>
        <key>public.mime-type</key><array><string>application/x-sandhill-session</string></array>
      </dict>
    </dict>
  </array>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
echo "made $app"
