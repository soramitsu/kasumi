#!/bin/bash
# accept.sh BASE_TREE PATCHED_TREE WORK [CORE_DIR]
# Reviewer's acceptance checks for patch 0008. BASE_TREE lacks it, PATCHED_TREE has it; both are only read. All output goes
# to WORK, a private absolute directory. CORE_DIR optionally holds Core programs (*.json) whose complete output is compared.
# Exit 0: all checks passed.
set -euo pipefail
base=$(cd "$1" && pwd); new=$(cd "$2" && pwd); work=$3; core=${4:-}
case $work in /*) ;; *) echo "WORK must be absolute" >&2; exit 2;; esac
mkdir -p "$work/tmp" "$work/drv-src"; export TMPDIR=$work/tmp
cat > "$work/drv-src/main.rs" <<'RUST'
//! emit SRC: release and checked output. interp SRC FN < cases. core DIR: output of each Core program.
use makoto_cgen::{emit_library_bundle, target::Target, Mode};
use makoto_core::{FnId, Program, Ty};
use makoto_front::{check_linked_package_as, LanguageProfile, Options};
use makoto_interp::{Interpreter, Outcome, Value};
use serde_json::{json, Value as J};
fn bundle(p: &Program, mode: Mode) -> J {
    let modules = p.fns.iter().map(|f| f.name.module.to_string()).collect();
    match emit_library_bundle(p, mode, &modules, Target::Portable) {
        Ok(b) => json!({"source": b.source, "header": b.header, "rust_inline": b.rust_inline, "arm64": b.arm64, "metal": b.metal}),
        Err(e) => json!({"error": format!("{e:?}")}),
    }
}
fn both(p: &Program) -> J { json!({"release": bundle(p, Mode::Release), "checked": bundle(p, Mode::Checked)}) }
fn load(path: &str) -> Program {
    let src = std::fs::read(path).unwrap();
    let options = Options { package: "review".into(), granted: None };
    check_linked_package_as(LanguageProfile::V0_2, &[("src/main.mkt", &src)], &options, &[])
        .unwrap_or_else(|d| { eprintln!("FRONT {d:?}"); std::process::exit(3) }).program
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a[0].as_str() {
        "emit" => println!("{}", both(&load(&a[1]))),
        "core" => {
            let mut names: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).collect();
            names.sort();
            for n in names {
                let text = std::fs::read_to_string(&n).unwrap();
                let mut d = serde_json::Deserializer::from_str(&text);
                d.disable_recursion_limit();
                let p: Program = serde::Deserialize::deserialize(&mut d).unwrap_or_else(|e| panic!("{n:?} {e}"));
                println!("{}", json!({"name": n.file_name().unwrap().to_str().unwrap(), "out": both(&p)}));
            }
        }
        "interp" => {
            let p = load(&a[1]);
            let i = p.fns.iter().position(|f| f.name.name == a[2]).unwrap();
            let f = &p.fns[i];
            let inputs: Vec<_> = std::io::read_to_string(std::io::stdin()).unwrap().lines().map(|l| {
                (l.split(' ').zip(&f.params).map(|(w, q)| match f.locals[q.local.index()].ty {
                    Ty::Int(t) => Value::Int(w.parse().unwrap(), t), _ => panic!() }).collect::<Vec<_>>(), Vec::new())
            }).collect();
            for r in Interpreter::new(&p).unwrap().run_function_batch(FnId(i as u32), &inputs).unwrap() {
                match r.outcome { Outcome::Returned(Value::Int(n, _)) => println!("{n}"), o => println!("{o:?}") }
            }
        }
        _ => panic!("usage"),
    }
}
RUST
driver() { mkdir -p "$work/drv-$1/src"; cp "$work/drv-src/main.rs" "$work/drv-$1/src/"; cp "$2/Cargo.lock" "$work/drv-$1/"
  { printf '[package]\nname = "drv"\nversion = "0.0.0"\nedition = "2021"\n[workspace]\n[dependencies]\n'
    for c in cgen core front interp; do echo "makoto-$c = { path = \"$2/crates/makoto-$c\" }"; done
    printf 'serde_json = { version = "1", features = ["unbounded_depth"] }\nserde = "1"\n[profile.release]\nopt-level = 1\n'; } > "$work/drv-$1/Cargo.toml"
  (cd "$work/drv-$1" && CARGO_TARGET_DIR=$work/target-$1 cargo build -q --release --offline) || exit 2; }
driver base "$base"; driver new "$new"
cat > "$work/harness.py" <<'PY'
import json, random, subprocess, sys
from pathlib import Path
work, core = Path(sys.argv[1]), sys.argv[2]
BASE, NEW = (str(work / f"target-{t}/release/drv") for t in ("base", "new"))
OLD_LINE, NEW_LINE = "    #[inline(never)]\n    fn matches(b: &[u8]) -> bool {\n", "    #[inline]\n    fn matches(b: &[u8]) -> bool {\n"
random.seed(0x0008)
def drv(tool, *a, **k):
    r = subprocess.run([tool, *a], capture_output=True, text=True, **k)
    if r.returncode: sys.exit(f"{a}: {r.stderr[-2000:]}")
    return r.stdout
def only_the_hint(old, new):
    """The outputs agree except for the attribute, once in each prefix entry. Returns the number of entries."""
    n = 0
    for mode in old:
        o, p = dict(old[mode]), dict(new[mode]); ro, rp = o.pop("rust_inline", {}), p.pop("rust_inline", {})
        assert o == p, "C, header or other output differs"
        assert ro.keys() == rp.keys(), "a different set of inline functions"
        for k in ro:
            entry = "pub fn prefix_" in ro[k]; n += entry
            assert ro[k].count(OLD_LINE) == entry and rp[k].count(NEW_LINE) == entry, k
            assert ro[k].replace(OLD_LINE, NEW_LINE) == rp[k], f"{k} differs elsewhere"
            assert not entry or "inline(never)" not in rp[k], k
    return n
# 1. Keys of each width, in functions whose names and modules have nothing in common.
KEYS = []
for w in (2, 4, 8):
    top = 1 << 8 * w
    ks = [1, 0xff, 0x80, top - 1, top >> 1, top >> 8, 0x0100, int.from_bytes(b"/values/"[:w]), int.from_bytes(b"zz" * (w // 2)),
          int.from_bytes(bytes(range(1, w + 1))), top - 0x100] + [random.randrange(1, top) for _ in range(4)]
    KEYS += [(w, k) for k in dict.fromkeys(ks)]
src = "fn main() {}\n"
names = []
for i, (w, k) in enumerate(KEYS):
    f, a, b = (f"probe{i}", "flag", "x") if i % 3 else (f"zorn{i}_lemma", "q", "rho"); names.append(f)
    src += f"pub fn {f}({a}: u8, {b}: u{8*w}) -> u8 {{ if {a} == 0 || {b} == {k} {{ 1 }} else {{ 0 }} }}\n"
(work / "keys.mkt").write_text(src)
old, new = (json.loads(drv(t, "emit", str(work / "keys.mkt"))) for t in (BASE, NEW))
assert only_the_hint(old, new) == len(KEYS), "every key gets the entry"
print(f"text: {len(KEYS)} guarded prefixes differ from the base in the attribute only; C and headers are identical")
# 2. Neighbours of the recognized form: identical output, no entry.
near = []
for w in (8, 16, 32, 64, 128):
    for sign in "ui":
        t = f"{sign}{w}"
        for flag in ("u8", "u16", "i8"):
            near += [(t, flag, e) for e in ("f == 0 || x == 5", "f == 1 || x == 5", "f != 0 || x == 5", "f == 0 && x == 5", "x == 5 || f == 0",
                "f == 0 || x == 0", "f == 0 || x != 5", "f == 0 || x <= 5", "f == 0 || 5 == x", "f == 0 || x == 5 || x == 6", "f == 0", "x == 5")]
src = "fn main() {}\n" + "".join(f"pub fn n{i}(f: {fl}, x: {t}) -> u8 {{ if {e} {{ 1 }} else {{ 0 }} }}\n" for i, (t, fl, e) in enumerate(near))
extra = ["pub fn q{i}(x: u{w}, y: u{w}, f: u8) -> u8 {{ if f == 1 && x <= y / 3 {{ 1 }} else {{ 0 }} }}", "pub fn q{i}(x: u{w}, f: u8, y: u{w}) -> u8 {{ if x >= 2 && x <= 9 && f == 0 && y != 0 {{ 1 }} else {{ 0 }} }}",
         "pub fn q{i}(f: u8, x: u{w}) -> u8 {{ if f == 0 || x == 5 {{ 0 }} else {{ 1 }} }}", "pub fn q{i}(f: u8, x: u{w}) -> u8 {{ if f == 0 || x == 5 {{ 1 }} else {{ 2 }} }}", "pub fn q{i}(f: u8, x: u{w}) -> u16 {{ if f == 0 || x == 5 {{ 1 }} else {{ 0 }} }}",
         "pub fn q{i}(f: u8, x: u{w}, z: u8) -> u8 {{ if f == 0 || x == 5 {{ 1 }} else {{ 0 }} }}", "pub fn q{i}(f: u8, x: u{w}) -> bool {{ f == 0 || x == 5 }}"]
src += "".join(e.format(i=10 * j + n, w=w) + "\n" for j, w in enumerate((16, 32, 64)) for n, e in enumerate(extra))
(work / "near.mkt").write_text(src)
o, p = (json.loads(drv(t, "emit", str(work / "near.mkt"))) for t in (BASE, NEW))
def entries(x): return sorted(k.rsplit("n", 1)[1] for k, v in x["release"]["rust_inline"].items() if "pub fn prefix_" in v)
want = sorted(str(i) for i, (t, fl, e) in enumerate(near) if t in ("u16", "u32", "u64") and fl == "u8" and e == "f == 0 || x == 5")
assert only_the_hint(o, p) == len(want) and entries(o) == entries(p) == want, entries(p)
print(f"text: {len(near) + 3 * len(extra)} neighbours: {len(want)} get the entry (u16, u32, u64 with a u8 flag), the same ones as in the base")
if core:
    a, b = (drv(t, "core", core).splitlines() for t in (BASE, NEW)); assert len(a) == len(b)
    n = hit = inl = 0
    for x, y in zip(a, b):
        x, y = json.loads(x), json.loads(y); assert x["name"] == y["name"]
        inl += len(x["out"]["release"].get("rust_inline", {})); hit += only_the_hint(x["out"], y["out"]) > 0; n += 1
    print(f"text: {n} Core programs with {inl} inline definitions: {hit} contain a prefix entry and differ in the attribute only, the others are identical")
# 3. The interpreter on the zero word, the key, its neighbours and random words, with every flag.
runs = 0
for f, (w, k) in zip(names, KEYS):
    words = [0, k, (k + 1) % (1 << 8 * w), k - 1] + [k ^ 1 << b for b in range(8 * w)] + [random.randrange(1 << 8 * w) for _ in range(8)]
    cases = [(g, x) for x in words for g in (0, 1, 2, 127, 128, 255)] + [(g, x) for g in range(256) for x in (0, k)]
    out = drv(NEW, "interp", str(work / "keys.mkt"), f, input="".join(f"{g} {x}\n" for g, x in cases)).split()
    assert out == [str(int(g == 0 or x == k)) for g, x in cases], f; runs += len(cases)
print(f"interpreter: {runs} calls agree with the oracle")
# 4. Differential: patched entry, base entry, both scalar Rust functions, the C export and a bytewise oracle.
rust = r"""
use std::{hint::black_box, panic::{catch_unwind, AssertUnwindSafe}};
unsafe extern "C" { fn mmap(a: *mut u8, n: usize, p: i32, f: i32, d: i32, o: i64) -> *mut u8; fn mprotect(a: *mut u8, n: usize, p: i32) -> i32; }
struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15); let mut z = self.0;
    z = (z ^ z >> 30).wrapping_mul(0xbf58476d1ce4e5b9); z = (z ^ z >> 27).wrapping_mul(0x94d049bb133111eb); z ^ z >> 31 } }
fn oracle(flag: bool, s: Option<&[u8]>, key: &[u8]) -> bool {
    if !flag { return true; }
    let Some(s) = s else { return false };
    if s.len() < key.len() { return false; }
    for i in 0..key.len() { if s[i] != key[i] { return false; } }
    true
}
const PAGE: usize = 1 << 16;
fn guarded() -> &'static mut [u8] { unsafe {
    let p = mmap(std::ptr::null_mut(), 2 * PAGE, 3, 0x1002, -1, 0); assert!(p as isize != -1);
    assert_eq!(mprotect(p.add(PAGE), PAGE, 0), 0); std::slice::from_raw_parts_mut(p, PAGE) } }
macro_rules! check { ($name:literal, $t:ty, $new:path, $old:path, $new1:path, $old1:path, $c:path, $key:expr, $page:expr, $total:expr) => {{
    const KEY: &[u8] = &$key; const W: usize = KEY.len();
    assert_eq!(W, size_of::<$t>());
    #[inline(never)] fn new_call(f: bool, s: Option<&[u8]>) -> bool { $new(f, || s) }
    #[inline(never)] fn branch(f: bool, s: Option<&[u8]>, a: &mut [u32; 2]) { if $new(f, || s) { a[1] += 1 } else { a[0] += 1 } }
    let mut n = 0u64; let mut arms = [0u32; 2]; let mut yes = 0u32;
    let mut one = |s: Option<&[u8]>| {
        let mut word: $t = 0;
        if let Some(b) = s { if b.len() >= W { for i in 0..W { word = (word << 8) | b[i] as $t; } } }
        for flag in [false, true] {
            let want = oracle(flag, s, KEY);
            let (mut a, mut b) = (0, 0);
            let got = $new(flag, || { a += 1; s });
            let was = $old(flag, || { b += 1; s });
            assert!(got == want && was == want && a == flag as i32 && b == a, "{} {flag} {s:?}: {got} {was} {want}, calls {a} {b}", $name);
            assert_eq!(new_call(black_box(flag), black_box(s)), want, "{} {flag} {s:?}", $name);
            branch(flag, s, &mut arms); yes += want as u32;
            for g in if flag { [1u8, 2, 128, 255] } else { [0; 4] } {
                assert_eq!($new1(g, word), want as u8); assert_eq!($old1(g, word), want as u8);
                assert_eq!(unsafe { $c(g, word) }, want as u8, "{} C {g} {word}", $name);
            }
            n += 1;
        }
    };
    one(None);
    let mut buf = [0u8; 32];
    for fill in [0u8, 255, KEY[0]] { buf.fill(fill); buf[..W].copy_from_slice(KEY); for l in 0..=W + 9 { one(Some(&buf[..l])); } }
    for l in 0..=W + 9 { one(Some(&[0u8; 32][..l])); one(Some(&[255u8; 32][..l])); }
    // Every value of every byte position, at the lengths around the position and the width, over every start alignment.
    for p in 0..W { for v in 0..=255u8 { let off = v as usize % 8; let mut b = [v; 40]; b[off..off + W].copy_from_slice(KEY); b[off + p] = v;
        for l in [p, p + 1, W - 1, W, W + 1, W + 9] { one(Some(&b[off..off + l])); } } }
    if W == 2 { for x in 0..=65535u16 { let b = [(x >> 8) as u8, x as u8, KEY[0]]; for l in 0..4 { one(Some(&b[..l])); } } }
    let mut r = Rng(0x0008 + $total);
    for p in 0..W { for q in 0..p { for _ in 0..32 { buf[..W].copy_from_slice(KEY); buf[p] ^= r.next() as u8; buf[q] ^= r.next() as u8; one(Some(&buf[..W + (r.next() % 3) as usize])); } } }
    for (i, b) in KEY.iter().rev().enumerate() { buf[i] = *b; } one(Some(&buf[..W]));
    let randoms = RANDOMS;
    for _ in 0..randoms { let x = r.next(); let keep = (x % (W as u64 + 1)) as usize; let l = ((x >> 8) % 20) as usize; let off = (x >> 16) as usize % 8;
        let mut b = [0u8; 40]; for c in b.chunks_mut(8) { c.copy_from_slice(&r.next().to_le_bytes()); } b[off..off + keep].copy_from_slice(&KEY[..keep]); one(Some(&b[off..off + l])); }
    // Slices that end at an unreadable page: no form may read past the slice.
    for l in 0..=W + 8 { for flip in 0..=W { let s = &mut $page[PAGE - l..]; for (i, b) in s.iter_mut().enumerate() { *b = if i < W { KEY[i] ^ (i == flip) as u8 } else { 7 }; } one(Some(s)); } }
    assert_eq!(arms[1], yes); assert_eq!(arms[0] as u64 + yes as u64, n);
    // One loop over many slices, where the comparison is copied into the loop.
    let rows: Vec<Option<Vec<u8>>> = (0..5000).map(|_| { let x = r.next(); let mut v = KEY.to_vec(); v.extend([1, 2, 3]);
        match x % 5 { 0 => return None, 1 => v.truncate((x >> 8) as usize % (W + 3)), 2 => v[(x >> 8) as usize % W] ^= 1 << (x >> 16) % 8, _ => {} } Some(v) }).collect();
    for flag in [false, true] { let flag = black_box(flag);
        let want = rows.iter().filter(|s| oracle(flag, s.as_deref(), KEY)).count();
        assert_eq!(rows.iter().filter(|s| $new(flag, || s.as_deref())).count(), want); assert_eq!(rows.iter().filter(|s| $old(flag, || s.as_deref())).count(), want);
        assert_eq!(rows.iter().position(|s| !$new(flag, || s.as_deref())), rows.iter().position(|s| !oracle(flag, s.as_deref(), KEY))); n += rows.len() as u64; }
    // A panic of the callback passes through, only when the callback is wanted, and what it owns is dropped once.
    let owned = std::rc::Rc::new(()); let o = owned.clone();
    assert!($new(false, move || { let _o = &o; panic!("unused") })); assert_eq!(std::rc::Rc::strong_count(&owned), 1); let o = owned.clone();
    let e = catch_unwind(AssertUnwindSafe(|| $new(true, move || { let _o = &o; std::panic::panic_any(41u8) }))).unwrap_err();
    assert_eq!(e.downcast_ref(), Some(&41u8)); assert_eq!(std::rc::Rc::strong_count(&owned), 1);
    $total += n;
}}; }
"""
calls = ""; ext = ""
sym = {}
for k in new["release"]["rust_inline"]:
    for f in names:
        if k.endswith(f"{len(f)}{f}") or k.endswith(f"_{f}"): sym[f] = k
for i, (f, (w, k)) in enumerate(zip(names, KEYS)):
    s = sym[f]
    for m, x in (("new", new), ("old", old)): rust += f"#[allow(unused)] mod {m}{i} {{ {x['release']['rust_inline'][s]} }}\n"
    ext += f"pub fn {s}(f: u8, x: u{8*w}) -> u8;\n"
    calls += f'check!("{f}", u{8*w}, new{i}::prefix_{s}, old{i}::prefix_{s}, new{i}::{s}, old{i}::{s}, c::{s}, {list(k.to_bytes(w))}, page, total);\n'
rust += f'mod c {{ unsafe extern "C" {{ {ext} }} }}\nfn main() {{ std::panic::set_hook(Box::new(|i| if i.payload().downcast_ref::<u8>().is_none() {{ eprintln!("{{i}}") }}));\nlet page = guarded(); let mut total = 0u64;\n{calls}println!("{{total}}"); }}\n'
(work / "lib.c").write_text(new["release"]["source"])
grand = 0
for level, flags, cc, randoms in (("0", [], "-O0", 5000), ("1", [], "-O1", 100000), ("2", [], "-O2", 100000), ("3", ["-Ccodegen-units=1"], "-O3", 1000000), ("3", ["-Ccodegen-units=16"], "-O3", 100000),
        ("3", ["-Cdebug-assertions=on", "-Coverflow-checks=on"], "-O2", 100000), ("3", ["-Ctarget-cpu=native"], "-O3", 100000), ("s", [], "-Os", 100000), ("z", [], "-Os", 100000)):
    (work / "diff.rs").write_text(rust.replace("RANDOMS;", f"{randoms};"))
    subprocess.run(["cc", "-std=c11", "-fwrapv", "-fno-strict-aliasing", cc, "-c", work / "lib.c", "-o", work / "lib.o"], check=True)
    b = subprocess.run(["rustc", "--edition=2024", "-Awarnings", f"-Copt-level={level}", *flags, f"-Clink-arg={work}/lib.o", work / "diff.rs", "-o", work / "diff"], capture_output=True, text=True)
    if b.returncode: sys.exit(b.stderr[-3000:])
    r = subprocess.run([work / "diff"], capture_output=True, text=True)
    if r.returncode: sys.exit(f"opt-level {level} {flags}: exit {r.returncode}\n{r.stderr[-3000:]}")
    grand += int(r.stdout); print(f"differential: opt-level {level} {' '.join(flags)} C {cc}: {int(r.stdout)} cases agree", flush=True)
print(f"differential: {grand} cases in all\nACCEPT: all checks passed")
PY
python3 -B "$work/harness.py" "$work" "$core"
