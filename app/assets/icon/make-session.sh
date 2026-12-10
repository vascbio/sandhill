#!/bin/sh
# Makes the icon of a Sandhill session saved as one file (Q1220),
# session.icns, which the bundle names for `.sandhill-session`, and
# session-128.png, the picture Save as One File… shows:
#
#   sh app/assets/icon/make-session.sh
#
# session.svg and session-small.svg (16 and 32 px, without the word) are
# written by docs/design/ui/brand/build.py; change them there. rsvg-convert
# draws them and macOS's own iconutil packs them; nothing is fetched.
set -eu
icons=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/sandhill-session-icon.XXXXXX")
set_dir="$work/session.iconset"
mkdir "$set_dir"
draw() { rsvg-convert -w "$2" -h "$2" "$icons/$1" -o "$set_dir/$3"; }
draw session-small.svg 16 icon_16x16.png
draw session-small.svg 32 icon_16x16@2x.png
draw session-small.svg 32 icon_32x32.png
draw session.svg 64 icon_32x32@2x.png
draw session.svg 128 icon_128x128.png
draw session.svg 256 icon_128x128@2x.png
draw session.svg 256 icon_256x256.png
draw session.svg 512 icon_256x256@2x.png
draw session.svg 512 icon_512x512.png
draw session.svg 1024 icon_512x512@2x.png
iconutil -c icns "$set_dir" -o "$icons/session.icns"
cp "$set_dir/icon_128x128.png" "$icons/session-128.png"
rm -r "$work"
echo "made $icons/session.icns"
