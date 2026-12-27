#!/bin/sh
# Puts a built Paisley.app in a disk image beside a link to Applications, and signs the image with the app's own
# signing identity (an app signed ad hoc leaves the image unsigned). Needs dmgbuild (pip install dmgbuild).
#   Scripts/make-dmg.sh path/to/Paisley.app out/Paisley.dmg
set -eu

app=$1
out=$2
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The window's arrow at 1x and 2x, in one Retina TIFF (sips reads SVG).
sips -s format png "$here/Icon/dmg-background.svg" --out "$work/bg.png" >/dev/null
sips -s format png -z 640 1080 "$here/Icon/dmg-background.svg" --out "$work/bg@2x.png" >/dev/null
tiffutil -cathidpicheck "$work/bg.png" "$work/bg@2x.png" -out "$work/bg.tiff" >/dev/null

rm -f "$out"
mkdir -p "$(dirname "$out")"
dmgbuild -s "$here/Scripts/dmg.py" -D app="$app" -D background="$work/bg.tiff" Paisley "$out"

identity=$(codesign -dvv "$app" 2>&1 | sed -n 's/^Authority=//p' | head -1)
if [ -n "$identity" ]; then
  codesign --timestamp --sign "$identity" "$out"
fi
