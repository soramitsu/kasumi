"""Published changes at equal allocator levels (written after the freeze; changes no table).
The copy of a table costs 0, 67 or 134 extra instructions, fixed for a process. A pair of medians counts for the last
columns when both sides are at their lowest level. usage: levels.py"""
import collections, glob, re, statistics as st
P = '/Users/mtakemiya/dev/kasumi/target/makoto-port/m61check2/'; J = '/Users/mtakemiya/dev/kasumi/benchmarks/makoto-port/'
rx = re.compile(r'CORE joint_(update_published|placed)_(\d+x\d+)_(class|row|insert)(_place\d)? core=P pairs=(\d+) cpu_makoto_ns=([\d.]+) cpu_rust_ns=([\d.]+) .*?makoto_instructions=([\d.]+) rust_instructions=([\d.]+)')
v = collections.defaultdict(list)
for f in glob.glob(P + 'raw/asis-ship/*updates*.txt') + glob.glob(P + 'raw/placed-ship/bench*.txt') + [J + 'joint-shipping.txt']:
    src = 'as is' if 'asis' in f else 'placed' if 'placed' in f else 'implementer'
    for l in open(f, errors='replace'):
        m = rx.search(l)
        if m and int(m[5]) >= 8: v[m[2], m[3]].append((src, *map(float, m.group(6, 7, 8, 9))))
print(f"{'case':14} {'extra instructions: Rust as is':32} {'Rust placed':14} {'port as is':12} {'port placed':12} {'both lowest':>11} {'Rust ns':>8} {'port ns':>8} {'ratio':>6} instr.")
order = ['3x2', '8x3', '32x7', '63x7']
for size, kind in sorted(v, key=lambda k: (order.index(k[0]), k[1])):
    rows = v[size, kind]; out = []
    lo = {}
    for g in ('placed', 'other'):
        s = [r for r in rows if (r[0] == 'placed') == (g == 'placed')]
        lo[g] = (min(r[4] for r in s), min(r[3] for r in s))
    lev = lambda r, i: round((r[4 - i] - lo['placed' if r[0] == 'placed' else 'other'][i]) / 67)
    def count(src, i):
        c = collections.Counter(lev(r, i) for r in rows if r[0] in src); return ' '.join(f'{67 * k}:{n}' for k, n in sorted(c.items()))
    both = [r for r in rows if lev(r, 0) == 0 and lev(r, 1) == 0]
    rn, pn = st.median(r[2] for r in both), st.median(r[1] for r in both)
    print(f"{size + ' ' + kind:14} {count(('as is', 'implementer'), 0):32} {count(('placed',), 0):14} {count(('as is', 'implementer'), 1):12} {count(('placed',), 1):12} {len(both):11} {rn:8.1f} {pn:8.1f} {st.median(r[2] / r[1] for r in both):6.3f} {st.median(r[4] / r[3] for r in both):.3f}")
