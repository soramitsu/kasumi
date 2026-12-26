import sys; sys.path.insert(0, "/private/tmp/claude-501/s/929253801893/scratchpad/patch0008")
from table import *
d = load(sys.argv[1]); N = ["eq8","eq24","eq64","d0","d4","d12","d20","long4","long20","long40","long200","any"]
print(f"{'':12}" + "".join(f"{n:>9}" for n in N))
for f in ["common","bounded","narrow"]:
    for k in ["nn","hn","nh","hh"]:
        print(f"{f+' '+k:12}" + "".join(f"{med(d.get(f'{f}_{k}_{n}') or [[float('nan')]*6],0):9.3f}" for n in N))
