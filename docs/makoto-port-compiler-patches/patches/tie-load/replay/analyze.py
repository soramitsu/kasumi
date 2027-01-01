#!/usr/bin/env python3
"""Tables from the raw samples of kasumi-replay.

  analyze.py cells|pools|order|counters DIR    one executable with every engine (campaign.sh joint)
  analyze.py alone DIR                         one executable for each engine (campaign.sh alone)

A sample line is: S cell round instance engine ns cycles instructions performance-share.

Rules, after section 3 of docs/makoto-port-questions/2026-12-25-fix-round-answer.md:
- A paired ratio counts if both sides spent at least 99 % of the round on performance cores.
- A process counts for a ratio if at least 8 such pairs remain for the ratio AND for the
  control of the same cell (Rust against a second instance of Rust). There is no fallback
  to all cores. Fewer than 3 processes: the ratio is `unresolved`.
- No pair is rejected because of its control.
- An entry is the median of the processes' medians, with the least and greatest process.
- `+` (right side faster) or `-` (right side slower) needs all of: every process on that
  side of 1; the rounds in which the left side ran first and those in which it ran second
  both on that side; and a distance from 1 greater than that of every process's control.
  Otherwise the entry ends in `?`: control, order or process variation can explain it.
  Different code placement is not excluded by this. The separate executables test that."""
import collections, glob, math, os, statistics as st, sys

PAIRS_MIN, PROCESSES_MIN, WARM = 8, 3, 4
PAIRS = [('off', 'old'), ('off', 'late'), ('off', 'third'), ('off', 'fourth'), ('old', 'late'), ('old', 'fourth'), ('late', 'fourth')]
CONTROL = ('off', 'control')
ENGINES = ('off', 'old', 'late', 'third', 'fourth')
NS, CYCLES, INSTRUCTIONS = 0, 1, 2

def read(path):
    """cell -> (round, instance) -> (engine, ns, cycles, instructions, share)"""
    cells = collections.defaultdict(dict); done = False
    for line in open(path):
        w = line.split()
        if line.startswith('S '): cells[w[1]][int(w[2]), int(w[3])] = (w[4], *map(float, w[5:9]))
        elif line.startswith('DONE'): done = True
    if not done: print('INCOMPLETE, not used:', path)
    return cells if done else {}

