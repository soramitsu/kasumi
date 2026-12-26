"""table.py DIR [DIR]: P-core medians over processes for the unchanged (kasumi) and the regenerated (knew) copy."""
import re, sys
from pathlib import Path
from statistics import median
def load(d, t):
    out = {}
    for f in sorted(Path(d).glob(f"{t}-*.txt")):
        for m in re.finditer(r"CORE (\S+) core=P (.*)", f.read_text()):
            v = dict(re.findall(r"(\w+)=(\S+)", m[2]))
            out.setdefault(m[1], []).append(tuple(float(v[k]) for k in ("cpu_ratio", "cpu_makoto_ns", "cpu_rust_ns", "control_ratio")))
    return out
d = sys.argv[1]; a, b = load(d, "kasumi"), load(d, "knew")
print(f"{'case':42}{'ratio before':>13}{'after':>7}  {'control b/a':>13}  {'Makoto ns b/a':>17}{'change':>8}  {'Rust ns b/a':>17}{'change':>8}  n")
for c in a:
    x, y = ([median(q[i] for q in v[c]) for i in range(4)] if c in v else [float('nan')] * 4 for v in (a, b))
    flag = ("SLOWER " if y[1] > x[1] * 1.02 else "") + ("ratio-" if y[0] < x[0] * .98 else "")
    print(f"{c:42}{x[0]:13.3f}{y[0]:7.3f}  {x[3]:6.3f}/{y[3]:.3f}  {x[1]:8.2f}/{y[1]:8.2f}{y[1]/x[1]:8.3f}  {x[2]:8.2f}/{y[2]:8.2f}{y[2]/x[2]:8.3f}  {len(a[c])}/{len(b.get(c, []))} {flag}")
