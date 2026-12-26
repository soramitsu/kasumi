"""kregen.py ROOT TOOLS SAVE CRATE MODULE [--write]: run the package's own regenerate.py (its main, unchanged) from the copy
ROOT with the compilers in TOOLS first on PATH. Before the script removes its temporary directory, keep the lock file, the
release artefacts and the complete makotoc output in SAVE/MODULE, and check that the script used the compilers in TOOLS."""
import hashlib, importlib.util, os, pathlib, shutil, subprocess, sys, tempfile, time
root, tools, save = map(pathlib.Path, sys.argv[1:4]); crate, module = sys.argv[4:6]; write = sys.argv[6:]
os.environ["PATH"] = f"{tools}:{os.environ['PATH']}"
sha = lambda b: hashlib.sha256(b).hexdigest()
script = root / f"crates/{crate}/makoto/regenerate.py"
spec = importlib.util.spec_from_file_location("regen", script); m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
flags = {"tuple": ["--tuples"], "cost": ["--counts"], "model": [], "pages": [], "directory": []}.get(module, [f"--{module}"])
to = save / module; shutil.rmtree(to, ignore_errors=True); to.mkdir(parents=True)
class Keep(tempfile.TemporaryDirectory):
    def __exit__(self, *a):
        work = pathlib.Path(self.name)
        try:
            for t in ("kamotsu", "makotoc"):
                print(f"RESULT {module} TOOL {t} {'same' if (work / t).read_bytes() == (tools / t).read_bytes() else 'OTHER COMPILER'}")
            f = work / "fitted"; r = (f / "target/release").resolve()
            for p in [f / "Kamotsu.lock", *(x for x in r.rglob("*") if x.is_file())]:
                if p.exists():
                    d = to / (p.name if p.parent == f else p.relative_to(r)); d.parent.mkdir(parents=True, exist_ok=True); shutil.copy(p, d)
            j = subprocess.run([work / "makotoc", "emit-c", "--library-json", "--release", "--inline-rust", f], capture_output=True)
            (to / "emit.json").write_bytes(j.stdout); print(f"RESULT {module} EMIT exit {j.returncode} {sha(j.stdout)}")
        except Exception as e: print(f"RESULT {module} KEEP FAILED {e!r}")
        return super().__exit__(*a)
tempfile.TemporaryDirectory = Keep
here = script.parent; before = {p: sha(p.read_bytes()) for p in here.rglob("*") if p.is_file()}
sys.argv = [str(script), *flags, *write]; t = time.time(); e = 0
try: m.main()
except SystemExit as x: e = x.code or 0; print(f"RESULT {module} SystemExit {str(e)[:1500]}")
except BaseException as x: e = 1; print(f"RESULT {module} {type(x).__name__}: {str(x)[:1500]}")
if write:
    for p in sorted(here.rglob("*")):
        if p.is_file() and "__pycache__" not in p.parts and before.get(p) != sha(p.read_bytes()): print(f"RESULT {module} WROTE {p.relative_to(root)} {before.get(p)} {sha(p.read_bytes())}")
print(f"RESULT {module} {'passed' if not e else 'FAILED'} {time.time() - t:.0f} s", flush=True); sys.exit(1 if e else 0)
