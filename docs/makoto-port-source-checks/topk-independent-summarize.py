#!/usr/bin/env python3
"""Median over the processes of each case's median paired ratio, by group.
usage: summarize.py PREFIX [--cases N]   (files PREFIX-<process>-<mode>.txt)"""
import glob, math, re, statistics, sys
prefix, show = sys.argv[1], int(sys.argv[3]) if len(sys.argv) > 3 else 12
cases = {}
for path in sorted(glob.glob(prefix + "-*.txt")):
    for line in open(path):
        if line.startswith("CASE "):
            words = line.split(); row = {k: float(v) for k, v in (w.split("=") for w in words[2:])}
            cases.setdefault(words[1], []).append(row)
def mid(name, key): return statistics.median([r[key] for r in cases[name] if r[key] == r[key]] or [float("nan")])  # NaN: no pair on P cores
def geo(xs):
    xs = [x for x in xs if x == x]
    return math.exp(sum(map(math.log, xs)) / len(xs))
def group(name):
    p = name.split("/"); n = int(p[1])
    size = "to 200" if n <= 200 else "201 to 1,000" if n <= 1000 else "above 1,000"
    return f"{p[0]:8} n {size}"
groups = {}
for name in cases: groups.setdefault(group(name), []).append(name)
runs = sorted({len(v) for v in cases.values()})
print(len(cases), "cases, processes per case", runs)
keys = ["ratio", "rust_control", "makoto_control", "l1", "l2", "l3", "hooked", "hook_rust", "hook_makoto"]
print(f"{'group':26} {'cases':>5} {'below 1':>7} {'range of ratio':>15}  " + " ".join(f"{k:>14}" for k in keys))
for g, names in [*sorted(groups.items()), ("all", list(cases))]:
    rs = [mid(n, "ratio") for n in names]
    print(f"{g:26} {len(names):5} {sum(r < 1 for r in rs):7} {min(rs):7.3f}-{max(rs):6.3f}  " + " ".join(f"{geo([mid(n, k) for n in names]):14.3f}" for k in keys))
controls = [mid(n, "rust_control") for n in cases]; print("Rust/Rust control by case: %.3f-%.3f" % (min(controls), max(controls)))
low = sorted(cases, key=lambda n: mid(n, "ratio"))[:show]
print("lowest cases:")
for n in low: print(f"  {n:34} {mid(n,'ratio'):.3f} (processes {min(r['ratio'] for r in cases[n]):.3f}-{max(r['ratio'] for r in cases[n]):.3f}) control {mid(n,'rust_control'):.3f} off {mid(n,'off_ns'):.0f} ns on {mid(n,'on_ns'):.0f} ns")
print("cases below 1.00:", sum(mid(n, "ratio") < 1 for n in cases), " below 0.98:", sum(mid(n, "ratio") < 0.98 for n in cases))
