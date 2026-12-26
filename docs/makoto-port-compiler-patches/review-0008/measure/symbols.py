"""symbols.py EXE EXE: functions whose instructions differ, addresses and branch targets removed, and how many moved by a multiple of 64."""
import re, subprocess, sys
def funcs(p):
    out, name = {}, None
    for l in subprocess.Popen(["/usr/bin/objdump", "-d", "--no-show-raw-insn", p], stdout=subprocess.PIPE, text=True).stdout:
        if m := re.match(r"([0-9a-f]+) <(.*)>:", l): name = re.sub(r"17h[0-9a-f]{16}E|\.llvm\.\d+|Cs[0-9A-Za-z]+_", "", m[2]); out.setdefault(name, []).append([int(m[1], 16), []])
        elif name and (m := re.match(r"\s*[0-9a-f]+:\s+(.*)", l)): out[name][-1][1].append(re.sub(r";.*|<.*?>|0x[0-9a-f]+|(?<![a-z0-9])-?\d+", "", m[1]).strip())
    return out
a, b = funcs(sys.argv[1]), funcs(sys.argv[2])
print("functions", sum(map(len, a.values())), sum(map(len, b.values())), "only in first", sorted(a.keys() - b.keys())[:8], "only in second", sorted(b.keys() - a.keys())[:8])
same = moved = 0; shift = {}
for k in a.keys() & b.keys():
    x, y = a[k], b[k]
    if [i[1] for i in x] == [i[1] for i in y]:
        for i, j in zip(x, y): same += 1; d = j[0] - i[0]; moved += d % 64 != 0; shift[d] = shift.get(d, 0) + 1
    else: print("differs", k[:200], [len(i[1]) for i in x], [len(i[1]) for i in y])
print("same instructions", same, "of those with another address modulo 64:", moved, "commonest shifts", sorted(shift.items(), key=lambda t: -t[1])[:6])
