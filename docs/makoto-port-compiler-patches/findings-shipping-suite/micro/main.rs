mod harness;
use harness::compare;
#[allow(clippy::all, unused)]
mod gen_add { include!("add.rs"); }
#[allow(clippy::all, unused)]
mod gen_flat { include!("flat.rs"); }

pub enum Exact { Small { coefficient: i128, scale: i64 }, Big(Box<[u64; 4]>) }
impl Default for Exact { fn default() -> Self { Exact::Small { coefficient: 0, scale: 0 } } }

const POWERS: [i128; 39] = {
    let mut p = [1i128; 39];
    let mut e = 1;
    while e < 39 { p[e] = p[e - 1] * 10; e += 1; }
    p
};
fn rust_scaled(c: i128, e: i64) -> Option<i128> {
    let p = POWERS.get(usize::try_from(e).ok()?)?;
    c.checked_mul(*p)
}
trait A { fn add(a: i128, ae: i64, b: i128, be: i64) -> Option<i128>; }
struct Makoto; struct Flat; struct Rust;
macro_rules! gen_impl { ($t:ty, $f:path) => { impl A for $t {
    #[inline(always)]
    fn add(a: i128, ae: i64, b: i128, be: i64) -> Option<i128> {
        let mut o = (0u64, 0u64);
        ($f((a >> 64) as u64, a as u64, ae as u64, (b >> 64) as u64, b as u64, be as u64, &mut o.0, &mut o.1) == 1)
            .then_some((i128::from(o.0) << 64) | i128::from(o.1))
    }
} } }
gen_impl!(Makoto, gen_add::makoto_6kasumi_5exact_add);
gen_impl!(Flat, gen_flat::flat_add);
impl A for Rust {
    fn add(a: i128, ae: i64, b: i128, be: i64) -> Option<i128> {
        rust_scaled(a, ae).zip(rust_scaled(b, be)).and_then(|(l, r)| l.checked_add(r))
    }
}
#[inline(never)]
fn add_with<T: A>(this: &mut Exact, other: &Exact) {
    if let (Exact::Small { coefficient, scale }, Exact::Small { coefficient: c2, scale: s2 }) = (&*this, other) {
        let target = (*scale).max(*s2);
        if let Some(coefficient) = T::add(*coefficient, target - scale, *c2, target - s2) {
            *this = Exact::Small { coefficient, scale: target };
            return;
        }
    }
    *this = Exact::Big(Box::new([1; 4]));
}
/// The same step with the accumulator's scale loaded on its own, as in the shipping executable.
#[inline(never)]
fn add_sep<T: A>(this: &mut Exact, other: &Exact) {
    if let (Exact::Small { coefficient, scale }, Exact::Small { coefficient: c2, scale: s2 }) = (&*this, other) {
        let scale = unsafe { std::ptr::read_volatile(scale) };
        let target = scale.max(*s2);
        if let Some(coefficient) = T::add(*coefficient, target - scale, *c2, target - s2) {
            *this = Exact::Small { coefficient, scale: target };
            return;
        }
    }
    *this = Exact::Big(Box::new([1; 4]));
}
fn sum_sep<T: A>(g: &[Exact]) -> (i128, i64) {
    let mut t = Exact::default();
    for v in g { add_sep::<T>(&mut t, v); }
    match t { Exact::Small { coefficient, scale } => (coefficient, scale), Exact::Big(b) => (b[0] as i128, -9) }
}
fn sum<T: A>(g: &[Exact]) -> (i128, i64) {
    let mut t = Exact::default();
    for v in g { add_with::<T>(&mut t, v); }
    match t { Exact::Small { coefficient, scale } => (coefficient, scale), Exact::Big(b) => (b[0] as i128, -9) }
}

