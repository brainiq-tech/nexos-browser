#!/usr/bin/env bash
# NexOS Browser checks: formatting, lints, unit tests, and (with a display
# and network) a smoke run that loads a page and saves the window.
set -euo pipefail
cd "$(dirname "$0")"
# Our own Chromium build (with H.264 and AAC, packaging/cef-build) when
# it's here; otherwise the public one, which can't play those formats.
if [[ -z "${CEF_PATH:-}" && -f "$HOME/.cache/nexos/cef-codecs/archive.json" ]]; then
  export CEF_PATH="$HOME/.cache/nexos/cef-codecs"
fi
export CEF_PATH="${CEF_PATH:-$HOME/.cache/nexos/cef}"
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -q
if [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" && -z "${NEXB_SKIP_SMOKE:-}" ]]; then
  cargo build --locked -q -p nexos-browser
  shot="target/smoke.ppm"
  rm -f "$shot"
  # Its own profile: never the one of a NexOS Browser you have open.
  prof=$(mktemp -d)
  out=$(NEXB_PROFILE="$prof" NEXB_SNAPSHOT="$shot" timeout 90 ./target/debug/nexos-browser https://example.com 2>/dev/null)
  rm -rf "$prof"
  echo "$out"
  grep -q 'tab "Example Domain" at https://example.com/' <<<"$out"
  test -s "$shot"
  echo "browser smoke: example.com loaded and drawn"
  # Private tabs leave nothing behind: not in history, not in another
  # tab's address-bar suggestions.
  prof=$(mktemp -d)
  mkdir -p "$prof/NexOS"
  printf 'welcome.done\t1\n' > "$prof/NexOS/settings.tsv"
  out=$(NEXB_PROFILE="$prof" NEXB_SNAPSHOT=/dev/null NEXB_SNAPSHOT_WAIT_MS=5000 \
    NEXB_TEST_TABS="privtab:nexos://home,typeaddr:example.org,wait:3000,close:1,focusaddr" \
    timeout 90 ./target/debug/nexos-browser https://example.com 2>&1)
  grep -q 'suggestions shown \[\]' <<<"$out" || { echo "FAIL: a private tab's typing showed in a normal tab"; exit 1; }
  if grep -q 'example.org' "$prof/NexOS/history.tsv" 2>/dev/null; then
    echo "FAIL: a private tab's page is in the history"; exit 1
  fi
  rm -rf "$prof"
  echo "browser smoke: private tabs leave no history or suggestions"
  # Selecting part of the address with the mouse (a drag over its start).
  prof=$(mktemp -d)
  mkdir -p "$prof/NexOS"
  printf 'welcome.done\t1\n' > "$prof/NexOS/settings.tsv"
  out=$(NEXB_PROFILE="$prof" NEXB_SNAPSHOT=/dev/null NEXB_SNAPSHOT_WAIT_MS=4000 \
    NEXB_TEST_TABS="wait:2500,addrdrag:3:60" \
    timeout 90 ./target/debug/nexos-browser https://example.com/some/path 2>&1)
  rm -rf "$prof"
  grep -q 'address "https://example.com/some/path" selected Some("http' <<<"$out" \
    || { echo "FAIL: dragging in the address bar didn't select part of it"; grep 'address "' <<<"$out"; exit 1; }
  echo "browser smoke: part of the address can be selected with the mouse"
  # The video and sound formats: YouTube's always; H.264 and AAC with our
  # own Chromium build.
  prof=$(mktemp -d)
  out=$(NEXB_PROFILE="$prof" NEXB_SNAPSHOT=/dev/null NEXB_SNAPSHOT_WAIT_MS=2000 \
    timeout 90 ./target/debug/nexos-browser "file://$PWD/tools/codecs.html" 2>/dev/null)
  rm -rf "$prof"
  grep -q 'codecs vp9=Y av1=Y .*opus=Y' <<<"$out" || { echo "FAIL: VP9/AV1/Opus don't play: $out"; exit 1; }
  if [[ "$CEF_PATH" == *cef-codecs* ]]; then
    grep -q 'h264=Y opus=Y aac=Y' <<<"$out" || { echo "FAIL: our Chromium build lacks H.264/AAC: $out"; exit 1; }
    echo "browser smoke: H.264, AAC, VP9, AV1 and Opus play"
  else
    echo "browser smoke: VP9, AV1 and Opus play (public Chromium: no H.264/AAC)"
  fi
  # Nothing reaches Google's services on its own.
  python3 tools/net-audit.py "" 20
fi
echo "browser ci: ALL CHECKS PASSED"
