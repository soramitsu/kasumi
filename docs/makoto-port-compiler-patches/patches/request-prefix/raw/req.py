"""req.py PROFILE NAME...: per case the median over processes of the paired P-core ratio Rust/Makoto, its control, and Makoto's time"""
import sys; sys.path.insert(0, "/private/tmp/claude-501/s/929253801893/scratchpad/patch0008")
from table import *
p, names = sys.argv[1], sys.argv[2:]; d = {n: load(f"{p}-{n}-bench_makoto_request") for n in names}
cases = list(d[names[0]]) + [c for n in names[1:] for c in d[n] if c not in d[names[0]]]
print(f"{'case':42}" + "".join(f"{n+' ratio':>16}{'(control)':>10}{'ns':>10}{'n':>3}" for n in names) + f"{'after/before':>14}")
for c in dict.fromkeys(cases):
    row = [d[n].get(c) for n in names]
    s = "".join(f"{med(v,0):16.3f}{'('+format(med(v,1),'.3f')+')':>10}{med(v,2):10.2f}{len(v):3d}" if v else f"{'-':>39}" for v in row)
    print(f"{c:42}{s}" + (f"{med(row[1],0)/med(row[0],0):14.3f}" if len(row) > 1 and row[0] and row[1] else ""))
