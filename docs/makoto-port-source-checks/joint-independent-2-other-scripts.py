"""Which source scripts of check.py other than joint_table.py see the accepted hostile edits?
usage: other-scripts.py SRC WORK EDITS.py OUT
First all accepted edits stand in one copy together. A script that passes there sees none of them. For a script
that fails, each edit then stands alone. An edit that cannot stand beside the others is tried alone everywhere."""
import importlib.util, re, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
SRC, WORK, EDITS, OUT = map(Path, sys.argv[1:5])
spec = importlib.util.spec_from_file_location('edits', EDITS); m = importlib.util.module_from_spec(spec); sys.dont_write_bytecode = True
spec.loader.exec_module(m)
accepted = re.findall(r'^ACCEPTED (\S+)', Path(str(EDITS).replace('.py', '.txt')).read_text(), re.M)
edits = {e[0]: e for e in m.EDITS if e[0] in accepted}
assert len(edits) == len(accepted) == 50, (len(edits), len(accepted))
check = (SRC / 'verification/lean/check.py').read_text()
names = re.findall(r"'(\w+)'", check[check.index('SOURCE_CHECKS = ('):check.index('def check_binaries')])
names.remove('joint_table')
RUN = 'import runpy, sys; sys.path.insert(0, sys.argv[1]); del sys.argv[:2]; runpy.run_path(sys.argv[0], run_name="__main__")'
out = OUT.open('w')
def log(*a): print(*a, file=out, flush=True)
def tree(k): return WORK / f't{k}'
def copy(k):
    subprocess.run(['rsync', '-a', '--delete', '--exclude', 'target', '--exclude', '.lake', '--exclude', '/docs', '--exclude', 'benchmarks', '--exclude', '.git', f'{SRC}/', f'{tree(k)}/'], check=True)
    for e in edits.values():
        for path, *_ in e[3]:
            if (SRC / path).exists():
                (tree(k) / path).parent.mkdir(parents=True, exist_ok=True); shutil.copy2(SRC / path, tree(k) / path)
def apply(k, ids):
    done, no = [], []
    for i in ids:
        text, bad = {}, False
        for path, before, after in edits[i][3]:
            p = tree(k) / path
            s = text[p] if p in text else p.read_text() if p.exists() else ''
            if before and s.count(before) != 1: bad = True; break
            text[p] = s.replace(before, after) if before else s + after
        if bad: no.append(i); continue
        for p, s in text.items(): p.write_text(s)
        done.append(i)
    return done, no
def undo(k):
    for e in edits.values():
        for path, *_ in e[3]:
            if (SRC / path).exists(): shutil.copy2(SRC / path, tree(k) / path)
            else: (tree(k) / path).unlink(missing_ok=True)
def run(k, name):
    lean = tree(k) / 'verification/lean'
    with tempfile.TemporaryDirectory() as b:
        r = subprocess.run([sys.executable, '-I', '-X', f'pycache_prefix={b}', '-c', RUN, str(lean / 'scripts'), str(lean / 'scripts' / f'{name}.py'), '--check'], cwd=lean, capture_output=True, text=True)
    return r.returncode, (r.stderr.strip().splitlines() or r.stdout.strip().splitlines() or [''])[-1][:300]
N = 6
WORK.mkdir(exist_ok=True)
for k in range(N): copy(k)
log('start', time.strftime('%H:%M:%S'), 'scripts', len(names))
with ThreadPoolExecutor(N) as pool:
    # Without an edit all 124 passed in the first run, 21:07 to 21:26 (other-scripts-baseline.txt).
    plain = []
    for n, rc, why in plain:
        if rc: log('PLAIN FAILS', n, why)
    bad_plain = {n for n, rc, _ in plain if rc}
    left = None
    for k in range(N): done, left = apply(k, list(edits))
    log('together:', *done); log('alone:', *left)
    together = list(pool.map(lambda i: (names[i], *run(i % N, names[i])), range(len(names))))
failing = [n for n, rc, _ in together if rc and n not in bad_plain]
for n, rc, why in together:
    if rc: log('SEES SOMETHING', n, '|', why)
log('pass with all edits:', sum(1 for _, rc, _ in together if not rc))
jobs = [(i, n) for i in done for n in failing] + [(i, n) for i in left for n in names if n not in bad_plain]
groups = {}
for i, n in jobs: groups.setdefault(i, []).append(n)
import queue
free = queue.Queue()
for k in range(N): undo(k); free.put(k)
def one(i):
    k = free.get()
    try:
        ok, no = apply(k, [i]); assert ok == [i], i
        seen = [(n, why) for n in groups[i] for rc, why in [run(k, n)] if rc]
        undo(k)
    finally: free.put(k)
    log('EDIT', i, 'seen by' if seen else 'seen by no script', '; '.join(f'{n}: {why}' for n, why in seen))
with ThreadPoolExecutor(N) as pool: list(pool.map(one, groups))
log('end', time.strftime('%H:%M:%S'))
