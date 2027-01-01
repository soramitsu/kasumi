"""caller.py BASE_INLINE NEW_INLINE OUT: the production call shape: one out-of-line caller per request that branches on the answer, as
`ranks_counts` in group_counts.rs. No test switch and no loop around the comparison itself. Builds with the toolchain in the current directory."""
import subprocess, sys
from pathlib import Path
from statistics import median
old, new, out = (Path(p) for p in sys.argv[1:4])
src = f"#[allow(unused)] mod old {{ {old.read_text()} }}\n#[allow(unused)] mod new {{ {new.read_text()} }}\n" + r'''
use std::{hint::black_box, time::Instant};
struct Key { field: String, _descending: bool }
struct Request { _collection: String, sort: Vec<Key>, limit: Option<usize> }
fn head(r: &Request) -> Option<&[u8]> { r.sort.first().map(|k| k.field.as_bytes()) }
macro_rules! caller { ($n:ident, |$r:ident| $e:expr) => {
    #[inline(never)] fn $n($r: &Request, work: &mut u64) -> bool { if $e { ranked(work) } else { documents(work) } } } }
// Two routes, as in the planner. Sharing their code lets the optimizer turn the branch into a select.
#[inline(never)] fn ranked(w: &mut u64) -> bool { *w += 1; true }
#[inline(never)] fn documents(w: &mut u64) -> bool { *w = w.rotate_left(3); false }
caller!(old, |r| old::prefix_makoto_6kasumi_7request_ranks(r.limit.is_some(), || head(r)));
caller!(new, |r| new::prefix_makoto_6kasumi_7request_ranks(r.limit.is_some(), || head(r)));
caller!(rust, |r| r.limit.is_none() || r.sort.first().is_some_and(|k| k.field.starts_with("/values/")));
fn time(f: fn(&Request, &mut u64) -> bool, v: &[Request]) -> f64 {
    let mut w = 1; let t = Instant::now();
    for _ in 0..400 { for r in v { black_box(f(black_box(r), &mut w)); } }
    black_box(w); t.elapsed().as_nanos() as f64 / (400 * v.len()) as f64
}
fn main() {
    let r = |s: Option<&str>, limit| Request { _collection: "orders".into(), sort: s.into_iter().map(|f| Key { field: f.into(), _descending: true }).collect(), limit };
    let kinds = [r(Some("/group/region"), None), r(None, Some(3)), r(Some("/group/region"), Some(3)), r(Some("/values/rows"), Some(3))];
    let copy = |q: &Request| Request { _collection: q._collection.clone(), sort: q.sort.iter().map(|k| Key { field: k.field.clone(), _descending: true }).collect(), limit: q.limit };
    let mut x = 1u64;
    for (i, name) in ["unlimited", "none", "group", "value", "mixed"].iter().enumerate() {
        let v: Vec<Request> = (0..1024).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; copy(&kinds[if i < 4 { i } else { (x >> 33) as usize % 4 }]) }).collect();
        for q in &v { let (mut a, mut b, mut c) = (1, 1, 1); let want = rust(q, &mut b); assert!(old(q, &mut a) == want && new(q, &mut c) == want && a == b && b == c); }
        let mut t: [Vec<f64>; 4] = Default::default();
        for k in 0..44 { for j in 0..4 { let j = (j + k) % 4; let d = time([old, new, rust, rust][j], &v); if k >= 4 { t[j].push(d); } } }
        let m = t.map(|mut v| { v.sort_by(f64::total_cmp); v[v.len() / 2] });
        println!("{name} {:.3} {:.3} {:.3} {:.3}", m[0], m[1], m[2], m[3]);
    }
}
'''
out.mkdir(exist_ok=True); (out / "caller.rs").write_text(src)
for profile, flags in (("shipping", ["-Copt-level=3", "-Ccodegen-units=1", "-Clto=thin"]), ("established", ["-Copt-level=3", "-Ccodegen-units=16"])):
    exe = out / f"caller-{profile}"
    subprocess.run(["rustc", "--edition=2024", "-Awarnings", *flags, out / "caller.rs", "-o", exe], check=True)
    runs = [[l.split() for l in subprocess.run([exe], capture_output=True, text=True, check=True).stdout.splitlines()] for _ in range(7)]
    print(f"{profile}: ns per call, medians of 7 processes (wall time)   before   after    Rust  Rust again")
    for rows in zip(*runs): print(f"  {rows[0][0]:10}" + " " * 42 + "".join(f"{median(float(r[i]) for r in rows):9.3f}" for i in range(1, 5)))
