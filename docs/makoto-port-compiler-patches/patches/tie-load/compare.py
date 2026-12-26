"""compare.py NAME TREE: files of adoption/NAME against TREE and against the output of compiler v3 (adoption/v3 of the steward)."""
import difflib, hashlib, pathlib, sys
W = pathlib.Path(__file__).parent; V3 = W.parent / "compiler/adoption/v3"; name, tree = sys.argv[1:]
sha = lambda b: hashlib.sha256(b).hexdigest(); out = W / "adoption" / name
files = sorted(p.relative_to(out) for p in out.rglob("*") if p.is_file())
print(len(files), "files; missing:", [str(p.relative_to(V3)) for p in V3.rglob("*") if p.is_file() and not (out / p.relative_to(V3)).exists()])
for what, get in [("compiler v3's output", lambda f: V3 / f), (f"checked in ({tree})", lambda f: W / tree / "crates" / f.parts[0] / "makoto" / pathlib.Path(*f.parts[1:]))]:
    ch = [f for f in files if get(f).read_bytes() != (out / f).read_bytes()]
    print(f"{len(ch)} differ from {what}")
    for f in ch:
        a, b = get(f).read_bytes(), (out / f).read_bytes(); path = f"crates/{f.parts[0]}/makoto/{'/'.join(f.parts[1:])}"
        d = "".join(difflib.unified_diff(a.decode().splitlines(True), b.decode().splitlines(True), "a/" + path, "b/" + path))
        print("  ", path, sha(a)[:16], "->", sha(b)[:16], f"{len(d.splitlines())} diff lines")
        if what.startswith("compiler"): print(d)
