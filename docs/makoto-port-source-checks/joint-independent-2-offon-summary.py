"""offon-summary.py DIR : feature off / feature on (above 1: the port is faster), from performance-core pairs only.
A run counts for a case with at least 8 such pairs and 4 such control pairs; a case needs three such runs, else it is
unresolved. Direction as in summary.py."""
import re, sys, math, glob
from statistics import median, geometric_mean
from collections import defaultdict
d, order = defaultdict(list), []
files = sorted(glob.glob(sys.argv[1] + '/run-*.txt'))
loads = [float(x) for f in files for x in re.findall(r'load \{ ([\d.]+)', open(f).read())]
for f in files:
    for l in open(f):
        if l.startswith('OFFON'):
            w = l.split()
            if w[1] not in order: order.append(w[1])
            v = {k: float(x) for k, x in (kv.split('=') for kv in w[2:])}
            if v['p_pairs'] >= 8 and v['p_control_pairs'] >= 4: d[w[1]].append(v)
print(f'{len(files)} runs, load {min(loads):.0f} to {max(loads):.0f}')
print(f'{"case":28}{"off ns":>10}{"cpu":>7}{"range":>14}{"cycles":>8}{"instr.":>8}{"control":>9}{"range":>14}{"runs":>6}')
groups, un = defaultdict(list), []
for n in order:
    x = d[n]
    if len(x) < 3: un.append(n); print(f'{n:28} unresolved: {len(x)} of {len(files)} runs have enough performance-core pairs'); continue
    f = lambda k: [v[k] for v in x]
    r, c = f('p_ratio'), f('p_control'); m = median(r); i = median([v['off_instructions'] / v['on_instructions'] for v in x]); y = median(f('p_cycles'))
    off = max(abs(math.log(k)) for k in c); miss = 1 if len(r) >= 5 else 0
    side = 'faster' if sum(k <= 1 for k in r) <= miss and math.log(m) > off else 'slower' if sum(k >= 1 for k in r) <= miss and -math.log(m) > off else '-'
    print(f'{n:28}{median(f("off_ns")):10.1f}{m:7.3f}{min(r):8.3f}-{max(r):.3f}{y:8.3f}{i:8.3f}{median(c):9.3f}{min(c):8.3f}-{max(c):.3f}{len(x):4}/{len(files)}  {side}')
    groups[n.split('_')[0]].append((m, y, i, median(c), side))
g = lambda l, k: geometric_mean([v[k] for v in l])
for k, v in groups.items(): print(f'geometric mean {k:8} cpu {g(v,0):.3f} cycles {g(v,1):.3f} instructions {g(v,2):.3f} control {g(v,3):.3f}  cases {len(v)}, faster {sum(x[4]=="faster" for x in v)}, slower {sum(x[4]=="slower" for x in v)}, no direction {sum(x[4]=="-" for x in v)}')
