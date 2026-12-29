import re,sys,math
from collections import defaultdict
def med(v): v=sorted(v); n=len(v); return (v[(n-1)//2]+v[n//2])/2
def load(path, what):
    d=defaultdict(list)
    for line in open(path):
        m=re.match(r"OWN (\S+) (\S+) (\S+) a_ns=(\S+) b_ns=(\S+)",line)
        if m and m[3]==what: d[m[1],m[2]].append(float(m[4]))
    return {k:min(v) for k,v in d.items()}
on=load(sys.argv[1],"control"); off=load(sys.argv[2],"control")
ops=list(dict.fromkeys(k[0] for k in on))
for op in ops:
    r=[on[k]/off[k] for k in on if k[0]==op and k in off]
    print(f"{op:18} n={len(r)} in-binary reference / feature-off build: geo={math.exp(sum(map(math.log,r))/len(r)):.3f} range={min(r):.3f}-{max(r):.3f}")
