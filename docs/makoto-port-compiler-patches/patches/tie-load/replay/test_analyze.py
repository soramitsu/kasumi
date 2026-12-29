#!/usr/bin/env python3
"""analyze.py on synthetic samples with known answers. None of this is a measurement."""
import math, pathlib, random, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).parent)); import analyze as A
ENGINES = ['off', 'old', 'late', 'third', 'fourth', 'off']

def write(directory, speed, noise=.01, fast=1.0, control=lambda t: 1.0, drift=0, turns=7, done=True):
    """speed: engine -> time against Rust. control: the second Rust's bias in a process. drift: extra cost for each place nearer the start."""
    rng = random.Random(7)
    for t in range(turns):
        with open(f'{directory}/p{t}-x.txt', 'w') as f:
            for r in range(30):
                n = 6; order = [(k + (r + 4) // 2) % n for k in range(n)]
                if (r + 4) % 2: order.reverse()
                for i, e in enumerate(ENGINES):
                    ns = 1e5 * speed.get(e, 1) * math.exp(rng.gauss(0, noise)) * (control(t) if i == 5 else 1) * (1 + drift * (5 - order.index(i)))
                    f.write(f'S pre16/stored/random/158/of1 {r} {i} {e} {ns:.0f} {ns * 3:.0f} {1e6 * speed.get(e, 1):.0f} {1 if rng.random() < fast else .5}\n')
            if done: f.write('DONE\n')

def mark(pair, **k):
    with tempfile.TemporaryDirectory() as d:
        write(d, **k); return A.entry(A.runs(d), 'pre16/stored/random/158/of1', pair)

late = {'late': 1 / 1.05}
e = mark(('off', 'late'), speed=late); assert e.mark == '+' and abs(e.mid - 1.05) < .01, e
assert mark(('off', 'late'), speed={'late': 1.05}).mark == '-'
assert mark(('old', 'late'), speed=late).mark == '+'
assert mark(('off', 'old'), speed=late).mark == '?', 'equal engines'
assert mark(('off', 'late'), speed=late, control=lambda t: 1.08 if t == 3 else 1).mark == '?', 'one control as far off as the effect'
assert mark(('off', 'late'), speed=late, fast=.35).mark == 'unresolved', 'too few performance-core pairs'
assert mark(('off', 'late'), speed=late, turns=2).mark == 'unresolved', 'two processes'
assert mark(('off', 'late'), speed=late, done=False).mark == 'unresolved', 'unfinished files'
# An advantage that only comes from running later must not count, and the two orders must show it.
e = mark(('off', 'old'), speed={}, drift=.03); assert e.mark == '?', e
first, second = map(float, e.order().split('/')); assert first > 1.01 > .99 > second, e.order()
# The places computed here are the places main.rs uses.
with tempfile.TemporaryDirectory() as d:
    write(d, speed={}); engines = A.runs(d)['p0']['pre16/stored/random/158/of1']
    for r in range(30):
        order = [(k + (r + 4) // 2) % 6 for k in range(6)]
        if (r + 4) % 2: order.reverse()
        got = sorted(('off', 'old', 'late', 'third', 'fourth', 'control'), key=lambda n: engines[n][r][4])
        assert got == [(ENGINES[:5] + ['control'])[i] for i in order], (r, got)
print('analyze.py: all synthetic cases as expected')
