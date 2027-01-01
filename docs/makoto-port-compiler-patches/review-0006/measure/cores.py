#!/usr/bin/env python3
"""cores.py LOG...: for each case and core type, medians over processes. ratio = second implementation's time over the first's
(shipped_over/patched_over: Rust over Makoto; patched_vs_shipped: shipped over patched), paired thread CPU time.
control = Rust (or shipped) against itself after the pairs."""
import re, sys
from statistics import median as med
rows = {}; bad = []
for p in sys.argv[1:]:
    t = open(p).read()
    if 'exit 0' not in t: bad.append(p)
    for l in t.splitlines():
        if 'CORE ' in l:
            m = re.match(r'CORE (\S+) (.*)', l[l.index('CORE '):]); d = dict(x.split('=') for x in m[2].split()); c = d.pop('core')
            rows.setdefault((m[1], c), []).append({k: float(v) for k, v in d.items()})
print(f"{'case':42} core runs pairs   first ns  second ns   ratio (range)         control (range)       cycles  instr first/second")
for (n, c), x in sorted(rows.items(), key=lambda r: (r[0][1], 0)):
    x = [y for y in x if y['pairs'] >= 5 and y['cpu_ratio'] == y['cpu_ratio']]
    if not x: continue
    v = lambda k: [y[k] for y in x if y[k] == y[k]] or [float('nan')]
    s = lambda k: f"{med(v(k)):.3f} ({min(v(k)):.3f}-{max(v(k)):.3f})"
    print(f"{n:42} {c:4} {len(x):4} {int(sum(v('pairs'))):5} {med(v('cpu_makoto_ns')):10.1f} {med(v('cpu_rust_ns')):10.1f}   {s('cpu_ratio'):21} {s('control_ratio'):21} {med(v('cycle_ratio')):.3f}  {med(v('makoto_instructions')):.0f}/{med(v('rust_instructions')):.0f}")
print('failed or incomplete runs:', bad)
