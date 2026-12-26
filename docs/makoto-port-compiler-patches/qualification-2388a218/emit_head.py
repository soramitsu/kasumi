"""Emit offset and page with v3a, v3 and the release build of src-head. makotoc proves the package first."""
import importlib.util, json, pathlib, subprocess, sys, tempfile, hashlib
W = pathlib.Path("/private/tmp/claude-501/s/929253801893/scratchpad/compiler"); K = W / "kasumi/crates"
def load(p):
    s = importlib.util.spec_from_file_location("regen", p); m = importlib.util.module_from_spec(s); s.loader.exec_module(m); return m
q = load(K / "kasumi-query/makoto/regenerate.py"); s = load(K / "kasumi-store/makoto/regenerate.py")
for c in ("ref-head", "v3a", "v3"):
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t); out = W / "adoption" / f"emit-{c}"; out.mkdir(exist_ok=True)
        q.package(q.HERE / "offset", t / "offset"); q.package(s.HERE / "pages", t / "pages")
        for n in ("offset", "pages"):
            e = json.loads(subprocess.check_output([W / c / "makotoc", "emit-c", "--library-json", "--release", t / n], stderr=subprocess.DEVNULL))
            (out / f"{n}.c").write_text(e["source"]); print(c, n, hashlib.sha256(e["source"].encode()).hexdigest(), flush=True)
