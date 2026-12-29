#!/usr/bin/env python3
"""The rerun of the implementer's harness: medians over seven processes, by group, with controls and core pairs."""
import re, sys, math, statistics as st, collections
geo = lambda v: math.exp(sum(map(math.log, v)) / len(v))
for path in sys.argv[1:]:
    t = collections.defaultdict(list); load = re.findall(r"averages: ([\d.]+)", open(path).read())
    for m in re.finditer(r"KERNEL predicate_(\S+) .*? cpu_ratio=([\d.]+) .*?control_ratio=([\d.]+) performance_pairs=(\d+) efficiency_pairs=(\d+) mixed_pairs=(\d+)", open(path).read()):
        t[m[1]].append((float(m[2]), float(m[3]), *map(int, m.groups()[3:])))
    med = {k: st.median(x[0] for x in v) for k, v in t.items()}
    print(path.split("/")[-1], {len(v) for v in t.values()}, "processes, load", load[0], "to", load[-1], "min", min(map(float, load)), "max", max(map(float, load)))
    for title, g in [("One document", "row_.*"), ("Scan of 10,000", "scan_.*_10000"), ("Scan of 1, 4, 32", r"scan_.*_(1|4|32)"), ("Complete query", "query_.*"), ("All", ".*")]:
        v = {k: x for k, x in med.items() if re.fullmatch(g, k)}
        print(f"  {title}: {len(v)} cases {geo(v.values()):.3f} ({min(v.values()):.3f}-{max(v.values()):.3f})")
    print("  below one:", ", ".join(f"{k} {x:.3f}" for k, x in med.items() if x < 1))
    c = [st.median(x[1] for x in v) for v in t.values()]; every = [x[1] for v in t.values() for x in v]
    pairs = [sum(x[i] for v in t.values() for x in v) for i in (2, 3, 4)]
    print(f"  control medians {min(c):.3f}-{max(c):.3f}, single {min(every):.3f}-{max(every):.3f}; pairs P/E/both {[round(100 * p / sum(pairs)) for p in pairs]}%")
