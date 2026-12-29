"""The implementer's case tables (joint-table.md) against my summary. usage: compare-report.py SUMMARY ship|est"""
import math, re, sys, statistics as st
rep = open('/Users/mtakemiya/dev/kasumi/benchmarks/makoto-port/joint-table.md').read()
col = 4 if sys.argv[2] == 'ship' else 5
theirs = {m[1]: float(m[col]) for m in re.finditer(r'^\| `(\w+)` \| ([\d,.]+) \| ([\d,.]+) \| ([\d.]+) \| ([\d.]+) \|', rep, re.M)}
rows = {}
for l in open(sys.argv[1]):
    m = re.match(r'(joint_\w+|cutoff\w+) cpu=([\d.]+) \[([\d.]+) ([\d.]+)\].* (faster|slower|-|UNRESOLVED)$', l)
    if m: rows[m[1]] = (float(m[2]), float(m[3]), float(m[4]), m[5])
print(len(theirs), 'cases in the report,', len(rows), 'mine,', len(theirs.keys() & rows.keys()), 'common')
groups = {}
for n in rows: groups.setdefault(re.sub(r'_\d+x\d+.*|_(ready|deferred|eq|in_8|not)$', '', n), []).append(n)
g = lambda v: math.exp(st.mean(map(math.log, v)))
for k, ns in groups.items():
    ns = [n for n in ns if n in theirs]
    if ns: print(f'{k:28} {len(ns):3} report {g(theirs[n] for n in ns):.3f} mine {g(rows[n][0] for n in ns):.3f}  largest difference of a case {max(abs(rows[n][0] / theirs[n] - 1) for n in ns):.3f}')
print('outside my range of processes and more than 1.5 percent from my median:')
for n in sorted(rows, key=lambda n: -abs(math.log(rows[n][0] / theirs.get(n, rows[n][0])))):
    c, lo, hi, d = rows[n]
    if n in theirs and not lo <= theirs[n] <= hi and abs(c / theirs[n] - 1) > .015: print(f'  {n:42} report {theirs[n]:.3f} mine {c:.3f} [{lo:.3f} {hi:.3f}] {d}')
print('other side of 1:')
for n, (c, lo, hi, d) in rows.items():
    if n in theirs and (c < 1) != (theirs[n] < 1): print(f'  {n:42} report {theirs[n]:.3f} mine {c:.3f} [{lo:.3f} {hi:.3f}] {d}')
