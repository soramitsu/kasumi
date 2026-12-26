use std::time::Instant;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::cmp::Ordering;
unsafe extern "C" { fn arrange(o: *mut u32, n: u64, k: *const u8, e: *const u32) -> u64; fn arrange2(o: *mut u32, n: u64, p: *const u64, k: *const u8, e: *const u32) -> u64; }
#[allow(dead_code)]
#[derive(Clone)] enum Scalar { Missing, Null, Boolean(bool), Number(Vec<u64>, i64, bool), String(Box<str>), Upper }
impl Scalar { fn cmp(&self, o: &Self) -> Ordering { match (self, o) { (Scalar::String(a), Scalar::String(b)) => a.cmp(b), (Scalar::Null, Scalar::Null) => Ordering::Equal, _ => Ordering::Less } } }
#[derive(Clone)] struct Row<'a> { id: &'a str, _score: Option<f32>, keys: Box<[Scalar]>, _position: usize }
struct Token(AtomicBool);
impl Token { #[inline(never)] fn none() {} fn check(&self) -> Result<(), String> { if self.0.load(Acquire) { return Err("query work cancelled".into()); } Ok(()) } }
fn sort<T>(items: &mut [T], token: &Token, compare: impl Fn(&T, &T) -> Ordering) -> Result<(), String> {
    token.check()?;
    for root in (0..items.len() / 2).rev() { sift(items, root, items.len(), token, &compare)?; }
    for end in (1..items.len()).rev() { token.check()?; items.swap(0, end); sift(items, 0, end, token, &compare)?; }
    token.check()
}
fn sift<T>(items: &mut [T], root: usize, end: usize, token: &Token, compare: &impl Fn(&T, &T) -> Ordering) -> Result<(), String> {
    let mut node = root;
    while let Some(left) = node.checked_mul(2).and_then(|x| x.checked_add(1)).filter(|x| *x < end) {
        let right = left + 1;
        node = if right < end { token.check()?; if compare(&items[left], &items[right]).is_lt() { right } else { left } } else { left };
    }
    while node > root { token.check()?; if compare(&items[root], &items[node]).is_lt() { break; } node = (node - 1) / 2; }
    while node > root { items.swap(root, node); node = (node - 1) / 2; }
    Ok(())
}
fn main() {
    Token::none();
    let token = Token(AtomicBool::new(false));
    let mut x = 88172645463325252u64;
    let mut next = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
    for n in [100usize, 1000, 5000, 50000] { for (shape, key) in [("random8", 0), ("prefixed", 1), ("tens", 2)] {
        let ids: Vec<String> = (0..n).map(|i| format!("{i:06}")).collect();
        let keys: Vec<String> = (0..n).map(|i| match key { 0 => format!("{:08x}", next() as u32), 1 => format!("customer-name-{:016x}", next()), _ => format!("key-{:04}", (i * 7919) % (n / 10)) }).collect();
        let reps = (2_000_000 / n).clamp(5, 2000) / 20 + 5;
        let mut t = [const { Vec::new() }; 4];
        for _ in 0..reps {
            let mut rows: Vec<Row> = ids.iter().zip(&keys).enumerate().map(|(i, (id, k))| Row { id, _score: None, keys: vec![Scalar::String(k.as_str().into())].into(), _position: i }).collect();
            let desc = [false];
            // Encode as the port would, from the scalars.
            let s = Instant::now();
            let mut arena = Vec::with_capacity(rows.iter().map(|r| match &r.keys[0] { Scalar::String(s) => s.len() + 3, _ => 1 }).sum());
            let mut ends = Vec::with_capacity(n + 1); ends.push(0u32);
            for r in &rows { for k in &r.keys { if let Scalar::String(s) = k { arena.push(4); for &b in s.as_bytes() { arena.push(b); if b == 0 { arena.push(255); } } arena.extend_from_slice(&[0, 0]); } } ends.push(arena.len() as u32); }
            let mut order: Vec<u32> = (0..n as u32).collect();
            t[1].push(s.elapsed().as_nanos() as u64);
            let mut order2 = order.clone();
            let s = Instant::now();
            unsafe { arrange(order.as_mut_ptr(), n as u64, arena.as_ptr(), ends.as_ptr()) };
            t[2].push(s.elapsed().as_nanos() as u64);
            let s = Instant::now();
            let prefix: Vec<u64> = (0..n).map(|i| { let mut b = [0; 8]; let k = &arena[ends[i] as usize..ends[i + 1] as usize]; let l = k.len().min(8); b[..l].copy_from_slice(&k[..l]); u64::from_be_bytes(b) }).collect();
            unsafe { arrange2(order2.as_mut_ptr(), n as u64, prefix.as_ptr(), arena.as_ptr(), ends.as_ptr()) };
            t[3].push(s.elapsed().as_nanos() as u64);
            let s = Instant::now();
            sort(&mut rows, &token, |a, b| { for ((x, y), d) in a.keys.iter().zip(&b.keys).zip(&desc) { let o = x.cmp(y); let o = if *d { o.reverse() } else { o }; if !o.is_eq() { return o; } } a.id.cmp(b.id) }).unwrap();
            t[0].push(s.elapsed().as_nanos() as u64);
            assert!(rows.iter().zip(&order).all(|(r, &o)| r._position == o as usize)); assert_eq!(order, order2);
        }
        let m: Vec<f64> = t.iter_mut().map(|v| { v.sort_unstable(); v[v.len() / 2] as f64 / 1000.0 }).collect();
        println!("n={n} {shape}: rust {:.1} us, encode {:.1}, arena {:.1}, with prefixes {:.1}; ratio {:.2} / {:.2}, sort only {:.2} / {:.2}", m[0], m[1], m[2], m[3], m[0] / (m[1] + m[2]), m[0] / (m[1] + m[3]), m[0] / m[2], m[0] / m[3]);
    } }
}
