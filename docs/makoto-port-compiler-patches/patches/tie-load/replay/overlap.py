#!/usr/bin/env python3
"""overlap.py DIR [HEAVY_LOG]: the load and the builds of this round that ran beside each raw file.

A file's window is from its creation to its last write. Builds and campaigns come from the
START and END lines of heavy.log. Work of other sessions is only visible in the load."""
import collections, datetime as dt, glob, os, re, sys
log = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(os.path.abspath(__file__)), '../heavy.log')
clock = lambda s: dt.datetime.strptime(s, '%Y-%m-%d %H:%M:%S').timestamp()
spans, open_ = [], {}
for line in open(log):
    m = re.match(r'(\S+ \S+) (START|END) +(build|measure) (\S+)', line)
    if not m: continue
    at, what, kind, label = clock(m[1]), m[2], m[3], m[4]
    if what == 'START': open_[kind, label] = at
    elif (kind, label) in open_: spans.append((kind, label, open_.pop((kind, label)), at))
spans += [(kind, label, at, float('inf')) for (kind, label), at in open_.items()]
print('| file | start | minutes | load, start/measure/end | own builds beside it: most at once, share of the time with any | labels |\n|---|---|---|---|---|---|')
for path in sorted(glob.glob(sys.argv[1] + '/*.txt'), key=lambda p: os.stat(p).st_birthtime):
    s = os.stat(path); a, b = s.st_birthtime, s.st_mtime
    beside = [(max(a, x), min(b, y), label) for kind, label, x, y in spans if kind == 'build' and x < b and y > a]
    edges = sorted({a, b, *(t for x, y, _ in beside for t in (x, y))})
    counts = collections.Counter()
    for x, y in zip(edges, edges[1:]): counts[sum(p <= x and q >= y for p, q, _ in beside)] += y - x
    load = [re.search(r'\{ (\S+)', l)[1] for l in open(path) if l.startswith('LOAD')]
    none = counts[0] / (b - a) if b > a else 1
    print(f"| {os.path.basename(path)} | {dt.datetime.fromtimestamp(a):%m-%d %H:%M:%S} | {(b - a) / 60:.1f} | {'/'.join(load)} | {max(counts, default=0)}, {1 - none:.0%} | {', '.join(sorted({l for _, _, l in beside}))} |")
