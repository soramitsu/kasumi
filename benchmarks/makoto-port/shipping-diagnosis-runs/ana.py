import re,glob,collections
from statistics import median
def load(paths):
    d=collections.defaultdict(list)
    for p in paths:
        for l in open(p):
            m=re.search(r'KERNEL (\S+) pairs=(\d+) ops_per_batch=(\d+) cpu_makoto_ns=([\d.]+) cpu_rust_ns=([\d.]+) cpu_ratio=([\d.]+)',l)
            if m: d[m[1]].append((float(m[4]),float(m[5]),float(m[6])))
    return d
K='/Users/mtakemiya/dev/kasumi/benchmarks/makoto-port/'
ship=load([K+'shipping-profile.txt'])
est=load(sorted(glob.glob('/private/tmp/claude-501/s/487294313792/scratchpad/m52/campaign/full-*.log')))
def med(d,k,i): return median(x[i] for x in d[k])
if __name__=='__main__':
    import sys
    print(len(ship),len(est),set(map(len,ship.values())),set(map(len,est.values())), len(set(ship)^set(est)))
    for k in sys.argv[1:]:
        print(k,'ship m/r/ratio',[round(med(ship,k,i),3) for i in range(3)],[min(x[2] for x in ship[k]),max(x[2] for x in ship[k])],'est',[round(med(est,k,i),3) for i in range(3)])
