#!/usr/bin/env python3
"""Runs the differential driver (library build of both sides) on planted defects.
usage: plantdrv.py WORK_DIR PLANT_LOG   (all defects that the log calls MISSED)"""
import os, re, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
W = Path(sys.argv[1]); log = Path(sys.argv[2]).read_text()
text = (W / "plant.py").read_text().replace("\nmain()\n", "\n"); argv, sys.argv = sys.argv, ["x", str(W / "frozen"), str(W / "pt"), "3"]
g = {}; exec(text, g); sys.argv = argv
names = {n.split("|")[1].strip() for n in log.splitlines() if n.startswith("MISSED")} if "all" not in sys.argv else {n for n, _ in g["DEFECTS"]}
todo = [d for d in g["DEFECTS"] if d[0] in names]
N = 3
def setup(i):
    if not (W / f"pd{i}").exists():
        subprocess.run(["cp", "-c", "-R", str(W / "d"), str(W / f"pd{i}")], check=True)
        subprocess.run(["cp", "-c", "-R", str(W / "target-d"), str(W / f"target-pd{i}")], check=True)
def build(i):
    env = dict(os.environ, CARGO_TARGET_DIR=str(W / f"target-pd{i}"), CARGO_NET_OFFLINE="true")
    d = subprocess.run(["cargo", "build", "--release", "--offline", "-p", "driver"], cwd=W / f"pd{i}", env=env, capture_output=True, text=True)
    return d.returncode, d.stderr
def run(i, name=""):
    result = []
    for args in (["pages", "71", "300"], ["ranks", "72", "1500"], ["queries", "73", "300"], ["wide", "74", "0"]):
        # The runs near the limits take minutes: only for defects that change a limit.
        if args[0] == "wide" and not re.search(r"limit 2\^|2\^20 \+|65,537", name): continue
        try: d = subprocess.run([str(W / f"target-pd{i}/release/driver"), *args], capture_output=True, text=True, timeout=600)
        except subprocess.TimeoutExpired: return f"CAUGHT by {args[0]} (no end)"
        if d.returncode: return f"CAUGHT by {args[0]}: " + next((l for l in d.stderr.splitlines() if "assert" in l or "panicked" in l or "left" in l or "port" in l), d.stderr[-150:])[:150]
    return "not caught"
def work(i):
    setup(i)
    for name, (path, scope, a, b) in todo[i::N]:
        f = W / f"pd{i}/crates/ev-on" / path.removeprefix("crates/kasumi-query/"); old = f.read_text(); start = 0
        if scope: start = [m for m in re.finditer(scope, old, re.M)][0].start()
        at = old.find(a, start)
        if at < 0: print("NOT APPLICABLE |", name, flush=True); continue
        if scope: end = old.index("\n}\n", start); new = old[:start] + old[start:end].replace(a, b) + old[end:]
        else: new = old[:at] + b + old[at + len(a):]
        f.write_text(new)
        try:
            code, err = build(i); print((f"BUILD FAILED {err[-200:]}" if code else run(i, name)), "|", name, flush=True)
        finally: f.write_text(old)
    print("restored", build(i)[0], run(i), flush=True)
with ThreadPoolExecutor(N) as pool: list(pool.map(work, range(N)))
