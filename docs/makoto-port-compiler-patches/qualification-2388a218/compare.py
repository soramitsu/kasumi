"""compare.py NAME...: files of adoption/NAME against the checked-in ones and against the last adoption run (kfout)."""
import difflib, hashlib, pathlib, sys
W = pathlib.Path(__file__).parent; OLD = pathlib.Path("/private/tmp/claude-501/s/487294313792/scratchpad/cgen/kfout")
sha = lambda b: hashlib.sha256(b).hexdigest()
for name in sys.argv[1:]:
    out = W / "adoption" / name; files = sorted(p.relative_to(out) for p in out.rglob("*") if p.is_file())
    changed = []; other = []
    for f in files:
        new = (out / f).read_bytes(); here = W / "kasumi/crates" / f.parts[0] / "makoto" / pathlib.Path(*f.parts[1:])
        if here.read_bytes() != new: changed.append((f, here.read_bytes(), new))
        if (OLD / f).read_bytes() != new: other.append(f)
    lost = [p.relative_to(OLD) for p in OLD.rglob("*") if p.is_file() and not (out / p.relative_to(OLD)).exists()]
    print(f"{name}: {len(files)} files, {len(changed)} differ from the checked-in ones, {len(other)} differ from the last adoption run {other}, missing {lost}")
    to = W / "adoption" / f"changed-{name}"; to.mkdir(exist_ok=True)
    for f, a, b in changed:
        print("  crates/%s/makoto/%s\n    old %s\n    new %s" % (f.parts[0], "/".join(f.parts[1:]), sha(a), sha(b)))
        (to / f.name).write_bytes(b); (to / (f.name + ".diff")).write_text("".join(difflib.unified_diff(a.decode().splitlines(True), b.decode().splitlines(True), f"a/crates/{f.parts[0]}/makoto/{'/'.join(f.parts[1:])}", f"b/crates/{f.parts[0]}/makoto/{'/'.join(f.parts[1:])}")))
