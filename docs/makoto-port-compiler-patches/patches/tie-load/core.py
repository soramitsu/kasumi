#!/usr/bin/env python3
"""core.py TAG [REGEX]: CORE lines by core type. Median over processes with at least 8 pairs on that core type, with range and process/pair counts.
The left time is the variant's, the right the Rust reference's. The ratio is Rust / variant, so above 1 the variant is faster."""
import glob,re,sys
from statistics import median
rows={}
for p in sorted(glob.glob(f'/private/tmp/claude-501/s/929253801893/scratchpad/tieload/runs/{sys.argv[1]}-[0-9]*.log')):
    for l in open(p):
        m=re.search(r'CORE (.*?) core=(.) pairs=(\d+) cpu_makoto_ns=([\d.]+) cpu_rust_ns=([\d.]+) cpu_ratio=([\d.]+)',l)
        if m and int(m[3])>=8: rows.setdefault(m[1],{}).setdefault(m[2],[]).append((int(m[3]),*map(float,m.groups()[3:])))
f=re.compile(sys.argv[2] if len(sys.argv)>2 else '')
for k,v in rows.items():
    if not f.search(k): continue
    o=[]
    for c in 'PE':
        x=v.get(c)
        if x:
            r=[y[3] for y in x]
            o.append(f'{c}: {median(y[1] for y in x):9.3f}/{median(y[2] for y in x):9.3f} {median(r):.3f} ({min(r):.3f}-{max(r):.3f}) n{len(x)}/{sum(y[0] for y in x)}')
        else: o.append(f'{c}: -')
    print(f'{k:36s} '+' | '.join(o))
