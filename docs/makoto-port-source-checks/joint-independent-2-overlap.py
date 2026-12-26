"""overlap.py LABEL... : which of our builds ran beside a campaign, from heavy.log"""
import re, sys, datetime as D
t = lambda s: D.datetime.strptime(s, '%Y-%m-%d %H:%M:%S')
ev, spans = {}, []
for l in open('/Users/mtakemiya/dev/kasumi/target/makoto-port/heavy.log'):
    m = re.match(r'(\S+ \S+) (START|END)\s+(build|measure) (\S+)', l)
    if not m: continue
    if m[2] == 'START': ev[m[3], m[4]] = t(m[1])
    elif (m[3], m[4]) in ev: spans.append((m[3], m[4], ev.pop((m[3], m[4])), t(m[1])))
import glob
live = {open(f).read().strip() for f in glob.glob('/private/tmp/claude-501/s/755064709818/scratchpad/locks/build.*')}
# A build without an END line that no longer holds the lock was stopped; its end is unknown and it is left out.
spans += [(k, l, s, None) for (k, l), s in ev.items() if l in live]
for want in sys.argv[1:]:
    for k, l, s, e in spans:
        if k != 'measure' or l != want or not e: continue
        total = (e - s).total_seconds(); print(f'{want}: {s:%H:%M:%S} to {e:%H:%M:%S}, our builds beside it:')
        for k2, l2, s2, e2 in spans:
            a, b = max(s, s2), min(e, e2 or e)
            if k2 == 'build' and a < b: print(f'  {l2} {a:%H:%M:%S} to {b:%H:%M:%S} ({(b - a).total_seconds() / total:.0%})')
