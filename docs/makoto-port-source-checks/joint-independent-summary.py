import re,glob,math,statistics as st,sys
W='/private/tmp/claude-501/s/929253801893/scratchpad/m61check/'
d={}
files=sorted(glob.glob(W+'bench-[123].txt'))
for f in files:
    for l in open(f):
        m=re.search(r'KERNEL (\S+) .*? cpu_ratio=(\S+) .*?control_ratio=(\S+) performance_pairs=(\d+)',l)
        if m: d.setdefault(m[1],[]).append((float(m[2]),float(m[3]),int(m[4])))
g=lambda v: math.exp(sum(map(math.log,v))/len(v))
def group(n):
    if '_safe' in n or n.startswith('joint_safe'): 
        return 'safe '+('rows' if 'fold_rows' in n else 'classes' if 'fold_classes' in n else 'batch' if 'batch' in n else 'published')
    if 'fold_rows' in n: return '1 sum over rows'
    if 'fold_classes' in n: return '2 sum over classes'
    if 'update_batch' in n: return '3 change in a batch'
    if 'update_published' in n: return '4 change of a published table'
    if 'joint_write' in n: return '5 complete write'
    if 'joint_build' in n: return '6 new table'
    if 'cutoff_query' in n: return '7 complete query'
    return '? '+n
G={}
for n,v in d.items(): G.setdefault(group(n),[]).append((n,st.median(x[0] for x in v),st.median(x[1] for x in v),len(v),v))
for k in sorted(G):
    v=G[k]; below=[x for x in v if x[1]<1]
    per=[g([x[4][i][0] for x in v]) for i in range(min(x[3] for x in v))]
    print(f"{k} | cases {len(v)} | procs {min(x[3] for x in v)} | {g([x[1] for x in v]):.3f} | per process {' '.join('%.3f'%p for p in per)} | control {g([x[2] for x in v]):.3f} | ctrl range {min(x[2] for x in v):.3f}-{max(x[2] for x in v):.3f} | lowest {min(x[1] for x in v):.3f} | below 1: {len(below)}")
print()
for k in sorted(G):
    if k.startswith('safe'): continue
    for n,r,c,_,v in sorted(G[k],key=lambda x:x[1]):
        if r<1: print(k[0],n,f"{r:.3f}",'procs',' '.join('%.3f'%x[0] for x in v),f"control {c:.3f}")
