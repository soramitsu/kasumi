import sys; sys.path.insert(0, "/private/tmp/claude-501/s/929253801893/scratchpad/patch0008")
from table import *
d = load(sys.argv[1]); t = sys.argv[2]; suffix = sys.argv[3] if len(sys.argv) > 3 else ""
vs = ["never","hint","plain","always","direct","starts","coldmiss","coldcmp","coldpass","word"]
names = ["unlimited","none","short","group","value","second","mixed","mostly"]
print(f"{'':10}" + "".join(f"{n:>18}" for n in names))
for v in vs:
    print(f"{v:10}" + "".join((lambda c: f"{med(c,0):8.3f} {med(c,2):5.2f}ns" if c else f"{'-':>15}").__call__(d.get(f"{t}_{v}_{n}{suffix}")).rjust(18) for n in names))
ctl = [med(c,1) for k,c in d.items() if k.startswith(t+"_") and any(x[1]==x[1] for x in c)]; print(f"controls {min(ctl):.3f}-{max(ctl):.3f}, median {median(ctl):.3f}")
