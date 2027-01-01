"""summary.py DIR : every case of a campaign, from performance-core pairs only.
A process counts for a case if at least 8 of its timed pairs AND at least 4 of its control pairs ran wholly on performance
cores. A case needs three such processes, else it is unresolved. There is no fallback to all cores.
Ratios are Rust / Makoto (above 1: the port is faster): CPU time, cycles, retired instructions, each the median over the processes.
Direction: "faster" or "slower" only if every process but at most one (none, below five processes) lies on that side of 1 and
the median is farther from 1 than the control of any process. Otherwise "-": the control or the processes can explain it."""
import re, sys, json, math
from collections import defaultdict
from pathlib import Path
from statistics import median, geometric_mean
d = Path(sys.argv[1]); case = defaultdict(list); seen = defaultdict(int); loads = []; files = 0; bad = []
for p in sorted(d.glob('*-[0-9]*.txt')):
    text = p.read_text(errors='replace'); files += 1
    if 'exit 0' not in text or 'test result: ok. 1 passed' not in text: bad.append(p.name); continue
    loads += [float(x) for x in re.findall(r'^load \{ ([\d.]+)', text, re.M)]
    for l in text.splitlines():
        m = re.match(r'(?:test \S+ \.\.\. )?(KERNEL|CORE) (\S+) (.*)', l)
        if not m: continue
        v = dict(x.split('=') for x in m[3].split() if '=' in x)
        if m[1] == 'KERNEL': seen[m[2]] += 1
        elif v['core'] == 'P' and int(v['pairs']) >= 8 and int(v['control_pairs']) >= 4:
            case[m[2]].append({k: float(v[k]) for k in ('cpu_ratio', 'cycle_ratio', 'control_ratio', 'cpu_makoto_ns', 'cpu_rust_ns', 'makoto_instructions', 'rust_instructions')} | {'pairs': int(v['pairs'])})
print(f'{files} files, failed: {bad}, load {min(loads):.0f} to {max(loads):.0f}')
rows = {}
for n in seen:
    c = case[n]
    if len(c) < 3: print(f'{n} UNRESOLVED: only {len(c)} of {seen[n]} processes have enough performance-core pairs'); rows[n] = None; continue
    f = lambda k: [x[k] for x in c]
    r, k = f('cpu_ratio'), f('control_ratio'); m = median(r); i = median([x['rust_instructions'] / x['makoto_instructions'] for x in c])
    off = max(abs(math.log(x)) for x in k); miss = 1 if len(r) >= 5 else 0
    side = 'faster' if sum(x <= 1 for x in r) <= miss and math.log(m) > off else 'slower' if sum(x >= 1 for x in r) <= miss and -math.log(m) > off else '-'
    rows[n] = (m, side, median(f('cycle_ratio')), i)
    print(f"{n} cpu={m:.3f} [{min(r):.3f} {max(r):.3f}] cycles={median(f('cycle_ratio')):.3f} instructions={i:.3f} control={median(k):.3f} [{min(k):.3f} {max(k):.3f}] processes={len(r)}/{seen[n]} port_ns={median(f('cpu_makoto_ns')):.1f} rust_ns={median(f('cpu_rust_ns')):.1f} instr={median(f('makoto_instructions')):.0f}/{median(f('rust_instructions')):.0f} {side}")
groups = defaultdict(list)
for n, r in rows.items():
    parts = re.sub(r'_\d+x\d+(?=_|$)', '', n).split('_')
    for g in {'_'.join(parts[:i]) for i in (2, 3, 4, 5)}: groups[g].append(r)
print()
for g, l in sorted(groups.items()):
    v = [r for r in l if r]
    if len(l) > 1 and v:
        print(f"GROUP {g} cases={len(l)} cpu={geometric_mean([r[0] for r in v]):.3f} cycles={geometric_mean([r[2] for r in v]):.3f} instructions={geometric_mean([r[3] for r in v]):.3f} faster={sum(r[1] == 'faster' for r in v)} slower={sum(r[1] == 'slower' for r in v)} no_direction={sum(r[1] == '-' for r in v)} unresolved={len(l) - len(v)} below_1={sum(r[0] < 1 for r in v)}")
