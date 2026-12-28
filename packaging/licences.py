#!/usr/bin/env python3
"""Puts the notices for everything in a download into a folder:
Chromium's credits (from the CEF distribution), the fonts' licences, and
the licences of the Rust libraries.

    python3 packaging/licences.py <folder>      (CEF_PATH set, as for the build)
"""
import json
import os
import pathlib
import shutil
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
out = pathlib.Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)

credits = sorted(pathlib.Path(os.environ["CEF_PATH"]).rglob("CREDITS.html"))
if not credits:
    sys.exit("Chromium's CREDITS.html isn't in CEF_PATH")
shutil.copyfile(credits[0], out / "Chromium-CREDITS.html")

for src, name in [
    ("shared/fonts/OFL.txt", "NotoSans-OFL.txt"),
    ("shared/fonts/Inter-LICENSE.txt", "Inter-OFL.txt"),
    ("ui/fonts/OFL-SourceSerif4.txt", "SourceSerif4-OFL.txt"),
]:
    shutil.copyfile(root / src, out / name)

host = next(
    line.split()[1]
    for line in subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
    if line.startswith("host:")
)
meta = json.loads(
    subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", host],
        cwd=root,
    )
)
ours = set(meta["workspace_members"])
used = {n["id"] for n in meta["resolve"]["nodes"]} - ours
parts = ["The Rust libraries in NexOS Browser, and their licences.\n"]
for p in sorted((p for p in meta["packages"] if p["id"] in used), key=lambda p: p["name"]):
    parts.append("=" * 72)
    parts.append(f"{p['name']} {p['version']}: {p.get('license') or 'see its licence below'}")
    if p.get("authors"):
        parts.append("By " + ", ".join(a.split(" <")[0] for a in p["authors"]))
    if p.get("repository"):
        parts.append(p["repository"])
    here = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(here.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
            parts.append(f"\n--- {f.name}\n" + f.read_text(encoding="utf-8", errors="replace").strip())
    parts.append("")
(out / "Rust-libraries.txt").write_text("\n".join(parts), encoding="utf-8")
print(f"licences: {len(used)} libraries, in {out}")
