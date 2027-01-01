"""per-process.py DIR TEST PREFIX... : geometric mean of a group of cases, one value for each process, all pairs and P-core pairs."""
import re, sys, math, glob
d, test, prefixes = sys.argv[1], sys.argv[2], sys.argv[3:]
g = lambda v: math.exp(sum(map(math.log, v)) / len(v)) if v else float('nan')
for prefix in prefixes:
    rows = []
    for f in sorted(glob.glob(f'{d}/{test}-*.txt')):
        t = open(f).read(); a, c, p = [], [], []
        for m in re.finditer(r'KERNEL (\S+) .*? cpu_ratio=([\d.]+) .*? control_ratio=([\d.]+)', t):
            if m[1].startswith(prefix): a.append(float(m[2])); c.append(float(m[3]))
        for m in re.finditer(r'CORE (\S+) core=P .*? cpu_ratio=([\d.]+) ', t):
            if m[1].startswith(prefix): p.append(float(m[2]))
        rows.append((g(a), g(p), g(c), len(a)))
    if not rows or not rows[0][3]: continue
    s = sorted(r[0] for r in rows)
    print(f'{prefix:42} cases {rows[0][3]:3} median {s[len(s)//2]:.3f} | all ' + ' '.join(f'{r[0]:.3f}' for r in rows) + ' | P ' + ' '.join(f'{r[1]:.3f}' for r in rows) + ' | control ' + ' '.join(f'{r[2]:.3f}' for r in rows))
