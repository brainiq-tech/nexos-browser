#!/usr/bin/env bash
# On GitHub: runs a command, and if it fails puts the end of its output in
# the run's summary (as an annotation), where it can be read without
# signing in.
set -uo pipefail
log="$(mktemp)"
"$@" 2>&1 | tee "$log"
code=${PIPESTATUS[0]}
if [[ $code -ne 0 ]]; then
  text=$(grep -vE '^ *(Compiling|Downloaded|Downloading) ' "$log" | tail -n 45 | cut -c1-400 | tr -d '\r' | sed -e 's/%/%25/g' | awk '{printf "%s%%0A", $0}')
  echo "::error title=$(basename "$1") failed ($code)::$text"
fi
exit "$code"
