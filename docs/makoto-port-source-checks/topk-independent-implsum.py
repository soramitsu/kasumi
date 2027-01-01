#!/usr/bin/env python3
"""The implementer's KERNEL lines: median over processes of each case's cpu_ratio, by group.
usage: implsum.py NAME... (files raw/impl-NAME-<process>.txt), or a file of the implementer with RUN sections"""
import math, re, statistics, sys
from pathlib import Path
W = Path(__file__).resolve().parent
GROUPS = ["topk_page_high_", "topk_page_low_", "topk_order_", "topk_groups_", "topk_query_", "topk_"]
geo = lambda v: math.exp(sum(map(math.log, v)) / len(v))
def load(name):
    p = Path(name)
    sections = re.split(r"^RUN \d$", p.read_text(), flags=re.M)[1:] if p.is_file() else [f.read_text() for f in sorted(W.glob(f"raw/impl-{name}-[0-9].txt"))]
    cases = {}
    for s in sections:
        for case, data in re.findall(r"KERNEL (\S+) (.*)", s):
            cases.setdefault(case, []).append({k: float(v) for k, v in (e.split("=") for e in data.split())})
    return cases, len(sections)
for name in sys.argv[1:]:
    cases, n = load(name); mid = {c: statistics.median(r["cpu_ratio"] for r in v) for c, v in cases.items()}
    con = {c: statistics.median(r["control_ratio"] for r in v) for c, v in cases.items()}
    print(f"{name}: {n} processes, {len(cases)} cases, runs per case {sorted({len(v) for v in cases.values()})}, controls {min(con.values()):.3f}-{max(con.values()):.3f}")
    for g in GROUPS:
        v = [r for c, r in mid.items() if c.startswith(g)]
        print(f"  {g:16} {len(v):4} cases  geometric mean {geo(v):.3f}  range {min(v):.3f}-{max(v):.3f}  below 1: {sum(x < 1 for x in v)}")
    for c in sorted(mid, key=mid.get)[:8]: print(f"    {mid[c]:.3f} {c} control {con[c]:.3f}")
