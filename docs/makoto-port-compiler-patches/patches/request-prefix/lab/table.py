"""table.py PREFIX [REGEX]: median over processes of the P-core paired ratio (Rust/Makoto), control, ns, instructions"""
import glob, re, sys
from collections import defaultdict
from statistics import median
W = "/private/tmp/claude-501/s/929253801893/scratchpad/patch0008/runs/"
def load(prefix):
    d = defaultdict(list)
    for p in sorted(glob.glob(W + prefix + "-[0-9]*.txt")):
        for l in open(p):
            if l.startswith("CORE") and " core=P " in l:
                f = dict(re.findall(r"(\w+)=(\S+)", l))
                if int(f["pairs"]) >= 8:
                    d[l.split()[1]].append([float(f[k]) for k in ("cpu_ratio", "control_ratio", "cpu_makoto_ns", "cpu_rust_ns", "makoto_instructions", "rust_instructions")])
    return d
def med(v, i): return median([x[i] for x in v if x[i] == x[i]] or [float('nan')])
