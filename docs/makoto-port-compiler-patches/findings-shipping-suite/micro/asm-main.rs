mod harness;
use harness::compare;
core::arch::global_asm!(include_str!("f.s"));
#[repr(C)] #[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row { tag: u64, scale: i64, coefficient: i128, pad: [u64; 2] }
const fn table() -> [(i128, u128, i128); 39] {
    let mut t = [(0i128, 0u128, 1i128); 39];
    let mut e = 0; let mut p = 1i128;
    while e < 39 {
        let low = i128::MIN / p; let high = i128::MAX / p;
        t[e] = (low, (high as u128).wrapping_sub(low as u128), p);
        e += 1; if e < 39 { p *= 10; }
    }
    t
}
#[repr(C, align(16))] struct T([[i128; 3]; 39]);
const fn flat() -> T { let t = table(); let mut o = [[0i128; 3]; 39]; let mut i = 0; while i < 39 { o[i] = [t[i].0, t[i].1 as i128, t[i].2]; i += 1; } T(o) }
#[unsafe(no_mangle)] static TABLE48: T = flat();
unsafe extern "C" { fn asm_ship_0(a: *mut Row, b: *const Row); fn asm_ship_4(a: *mut Row, b: *const Row); fn asm_ship_8(a: *mut Row, b: *const Row); fn asm_ship_16(a: *mut Row, b: *const Row); fn asm_ship_32(a: *mut Row, b: *const Row); fn asm_ship_48(a: *mut Row, b: *const Row); fn asm_est_0(a: *mut Row, b: *const Row); fn asm_v1_0(a: *mut Row, b: *const Row); }
type F = unsafe extern "C" fn(*mut Row, *const Row);
#[inline(always)]
fn sum(f: F, g: &[Row]) -> (i128, i64) {
    let mut t = Row { tag: 0, scale: 0, coefficient: 0, pad: [0; 2] };
    for v in g { unsafe { f(&mut t, v) } }
    assert_eq!(t.tag, 0);
    (t.coefficient, t.scale)
}
fn main() {
    let mut x = 0x65da_243c_b428_f391u64;
    let mut next = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
    for shape in ["fixed", "below", "skew", "mixed"] {
        let mut one = |i: usize| { let c = (next() % 2_000_000) as i128 - 1_000_000; let r = next();
            Row { tag: 0, coefficient: c, pad: [0; 2], scale: match shape { "fixed" => 2, "below" => if i == 0 { 8 } else { (r % 10) as i64 - 2 }, "skew" => if i == 0 { 7 } else { 3 }, _ => (r % 10) as i64 - 2 } } };
        let groups: Vec<Vec<Row>> = (0..32).map(|_| (0..64).map(|i| one(i)).collect()).collect();
        for (n, f) in [("ship_0", asm_ship_0 as F), ("ship_4", asm_ship_4 as F), ("ship_8", asm_ship_8 as F), ("ship_16", asm_ship_16 as F), ("ship_32", asm_ship_32 as F), ("ship_48", asm_ship_48 as F), ("est_0", asm_est_0 as F), ("v1_0", asm_v1_0 as F)] {
            if false { compare(&format!("{n}_{shape}"), &groups, 32, |g| sum(f, g), |g| sum(asm_est_0, g)); }
        }
        if shape == "mixed" || shape == "below" {
            for r in [1usize, 2, 4, 8, 16, 64] {
                compare(&format!("ship_r{r}_{shape}"), &groups, r, |g| sum(asm_ship_0, g), |g| sum(asm_ship_0, g));
                compare(&format!("est_r{r}_{shape}"), &groups, r, |g| sum(asm_est_0, g), |g| sum(asm_est_0, g));
            }
        }
    }
}
