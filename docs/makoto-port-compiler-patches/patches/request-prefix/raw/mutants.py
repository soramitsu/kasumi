"""mutants.py TREE TARGET OUT [ID...]: apply one change at a time to a disposable copy TREE of the patched compiler and run the tests
of this patch: the makoto-cgen tests whose names contain `predicate` and kamotsu word_prefix. The file is restored after each run."""
import os, pathlib, re, subprocess, sys, json
tree, target, out = map(pathlib.Path, sys.argv[1:4]); only = sys.argv[4:]
G = "crates/makoto-cgen/src/guarded_predicate.rs"
hint = 'code.line("#[inline]");'
cmp_ = '"b.first_chunk::<{width}>().is_some_and(|h| *h == {key}{ty}.to_be_bytes())"'
tail = 'code.line("!v0 || v1().is_some_and(matches)");'
M = [
 # the change itself
 ("A1 comparison forced out of line again", hint, 'code.line("#[inline(never)]");'),
 ("A2 comparison always inlined", hint, 'code.line("#[inline(always)]");'),
 ("A3 no hint", hint, ""),
 ("A4 comparison marked cold", hint, 'code.line("#[cold]");'),
 ("A5 hint before the entry too", hint, hint + '\n                ' + hint),
 # the emitted entry
 ("E1 little-endian key", cmp_, cmp_.replace("to_be_bytes", "to_le_bytes")),
 ("E2 native-endian key", cmp_, cmp_.replace("to_be_bytes", "to_ne_bytes")),
 ("E3 last bytes compared", cmp_, cmp_.replace("first_chunk", "last_chunk")),
 ("E4 short slices accepted", cmp_, cmp_.replace("is_some_and(", "is_none_or(")),
 ("E5 comparison inverted", cmp_, cmp_.replace("*h ==", "*h !=")),
 ("E6 slices must have the exact length", cmp_, cmp_.replace('"b.first', '"b.len() == {width} && b.first')),
 ("E7 slices must be longer", cmp_, cmp_.replace('"b.first', '"b.len() > {width} && b.first')),
 ("E8 flag inverted", tail, tail.replace("!v0", "v0")),
 ("E9 missing slice accepted", tail, tail.replace("is_some_and", "is_none_or")),
 ("E10 callback always called", tail, 'code.line("let hit = v1().is_some_and(matches);");\n                code.line("!v0 || hit");'),
 ("E11 flag ignored", tail, tail.replace("!v0 || ", "let _ = v0; ")),
 ("E12 first byte not compared", cmp_, cmp_.replace("*h ==", "h[1..] ==").replace("to_be_bytes()", "to_be_bytes()[1..]")),
 # the recognizer that the entry depends on
 ("R1 zero key accepted", "(key != 0\n                && ", "(true\n                && "),
 ("R2 any flag literal", "literal(guard, 2, BinOp::Eq, 0, U8)? == 0", "literal(guard, 2, BinOp::Eq, 0, U8)? >= 0"),
 ("R3 taken arm unchecked", "binding(skip, 3, Rvalue::Use(Const(ConstVal::Bool(true))))", "(true || binding(skip, 3, Rvalue::Use(Const(ConstVal::Bool(true)))))"),
 ("R4 results unchecked", "&& byte_result(select, ret, 3, 5))", "&& (true || byte_result(select, ret, 3, 5)))"),
 ("R5 word compared by an inequality", "let key = literal(compare, 4, BinOp::Eq, 1, *word)?;", "let key = literal(compare, 4, BinOp::Eq, 1, *word).or_else(|| literal(compare, 4, BinOp::Ge, 1, *word))?;"),
 ("R6 any flag type", "(2, 6) if *ty(0) == Ty::Int(U8) =>", "(2, 6) =>"),
]
env = dict(os.environ, CARGO_TARGET_DIR=str(target)); res = {}
def run(args, log):
    r = subprocess.run(["cargo", "test", "--locked", "--offline", "--no-fail-fast", *args], cwd=tree, env=env, capture_output=True, text=True)
    t = r.stdout + r.stderr; (out / log).write_text(t)
    if "could not compile" in t: return "does not compile"
    f = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", t, re.M)))
    return [x.split("::")[-1] for x in f] if r.returncode else "pass"
out.mkdir(parents=True, exist_ok=True); p = tree / G; s = p.read_text()
for name, old, new in M:
    i = name.split()[0]
    if only and i not in only: continue
    assert s.count(old) == 1, (name, s.count(old))
    p.write_text(s.replace(old, new))
    try:
        a = run(["-p", "makoto-cgen", "--lib", "predicate"], f"{i}-cgen.log")
        b = run(["-p", "kamotsu", "--test", "word_prefix"], f"{i}-word_prefix.log") if i in ("E6", "E10", "E12") else "not run"
    finally: p.write_text(s)
    res[name] = [a, b]; print(f"{name} | cgen: {a} | word_prefix: {b}", flush=True)
(out / "result.json").write_text(json.dumps(res, indent=1))
