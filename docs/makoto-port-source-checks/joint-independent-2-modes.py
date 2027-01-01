"""Instructions and time of each process for the changes of a published table (P-core lines only; written after the freeze, changes no table).
usage: modes.py NAME-REGEX FILE..."""
import re, sys
rx = re.compile(sys.argv[1]); d = {}
for f in sys.argv[2:]:
    for l in open(f, errors='replace'):
        m = re.match(r'.*?CORE (\S+) core=P pairs=(\d+) cpu_makoto_ns=([\d.]+) cpu_rust_ns=([\d.]+) .*?makoto_instructions=([\d.]+) rust_instructions=([\d.]+)', l)
        if m and rx.search(m[1]) and int(m[2]) >= 8: d.setdefault(m[1], []).append(tuple(map(float, m.group(5, 3, 6, 4))))
for n, v in d.items():
    print(n)
    print('   Rust ', '  '.join(f'{r:.0f}:{t:.0f}' for _, _, r, t in sorted(v, key=lambda x: x[2:])))
    print('   port ', '  '.join(f'{r:.0f}:{t:.0f}' for r, t, _, _ in sorted(v)))
