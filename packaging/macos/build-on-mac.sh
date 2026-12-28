#!/bin/bash
# Makes the NexOS Browser disk image on this Mac, from this folder, and
# opens it. Checks for the tools it needs first:
#
#   bash packaging/macos/build-on-mac.sh
#
# Written for the bash 3.2 that macOS ships.
set -euo pipefail
cd "$(dirname "$0")/../.."
say() { printf '\n== %s\n' "$*"; }

[[ "$(uname -s)" == Darwin ]] || { echo "This is for a Mac."; exit 1; }

# Apple's command-line tools: the compiler, python3, codesign.
if ! xcode-select -p >/dev/null 2>&1; then
  say "Apple's command-line tools are needed. A window opens: choose Install."
  xcode-select --install || true
  echo "When it has finished, run this again."
  exit 1
fi

free_gb=$(df -g . | awk 'NR==2 {print $4}')
if (( free_gb < 15 )); then
  echo "Only ${free_gb} GB free; about 15 GB is needed."
  exit 1
fi

# Rust, from its makers (https://rustup.rs).
export PATH="$HOME/.cargo/bin:$PATH"
if ! command -v cargo >/dev/null; then
  read -r -p "Rust is needed. Install it from rustup.rs now? [y/N] " yes
  [[ "$yes" == [yY]* ]] || exit 1
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi

# CMake and Ninja: the ones here, or private copies in target/.
if ! command -v cmake >/dev/null || ! command -v ninja >/dev/null; then
  say "Getting CMake and Ninja (kept in this folder)"
  mkdir -p target
  python3 -m venv target/mac-tools
  target/mac-tools/bin/python3 -m pip install -q cmake ninja
  export PATH="$PWD/target/mac-tools/bin:$PATH"
fi

say "Building (the first time downloads Chromium and takes a while)"
packaging/macos/package.sh

dmg=$(ls -t target/package/NexOS-Browser-*.dmg | head -1)
say "Done: $PWD/$dmg"
open "$dmg"
