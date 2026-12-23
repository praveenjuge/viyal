#!/usr/bin/env bash
# Builds Viyal.app, for Apple silicon and Intel in one binary, and zips it.
#
#   scripts/bundle.sh [BUILD_NUMBER]
#
# With APPLE_SIGN_IDENTITY set it's signed for distribution, and with APPLE_NOTARY_KEY,
# APPLE_NOTARY_KEY_ID and APPLE_NOTARY_ISSUER_ID as well it's notarized. Otherwise it gets an
# ad-hoc signature, which is enough to run it on this Mac. Everything lands in dist/.
set -euo pipefail
cd "$(dirname "$0")/.."

BUILD="${1:-1}"
VERSION="$(sed -n 's/^pub const VERSION: str = "\(.*\)"/\1/p' src/app/state.blood)"
MIN_MACOS="15.0"
APP="dist/Viyal.app"
ZIP="dist/Viyal-$VERSION-universal.app.zip"

export MACOSX_DEPLOYMENT_TARGET="$MIN_MACOS"
rm -rf "$APP" "$ZIP" dist/build
mkdir -p dist/build "$APP/Contents/MacOS" "$APP/Contents/Resources"
for target in macos-arm64 macos-x64; do
  blood build viyal.main --target "$target" --opt s -o "dist/build/viyal-$target"
done
lipo -create -output "$APP/Contents/MacOS/viyal" dist/build/viyal-macos-arm64 dist/build/viyal-macos-x64
strip -x "$APP/Contents/MacOS/viyal"
cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
cat >"$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>Viyal</string>
  <key>CFBundleExecutable</key><string>viyal</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIconName</key><string>AppIcon</string>
  <key>CFBundleIdentifier</key><string>com.praveenjuge.viyal</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Viyal</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string>
  <key>LSMinimumSystemVersion</key><string>$MIN_MACOS</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>© 2026 Praveen Juge</string>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist"

if [ -n "${APPLE_SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$APPLE_SIGN_IDENTITY" "$APP"
else
  codesign --force --deep --sign - "$APP"
fi
codesign --verify --deep --strict "$APP"
ditto -c -k --keepParent "$APP" "$ZIP"
if [ -n "${APPLE_SIGN_IDENTITY:-}" ] && [ -n "${APPLE_NOTARY_KEY:-}" ]; then
  xcrun notarytool submit "$ZIP" --key "$APPLE_NOTARY_KEY" \
    --key-id "$APPLE_NOTARY_KEY_ID" --issuer "$APPLE_NOTARY_ISSUER_ID" --wait
  xcrun stapler staple "$APP"
  # Zip it again, now with its ticket inside.
  rm "$ZIP"
  ditto -c -k --keepParent "$APP" "$ZIP"
fi
rm -rf dist/build

bytes() { find "$1" -type f -exec stat -f %z {} + | awk '{ n += $1 } END { print n }'; }
echo "Viyal.app   $(bytes "$APP") bytes"
echo "executable  $(stat -f %z "$APP/Contents/MacOS/viyal") bytes ($(lipo -detailed_info "$APP/Contents/MacOS/viyal" | awk '/architecture/ { a = $2 } / size/ { printf "%s%s %s", s, a, $2; s = ", " }'))"
echo "zip         $(stat -f %z "$ZIP") bytes"
