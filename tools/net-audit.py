#!/usr/bin/env python3
"""What NexOS Browser contacts on its own.

Runs the browser on a fresh profile with Chromium's network log, idle on the
start page (or on a page given as the first argument) for a while, and lists
every host it sent a request to and whether an answer came back. Fails if
any Google service host was answered.

  tools/net-audit.py [url] [seconds]
"""
import json, os, subprocess, sys, tempfile, collections

here = os.path.dirname(os.path.abspath(__file__))
exe = os.path.join(here, "..", "target", "debug", "nexos-browser")
url = sys.argv[1] if len(sys.argv) > 1 else None
secs = int(sys.argv[2]) if len(sys.argv) > 2 else 30
prof = tempfile.mkdtemp(prefix="nexb-audit-")
log = os.path.join(prof, "net.json")
# Skip the welcome tour: it doesn't change what's contacted.
os.makedirs(os.path.join(prof, "NexOS"))
open(os.path.join(prof, "NexOS", "settings.tsv"), "w").write("welcome.done\t1\n")
env = dict(os.environ, NEXB_PROFILE=prof, NEXB_SNAPSHOT=os.path.join(prof, "s.ppm"),
           NEXB_SNAPSHOT_WAIT_MS=str(secs * 1000))
args = [exe, f"--log-net-log={log}"] + ([url] if url else [])
subprocess.run(args, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=secs + 90)
d = json.load(open(log))
types = {v: k for k, v in d["constants"]["logEventTypes"].items()}
by = collections.defaultdict(list)
for e in d["events"]:
    by[e["source"]["id"]].append(e)
hosts = collections.OrderedDict()
for evs in by.values():
    u = next((x["params"]["url"] for x in evs if "url" in x.get("params", {})), None)
    if not u or "://" not in u:
        continue
    h = u.split("/")[2].split(":")[0]
    answered = any(types.get(x["type"]) == "HTTP_TRANSACTION_READ_RESPONSE_HEADERS" for x in evs)
    a, n = hosts.get(h, (False, 0))
    hosts[h] = (a or answered, n + 1)
google = ("google.com", "googleapis.com", "gvt1.com", "googleusercontent.com", "gstatic.com", "doubleclick.net")
bad = []
for h, (answered, n) in hosts.items():
    mark = "answered" if answered else "never answered (blocked or failed)"
    print(f"  {h}: {n} request(s), {mark}")
    if answered and h.endswith(google) and not (url and h in url):
        bad.append(h)
if bad:
    print("FAIL: Google services answered:", ", ".join(bad))
    sys.exit(1)
print(f"PASS: no Google service reached ({'idle on the start page' if not url else url}, {secs} s)")
