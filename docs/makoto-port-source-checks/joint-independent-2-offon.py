"""Compare the feature-off and the feature-on executable: alternating batches in two live processes, four
warm-up pairs, at least thirty measured pairs and more until sixteen of them ran wholly on performance cores
(control: fifteen and eight), median of the paired ratios off / on (above 1: the port is faster).
The control pairs two processes of the feature-off executable.   usage: offon.py OFF ON OUT"""
import subprocess, sys, os
OFF, ON, OUT = sys.argv[1:4]
def load(): return subprocess.check_output(['sysctl','-n','vm.loadavg'],text=True).strip()
class Side:
    def __init__(self, path):
        self.p = subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        self.names = self.p.stdout.readline().split()
    def run(self, case, repeats):
        self.p.stdin.write(f'{case} {repeats}\n'); self.p.stdin.flush()
        return list(map(int, self.p.stdout.readline().split()))
def median(v):
    v = sorted(v); n = len(v)
    return (v[(n-1)//2] + v[n//2]) / 2 if n else float('nan')
out = open(OUT, 'w')
print('load', load(), file=out)
# The order in which the processes start changes from run to run.
first = os.getpid() % 2
sides = {}
for name, path in [('off', OFF), ('on', ON), ('off2', OFF)][::1 if first else -1]:
    sides[name] = Side(path)
off, on, off2 = sides['off'], sides['on'], sides['off2']
assert off.names == on.names == off2.names
def fast(a): return a[4] <= 0.01 * (a[3] + a[4])
def pairs(case, repeats, x, y, count, enough, most):
    """At least COUNT pairs, then more until ENOUGH of them ran wholly on performance cores, at most MOST."""
    result, i = [], 0
    while True:
        got = {}
        for side in ((x, y) if i % 2 else (y, x)):
            got[id(side)] = side.run(case, repeats)
        if i >= 4: result.append((got[id(x)], got[id(y)]))
        i += 1
        if len(result) >= most or len(result) >= count and sum(fast(a) and fast(b) for a, b in result) >= enough: return result
cyc = lambda a: a[3] + a[4]
for case, name in enumerate(off.names):
    best = min(off.run(case, 5)[0] for _ in range(6)) / 5
    repeats = max(1, int(1_500_000 / best))
    a, c = pairs(case, repeats, off, on, 30, 16, 200), pairs(case, repeats, off2, off, 15, 8, 100)
    p, q = [x for x in a if fast(x[0]) and fast(x[1])], [x for x in c if fast(x[0]) and fast(x[1])]
    ratio = lambda l, f=lambda s: s[0]: median([f(x) / f(y) for x, y in l])
    print(f'OFFON {name} repeats={repeats} pairs={len(a)} p_pairs={len(p)} control_pairs={len(c)} p_control_pairs={len(q)} p_ratio={ratio(p):.4f} p_cycles={ratio(p, cyc):.4f} p_control={ratio(q):.4f} off_ns={median([x[0] for x,_ in p])/repeats:.1f} on_ns={median([y[0] for _,y in p])/repeats:.1f} off_instructions={median([x[2] for x,_ in a])/repeats:.0f} on_instructions={median([y[2] for _,y in a])/repeats:.0f}', file=out, flush=True)
print('load', load(), file=out)
