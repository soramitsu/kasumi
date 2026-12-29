"""both.py PROFILE REGEX NAME...: P-core medians: Makoto ns, Rust ns, instructions of each"""
import sys; sys.path.insert(0, "/private/tmp/claude-501/s/929253801893/scratchpad/patch0008")
from table import *
p, rx, names = sys.argv[1], sys.argv[2], sys.argv[3:]
for n in names:
    d = load(f"{p}-{n}-bench_makoto_request")
    for c, v in d.items():
        if re.search(rx, c): print(f"{n:9}{c:40} makoto {med(v,2):9.3f} ns {med(v,4):8.1f} instr   rust {med(v,3):9.3f} ns {med(v,5):8.1f} instr   ratio {med(v,0):.3f} [{min(x[0] for x in v):.3f}-{max(x[0] for x in v):.3f}]")
