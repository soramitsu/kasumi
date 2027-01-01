"""medians.py DIR REGEX NAME...: P-core median over processes of Makoto ns / Rust ns / ratio / control for each binary"""
import re, sys
from pathlib import Path
from statistics import median
d, rx, names = Path(sys.argv[1]), sys.argv[2], sys.argv[3:]
rows = {}
for n in names:
    for f in d.glob(f"{n}-*.txt"):
        for m in re.finditer(r"CORE (\S+) core=P (.*)", f.read_text()):
            v = dict(re.findall(r"(\w+)=(\S+)", m[2]))
            if re.search(rx, m[1]) and v["control_ratio"] != "NaN": rows.setdefault(m[1], {}).setdefault(n, []).append([float(v[k]) for k in ("cpu_makoto_ns", "cpu_rust_ns", "cpu_ratio", "control_ratio")])
print(f"{'case':40}" + "".join(f"{n + ' (Makoto ns, Rust ns, ratio, control)':>48}" for n in names))
for c, r in rows.items(): print(f"{c:40}" + "".join(("{:12.2f}{:12.2f}{:12.3f}{:12.3f}".format(*(median(x[i] for x in r[n]) for i in range(4))) if n in r else " " * 48) for n in names))
