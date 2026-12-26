"""placed-table.py DIR : change of a published table with both tables at six places in memory, seven processes.
Performance-core pairs only: a cell (process, place) counts with 8 timed and 4 control pairs. The control pairs the first
Rust table with a second Rust table that lies elsewhere. Direction from the processes' medians over the places, as in summary.py."""
import re, sys, glob, math
from collections import defaultdict
from statistics import median as med, geometric_mean as g, pstdev
R, C, Y, I = (defaultdict(dict) for _ in range(4)); cells = 0
files = sorted(glob.glob(sys.argv[1] + '/bench_makoto_joint_placed-*.txt'))
for p, f in enumerate(files):
    for l in open(f):
        m = re.match(r'CORE joint_placed_(\d+x\d+)_(\S+)_place(\d) core=P (.*)', l)
        if not m: continue
        v = {k: float(x) for k, x in (kv.split('=') for kv in m[4].split())}; cells += 1
        if v['pairs'] < 8 or v['control_pairs'] < 4: continue
        k, at = (m[1], m[2]), (p, int(m[3]))
        R[k][at], C[k][at], Y[k][at], I[k][at] = v['cpu_ratio'], v['control_ratio'], v['cycle_ratio'], v['rust_instructions'] / v['makoto_instructions']
n = len(files); print(f'{n} processes, 6 places, {len(R)} cases, {sum(map(len, R.values()))} of {n * 6 * len(R)} cells with enough performance-core pairs\n')
print('| Case | CPU | lowest, highest of the cells | cycles | instructions | Rust against Rust elsewhere: lowest, highest | processes above 1 | direction |'); print('|---|---|---|---|---|---|---|---|')
for k in R:
    per = [med(v) for p in range(n) if (v := [R[k][a] for a in R[k] if a[0] == p])]
    con = [med(v) for p in range(n) if (v := [C[k][a] for a in C[k] if a[0] == p])]
    if len(per) < 3: print(f'| {k[0]} {k[1]} | unresolved |'); continue
    m = med(per); off = max(abs(math.log(x)) for x in con); miss = 1 if len(per) >= 5 else 0
    side = 'faster' if sum(x <= 1 for x in per) <= miss and math.log(m) > off else 'slower' if sum(x >= 1 for x in per) <= miss and -math.log(m) > off else 'none'
    print(f'| {k[0]} {k[1]} | {m:.3f} | {min(R[k].values()):.3f}, {max(R[k].values()):.3f} | {med(Y[k].values()):.3f} | {med(I[k].values()):.3f} | {min(C[k].values()):.3f}, {max(C[k].values()):.3f} | {sum(x > 1 for x in per)} of {len(per)} | {side} |')
def mean(sel, T): return g([T[k][a] for k in T for a in T[k] if sel(a)])
f3 = lambda v: ' '.join(f'{x:.3f}' for x in v)
print('\nGeometric means over all cases')
print('  by place  :', f3(mean(lambda a: a[1] == q, R) for q in range(6)), '| control', f3(mean(lambda a: a[1] == q, C) for q in range(6)))
print('  by process:', f3(mean(lambda a: a[0] == p, R) for p in range(n)), '| control', f3(mean(lambda a: a[0] == p, C) for p in range(n)))
print('  port built first (even places), last (odd):', f3([mean(lambda a: a[1] % 2 == 0, R), mean(lambda a: a[1] % 2 == 1, R)]))
for size in ['3x2', '8x3', '32x7', '63x7']: print(f'  {size:5}: {g([x for k in R if k[0] == size for x in R[k].values()]):.3f}, by process', f3(g([R[k][a] for k in R if k[0] == size for a in R[k] if a[0] == p]) for p in range(n)))
allc = lambda T: g([x for k in T for x in T[k].values()])
print(f'  all  : CPU {allc(R):.3f}, cycles {allc(Y):.3f}, instructions {allc(I):.3f}, control {allc(C):.3f}')
ln = lambda v: pstdev([math.log(x) for x in v]) if len(v) > 1 else 0
sp = lambda T, j: sum(ln([T[k][a] for a in T[k] if a[j] == q]) for k in T for q in {a[j] for a in T[k]}) / sum(len({a[j] for a in T[k]}) for k in T)
print(f'  spread (standard deviation of the logarithm): between places in one process {sp(R, 0):.3f}, between processes at one place {sp(R, 1):.3f}, control between places {sp(C, 0):.3f}')
