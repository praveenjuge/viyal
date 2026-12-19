#!/bin/sh
# Rebuilds assets/AppIcon.icns from assets/icon.svg.
set -eu
cd "$(dirname "$0")/.."
SET="$(mktemp -d)/AppIcon.iconset"
mkdir -p "$SET"
cargo build -q -p viyal-svg --example svg_to_png
for s in 16 32 128 256 512; do
  target/debug/examples/svg_to_png assets/icon.svg "$SET/icon_${s}x${s}.png" "$s"
  target/debug/examples/svg_to_png assets/icon.svg "$SET/icon_${s}x${s}@2x.png" "$((s * 2))"
done
iconutil -c icns "$SET" -o assets/AppIcon.icns
echo "Wrote assets/AppIcon.icns"
