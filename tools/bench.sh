#!/usr/bin/env bash
# Page load times with AdShield on and off (release build, a fresh
# profile each run, the same sites). Usage: tools/bench.sh [runs]
set -u
cd "$(dirname "$0")/.."
runs=${1:-2}
sites=(https://www.bbc.com/news https://www.cnn.com https://en.wikipedia.org/wiki/Web_browser https://www.theguardian.com/international https://www.reddit.com)
cargo build --locked -q --release -p nexos-browser
for mode in on off; do
  total=0; n=0
  for s in "${sites[@]}"; do
    for _ in $(seq "$runs"); do
      p=$(mktemp -d); mkdir -p "$p/NexOS"
      printf 'welcome.done\t1\n' > "$p/NexOS/settings.tsv"
      [ "$mode" = off ] && printf 'privacy.ads\t0\n' >> "$p/NexOS/settings.tsv"
      # The lists from the package, so blocking is ready at once.
      [ "$mode" = on ] && mkdir -p "$p/NexOS/filters" && cp target/package/nexos-browser/filters/{easylist,easyprivacy,ublock-*}.txt "$p/NexOS/filters/" 2>/dev/null
      ms=$(NEXB_BENCH=1 NEXB_PROFILE="$p" NEXB_SNAPSHOT=/dev/null NEXB_SNAPSHOT_WAIT_MS=500 timeout 60 \
        ./target/release/nexos-browser "$s" 2>&1 | grep -oE 'bench [0-9]+ ms' | tail -1 | grep -oE '[0-9]+')
      rm -rf "$p"
      if [ -n "$ms" ]; then total=$((total + ms)); n=$((n + 1)); echo "AdShield $mode  $ms ms  $s"; fi
    done
  done
  [ "$n" -gt 0 ] && echo "AdShield $mode: average $((total / n)) ms over $n loads"
done
