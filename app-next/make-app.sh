#!/bin/sh
# Puts together app/target/release/Sandhill Next.app from the release builds,
# beside Sandhill.app (CLAUDE.md: the build exception for the move to nsh,
# Juanjose, 2026-11-24). As .github/workflows/mac-app.yml makes Sandhill.app,
# without the server builds (Resources/daemons: phase 1 opens folders on this
# Mac only).
#
# Build first, from the repository's root:
#   (cd app-next && cargo build --release)
#   cargo build --release -p sandhill-daemon
# Needs cargo-about 0.9 for the notices (`cargo install cargo-about --locked
# --features cli`).
set -eu

repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo"
app="app/target/release/Sandhill Next.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app-next/Cargo.toml | head -1)
commit=$(git rev-parse --short=7 HEAD)

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses/icons"
cp app/target/release/sandhill-next "$app/Contents/MacOS/"
# The app finds sandhilld next to itself.
cp target/release/sandhilld "$app/Contents/MacOS/"
# Match actool's bundle metadata: both icon keys use the catalog's name.
# macOS 26 and later choose the look from Assets.car. Older macOS uses
# the hand-tuned navy .icns fallback from today's app.
cp app/assets/icon/Assets.car "$app/Contents/Resources/"
cp app/assets/icon/icon.icns "$app/Contents/Resources/Sandhill.icns"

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
