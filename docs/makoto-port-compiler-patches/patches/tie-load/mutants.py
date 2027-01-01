"""mutants.py TREE TARGET OUT [ID...]: apply one change at a time to a disposable copy TREE of the patched compiler and run the tests.
Each mutant is killed when a test fails (a mutant that does not compile is reported as such). The file is restored after each run."""
import os, pathlib, re, subprocess, sys, json
tree, target, out = map(pathlib.Path, sys.argv[1:4]); only = sys.argv[4:]
O, R = "crates/makoto-cgen/src/scalar_order.rs", "crates/makoto-cgen/src/rust_inline.rs"
lazy = '        code.line("let order = v0.cmp(&v2);");\n        code.line("let Some(tails) = tails else { return order; };");\n        code.line("if order.is_ne() { return order; }");\n'
M = [
 # the emitted entry
 ("E1 no return for unequal first words", O, '        code.line("if order.is_ne() { return order; }");\n', ""),
 ("E2 returns on a tie instead", O, "if order.is_ne() { return order; }", "if order.is_eq() { return order; }"),
 ("E3 reads the last words before the test", O, lazy + '        code.line("let (v1, v3) = tails();");\n', lazy.replace('        code.line("if order', '        code.line("let (v1, v3) = tails();");\n        code.line("if order')),
 ("E4 last words exchanged", O, "let (v1, v3) = tails();", "let (v3, v1) = tails();"),
 ("E5 first words exchanged", O, '"let order = v0.cmp(&v2);"', '"let order = v2.cmp(&v0);"'),
 ("E6 no last words means equal", O, "else { return order; };", "else { return ::core::cmp::Ordering::Equal; };"),
 ("E7 last words decide alone", O, '        code.line("v1.cmp(&v3)");', '        code.line("v1.cmp(&v3).then(order).reverse()");'),
 ("E8 only greater returns early", O, "if order.is_ne() { return order; }", "if order.is_gt() { return order; }"),
 ("E9 only less returns early", O, "if order.is_ne() { return order; }", "if order.is_lt() { return order; }"),
 ("E10 reads twice", O, "Option<impl FnOnce() -> ({t}, {t})>) -> ::core::cmp::Ordering\"\n        ));\n        code.line(\"let order", "Option<impl FnMut() -> ({t}, {t})>) -> ::core::cmp::Ordering\"\n        ));\n        code.line(\"let order"),
 ("E11 warns when unused", O, '        code.line("#[inline(always)]");\n        code.line("#[allow(dead_code)]");\n        code.begin(&format!(\n            "pub fn lazy_', '        code.line("#[inline(always)]");\n        code.begin(&format!(\n            "pub fn lazy_'),
 ("E12 last words not compared", O, '        code.line("v1.cmp(&v3)");', '        code.line("v1.cmp(&v1).then(v3.cmp(&v3))");'),
 # where it is emitted
 ("S1 never emitted", R, "        order.emit_lazy_tail(&mut code, name);\n", ""),
 ("S2 replaces the selecting entry", R, "        order.emit_optional_tail(&mut code, name);\n", ""),
 ("S3 also for a one-word order", R, "        order.emit_ordering(&mut code, name);\n", "        order.emit_ordering(&mut code, name);\n        order.emit_lazy_tail(&mut code, name);\n"),
 # the recognizer that the entry depends on
 ("R1 any guard operands", O, "binary(eq, BinOp::Eq, Copy(LocalId(0)), Copy(LocalId(2)))? != LocalId(4)", "!matches!(&eq.kind, Let { dst: LocalId(4), rv: Rvalue::Binary { op: BinOp::Eq, .. } })"),
 ("R2 guard is an inequality", O, "binary(eq, BinOp::Eq, Copy(LocalId(0)), Copy(LocalId(2)))?", "binary(eq, BinOp::Ne, Copy(LocalId(0)), Copy(LocalId(2)))?"),
 ("R3 any arguments of a call", O, "        && actual.as_slice() == args.map(|arg| Arg::Value(Copy(arg)))\n", "        && args.len() == actual.len()\n"),
 ("R4 another function in the other arm", O, "    if rank_call(different, [LocalId(0), LocalId(2)], LocalId(7))? != id {", "    if rank_call(different, [LocalId(0), LocalId(2)], LocalId(7)).is_none() {"),
 ("R5 other arm unchecked", O, "    if rank_call(different, [LocalId(0), LocalId(2)], LocalId(7))? != id {", "    if different.is_empty() {"),
 ("R6 folded keys", O, "(!order.reverse_low && f.locals", "(f.locals"),
 ("R7 any body length", O, "let [eq, branch, ret] = body else { return None };\n    if f.params.len() != 4\n        || f.locals.len() != 8", "let [.., eq, branch, ret] = body else { return None };\n    if f.params.len() != 4"),
 ("R8 any number of parameters", O, "    if f.params.len() != 4\n        || f.locals.len() != 8\n", "    if f.params.len() < 4\n        || f.locals.len() < 8\n"),
 ("R9 any middle rank", O, "let same = binary(eq, BinOp::Eq, Copy(x), Copy(y))?;", "let same = match &eq.kind { Let { dst, rv: Rvalue::Binary { .. } } => *dst, _ => return None };"),
 ("R10 any test of the rank", O, "let less = binary(lt, BinOp::Lt, Copy(x), Copy(y))?;", "let less = match &lt.kind { Let { dst, rv: Rvalue::Binary { .. } } => *dst, _ => return None };"),
]
env = dict(os.environ, CARGO_TARGET_DIR=str(target)); res = {}
def run(args, log):
    r = subprocess.run(["cargo", "test", "--locked", "--offline", "--no-fail-fast", *args], cwd=tree, env=env, capture_output=True, text=True)
    (out / log).write_text(r.stdout + r.stderr); t = r.stdout + r.stderr
    if "could not compile" in t: return "does not compile"
    f = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", t, re.M)))
    return [x.split("::")[-1] for x in f] if r.returncode else "pass"
out.mkdir(parents=True, exist_ok=True)
for name, file, old, new in M:
    i = name.split()[0]
    if only and i not in only: continue
    p = tree / file; s = p.read_text(); assert s.count(old) == 1, (name, s.count(old))
    if i == "E10":
        k = '        code.line("let (v1, v3) = tails();");\n'; t = s.replace(old, new).replace('let Some(tails) = tails else', 'let Some(mut tails) = tails else').replace(k, '        code.line("tails();");\n' + k)
    else: t = s.replace(old, new)
    p.write_text(t)
    try:
        a = run(["-p", "makoto-cgen", "--lib", "scalar_order"], f"{i}-cgen.log")
        b = run(["-p", "kamotsu", "--test", "word_order"], f"{i}-word_order.log") if i[0] != "R" else "not run"
    finally: p.write_text(s)
    res[name] = [a, b]; print(f"{name} | cgen: {a} | word_order: {b}", flush=True)
(out / "result.json").write_text(json.dumps(res, indent=1))
