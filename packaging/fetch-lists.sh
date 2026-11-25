#!/usr/bin/env bash
# Downloads the lists NexOS Browser ships (so protection works from the
# first page; the browser refreshes them itself) into the folder given.
set -euo pipefail
out="$1"
mkdir -p "$out"
get() { curl -fsSL --retry 3 --max-time 300 -o "$out/$1" "$2"; }
get easylist.txt https://easylist.to/easylist/easylist.txt
get easyprivacy.txt https://easylist.to/easylist/easyprivacy.txt
for l in filters privacy badware; do
  get "ublock-$l.txt" "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/$l.txt"
done
get malware-hosts.txt https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-hosts.txt
get phishing-domains.txt https://raw.githubusercontent.com/Phishing-Database/Phishing.Database/master/phishing-domains-ACTIVE.txt
get adult-domains.txt https://blocklistproject.github.io/Lists/alt-version/porn-nl.txt
cat > "$out/README.txt" <<'TXT'
Lists NexOS Browser reads (data, distributed unchanged; the browser refreshes them):

easylist.txt, easyprivacy.txt: EasyList and EasyPrivacy (https://easylist.to), GPLv3 or CC BY-SA 3.0.
ublock-*.txt: uBlock Origin's lists (https://github.com/uBlockOrigin/uAssets), GPLv3.
malware-hosts.txt: URLhaus (abuse.ch) via the malware-filter project, CC0.
phishing-domains.txt: Phishing.Database (Mitchell Krog, Nissar Chababy), MIT.
adult-domains.txt: The Block List Project, public domain (Unlicense). Used only to offer a private tab.
TXT
