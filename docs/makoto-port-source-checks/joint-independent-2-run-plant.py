"""Run the crate's tests with each planted defect.  usage: run-plant.py BINDIR DEFECTS.tsv OUT [IDS...]
Stage 1: the tests of the joint table (unit tests with `joint` in their name, joint_table, joint_calls).
Stage 2, for defects that stage 1 passes: every test binary of the crate, complete.
A crash or a run of more than 15 minutes counts as caught, and is named."""
import os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
bins, defects, out = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
only = set(sys.argv[4:])
rows = [l.split('\t') for l in defects.read_text().splitlines() if l.strip()]
rows = [r for r in rows if r[0].isdigit() and (not only or r[0] in only)]
names = sorted(p.name for p in bins.iterdir() if p.suffix == '' and os.access(p, os.X_OK) and p.is_file() and 'validate' not in p.name)
unit = 'kasumi_query'
assert {unit, 'joint_table', 'joint_calls'} <= set(names), names
CWD = Path('/private/tmp/claude-501/s/755064709818/scratchpad/m61check2/plant/crates/kasumi-query')
def run(n, name, *args):
    env = {**os.environ, 'PLANT': str(n), 'CARGO_MANIFEST_DIR': str(CWD), 'RUST_BACKTRACE': '0'}
    try: r = subprocess.run([str(bins / name), *args], env=env, cwd=CWD, capture_output=True, text=True, timeout=900, errors='replace')
    except subprocess.TimeoutExpired: return [f'{name}: more than 15 minutes'], 0
    passed = sum(int(m) for m in re.findall(r'^test result: \w+\. (\d+) passed', r.stdout, re.M))
    if r.returncode == 0: return [], passed
    failed = sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED', r.stdout, re.M)))
    if r.returncode < 0: failed.append(f'signal {-r.returncode}')
    return [f'{name}: {f}' for f in failed] or [f'{name}: exit {r.returncode}'], passed
f = out.open('a')
def one(row):
    n = int(row[0]); start = time.time()
    first = [run(n, unit, 'joint'), run(n, 'joint_table'), run(n, 'joint_calls')]
    failed, passed = sum((x for x, _ in first), []), sum(p for _, p in first)
    stage = 1
    if not failed:
        stage = 2
        rest = [run(n, name) for name in names]
        failed, passed = sum((x for x, _ in rest), []), sum(p for _, p in rest)
    print(f"{n}\t{'caught' if failed else 'SURVIVES'}\tstage {stage}\t{passed} passed, {len(failed)} failed\t{'; '.join(failed[:6])}\t{row[-1]}\t{time.time() - start:.0f} s", file=f, flush=True)
print('binaries', names, 'load', os.getloadavg(), file=f, flush=True)
one(['0', 'no defect'])
with ThreadPoolExecutor(4) as pool: list(pool.map(one, rows))
print('end', time.strftime('%H:%M:%S'), 'load', os.getloadavg(), file=f, flush=True)
