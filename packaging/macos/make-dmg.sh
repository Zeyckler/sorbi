#!/bin/sh
# Builds "Sorbi.app" for Apple Silicon and Intel at once, and a .dmg to install it.
# Usage: packaging/macos/make-dmg.sh VERSION
#   after: cargo build --release --target aarch64-apple-darwin
#          cargo build --release --target x86_64-apple-darwin
# BUNDLE_ID sets the app's identifier (reverse DNS, e.g. io.github.yourname.sorbi).
set -eu
version="$1"
bundle_id=$(printf '%s' "${BUNDLE_ID:-io.github.sorbi}" | tr '[:upper:]' '[:lower:]')
app="target/macos/Sorbi.app"
rm -rf target/macos
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist

lipo -create -output "$app/Contents/MacOS/sorbi" \
    target/aarch64-apple-darwin/release/sorbi \
    target/x86_64-apple-darwin/release/sorbi
sed -e "s/@VERSION@/$version/g" -e "s/@BUNDLE_ID@/$bundle_id/g" packaging/macos/Info.plist >"$app/Contents/Info.plist"

iconset=target/macos/AppIcon.iconset
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/icon-1024.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) assets/icon-1024.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"

# An ad-hoc signature: enough for macOS to run it. It is not notarized (that needs a paid Apple
# Developer account), so the first launch has to be confirmed (see the README).
codesign --force --deep --sign - "$app"

mkdir -p target/macos/dmg
cp -R "$app" target/macos/dmg/
ln -s /Applications target/macos/dmg/Applications
hdiutil create -volname "Sorbi" -srcfolder target/macos/dmg -ov -format UDZO \
    "dist/sorbi-$version-macos-universal.dmg"
