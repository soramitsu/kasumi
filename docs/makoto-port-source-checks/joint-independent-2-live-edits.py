"""Do the source scripts of a tree refuse my hostile edits?
usage: live-edits.py TREE WORK EDITS.py OUT ID...
Every script of SOURCE_CHECKS in check.py runs with --check, as check.py runs it: first on the unchanged tree, then with all edits
together (a script that passes there refuses none of them), then each script that failed there with each edit alone."""
import importlib.util, os, queue, re, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
SRC, WORK, EDITS, OUT = map(Path, sys.argv[1:5]); IDS = sys.argv[5:]
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('edits', EDITS); m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
edits = {e[0]: e for e in m.EDITS if e[0] in IDS}
assert list(edits) == IDS, (list(edits), IDS)
check = (SRC / 'verification/lean/check.py').read_text()
names = re.findall(r"'(\w+)'", check[check.index('SOURCE_CHECKS = ('):check.index('def check_binaries')])
RUN = 'import runpy, sys; sys.path.insert(0, sys.argv[1]); del sys.argv[:2]; runpy.run_path(sys.argv[0], run_name="__main__")'
out = OUT.open('w')
def log(*a): print(*a, file=out, flush=True)
N = 6
def tree(k): return WORK / f'l{k}'
def copy(k): subprocess.run(['rsync', '-a', '--delete', f'{SRC}/', f'{tree(k)}/'], check=True)
def apply(k, ids):
    done, no = [], []
    for i in ids:
        text, bad = {}, None
        for path, before, after in edits[i][3]:
            p = tree(k) / path
            s = text[p] if p in text else p.read_text() if p.exists() else ''
            if before and s.count(before) != 1: bad = f'{path}: {s.count(before)} places'; break
            text[p] = s.replace(before, after) if before else s + after
        if bad: no.append((i, bad)); continue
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
        r = subprocess.run(['nice', '-n', '10', sys.executable, '-I', '-X', f'pycache_prefix={b}', '-c', RUN, str(lean / 'scripts'), str(lean / 'scripts' / f'{name}.py'), '--check'], cwd=lean, capture_output=True, text=True)
    return r.returncode, (r.stderr.strip().splitlines() or r.stdout.strip().splitlines() or [''])[-1][:300]
WORK.mkdir(exist_ok=True)
free = queue.Queue()
for k in range(N): copy(k); free.put(k)
def on(name, ids=None):
    k = free.get()
    try:
        if ids:
            ok, no = apply(k, ids); assert ok == ids, no
        r = run(k, name)
        if ids: undo(k)
        return r
    finally: free.put(k)
log('start', time.strftime('%F %H:%M:%S'), 'load', os.getloadavg()[0], 'scripts', len(names), 'edits', *IDS)
with ThreadPoolExecutor(N) as pool:
    plain = list(pool.map(lambda n: (n, *on(n)), names))
    bad = [n for n, rc, _ in plain if rc]
    for n, rc, why in plain:
        if rc: log('UNCHANGED TREE REFUSED', n, '|', why)
    log('unchanged tree:', sum(1 for _, rc, _ in plain if not rc), 'of', len(names), 'pass', time.strftime('%H:%M:%S'))
    for k in range(N): done, left = apply(k, IDS)
    log('together:', *done, '| cannot stand together:', left)
    together = list(pool.map(lambda n: (n, *on(n)), [n for n in names if n not in bad]))
    failing = [n for n, rc, _ in together if rc]
    log('with all edits:', len(together) - len(failing), 'pass; refused by', *failing, time.strftime('%H:%M:%S'))
    for k in range(N): undo(k)
    jobs = [(i, n) for i in done for n in failing] + [(i, n) for i, _ in left for n in names if n not in bad]
    seen = {}
    for (i, n), (rc, why) in zip(jobs, pool.map(lambda j: on(j[1], [j[0]]), jobs)):
        if rc: seen.setdefault(i, []).append(f'{n}: {why}')
for i in IDS: log('REFUSED ' if i in seen else 'ACCEPTED', i, f'[{edits[i][1]}]', edits[i][2], *('\n           ' + s for s in seen.get(i, [])))
log('end', time.strftime('%F %H:%M:%S'))
