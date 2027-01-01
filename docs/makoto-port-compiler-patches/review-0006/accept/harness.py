"""harness.py DRV OUT [--full] [--base BASE_DRV] [--jobs N]
Reviewer's acceptance checks of patch 0006 against one build of the driver. Prints one line for each failed check
and exits 1 if there is one. Reference for every value: the source semantics written out below in Rust (`want_*`), the
C export of the same function, and the interpreter on a sample."""
import argparse, itertools, json, os, pathlib, random, re, subprocess, sys
sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).parent))
import cases

ap = argparse.ArgumentParser()
ap.add_argument("drv"); ap.add_argument("out"); ap.add_argument("--full", action="store_true")
ap.add_argument("--base"); ap.add_argument("--no-run", action="store_true")
ap.add_argument("--allow-clear-pair", action="store_true", help="the known defect of the base: a marked pair has entries")
a = ap.parse_args()
out = pathlib.Path(a.out).resolve(); out.mkdir(parents=True, exist_ok=True)
failed = []
def check(name, ok, detail=""):
    if not ok:
        failed.append(name); print(f"FAIL {name} {str(detail)[:400]}", flush=True)
    return ok
def drv(tool, *args, stdin=None):
    r = subprocess.run([tool, *map(str, args)], input=stdin, capture_output=True, text=True)
    if r.returncode: raise SystemExit(f"FAIL driver {args} {r.stderr[:500]}")
    return r.stdout
def emit(tool, name, source):
    path = out / f"{name}.mkt"; path.write_text(source)
    return json.loads(drv(tool, "emit", path))
LAZY = re.compile(r"(?:^[ \t]*#\[[^\n]*\]\n)*^[ \t]*pub fn lazy_ordering_.*?^\}\n", re.M | re.S)
def without(entries): return {k: LAZY.sub("", v) for k, v in entries.items()}
counts = dict(positive=0, near=0, still=0, corpus=0)

# 1. What is emitted, for which programs.
src = cases.positive_source(); E = emit(a.drv, "positive", src); R = E["release"]
if "error" in R: raise SystemExit("FAIL emission " + R["error"])
symbol = {}
for name, ty, res, bias in cases.positives():
    s = f"makoto_1r_4main_{name}"; code = R["rust_inline"].get(s, ""); symbol[name] = s; counts["positive"] += 1
    head = f"pub fn lazy_ordering_{s}(v0: {ty}, v2: {ty}, tails: Option<impl FnOnce() -> ({ty}, {ty})>) -> ::core::cmp::Ordering {{"
    check(f"signature {name}", code.count(head) == 1 and code.count("lazy_ordering_") == 1, code)
    check(f"selecting entry {name}", code.count(f"pub fn ordering_{s}(v0: {ty}, v2: {ty}, tails: Option<({ty}, {ty})>)") == 1)
check("no inline Rust in checked mode", not E["checked"]["rust_inline"])
near = {}
for name, source in cases.NEAR.items():
    j = emit(a.drv, "near_" + name, source); near[name] = j; counts["near"] += 1
    text = json.dumps(j)
    check(f"near miss {name}", "lazy_ordering_" not in text)
GOOD = cases.B + cases.K + cases.p(cases.GOOD)
(out / "good.mkt").write_text(GOOD)
for fn, flag in [("rank", "partial"), ("rank", "clear"), ("rank", "trait"), ("pair", "partial"), ("pair", "trait")]:
    j = drv(a.drv, "coremut", out / "good.mkt", fn, flag, '{"requires":[],"ensures":[]}'); counts["near"] += 1
    check(f"near miss {fn} {flag}", "lazy_ordering_" not in j)
for name, source in cases.STILL.items():
    j = emit(a.drv, "still_" + name, source); counts["still"] += 1
    check(f"kept {name}", "lazy_ordering_" in json.dumps(j))
clear = "lazy_ordering_" in json.dumps(emit(a.drv, "clear_pair", cases.CLEAR_PAIR))
if clear and not a.allow_clear_pair: check("near miss marked pair", False, "a #[clear_registers] pair has the entry")

# 2. Nothing else changes against the base compiler.
if a.base:
    todo = [("positive", src)] + [("near_" + k, v) for k, v in cases.NEAR.items()] + [("still_" + k, v) for k, v in cases.STILL.items()]
    for name, source in todo:
        old = json.loads(drv(a.base, "emit", out / f"{name}.mkt")); new = json.loads(drv(a.drv, "emit", out / f"{name}.mkt"))
        for mode in ("release", "checked"):
            o, n = old[mode], new[mode]
            if "error" in o or "error" in n: check(f"same refusal {name}", o == n); continue
            check(f"same C {name} {mode}", (o["source"], o["header"], o["arm64"], o["metal"]) == (n["source"], n["header"], n["arm64"], n["metal"]))
            if name == "near_clear_rank" and not clear:  # 0007 is applied: a caller of a marked function has no inline Rust
                check(f"marked callee {mode}", n["rust_inline"] == {}); continue
            check(f"only the entry is new {name} {mode}", o["rust_inline"] == without(n["rust_inline"]))
            if name.startswith("near_"): check(f"same inline {name} {mode}", o["rust_inline"] == n["rust_inline"])
if a.no_run or failed: print(f"{len(failed)} failed, {counts}"); sys.exit(bool(failed))

