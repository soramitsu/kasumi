"""kregen.py ROOT OUT TOOLS MODULE: run one package's whole regeneration (format check, proofs and examples, mutation
controls, native tests, release, verify, locked rebuild, emission) from the copy ROOT with the compilers in TOOLS and
compare every returned file with the one in ROOT. Writes only below OUT. Same method as cgen/snap/kregen.py of the last round."""
import hashlib, importlib.util, os, pathlib, sys, tempfile, time
root, out, tools = map(pathlib.Path, sys.argv[1:4]); module = sys.argv[4]
os.environ["PATH"] = f"{tools}:{os.environ['PATH']}"
crate = "kasumi-store" if module == "pages" else "kasumi-query"
spec = importlib.util.spec_from_file_location("regen", root / f"crates/{crate}/makoto/regenerate.py")
m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
sha = lambda b: hashlib.sha256(b).hexdigest()
t = time.time()
try:
    with tempfile.TemporaryDirectory() as tmp:
        r = {m.OUTPUT: m.regenerate(pathlib.Path(tmp))} if module == "pages" else m.regenerate(pathlib.Path(tmp), module)
        for tool in ("kamotsu", "makotoc"):
            assert (pathlib.Path(tmp) / tool).read_bytes() == (tools / tool).read_bytes(), "another compiler was used"
    for name, data in r.items():
        data = data.encode() if isinstance(data, str) else data
        old = m.HERE / name; before = old.read_bytes() if old.exists() else b""
        to = out / crate / name; to.parent.mkdir(parents=True, exist_ok=True); to.write_bytes(data)
        print(f"RESULT {module} FILE crates/{crate}/makoto/{name} {'same' if before == data else 'CHANGED'} {sha(before) if old.exists() else '-'} {sha(data)}", flush=True)
    print(f"RESULT {module} passed {time.time() - t:.0f} s", flush=True)
except BaseException as e:
    print(f"RESULT {module} FAILED {time.time() - t:.0f} s {type(e).__name__}: {str(e)[:1500]}", flush=True); sys.exit(1)
