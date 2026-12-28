#!/usr/bin/env bash
# Builds NexOS Browser for macOS (this Mac's architecture) and makes
# target/package/NexOS-Browser-<version>-<arch>.dmg.
# Signed only locally ("ad hoc") for now: testers open it with right-click →
# Open the first time (see the beta guide). Real signing and notarisation
# need an Apple Developer account.
set -euo pipefail
cd "$(dirname "$0")/../.."
# Our own Chromium build (with H.264 and AAC, packaging/cef-build) when
# it's here; otherwise the public one, which can't play those formats.
if [[ -z "${CEF_PATH:-}" && -f "$HOME/.cache/nexos/cef-codecs/archive.json" ]]; then
  export CEF_PATH="$HOME/.cache/nexos/cef-codecs"
fi
export CEF_PATH="${CEF_PATH:-$HOME/.cache/nexos/cef}"
# The oldest macOS this Chromium supports, whatever this Mac runs.
export MACOSX_DEPLOYMENT_TARGET="13.0"
cargo build --release --locked -p nexos-browser
version=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print([p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="nexos-browser"][0])')
arch=$(uname -m)
out=target/package/macos
rm -rf "$out"
mkdir -p "$out/resources/mac"

# The icon (an .icns from the PNG).
set_dir="$out/nexos-browser.iconset"
mkdir -p "$set_dir"
for s in 16 32 128 256; do
  sips -z $s $s packaging/linux/nexos-browser.png --out "$set_dir/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d packaging/linux/nexos-browser.png --out "$set_dir/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "$out/resources/mac/nexos-browser.icns"

# The .app with CEF's framework and the Helper apps.
cargo run --release --locked --manifest-path packaging/macos/bundler/Cargo.toml -- \
  "$PWD/target/release" "$PWD/$out" "$version"
mv "$out/nexos-browser.app" "$out/NexOS Browser.app"
# It's a web browser: it opens http and https links and HTML files (macOS
# then lists it in Settings → Desktop & Dock → Default web browser).
pl="$out/NexOS Browser.app/Contents/Info.plist"
pb=/usr/libexec/PlistBuddy
"$pb" -c "Set :LSMinimumSystemVersion $MACOSX_DEPLOYMENT_TARGET" "$pl"
"$pb" -c "Add :CFBundleURLTypes array" \
      -c "Add :CFBundleURLTypes:0 dict" \
      -c "Add :CFBundleURLTypes:0:CFBundleURLName string Web site URL" \
      -c "Add :CFBundleURLTypes:0:CFBundleURLSchemes array" \
      -c "Add :CFBundleURLTypes:0:CFBundleURLSchemes:0 string http" \
      -c "Add :CFBundleURLTypes:0:CFBundleURLSchemes:1 string https" \
      -c "Add :CFBundleDocumentTypes array" \
      -c "Add :CFBundleDocumentTypes:0 dict" \
      -c "Add :CFBundleDocumentTypes:0:CFBundleTypeName string HTML document" \
      -c "Add :CFBundleDocumentTypes:0:CFBundleTypeRole string Viewer" \
      -c "Add :CFBundleDocumentTypes:0:LSItemContentTypes array" \
      -c "Add :CFBundleDocumentTypes:0:LSItemContentTypes:0 string public.html" \
      -c "Add :CFBundleDocumentTypes:0:LSItemContentTypes:1 string public.xhtml" \
      "$pl"
res="$out/NexOS Browser.app/Contents/Resources"
packaging/fetch-lists.sh "$res/filters"
cp LICENSE "$res/LICENSE.txt"
python3 packaging/licences.py "$res/licences"

# A local signature (Apple Silicon runs nothing unsigned).
codesign --force --deep --sign - "$out/NexOS Browser.app"

dmg="target/package/NexOS-Browser-$version-$arch.dmg"
rm -f "$dmg"
mkdir -p "$out/dmg"
cp -R "$out/NexOS Browser.app" "$out/dmg/"
ln -s /Applications "$out/dmg/Applications"
hdiutil create -volname "NexOS Browser" -srcfolder "$out/dmg" -ov -format UDZO "$dmg"
echo "Disk image: $dmg"
