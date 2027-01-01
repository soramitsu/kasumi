"""regen.py ROOT OUT TOOLS MODULE: run the package's own regenerate.py (format check, proofs, controls, native tests, release, verify,
locked rebuild, emission) from the private copy ROOT with the compilers in TOOLS. Writes below OUT only; compares with ROOT's files."""
import hashlib, importlib.util, os, pathlib, sys, tempfile, time
root, out, tools = map(lambda p: pathlib.Path(p).resolve(), sys.argv[1:4]); module = sys.argv[4]
os.environ["PATH"] = f"{tools}:{os.environ['PATH']}"; sys.dont_write_bytecode = True
one = {"pages": "kasumi-store", "directory": "kasumi-kv", "blocks": "kasumi-frozen-run"}
crate = one.get(module, "kasumi-query")
spec = importlib.util.spec_from_file_location("regen", root / f"crates/{crate}/makoto/regenerate.py")
m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
sha = lambda b: hashlib.sha256(b).hexdigest()
t = time.time()
try:
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        r = {m.OUTPUT: m.regenerate(tmp)} if module in one else m.regenerate(tmp, module)
        assert all((tmp / x).read_bytes() == (tools / x).read_bytes() for x in ("kamotsu", "makotoc"))
    for name, data in sorted(r.items()):
        data = data.encode() if isinstance(data, str) else data
        old = m.HERE / name; before = old.read_bytes() if old.exists() else b""
        to = out / crate / name; to.parent.mkdir(parents=True, exist_ok=True); to.write_bytes(data)
        print(f"RESULT {module} FILE {crate}/{name} {'same' if before == data else 'CHANGED'} {sha(before)} {sha(data)}", flush=True)
    print(f"RESULT {module} passed {time.time() - t:.0f} s", flush=True)
except BaseException as e:
    print(f"RESULT {module} FAILED {time.time() - t:.0f} s {type(e).__name__}: {str(e)[:800]}", flush=True); sys.exit(1)
