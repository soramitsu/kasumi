use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
static CASES: AtomicU64 = AtomicU64::new(0);
fn report() { println!("cases {}", CASES.load(Relaxed)); }
struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15); let mut z = self.0;
    z = (z ^ z >> 30).wrapping_mul(0xbf58476d1ce4e5b9); z = (z ^ z >> 27).wrapping_mul(0x94d049bb133111eb); z ^ z >> 31 }
    fn wide(&mut self) -> u128 { (self.next() as u128) << 64 | self.next() as u128 } }
struct Dropped<'a>(&'a std::cell::Cell<u32>);
impl Drop for Dropped<'_> { fn drop(&mut self) { self.0.set(self.0.get() + 1); } }

macro_rules! checks { ($name:ident, $t:ty, $r:ty, $bias:expr, $c:ident, $rank:ident, $order:ident, $lazy:ident) => { mod $name { use super::*;
    // The source: `if a == c { rank(b, d) } else { rank(a, c) }`, with `rank` written out.
    #[inline(always)] fn want(a: $t, b: $t, c: $t, d: $t) -> $r {
        if a == c { if b < d { $bias - 1 } else if b == d { $bias } else { $bias + 1 } }
        else { if a < c { $bias - 1 } else if a == c { $bias } else { $bias + 1 } } }
    #[inline(always)] fn tag(o: Ordering) -> $r { match o { Ordering::Less => $bias - 1, Ordering::Equal => $bias, Ordering::Greater => $bias + 1 } }
    #[inline(always)] fn one(a: $t, b: $t, c: $t, d: $t) {
        let w = want(a, b, c, d);
        let mut calls = 0u32;
        let l = tag($lazy(a, c, Some(|| { calls += 1; (b, d) })));
        if l != w || calls != (a == c) as u32 || unsafe { $c(a, b, c, d) } != w || $rank(a, b, c, d) != w || tag($order(a, c, Some((b, d)))) != w {
            println!("{} {:?} want {} late {} calls {} c {} rank {}", stringify!($name), (a, b, c, d), w, l, calls, unsafe { $c(a, b, c, d) }, $rank(a, b, c, d));
            std::process::exit(1);
        } }
    #[inline(always)] fn none(a: $t, c: $t) {
        let w = want(a, a, c, c);
        if tag($lazy(a, c, None::<fn() -> ($t, $t)>)) != w || unsafe { $c(a, a, c, c) } != w { println!("{} none {:?}", stringify!($name), (a, c)); std::process::exit(1); } }
    pub fn structured(seed: u64) {
        let mut r = Rng(seed ^ stringify!($name).bytes().fold(0, |h: u64, b| h.wrapping_mul(31) + b as u64));
        let edge: [$t; 9] = [<$t>::MIN, <$t>::MIN + 1, <$t>::MAX / 2, <$t>::MAX / 2 + 1, <$t>::MAX - 1, <$t>::MAX, 0, 1, (0 as $t).wrapping_sub(1)];
        let mut n = 0u64;
        for a in edge { for c in edge { none(a, c); for b in edge { for d in edge { one(a, b, c, d); n += 2; } } } }
        for i in 0..40000u64 {
            let mut w = |near: $t| -> $t { let k = r.next(); match k % 8 {
                0 => edge[(k >> 8) as usize % 9], 1 => near.wrapping_add(1), 2 => near.wrapping_sub(1), 3 => near,
                4 => near ^ ((1 as $t) << ((k >> 8) as u32 % <$t>::BITS)), 5 => (r.next() >> (k >> 8) % 60) as $t,
                // Equal low halves, then equal high halves.
                6 => (near as u128 ^ r.wide() << <$t>::BITS / 2) as $t, _ => r.wide() as $t } };
            let a = w(0); let c = if i % 2 == 0 { a } else { w(a) };
            let b = w(a); let d = w(b);
            one(a, b, c, d); none(a, c); n += 2;
        }
        CASES.fetch_add(n, Relaxed);
    }
    pub fn closures() {
        let words: [$t; 5] = [<$t>::MIN, <$t>::MAX / 2, <$t>::MAX / 2 + 1, <$t>::MAX, 1];
        for a in words { for c in words { for b in words { for d in words {
            // A closure that panics does so exactly on a tie, with its own payload.
            let r = catch_unwind(AssertUnwindSafe(|| $lazy(a, c, Some(|| -> ($t, $t) { resume_unwind(Box::new(4711u32)) }))));
            match r { Ok(o) => assert!(a != c && tag(o) == want(a, b, c, d)), Err(p) => assert!(a == c && *p.downcast::<u32>().unwrap() == 4711) }
            // Something moved into the closure is dropped once, called or not.
            let drops = std::cell::Cell::new(0); let token = Dropped(&drops); let text = String::from("moved");
            let o = $lazy(a, c, Some(move || { let _t = token; drop(text); (b, d) }));
            assert!(drops.get() == 1 && tag(o) == want(a, b, c, d));
            // A subscript that is out of range faults only on a tie.
            let empty: &[$t] = std::hint::black_box(&[]);
            assert_eq!(catch_unwind(AssertUnwindSafe(|| $lazy(a, c, Some(|| (empty[0], empty[1]))))).is_err(), a == c);
            // Effects of the caller happen once, on a tie, and nested use gives a longer key.
            let mut log = Vec::new();
            let o = $lazy(a, c, Some(|| { log.push(1); (b, d) })).then_with(|| Ordering::Equal);
            assert_eq!(log.len(), (a == c) as usize); assert_eq!(tag(o), want(a, b, c, d));
            CASES.fetch_add(4, Relaxed);
        } } } }
    }
    pub fn all_heads() { let mut n = 0u64; for a in 0..256u32 { for c in 0..256u32 { let (a, c) = (a as $t, c as $t); none(a, c);
        for k in 0..24u32 { let b = (k * 37 + 5) as $t; for e in 0..24u32 { one(a, b, c, b.wrapping_add((e * e * 3) as $t).wrapping_sub(40 as $t)); n += 1; } } } } CASES.fetch_add(n, Relaxed); }
    pub fn all_quads() { for a in 0..256u32 { for c in 0..256u32 { for b in 0..256u32 { for d in 0..256u32 { one(a as $t, b as $t, c as $t, d as $t); } } } } CASES.fetch_add(1 << 32, Relaxed); }
    pub fn all_heads16() { for a in 0..65536u32 { for c in 0..65536u32 { let x = a.wrapping_mul(40503) ^ c; one(a as $t, x as $t, c as $t, (x >> 7 ^ c) as $t); } none(a as $t, a as $t); } CASES.fetch_add(1 << 32, Relaxed); }
    pub fn all_tails16() { for b in 0..65536u32 { for d in 0..65536u32 { let a = (b ^ 21845) as $t; one(a, b as $t, a, d as $t); } } CASES.fetch_add(1 << 32, Relaxed); }
} } }
