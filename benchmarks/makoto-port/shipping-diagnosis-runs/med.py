#!/usr/bin/env python3
"""med.py TAG [FILTER]: median over processes of the per-process medians."""
import glob,re,sys
from statistics import median
rows={}
for p in sorted(glob.glob(f'/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag/runs/{sys.argv[1]}-[0-9]*.log')):
    for l in open(p):
        m=re.search(r'KERNEL (.*?) pairs=(\d+).*?cpu_makoto_ns=([\d.]+) cpu_rust_ns=([\d.]+) cpu_ratio=([\d.]+)',l)
        if m: rows.setdefault(m[1],[]).append(tuple(map(float,m.groups()[2:])))
f=sys.argv[2] if len(sys.argv)>2 else ''
for k,v in rows.items():
    if f in k:
        r=[x[2] for x in v]
        print(f'{k:50s} n={len(v)} makoto={median(x[0] for x in v):8.3f} rust={median(x[1] for x in v):8.3f} ratio={median(r):.3f} ({min(r):.3f}-{max(r):.3f})')