pub struct Key { pub field: String, pub descending: bool }
pub struct Request { pub limit: Option<usize>, pub pad: [u64; 14], pub sort: Vec<Key>, pub tail: [u64; 19] }
#[inline(always)]
fn prefix<'a, const INLINE: bool>(v0: bool, v1: impl FnOnce() -> Option<&'a [u8]>) -> bool {
    #[inline(never)]
    fn matches(b: &[u8]) -> bool { b.first_chunk::<8>().is_some_and(|h| *h == 3420028085488415535u64.to_be_bytes()) }
    if INLINE {
        return !v0 || v1().is_some_and(|b| b.first_chunk::<8>().is_some_and(|h| *h == 3420028085488415535u64.to_be_bytes()));
    }
    !v0 || v1().is_some_and(matches)
}
fn ranked<const INLINE: bool>(r: &Request) -> bool {
    prefix::<INLINE>(r.limit.is_some(), || r.sort.first().map(|k| k.field.as_bytes()))
}
fn ranked_rust(r: &Request) -> bool {
    r.limit.is_none() || r.sort.first().is_some_and(|k| k.field.starts_with("/values/"))
}

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    let mut x = 0x65da_243c_b428_f391u64;
    let mut next = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
    if only.is_empty() || only == "exact" {
        let coefficients: Vec<Vec<i128>> = (0..32).map(|_| (0..64).map(|_| (next() % 2_000_000) as i128 - 1_000_000).collect()).collect();
        let random: Vec<Vec<i64>> = (0..32).map(|_| (0..64).map(|_| (next() % 10) as i64 - 2).collect()).collect();
        for shape in ["fixed", "mixed", "below", "skew", "flip"] {
            let groups: Vec<Vec<Exact>> = (0..32).map(|g| (0..64).map(|i| {
                let scale = match shape {
                    "fixed" => 2,
                    "mixed" => random[g][i],
                    "below" => if i == 0 { 8 } else { random[g][i] },
                    "skew" => if i == 0 { 7 } else { 3 },
                    _ => if i == 0 { 3 } else { 7 },
                };
                Exact::Small { coefficient: coefficients[g][i], scale }
            }).collect()).collect();
            compare(&format!("sum_{shape}"), &groups, 32, |g| sum::<Makoto>(g), |g| sum::<Rust>(g));
            compare(&format!("sumflat_{shape}"), &groups, 32, |g| sum::<Flat>(g), |g| sum::<Rust>(g));
        }
    }
    if only == "sep" {
        for shape in ["fixed", "below", "skew", "mixed", "mixed_sorted", "mixed_top_first", "top_tenth", "top_half"] {
            let mut groups: Vec<Vec<(i128, i64)>> = (0..32).map(|_| (0..64).map(|i| {
                let c = (next() % 2_000_000) as i128 - 1_000_000;
                let r = next();
                (c, match shape {
                    "fixed" => 2,
                    "below" => if i == 0 { 8 } else { (r % 10) as i64 - 2 },
                    "skew" => if i == 0 { 7 } else { 3 },
                    "top_tenth" => if i == 0 || r % 10 == 0 { 7 } else { 3 },
                    "top_half" => if i == 0 || r % 2 == 0 { 7 } else { 3 },
                    "mixed_top_first" => if i == 0 { 7 } else { (r % 10) as i64 - 2 },
                    _ => (r % 10) as i64 - 2,
                })
            }).collect()).collect();
            if shape == "mixed_sorted" { for g in &mut groups { g.sort_by_key(|r| -r.1); } }
            let groups: Vec<Vec<Exact>> = groups.into_iter().map(|g| g.into_iter().map(|(coefficient, scale)| Exact::Small { coefficient, scale }).collect()).collect();
            for (n, set) in [("32", &groups[..]), ("1", &groups[..1])] {
                compare(&format!("sep{n}_{shape}"), set, 1024 / set.len(), |g| sum_sep::<Makoto>(g), |g| sum_sep::<Rust>(g));
                compare(&format!("sepflat{n}_{shape}"), set, 1024 / set.len(), |g| sum_sep::<Flat>(g), |g| sum_sep::<Rust>(g));
            }
        }
    }
    if only.is_empty() || only == "request" {
        let key = |f: &str| Key { field: f.into(), descending: true };
        for (name, limit, fields) in [("unlimited", None, vec!["/group/region"]), ("none", Some(3), vec![]),
            ("short", Some(3), vec!["/values"]), ("group", Some(3), vec!["/group/region"]), ("value", Some(3), vec!["/values/rows"])] {
            let v: Vec<Request> = (0..256).map(|_| Request { limit, pad: [0; 14], sort: fields.iter().map(|f| key(f)).collect(), tail: [0; 19] }).collect();
            compare(&format!("keys_never_{name}"), &v, 128, ranked::<false>, ranked_rust);
            compare(&format!("keys_inline_{name}"), &v, 128, ranked::<true>, ranked_rust);
        }
    }
}
