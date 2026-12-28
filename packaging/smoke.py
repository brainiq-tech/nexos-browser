#!/usr/bin/env python3
"""Opens an installed NexOS Browser on a test page and checks that the page
was really drawn (Chromium, its sandbox and helpers, and the window all
work).

    python3 packaging/smoke.py <program>
"""
import os
import pathlib
import subprocess
import sys
import tempfile

GREEN = bytes((18, 171, 52))

with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
    d = pathlib.Path(d).resolve()
    page = d / "page.html"
    page.write_text(
        "<!doctype html><title>Smoke test</title><body style='margin:0;background:#fff'>"
        "<script>document.body.style.background='rgb(18,171,52)'</script>"
    )
    settings = d / "profile" / "NexOS" / "settings.tsv"
    settings.parent.mkdir(parents=True)
    settings.write_text("welcome.done\t1\n")
    shot = d / "shot.ppm"
    env = dict(
        os.environ,
        NEXB_PROFILE=str(d / "profile"),
        NEXB_SNAPSHOT=str(shot),
        NEXB_SNAPSHOT_WAIT_MS="5000",
    )
    log = d / "log.txt"
    with log.open("wb") as f:
        p = subprocess.Popen([sys.argv[1], page.as_uri()], env=env, stdout=f, stderr=f)
        try:
            code = p.wait(timeout=90)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            code = "none: still running after 90 seconds"
    print(log.read_text(errors="replace")[-3000:])
    print("exit code:", code)
    if not shot.exists():
        sys.exit("smoke test FAILED: no picture of the window")
    data = shot.read_bytes()
    magic, size, _, px = data.split(b"\n", 3)
    w, h = map(int, size.split())
    green = sum(px[i : i + 3] == GREEN for i in range(0, len(px) - 2, 3))
    share = green / (w * h)
    print(f"window {w}x{h}, the page fills {share:.0%} of it")
    if share < 0.5:
        sys.exit("smoke test FAILED: the page wasn't drawn")
    print("smoke test passed")
