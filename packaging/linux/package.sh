#!/usr/bin/env bash
# Builds NexOS Browser (release) and stages an installable copy in
# target/package/nexos-browser: the program, CEF's runtime files with debug
# symbols stripped, the icon, the menu entry and the AppArmor profile.
set -euo pipefail
cd "$(dirname "$0")/../.."
# Our own Chromium build (with H.264 and AAC, packaging/cef-build) when
# it's here; otherwise the public one, which can't play those formats.
if [[ -z "${CEF_PATH:-}" && -f "$HOME/.cache/nexos/cef-codecs/archive.json" ]]; then
  export CEF_PATH="$HOME/.cache/nexos/cef-codecs"
fi
export CEF_PATH="${CEF_PATH:-$HOME/.cache/nexos/cef}"
cargo build --release --locked -p nexos-browser
rel=target/release
out=target/package/nexos-browser
rm -rf "$out"
mkdir -p "$out"
# Chromium's SUID helper isn't shipped: the sandbox uses user namespaces,
# allowed for this program by its AppArmor profile.
for f in nexos-browser libcef.so libvk_swiftshader.so libvulkan.so.1 vk_swiftshader_icd.json \
         icudtl.dat v8_context_snapshot.bin resources.pak chrome_100_percent.pak chrome_200_percent.pak; do
  if [[ -e "$rel/$f" ]]; then cp -a "$rel/$f" "$out/"; fi
done
cp -a "$rel/locales" "$out/"
strip --strip-unneeded "$out/nexos-browser" "$out/libcef.so" "$out/libvk_swiftshader.so"
packaging/fetch-lists.sh "$out/filters"
cp packaging/linux/nexos-browser.png packaging/linux/nexos-browser.desktop packaging/linux/nexos-browser.apparmor "$out/"
cp packaging/linux/install.sh packaging/linux/uninstall.sh "$out/"
cp LICENSE "$out/LICENSE"
cp "$rel/CREDITS.html" "$out/CHROMIUM-CREDITS.html" 2>/dev/null || true
cp ui/fonts/OFL-SourceSerif4.txt ../desktop/graphics/fonts/OFL.txt "$out/" 2>/dev/null || true
du -sh "$out"
echo "staged in $out; install with: sudo packaging/linux/install.sh"
