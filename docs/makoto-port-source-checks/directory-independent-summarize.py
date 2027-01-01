#!/usr/bin/env python3
"""Median over the seven processes of the raw files. usage: summarize.py own|repo PROFILE [RAW_DIR]"""
import re, sys, statistics as st
from pathlib import Path
kind, profile = sys.argv[1:3]
raw = Path(sys.argv[3]) if len(sys.argv) > 3 else Path(__file__).parent / "raw"
def loads(files):
    v = [float(x) for f in files for x in re.findall(r"load averages: ([\d.]+)", f.read_text())]
    return f"{min(v):.0f}-{max(v):.0f}"
for group in ("operations", "reads"):
    files = sorted(raw.glob(f"{kind}-{profile}-{group}-*.txt"))
    if not files: continue
    print(f"## {kind} {profile} {group}: {len(files)} processes, load {loads(files)}, exits {[re.findall(r'^exit (\d+)', f.read_text(), re.M) for f in files].count(['0'])} zero")
    cases = {}
    for f in files:
        for line in f.read_text().splitlines():
            m = re.match(r"(CASE|KERNEL|CORE) (\S+) (.*)", line)
            if not m: continue
            d = dict(x.split("=") for x in m[3].split())
            if m[1] == "KERNEL": continue
            if m[1] == "CORE" and d["core"] != "P": continue
            cases.setdefault(m[2], []).append(d)
    med = lambda rows, k: st.median(float(r[k]) for r in rows if r[k] != "NaN")
    for name, rows in cases.items():
        if kind == "own":
            r = [float(x["ratio"]) for x in rows]
            print(f"{name:32} rust {med(rows,'rust_ns'):9.1f} makoto {med(rows,'makoto_ns'):9.1f} ratio {st.median(r):.3f} [{min(r):.3f}-{max(r):.3f}] R/R {med(rows,'rust_control'):.3f} M/M {med(rows,'makoto_control'):.3f} l1/M {med(rows,'l1_ratio'):.3f} l2/M {med(rows,'l2_ratio'):.3f} fast {sum(int(x['fast']) for x in rows)}/{sum(int(x['rounds']) for x in rows)}")
        else:
            r = [float(x["cpu_ratio"]) for x in rows]
            print(f"{name:32} rust {med(rows,'cpu_rust_ns'):9.1f} makoto {med(rows,'cpu_makoto_ns'):9.1f} ratio {st.median(r):.3f} [{min(r):.3f}-{max(r):.3f}] R/R {med(rows,'control_ratio'):.3f} pairs {sum(int(x['pairs']) for x in rows)}/{30*len(files)}")
