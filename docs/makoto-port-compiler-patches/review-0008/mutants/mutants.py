"""mutants.py TREE TARGET_DIR [NAME...]: TREE is a private copy of the patched tree. Plants one mutant at a time, runs the
makoto-cgen predicate tests, then for a survivor the kamotsu test word_prefix. Restores the tree after each."""
import os, re, subprocess, sys
from pathlib import Path
tree, target, only = Path(sys.argv[1]), sys.argv[2], sys.argv[3:]
G, B, P = (tree / f"crates/makoto-cgen/src/{n}.rs" for n in ("guarded_predicate", "bounded_product", "predicate"))
M = [  # name, file, old, new (the occurrence is counted from 0)
 ("E01 no attribute on the comparison", G, 'code.line("#[inline]");', "", 0),
 ("E02 comparison inline(always)", G, 'code.line("#[inline]");', 'code.line("#[inline(always)]");', 0),
 ("E03 comparison inline(never) again", G, 'code.line("#[inline]");', 'code.line("#[inline(never)]");', 0),
 ("E04 comparison also cold", G, 'code.line("#[inline]");', 'code.line("#[inline]"); code.line("#[cold]");', 0),
 ("E05 little-endian key", G, "to_be_bytes", "to_le_bytes", 0),
 ("E06 native-endian key", G, "to_be_bytes", "to_ne_bytes", 0),
 ("E07 last chunk", G, "b.first_chunk::<{width}>()", "b.last_chunk::<{width}>()", 0),
 ("E08 short slice accepted", G, ".is_some_and(|h|", ".is_none_or(|h|", 0),
 ("E09 last byte ignored", G, "*h == {key}{ty}.to_be_bytes()", "h[..{width} - 1] == {key}{ty}.to_be_bytes()[..{width} - 1]", 0),
 ("E10 exact length required", G, "b.first_chunk", "b.len() == {width} && b.first_chunk", 0),
 ("E11 eager callback", G, "!v0 || v1().is_some_and(matches)", "v1().is_some_and(matches) || !v0", 0),
 ("E12 absent key accepted", G, "v1().is_some_and(matches)", "v1().is_none_or(matches)", 0),
 ("E13 flag inverted", G, '"!v0 || v1()', '"v0 || v1()', 0),
 ("E14 entry only inline", G, 'code.line("#[inline(always)]");', 'code.line("#[inline]");', 0),
 ("E15 second evaluation of the callback", G, "v1: impl FnOnce()", "v1: impl Fn()", 0),
 ("R01 zero key", G, "(key != 0\n", "(true\n", 0),
 ("R02 any flag literal", G, "literal(guard, 2, BinOp::Eq, 0, U8)? == 0", "literal(guard, 2, BinOp::Eq, 0, U8)? >= 0", 0),
 ("R03 any flag type", G, "(2, 6) if *ty(0) == Ty::Int(U8) =>", "(2, 6) =>", 0),
 ("R04 u8 word", G, "(U16 | U32 | U64)", "(U8 | U16 | U32 | U64)", 1),
 ("R05 u128 word", G, "(U16 | U32 | U64)", "(U16 | U32 | U64 | U128)", 1),
 ("R06 no u16 word", G, "(U16 | U32 | U64)", "(U32 | U64)", 1),
 ("R07 skip arm unchecked", G, "&& binding(skip, 3, Rvalue::Use(Const(ConstVal::Bool(true))))", "&& { let _ = skip; true }", 0),
 ("R08 stored result unchecked", G, "&& binding(save, 3, Rvalue::Use(local(4)))", "&& { let _ = save; true }", 0),
 ("R09 result tags unchecked", G, "&& byte_result(select, ret, 3, 5))", "&& { let _ = (select, ret); true })", 0),
 ("R10 comparison by >=", G, "literal(compare, 4, BinOp::Eq, 1, *word)?", "literal(compare, 4, BinOp::Ge, 1, *word)?", 0),
 ("R11 any return type", G, "f.ret != Ty::Int(U8)\n        ||", "", 0),
 ("R12 parameter modes unchecked", G, "p.mode != ParamMode::Value || ", "", 0),
 ("R13 keys without the top bit only", G, "(key != 0\n", "(key != 0 && key < 1 << (word.bits() - 1)\n", 0),
 ("R14 compared operand unchecked", G, "&& *lhs == local(arg) ", "&& { let _ = (lhs, arg); true } ", 0),
 ("R15 literal destination unchecked", G, "(*id == LocalId(dst) && ", "({ let _ = (id, dst); true } && ", 0),
 ("R16 literal type unchecked", G, "&& kind == ty)", "&& { let _ = (kind, ty); true })", 0),
 ("R17 number of locals unchecked", G, "(2, 6) if", "(2, _) if", 0),
 ("R18 tag of the true arm unchecked", P, "binding(yes, result, byte(1)) && ", "({ let _ = yes; true }) && ", 0),
 ("R19 branch condition unchecked", B, "(*cond == local(flag)).then_some", "({ let _ = (cond, flag); true }).then_some", 0),
]
env = {**os.environ, "CARGO_TARGET_DIR": target}
def test(*a):
    r = subprocess.run(["cargo", "test", "--locked", "--offline", *a], cwd=tree, env=env, capture_output=True, text=True)
    out = r.stdout + r.stderr
    if r.returncode and "test result" not in out: return "BUILD FAILED " + (re.findall(r"^error.*", out, re.M) or [out[-300:]])[0]
    return re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M)
for name, file, old, new, nth in M:
    if only and name.split()[0] not in only: continue
    text = file.read_text(); parts = text.split(old)
    if len(parts) <= nth + 1: print(f"{name}: PATTERN NOT FOUND"); continue
    file.write_text(old.join(parts[:nth + 1]) + new + old.join(parts[nth + 1:]))
    try:
        got = test("-p", "makoto-cgen", "--lib", "predicate")
        if isinstance(got, str): print(f"{name}: {got}", flush=True); continue
        short = [g.rsplit("::", 1)[1] for g in got]
        if short: print(f"{name}: killed by makoto-cgen {', '.join(short)}", flush=True); continue
        got = test("-p", "kamotsu", "--test", "word_prefix")
        print(f"{name}: " + (got if isinstance(got, str) else "killed by kamotsu word_prefix only" if got else "SURVIVES makoto-cgen predicate tests and word_prefix"), flush=True)
    finally: file.write_text(text)