def runs(directory):
    """turn -> cell -> engine -> round -> (ns, cycles, instructions, share, place in the round)"""
    out = collections.defaultdict(dict)
    for path in sorted(glob.glob(directory + '/p*.txt')):
        for cell, samples in read(path).items():
            n = 1 + max(i for _, i in samples)
            engines = collections.defaultdict(dict)
            for (r, i), (name, *values) in samples.items():
                # main.rs: rotate by half the round, and reverse every other round.
                at = (i - (r + WARM) // 2) % n
                if (r + WARM) % 2: at = n - 1 - at
                engines['control' if i == n - 1 else name][r] = (*values, at)
            out[os.path.basename(path).split('-')[0]][cell] = engines
    return out

def paired(engines, pair, column, order=None):
    """The paired ratios of one process on performance cores. order: -1 left side first, 1 left side second."""
    a, b = (engines.get(n, {}) for n in pair)
    return [a[r][column] / b[r][column] for r in sorted(a.keys() & b.keys())
            if a[r][3] >= .99 and b[r][3] >= .99 and (order is None or (a[r][4] - b[r][4]) * order > 0)]

def process(engines, pair, column):
    """One process: (ratio, control, left first, left second), or None if it does not count."""
    xs, cs = paired(engines, pair, column), paired(engines, CONTROL, column)
    if min(len(xs), len(cs)) < PAIRS_MIN: return None
    sides = [paired(engines, pair, column, o) for o in (-1, 1)]
    return st.median(xs), st.median(cs), *(st.median(s) if len(s) >= 3 else None for s in sides)

class Entry:
    def __init__(self, processes):
        self.n = len(processes)
        if self.n < PROCESSES_MIN: self.mark = 'unresolved'; return
        self.xs, self.cs = [p[0] for p in processes], [p[1] for p in processes]
        self.sides = [[p[k] for p in processes if p[k]] for k in (2, 3)]
        self.mid = st.median(self.xs)
        def on(s): return all(s * math.log(x) > 0 for x in self.xs) and all(len(o) >= PROCESSES_MIN and s * math.log(st.median(o)) > 0 for o in self.sides)
        far = abs(math.log(self.mid)) > max(abs(math.log(c)) for c in self.cs)
        self.mark = '+' if far and on(1) else '-' if far and on(-1) else '?'
    def __str__(self):
        if self.mark == 'unresolved': return f'unresolved ({self.n})'
        return f'{self.mid:.3f}{self.mark} ({min(self.xs):.3f}–{max(self.xs):.3f})' + ('' if self.n == 7 else f' n={self.n}')
    def control(self):
        return '—' if self.n < PROCESSES_MIN else f'{st.median(self.cs):.3f} ({min(self.cs):.3f}–{max(self.cs):.3f})'
    def order(self):
        if self.n < PROCESSES_MIN: return '—'
        return '/'.join(f'{st.median(o):.3f}' if len(o) >= PROCESSES_MIN else '—' for o in self.sides)

def entry(data, cell, pair, column=NS):
    return Entry([p for p in (process(cells[cell], pair, column) for cells in data.values() if cell in cells) if p])

def names(data): return list(dict.fromkeys(c for cells in data.values() for c in cells))
def table(head, rows):
    print('| ' + ' | '.join(head) + ' |'); print('|---' * len(head) + '|')
    for row in rows: print('| ' + ' | '.join(row) + ' |')
label = lambda p: f"{'Rust' if p[0] == 'off' else p[0]}/{p[1]}"

def middle(data, cell, engine, column):
    """Median over the processes. Instructions use every round: they do not depend on the kind of core."""
    values = []
    for cells in data.values():
        s = [v[column] for v in cells.get(cell, {}).get(engine, {}).values() if column == INSTRUCTIONS or v[3] >= .99]
        if len(s) >= PAIRS_MIN: values.append(st.median(s))
    return st.median(values) if values else None

def cells(data):
    batch = int(os.environ.get('REPLAY_BATCH', 10)); rows = []
    for cell in names(data):
        us = middle(data, cell, 'off', NS); es = [entry(data, cell, p) for p in PAIRS]
        rows.append([cell, f'{us / batch / 1000:.1f}' if us else '—', *map(str, es), max(es, key=lambda e: e.n).control()])
    table(['cell', 'Rust us/query', *map(label, PAIRS), 'control'], rows)

def counters(data):
    rows = []
    for cell in names(data):
        row = [cell]
        for p in PAIRS:
            a, b = (middle(data, cell, e, INSTRUCTIONS) for e in p)
            row.append((f'{a / b:.4f}' if a and b else '—') + ' / ' + str(entry(data, cell, p, CYCLES)).split(' (')[0])
        kilo = lambda column: '/'.join(f'{v / 1000:.0f}' if v else '—' for v in (middle(data, cell, e, column) for e in ENGINES))
        rows.append(row + [kilo(INSTRUCTIONS), kilo(CYCLES)])
    table(['cell', *(label(p) + ' instructions / cycles' for p in PAIRS), 'thousand instructions a batch, ' + '/'.join(ENGINES), 'thousand cycles a batch'], rows)

def order(data):
    table(['cell', *(label(p) + ' left first/second' for p in PAIRS)], [[c, *(entry(data, c, p).order() for p in PAIRS)] for c in names(data)])

# How the IDs of a collection use the binding: comparisons for each query and the share whose first words tie.
KINDS = {'pre16': 'shared-word', 'pre15': 'shared-word', 'time16': 'shared-word', # 4,300-4,800; 16-37 %
         'hex16': 'random', 'rand12': 'random',                                  # about 4,700; under 5 %
         'mixed': 'few', 'pre9': 'never', 'pre12': 'never', 'hex8': 'width-8'}    # about 300; none; no last word

def reuse(cell):
    """The pooling key. Fixed on 2026-12-25 at 08:42 and split by kind of ID at 14:33, from the comparison counts
    (raw/ship-count) and before any timing of a used sample was looked at."""
    corpus, source, layout, _, draws = cell.split('/')
    if corpus == 'standing': return 'standing', source
    width = KINDS[corpus]
    n = int(draws[2:]) if draws.startswith('of') else None
    kind = draws if n is None else 'one' if n == 1 else '2-10' if n <= 10 else '16-50' if n <= 50 else '100' if n == 100 else '250'
    return width, source, layout, kind

def pools(data):
    """A process gives the geometric mean of its counted cells, and needs at least half the cells of the pool."""
    groups = collections.defaultdict(list)
    for cell in names(data): groups[reuse(cell)].append(cell)
    def pool(members, pair, column):
        found = []
        for cells in data.values():
            ps = [p for p in (process(cells[c], pair, column) for c in members if c in cells) if p]
            if 2 * len(ps) < len(members): continue
            gm = lambda k: st.geometric_mean([p[k] for p in ps if p[k]]) if any(p[k] for p in ps) else None
            found.append(tuple(gm(k) for k in range(4)))
        return Entry(found)
    rows = []
    for key, members in groups.items():
        es = [pool(members, p, NS) for p in PAIRS]
        ins = []
        for a, b in PAIRS:
            r = [middle(data, c, a, INSTRUCTIONS) / middle(data, c, b, INSTRUCTIONS) for c in members if middle(data, c, a, INSTRUCTIONS) and middle(data, c, b, INSTRUCTIONS)]
            ins.append(f'{st.geometric_mean(r):.4f}' if r else '—')
        rows.append([' '.join(key), str(len(members)), *map(str, es), max(es, key=lambda e: e.n).control(), ' '.join(ins)])
    table(['pool', 'cells', *map(label, PAIRS), 'control', 'instructions, same order of pairs'], rows)

def alone(directory):
    """Separate executables: the median of each process, paired by turn. There is no pairing of rounds."""
    engines = [e for e in ('off', 'old', 'late', 'third', 'fourth') if glob.glob(f'{directory}/{e}-p*.txt')]
    data = {e: collections.defaultdict(dict) for e in engines}
    for e in engines:
        for path in sorted(glob.glob(f'{directory}/{e}-p*.txt')):
            turn = os.path.basename(path)[len(e) + 1:].split('-')[0]
            for cell, samples in read(path).items():
                fast = [v[1:4] for v in samples.values() if v[4] >= .99]
                data[e][cell][turn] = ([st.median(c) for c in zip(*fast)][:2] if len(fast) >= PAIRS_MIN else [None, None]) + [st.median(v[3] for v in samples.values())]
    pairs = [p for p in PAIRS if p[0] in engines and p[1] in engines]; rows = []
    for cell in data[engines[0]]:
        row = [cell]
        for a, b in pairs:
            for column in (NS, CYCLES, INSTRUCTIONS):
                x, y = data[a][cell], data[b][cell]
                r = [x[t][column] / y[t][column] for t in x if t in y and x[t][column] and y[t][column]]
                row.append('unresolved' if len(r) < PROCESSES_MIN else f'{st.median(r):.4f}' if column == INSTRUCTIONS else f'{st.median(r):.3f} ({min(r):.3f}–{max(r):.3f})')
        rows.append(row)
    table(['cell', *(f'{label(p)} {what}' for p in pairs for what in ('time', 'cycles', 'instructions'))], rows)

if __name__ == '__main__':
    mode, directory = sys.argv[1:]
    if mode == 'alone': alone(directory)
    else:
        data = runs(directory)
        there = {e for cells_ in data.values() for engines in cells_.values() for e in engines}
        PAIRS = [p for p in PAIRS if set(p) <= there]
        {'cells': cells, 'counters': counters, 'order': order, 'pools': pools}[mode](data)
