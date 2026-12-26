#!/usr/bin/env python3
"""grid.py TAG CORE: one row per case, one column per variant, median ratio over processes (at least 8 pairs on that core type)."""
import glob,re,sys
from statistics import median
t={}; V=[]
for p in sorted(glob.glob(f'/private/tmp/claude-501/s/929253801893/scratchpad/tieload/runs/{sys.argv[1]}-[0-9]*.log')):
    for l in open(p):
        m=re.search(r'CORE (\S+) (\w+)/rust core=(.) pairs=(\d+) .*cpu_ratio=([\d.]+)',l)
        if m and m[3]==sys.argv[2] and int(m[4])>=8:
            t.setdefault(m[1],{}).setdefault(m[2],[]).append(float(m[5])); V.append(m[2]) if m[2] not in V else 0
print(f'{"case":18s}'+''.join(f'{v:>22s}' for v in V))
for k,r in t.items(): print(f'{k:18s}'+''.join(f'{median(r[v]):8.3f} ({min(r[v]):.2f}-{max(r[v]):.2f})' if v in r else f'{"-":>22s}' for v in V))