# 3. The interpreter against the source semantics evaluated here.
random.seed(20261223)
def limits(ty):
    bits = {"usize": 64}.get(ty) or int(ty[1:]); signed = ty[0] == "i"
    return (-(1 << bits - 1), (1 << bits - 1) - 1) if signed else (0, (1 << bits) - 1)
def semantics(a_, b_, c_, d_, bias):
    x, y = (b_, d_) if a_ == c_ else (a_, c_)
    return bias - 1 if x < y else bias if x == y else bias + 1
interp = 0
for i, (name, ty, res, bias) in enumerate(cases.positives()):
    lo, hi = limits(ty)
    if (res, bias) not in (("u8", 1), ("u32", 2)): continue
    edge = [lo, lo + 1, hi // 2, hi // 2 + 1, hi - 1, hi]
    vs = [tuple(random.choice(edge + [random.randint(lo, hi)]) for _ in range(4)) for _ in range(400)]
    vs = [(p, q, p if j % 2 else r, q if j % 7 == 0 else s) for j, (p, q, r, s) in enumerate(vs)]
    got = drv(a.drv, "interp", out / "positive.mkt", name, stdin="\n".join(" ".join(map(str, v)) for v in vs) + "\n").split()
    interp += len(vs)
    check(f"interpreter {name}", got == [str(semantics(*v, bias)) for v in vs])

# 4. C export, source semantics and all inline entries.
(out / "lib.c").write_text(R["source"])
def ok(cmd):
    r = subprocess.run(list(map(str, cmd)), capture_output=True, text=True)
    return check("build " + " ".join(map(str, cmd))[:60], r.returncode == 0, r.stderr[-1500:])
if not ok(["cc", "-std=c11", "-O2", "-fno-strict-aliasing", "-fwrapv", "-c", out / "lib.c", "-o", out / "lib.o"]): sys.exit(1)
rust = ["#![allow(improper_ctypes, dead_code, unused)]", "use std::cmp::Ordering;", "use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};"]
rust += [f"mod m_{n} {{ {code} }} use m_{n}::*;" for n, code in ((n, R["rust_inline"][symbol[n]].replace("// Generated", "\n// Generated")) for n in symbol)]
rust.append('unsafe extern "C" {'); 
rust += [f'  #[link_name = "{symbol[n]}"] fn c_{n}(a: {t}, b: {t}, c: {t}, d: {t}) -> {r};' for n, t, r, _ in cases.positives()]
rust.append("}")
rust.append((pathlib.Path(__file__).parent / "support.rs").read_text())
main = []
for n, ty, res, bias in cases.positives():
    s = symbol[n]; bits = 64 if ty == "usize" else int(ty[1:])
    rust.append(f"checks!({n}, {ty}, {res}, {bias}, c_{n}, {s}, ordering_{s}, lazy_ordering_{s});")
    main.append(f'if pick("{n}") {{ {n}::structured(seed); {n}::closures(); }}')
    if res == "u8" and bias == 1:
        if bits == 8: main.append(f'if pick("{n}") {{ if full {{ {n}::all_quads(); }} else {{ {n}::all_heads(); }} }}')
        if bits == 16 and a.full: main.append(f'if pick("{n}") {{ {n}::all_heads16(); {n}::all_tails16(); }}')
rust.append("fn main() { let full = std::env::args().nth(1).as_deref() == Some(\"full\"); let part: usize = std::env::args().nth(2).map_or(0, |x| x.parse().unwrap());\n"
            "let parts: usize = std::env::args().nth(3).map_or(1, |x| x.parse().unwrap()); let seed = 0x243f6a8885a308d3u64;\n"
            "std::panic::set_hook(Box::new(|_| {}));\n"
            "let mut k = 0usize; let mut last = String::new(); let mut pick = |n: &str| { if last != n { k += 1; last = n.to_string(); } (k - 1) % parts == part };\n"
            + "\n".join(main) + "\nreport(); }")
(out / "case.rs").write_text("\n".join(rust))
for level in ([0, 3] if not a.full else [3]):
    if not ok(["rustc", "--edition=2024", f"-Copt-level={level}", "-Coverflow-checks=on", "-Cdebug-assertions=on", "-Clink-arg=" + str(out / "lib.o"), "-o", out / f"case{level}", out / "case.rs"]): sys.exit(1)
    parts = 8 if a.full else 4
    ps = [subprocess.Popen([out / f"case{level}", "full" if a.full else "fast", str(i), str(parts)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) for i in range(parts)]
    total = 0
    for i, q in enumerate(ps):
        so, se = q.communicate()
        if check(f"run opt-level {level} part {i}", q.returncode == 0, so[-600:] + se[-600:]): total += int(re.search(r"cases (\d+)", so)[1])
    print(f"opt-level {level}: {total} differential cases")
# 5. The entry alone builds without warnings on each edition and without std.
one = R["rust_inline"][symbol["q0_u8_u8_1"]]; lazy = LAZY.search(one)
if check("entry text", lazy):
    for edition in ("2018", "2021", "2024"):
        (out / "lint.rs").write_text("#![no_std]\n#![deny(warnings)]\nmod inner {\n" + lazy[0] + "}\n")
        ok(["rustc", f"--edition={edition}", "--crate-type=lib", "--emit=metadata", "-o", out / "lint.rmeta", out / "lint.rs"])
print(f"{len(failed)} failed, {counts}, interpreter cases {interp}"); sys.exit(bool(failed))
