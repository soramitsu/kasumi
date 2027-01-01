"""table.py DIR: markdown table of the CORE rows, medians over processes (rows with at least 5 pairs)"""
import re,sys,glob
from statistics import median as med
rows={}
for p in sorted(glob.glob(sys.argv[1]+'/bench*.log')):
    for l in open(p):
        if 'CORE ' in l:
            m=re.match(r'CORE (\S+) (.*)',l[l.index('CORE '):]); d=dict(x.split('=') for x in m[2].split()); c=d.pop('core'); rows.setdefault((c,m[1]),[]).append({k:float(v) for k,v in d.items()})
def cell(c,n):
    x=[y for y in rows.get((c,n),[]) if y['pairs']>=5]
    if not x: return '-'
    k=[y['control_ratio'] for y in x if y['control_ratio']==y['control_ratio']]
    r=[y['cpu_ratio'] for y in x]
    return f"{med(r):.3f} ({min(r):.3f}-{max(r):.3f}; {len(x)}p {int(sum(y['pairs'] for y in x))}; c {med(k):.3f})" if k else f"{med(r):.3f} ({min(r):.3f}-{max(r):.3f}; {len(x)}p {int(sum(y['pairs'] for y in x))}; c -)"
for c in 'PE':
    print(f"\n{c} cores\n\n| Workload | Shape | Rust / shipped | Rust / patched | shipped / patched |\n|---|---|---|---|---|")
    for w in ['many','one','standing']:
        for s in ['short8','overlap9','overlap15','pair16','mixed15','fixed7']:
            v=[cell(c,f'{w}_{s}_{l}') for l in ('shipped_over','patched_over','patched_vs_shipped')]
            if v!=['-']*3: print(f"| {w} | {s} | "+' | '.join(v)+' |')
