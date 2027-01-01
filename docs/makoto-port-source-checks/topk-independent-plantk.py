#!/usr/bin/env python3
"""Runs the kernel driver on every defect of plant.py that is in the generated C.
usage: plantk.py WORK_DIR"""
import re, subprocess, sys
from pathlib import Path
W = Path(sys.argv[1]); text = (W / "plant.py").read_text().replace("\nmain()\n", "\n"); sys.argv = ["x", str(W / "frozen"), str(W / "pt"), "3"]
g = {}; exec(text, g); old = (W / "frozen" / g["C"]).read_text(); caught = n = 0
for name, (path, scope, a, b) in g["DEFECTS"]:
    if path != g["C"]: continue
    start = [m for m in re.finditer(scope, old, re.M)][0].start(); end = old.index("\n}\n", start)
    (W / "k/bad.c").write_text(old[:start] + old[start:end].replace(a, b) + old[end:])
    subprocess.run(["clang", "-std=c11", "-O1", "-w", "-fsanitize=address", str(W / "k/bad.c"), str(W / "k/kdriver.c"), "-o", str(W / "k/bad")], check=True)
    try: d = subprocess.run([str(W / "k/bad"), "7", "20000"], capture_output=True, text=True, timeout=60); r = d.returncode; m = (d.stdout + d.stderr).strip().splitlines()[0][:110] if r else ""
    except subprocess.TimeoutExpired: r, m = 1, "no end"
    n += 1; caught += r != 0; print("CAUGHT" if r else "missed", "|", name, "|", m, flush=True)
print(caught, "of", n)
