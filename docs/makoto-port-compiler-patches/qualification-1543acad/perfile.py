"""perfile.py: per-file counts of logs/kamotsu/summary against the run of 2388a218 + 0004 + 0005 (qualification-2388a218/cand-all.summary.txt)"""
import re, collections
def read(p):
    r = {}
    for l in open(p):
        m = re.match(r"(\w+) exit (\d+) (\d+)s \| test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", l)
        if m: r[m[1]] = tuple(map(int, m.groups()[3:]))
        elif re.match(r"(?!build)\w+ exit", l): r[l.split()[0]] = ("no result", l.strip()[:200])
    return r
new = read("logs/kamotsu/summary"); old = read("/Users/mtakemiya/dev/kasumi/docs/makoto-port-compiler-patches/qualification-2388a218/cand-all.summary.txt")
for f in sorted(new): print(f"{f:28} {'/'.join(map(str, new[f])):12} {'/'.join(map(str, old[f])) if f in old else 'new file':12} {'' if old.get(f) == new[f] else 'DIFFERS'}")
s = lambda r: [sum(v[i] for v in r.values() if len(v) == 3) for i in range(3)]
print(len(new), "files, passed/failed/ignored", s(new), "| before", len(old), s(old), "| missing", sorted(set(old) - set(new)))
