#!/usr/bin/env bash
# Builds Chromium (CEF) with the H.264 and AAC formats turned on, for Linux
# or macOS (this computer's system and architecture), at exactly the version
# NexOS Browser uses, and installs it where cargo can use it:
#
#   packaging/cef-build/build-cef.sh            # takes many hours
#   export CEF_PATH=$HOME/.cache/nexos/cef-codecs
#   ./ci.sh && packaging/linux/package.sh       # or macos/package.sh
#
# Needs about 32 GB of memory (16 works, slower), 200 GB free disk and a
# good connection (the Chromium source is ~30 GB). It can be stopped and
# run again; it carries on where it was.
#
# Linux, once before the first build (asks for your password):
#   packaging/cef-build/build-cef.sh deps
# macOS: Xcode (the full app, not only the command-line tools).
#
# H.264 and AAC are patented formats: see README.md here before shipping.
set -euo pipefail

# The CEF version cef-rs =156.3.0 expects (see target/*/archive.json).
CEF_BRANCH=8078
CEF_COMMIT=cf671c0  # its Chromium: 156.0.8078.80

WORK="${CEF_WORK:-$HOME/cef-build}"
OUT="${CEF_OUT:-$HOME/.cache/nexos/cef-codecs}"
mkdir -p "$WORK"

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=mac ;;
  *) echo "Linux or macOS only; on Windows use build-cef.ps1" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64) arch=--x64-build ;;
  arm64 | aarch64) arch=--arm64-build ;;
  *) echo "unsupported processor $(uname -m)" >&2; exit 1 ;;
esac

if [[ "${1:-}" == deps ]]; then
  [[ $os == linux ]] || { echo "deps is for Linux only"; exit 1; }
  # Chromium's own list of build tools for Ubuntu/Debian. It's fetched with
  # the source, so this needs a first (partial) run; failing that, the basics.
  deps="$WORK/code/chromium/src/build/install-build-deps.sh"
  if [[ -x "$deps" ]]; then
    sudo "$deps" --no-arm --no-chromeos-fonts --no-nacl
  else
    sudo apt-get install -y git curl python3 python3-setuptools lsb-release \
      file bzip2 xz-utils pkg-config gperf bison ninja-build
  fi
  exit 0
fi

free_gb=$(df -Pk "$WORK" | awk 'NR==2 {print int($4 / 1048576)}')
if (( free_gb < 150 )); then
  echo "Only ${free_gb} GB free in $WORK; Chromium needs about 200 GB." >&2
  echo "Set CEF_WORK to a bigger disk, or free space, and run again." >&2
  exit 1
fi

# Google's build tools and CEF's build script, at our branch.
if [[ ! -d "$WORK/depot_tools" ]]; then
  git clone --depth 1 https://chromium.googlesource.com/chromium/tools/depot_tools.git \
    "$WORK/depot_tools"
fi
curl -fsSL -o "$WORK/automate-git.py" \
  "https://raw.githubusercontent.com/chromiumembedded/cef/$CEF_BRANCH/tools/automate/automate-git.py"

# What's different from the public build: the patented formats on
# (proprietary_codecs, ffmpeg_branding=Chrome). The rest is a normal release
# build; no profile-guided optimisation (that needs Google's profiles).
export GN_DEFINES="is_official_build=true proprietary_codecs=true ffmpeg_branding=Chrome chrome_pgo_phase=0 symbol_level=0 enable_widevine=true"
export CEF_ARCHIVE_FORMAT=tar.bz2
export PATH="$WORK/depot_tools:$PATH"
if [[ $os == linux ]]; then
  # Build against Chromium's own copy of the Linux libraries (as the
  # official CEF builds do): no GTK etc. needed here, and the result runs
  # on older Linux systems too. CEF turns it off for local builds.
  export GN_DEFINES="$GN_DEFINES use_sysroot=true"
fi
if [[ $os == mac ]]; then
  export GN_DEFINES="$GN_DEFINES is_component_build=false"
fi

python3 "$WORK/automate-git.py" \
  --download-dir="$WORK/code" \
  --depot-tools-dir="$WORK/depot_tools" \
  --branch="$CEF_BRANCH" \
  --checkout="$CEF_COMMIT" \
  --no-chromium-history \
  --no-distrib-symbols \
  --minimal-distrib-only \
  --no-debug-build \
  --build-target=cefsimple \
  --no-distrib-docs \
  --force-config \
  --force-build \
  "$arch"

archive=$(ls -t "$WORK"/code/chromium/src/cef/binary_distrib/cef_binary_*_minimal.tar.bz2 | head -1)
echo "Built $archive"

# Lay it out the way cef-rs expects (as download-cef does with the public
# build): Release (+ Resources) at the top, with the headers and wrapper.
tmp="$OUT.new"
rm -rf "$tmp"
mkdir -p "$tmp"
tar -xjf "$archive" -C "$tmp"
src="$tmp/$(basename "$archive" .tar.bz2)"
dest="$tmp/cef"
mv "$src/Release" "$dest"
if [[ $os == linux ]]; then
  mv "$src/Resources/"* "$dest/"
fi
for f in CMakeLists.txt cmake include libcef_dll CREDITS.html; do
  mv "$src/$f" "$dest/"
done
sha1=$( (sha1sum "$archive" 2>/dev/null || shasum -a 1 "$archive") | cut -d' ' -f1)
printf '{\n  "type": "minimal",\n  "name": "%s",\n  "sha1": "%s"\n}' \
  "$(basename "$archive")" "$sha1" > "$dest/archive.json"
rm -rf "$OUT"
mv "$dest" "$OUT"
rm -rf "$tmp"
echo "Installed in $OUT"
echo "Now: export CEF_PATH=$OUT, then build NexOS Browser as usual."
