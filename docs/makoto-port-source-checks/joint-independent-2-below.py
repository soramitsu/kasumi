"""below.py SUMMARY : every case with a CPU ratio below 1.00, by comparison: slower, or below 1 without a direction."""
import re, sys
from collections import defaultdict
d = defaultdict(list); n = defaultdict(int)
for l in open(sys.argv[1]):
    m = re.match(r'(\S+) cpu=([\d.]+) .* instructions=([\d.]+) .* (\S+)$', l)
    if not m: continue
    who = 'safe Rust with the same layout' if '_safe_' in m[1] else "today's Rust"
    n[who] += 1
    if float(m[2]) < 1: d[who, m[4]].append((float(m[2]), m[1].replace('joint_safe_', '').replace('joint_', '').replace('cutoff_', ''), m[3]))
for who in sorted(n, reverse=True):
    for side, t in (('slower', 'slower'), ('-', 'below 1.00 without a direction')):
        l = sorted(d[who, side])
        print(f'Against {who}, {len(l)} of {n[who]} cases {t} (CPU ratio, instruction ratio):')
        print('  ' + (', '.join(f'{name} {r:.3f} {i}' for r, name, i in l) or 'none'))
