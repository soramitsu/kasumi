#!/usr/bin/env python3
"""fam.py REGEX: P-core processes only (time within 1.6x of the fastest process), ship and est medians."""
import re,sys
from statistics import median
from ana import ship,est
rx=re.compile(sys.argv[1])
def split(rows):
    b=min(m for m,_,_ in rows); return [x for x in rows if x[0]<1.6*b],[x for x in rows if x[0]>=1.6*b]
for k in ship:
    if not rx.search(k): continue
    o=[]
    for d in (ship,est):
        p,e=split(d[k]); f=lambda v: f'{median(x[0] for x in v):10.1f}/{median(x[1] for x in v):10.1f} {median(x[2] for x in v):.3f} n{len(v)}' if v else f'{"-":>30s}'
        o.append(f(p)+' | '+(f'{median(x[2] for x in e):.3f} n{len(e)}' if e else '   -    '))
    print(f'{k:36s} ship {o[0]}   est {o[1]}')
