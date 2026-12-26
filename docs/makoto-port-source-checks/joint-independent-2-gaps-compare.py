"""gaps-compare.py : time between consecutive flag reads of complete queries, feature off against on (three runs per side)."""
import glob, sys, math
P = sys.argv[1]
def read(f):
    d = {}
    for l in open(f):
        w = l.split(); d[' '.join(w[1:4])] = list(map(float, w[4:]))
    return d
med = lambda v: sorted(v)[len(v) // 2]
# The spread of one side with itself: the largest rise from its lowest to its highest run at the place in question.
off, on = ([read(f) for f in sorted(glob.glob(f'{P}/gaps-{s}-*.txt'))] for s in ('off', 'on'))
print(f'{len(off)} runs off, {len(on)} runs on; ns between two reads of the flag')
print(f'{"query":28} {"reads":>5} {"longest off":>11} {"longest on":>10} {"on/off":>7}  places, largest rise at one place, sums')
worst, tot, lon = [], [], []
for k in off[0]:
    a, b = ([med([r[k][i] for r in side]) for i in range(len(side[0][k]))] for side in (off, on))
    assert len(a) == len(b), k
    # the largest rise at any position, and the place of the longest gap
    i = max(range(len(a)), key=lambda i: a[i]); j = max(range(len(b)), key=lambda i: b[i])
    m = max(range(len(a)), key=lambda i: b[i] - a[i])
    worst.append((b[m] - a[m], k, m, a[m], b[m]))
    print(f'{k:28} {len(a)+1:5} {a[i]:11.1f} {b[j]:10.1f} {b[j]/a[i]:7.3f} pos {i}/{j}  rise {b[m]-a[m]:+7.1f} at {m} ({a[m]:.0f} to {b[m]:.0f}) {sum(a):9.0f} {sum(b):9.0f}   runs off {[round(r[k][m]) for r in off]} on {[round(r[k][m]) for r in on]}')
    tot.append((sum(a), sum(b))); lon.append((a[i], b[j]))
print('largest rises:', [(round(d, 1), k, m, a, b) for d, k, m, a, b in sorted(worst, reverse=True)[:6]])
g = lambda v: math.exp(sum(math.log(b / a) for a, b in v) / len(v))
print(f'geometric mean on/off: longest gap {g(lon):.3f}, whole query between first and last read {g(tot):.3f}')
print(f'longest gap of all queries: off {max(a for a, _ in lon):.0f} ns, on {max(b for _, b in lon):.0f} ns')
