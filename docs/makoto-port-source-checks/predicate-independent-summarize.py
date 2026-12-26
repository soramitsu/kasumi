#!/usr/bin/env python3
"""Median over processes, range and geometric mean of predicate-independent-bench-*.txt."""
import sys, math, collections, statistics as st
def main(path, full):
    rows = collections.defaultdict(list)
    n = 0
    for line in open(path):
        n += line.startswith("# process")
        if line.startswith("RESULT") and len(line.split()) == 7 and line.endswith("\n"):
            _, kind, group, name, ratio, a, b = line.split()
            rows[kind, group, name].append((float(ratio), float(a), float(b)))
    kinds = collections.defaultdict(dict)
    for (kind, group, name), v in rows.items():
        kinds[kind][group, name] = (st.median(x[0] for x in v), min(x[0] for x in v), max(x[0] for x in v), st.median(x[1] for x in v), st.median(x[2] for x in v), len(v))
    geo = lambda v: math.exp(sum(map(math.log, v)) / len(v))
    print(path, n, "processes")
    for kind, cases in kinds.items():
        v = [c[0] for c in cases.values()]
        groups = collections.defaultdict(list)
        for (group, _), c in cases.items(): groups[group].append(c[0])
        print(f"{kind}: {len(v)} cases, geomean {geo(v):.3f}, range {min(v):.3f}-{max(v):.3f}, below one {sum(x < 1 for x in v)}, runs {min(c[1] for c in cases.values()):.3f}-{max(c[2] for c in cases.values()):.3f}")
        print("   " + "; ".join(f"{g} {geo(x):.3f} ({min(x):.3f}-{max(x):.3f})" for g, x in groups.items()))
        if full and ("port" in kind or "remaining" in kind):
            for (group, name), c in cases.items(): print(f"   {group}/{name}: {c[0]:.3f} [{c[1]:.3f}-{c[2]:.3f}] {c[3]:.1f} / {c[4]:.1f} ns, n={c[5]}")
main(sys.argv[1], len(sys.argv) > 2)
