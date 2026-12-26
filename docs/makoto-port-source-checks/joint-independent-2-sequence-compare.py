"""Compare the raw logs of the two builds line by line. Nothing is sorted or normalized: every line that is
not identical is put into one of three classes, and each class is counted.   usage: seq-compare.py OFF ON
  site   the same flag read (same ordinal, same place in the log) from another source line
  order  the row or class that a fold turns to after a flag read; the fold's whole list is compared as a set
  OTHER  everything else: a difference that a caller or the accounting could see"""
import re, sys
from collections import Counter
off, on = (open(p, errors='surrogateescape') for p in sys.argv[1:3])
kinds, sites, lines, other = Counter(), Counter(), Counter(), []
site = re.compile(r'poll (\d+) (\S+?:\d+)')
fold = re.compile(r'  (row|class) (\d+)$')
pend = ([], [])      # rows or classes of the running fold on either side
where, folds, folds_other_order = '', 0, 0
def close():
    global folds, folds_other_order
    if pend[0] or pend[1]:
        folds += 1
        if sorted(pend[0]) != sorted(pend[1]) : other.append((where, 'fold members', pend[0][:], pend[1][:]))
        elif pend[0] != pend[1]: folds_other_order += 1
        if len(pend[0]) > 1 and (pend[0] != sorted(pend[0]) or pend[1] != sorted(pend[1], reverse=True)): other.append((where, 'fold order', pend[0][:], pend[1][:]))
        pend[0].clear(); pend[1].clear()
n = 0
while True:
    a, b = off.readline(), on.readline()
    if not a and not b: break
    n += 1
    a, b = a.rstrip('\n'), b.rstrip('\n')
    kind = re.match(r'\s*[A-Za-z=]+', a or '')
    lines[kind.group(0).strip() if kind else '?'] += 1
    if a[:2] in ('Q ', 'W ', 'B '): close(); where = a
    if a.startswith('='): close()
    x, y = fold.match(a), fold.match(b)
    if x and y:
        # A new fold starts with the lowest row or class on the side of Rust.
        pend[0].append(int(x[2])); pend[1].append(int(y[2])); assert x[1] == y[1]
        kinds['order' if a != b else 'same'] += 1
        continue
    if a == b: kinds['same'] += 1; continue
    p, q = site.findall(a), site.findall(b)
    if p and len(p) == len(q) and [i for i, _ in p] == [i for i, _ in q] and site.sub('poll', a) == site.sub('poll', b):
        kinds['site'] += 1
        for (_, s), (_, t) in zip(p, q):
            if s != t: sites[(s, t)] += 1
        continue
    kinds['OTHER'] += 1
    if len(other) < 40: other.append((where, a[:300], b[:300]))
close()
print('lines', n, dict(kinds)); print('by first word', dict(lines.most_common(20)))
print('folds', folds, 'visited in another order', folds_other_order)
print('flag reads from another source line:')
for (s, t), c in sites.most_common(): print(f'  {s} -> {t}: {c}')
left, right = Counter(s for s, _ in sites), Counter(t for _, t in sites)
print('one to one' if max([*left.values(), *right.values(), 0]) <= 1 else f'NOT one to one {left.most_common(3)} {right.most_common(3)}')
print('other differences', len(other))
for o in other: print('  ', o)
