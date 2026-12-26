#!/usr/bin/env python3
"""Aggregate the full-suite rerun. For each case: the median over processes of
the paired CPU ratio on P cores (CORE lines with core=P), the median control on
P cores, and the KERNEL ratio over all pairs. Usage: analyze.py [shipping|established]"""
import math
import re
import sys
from collections import defaultdict
from pathlib import Path
from statistics import median

B = Path(__file__).resolve().parent
profile = sys.argv[1] if len(sys.argv) > 1 else 'shipping'
family = dict(line.split() for line in open(B / 'harness-full-families.txt'))


def fields(line):
    return dict(m.groups() for m in re.finditer(r'(\w+)=(\S+)', line))


p_ratio, p_ctl, all_ratio, all_ctl = (defaultdict(list) for _ in range(4))
for line in open(B / f'harness-full-{profile}.txt'):
    if line.startswith('KERNEL'):
        f = fields(line)
        case = line.split()[1]
        all_ratio[case].append(float(f['cpu_ratio']))
        all_ctl[case].append(float(f['control_ratio']))
    elif line.startswith('CORE'):
        f = fields(line)
        case = line.split()[1]
        if f['core'] == 'P' and int(f['pairs']) >= 8:
            p_ratio[case].append(float(f['cpu_ratio']))
            c = float(f['control_ratio'])
            if c == c:
                p_ctl[case].append(c)

rows = []
for case in all_ratio:
    use_p = len(p_ratio[case]) >= 3
    r = median(p_ratio[case]) if use_p else median(all_ratio[case])
    c = median(p_ctl[case]) if use_p and p_ctl[case] else median(all_ctl[case])
    rows.append((case, r, c, len(p_ratio[case]), use_p))


def gm(v):
    return math.exp(sum(map(math.log, v)) / len(v))


ratios = [r for _, r, _, _, _ in rows]
ctls = [c for _, _, c, _, _ in rows]
print(f"{profile}: {len(rows)} cases; ratio from P-core pairs in {sum(u for *_, u in rows)}, from all pairs in {sum(not u for *_, u in rows)}")
print(f"geometric mean {gm(ratios):.3f}, median {median(ratios):.3f}, range {min(ratios):.3f}-{max(ratios):.3f}")
print(f"controls: geometric mean {gm(ctls):.3f}, range {min(ctls):.3f}-{max(ctls):.3f}, outside 0.98-1.02: {sum(c < 0.98 or c > 1.02 for c in ctls)}")
for lo, hi in [(0, 0.90), (0.90, 0.95), (0.95, 0.98), (0.98, 1.02), (1.02, 1.05), (1.05, 1.10), (1.10, 1.5), (1.5, 99)]:
    print(f"  {lo:.2f}-{hi:.2f}: {sum(lo <= r < hi for r in ratios)}")
real_low = [(c, r, k) for c, r, k, _, _ in rows if r < 0.98 and abs(k - 1) <= 0.02 and (1 - r) > 2 * abs(k - 1)]
print(f"below 0.98 with a control within 2% and less than half the shortfall: {len(real_low)}")

fams = defaultdict(list)
for case, r, c, n, u in rows:
    fams[family.get(case, '?').split('::')[-1]].append((case, r, c))
print("\n| Test | Cases | Geometric mean | Lowest | Highest | Below 0.98 | Above 1.02 |")
print("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
for name, items in sorted(fams.items(), key=lambda kv: gm([r for _, r, _ in kv[1]])):
    v = [r for _, r, _ in items]
    print(f"| `{name}` | {len(v)} | {gm(v):.3f} | {min(v):.3f} | {max(v):.3f} | {sum(r < 0.98 for r in v)} | {sum(r > 1.02 for r in v)} |")
print("\nlowest 30 cases (ratio, control):")
for case, r, c, n, u in sorted(rows, key=lambda x: x[1])[:30]:
    print(f"  {case} {r:.3f} ({c:.3f}){'' if u else ' all pairs'}")

# The suite measures many small functions twice: through inline Rust (the form
# the bindings use) and through the C export (case names with a `c` token).
def is_c(case):
    return re.search(r'(^|_)c(_|$)', case) is not None


def level(case):
    t = family.get(case, '?').split('::')[-1].replace('bench_makoto_', '')
    return 'function' if re.search(r'(kernels|decisions|steps)$', t) else 'other'


def stats(label, items):
    v = [r for _, r, _ in items]
    if not v:
        return
    print(f"| {label} | {len(v)} | {gm(v):.3f} | {median(v):.3f} | {min(v):.3f}–{max(v):.3f} | "
          f"{sum(r < 0.95 for r in v)} | {sum(0.95 <= r < 0.98 for r in v)} | {sum(0.98 <= r <= 1.02 for r in v)} | "
          f"{sum(1.02 < r <= 1.05 for r in v)} | {sum(r > 1.05 for r in v)} |")


trip = [(c, r, k) for c, r, k, _, _ in rows]
print("\n| Cases | Count | Geometric mean | Median | Range | Below 0.95 | 0.95–0.98 | 0.98–1.02 | 1.02–1.05 | Above 1.05 |")
print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
stats("All", trip)
stats("Through the C export (`c` in the name)", [x for x in trip if is_c(x[0])])
stats("All others", [x for x in trip if not is_c(x[0])])
stats("Others: single functions (kernels, decisions, steps)", [x for x in trip if not is_c(x[0]) and level(x[0]) == 'function'])
stats("Others: walks, plans, pages, queries and named families", [x for x in trip if not is_c(x[0]) and level(x[0]) == 'other'])
print("\nlowest 40 cases not through the C export (ratio, control, test):")
for c, r, k in sorted([x for x in trip if not is_c(x[0])], key=lambda x: x[1])[:40]:
    print(f"  {c} {r:.3f} ({k:.3f}) {family.get(c, '?').split('::')[-1].replace('bench_makoto_', '')}")
