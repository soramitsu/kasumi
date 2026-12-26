#!/usr/bin/env python3
"""Summaries of blocks-independent raw files. summarize.py own FILE | repo FILE"""
import re, sys, math
from collections import defaultdict
def med(v): v = sorted(v); n = len(v); return (v[(n - 1) // 2] + v[n // 2]) / 2
def geo(v): return math.exp(sum(map(math.log, v)) / len(v))
kind, path = sys.argv[1:3]
rows = defaultdict(list); extra = defaultdict(list)
for line in open(path):
    if kind == "own" and (m := re.match(r"OWN (\S+) (\S+) (\S+) a_ns=(\S+) b_ns=(\S+) ratio=(\S+) p_pairs=(\d+) p_ratio=(\S+)", line)):
        rows[m[3], m[1], m[2]].append(float(m[6])); extra[m[3], m[1], m[2]].append((float(m[4]), float(m[5]), float(m[8])))
    if kind == "repo" and (m := re.match(r"KERNEL (\S+?)/(\S+) .*?cpu_makoto_ns=(\S+) cpu_rust_ns=(\S+) cpu_ratio=(\S+) .*?control_ratio=(\S+)", line)):
        rows["rust/makoto", m[1], m[2]].append(float(m[5])); extra["rust/makoto", m[1], m[2]].append((float(m[3]), float(m[4]), 0)); rows["control", m[1], m[2]].append(float(m[6]))
whats = list(dict.fromkeys(k[0] for k in rows)); ops = list(dict.fromkeys(k[1] for k in rows))
for what in whats:
    print(f"== {what} ({max(len(v) for v in rows.values())} processes; median over processes of the median paired ratio)")
    every = []
    for op in ops:
        c = {k[2]: med(v) for k, v in rows.items() if k[:2] == (what, op)}
        if not c: continue
        every += c.values(); low = [f"{s} {r:.3f}" for s, r in sorted(c.items(), key=lambda x: x[1]) if r < 1]
        print(f"{op:18} n={len(c):2} geo={geo(c.values()):.3f} range={min(c.values()):.3f}-{max(c.values()):.3f}" + (f"  below 1.00: {', '.join(low)}" if low and what != "control" else ""))
    print(f"{'all':18} n={len(every)} geo={geo(every):.3f} below={sum(r < 1 for r in every)}")
