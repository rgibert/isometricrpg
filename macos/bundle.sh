#!/usr/bin/env bash
# Packages the game as a universal macOS app and disk image.
#
#   macos/bundle.sh <version> <build-number> <output-dir>
#
# Expects release builds for both Mac architectures in target/. Signs with
# the identity in MACOS_SIGN_IDENTITY, or ad hoc ("-") without one.
set -euo pipefail

version="$1"
build="$2"
out="$3"
root="$(cd "$(dirname "$0")/.." && pwd)"
app="$out/Thornvale.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

lipo -create \
  "$root/target/aarch64-apple-darwin/release/thornvale" \
  "$root/target/x86_64-apple-darwin/release/thornvale" \
  -output "$app/Contents/MacOS/thornvale"

# CFBundleShortVersionString must be numeric; commit builds use 0.0.0.
short="$version"
if [[ ! "$short" =~ ^[0-9]+(\.[0-9]+){0,2}$ ]]; then
  short="0.0.0"
fi
sed -e "s/__SHORT_VERSION__/$short/" -e "s/__BUILD_VERSION__/$build/" \
  "$root/macos/Info.plist" > "$app/Contents/Info.plist"

iconset="$(mktemp -d)/AppIcon.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$root/art/icon-1024.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" "$root/art/icon-1024.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"

codesign --force --deep --options runtime --timestamp=none \
  --sign "${MACOS_SIGN_IDENTITY:--}" "$app"
codesign --verify --deep --strict "$app"

dmg="$out/Thornvale-$version.dmg"
rm -f "$dmg"
staging="$(mktemp -d)"
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
hdiutil create -volname "Thornvale" -srcfolder "$staging" -ov -format UDZO "$dmg" >/dev/null
echo "$dmg"
