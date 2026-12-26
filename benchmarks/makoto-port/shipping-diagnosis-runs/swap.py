# swap.py REGEX: ratio (second closure / first closure) for the four selector patches, fast-core runs only
import re,sys,glob
from statistics import median
S='/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag/runs/'
D={}
for n in ('same','makoto','rust','swap'):
    for f in glob.glob(S+f'range-{n}-*.log'):
        for m in re.finditer(r'KERNEL (\S+) .*?cpu_makoto_ns=([\d.]+) cpu_rust_ns=([\d.]+) cpu_ratio=([\d.]+)',open(f).read()):
            D.setdefault(m[1],{}).setdefault(n,[]).append(tuple(map(float,m.groups()[1:])))
print('%-28s'%'case',*['%-34s'%x for x in ('same: M / R','makoto: M / M','rust: R / R','swap: R / M')])
P={}
for k,v in D.items():
    if not re.search(sys.argv[1] if len(sys.argv)>1 else '',k): continue
    lo=min(x[0] for w in v.values() for x in w); out=[]
    for n in ('same','makoto','rust','swap'):
        w=[x for x in v.get(n,[]) if x[0]<1.6*lo]; r=[x[2] for x in w]
        out.append('%8.0f %.3f (%.3f-%.3f) n%d/%d'%(median(x[0] for x in w),median(r),min(r),max(r),len(w),len(v[n])) if w else '-')
        if w: P.setdefault(n,[]).append(median(r))
    print('%-28s'%k,*['%-34s'%x for x in out])
print({n:(round(median(r),3),len(r)) for n,r in P.items()})
