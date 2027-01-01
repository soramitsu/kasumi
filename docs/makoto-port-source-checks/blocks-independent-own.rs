//! Independent differential harness (m63check). Not part of the port.
use super::*;
#[repr(C)]
struct S<T> { data: *mut T, len: u64 }
unsafe extern "C" {
    fn makoto_6kasumi_6blocks_encode(rows: *const S<u8>, out: *mut S<u8>) -> u64;
    fn makoto_6kasumi_6blocks_decode(i: *const S<u8>, f: *const S<u8>, l: *const S<u8>, r: *mut S<u8>, o: *mut S<u16>) -> u64;
    fn makoto_6kasumi_6blocks_index(b: *const S<u8>, f: *const S<u8>, l: *const S<u8>, o: *mut S<u16>) -> u64;
    fn makoto_6kasumi_6blocks_heads(b: *const S<u8>, o: *const S<u16>, h: *mut S<u32>) -> u64;
    fn makoto_6kasumi_6blocks_find(b: *const S<u8>, o: *const S<u16>, h: *const S<u32>, s: u64, k: *const S<u8>) -> u64;
}
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        // xorshift64*, unlike the implementer's splitmix
        self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn to(&mut self, n: usize) -> usize { ((self.next() >> 33) as usize) % n.max(1) }
    pub fn within(&mut self, a: usize, b: usize) -> usize { a + self.to(b - a + 1) }
}
/// Pages between two inaccessible ones.
struct Pen { base: *mut u8, size: usize }
const PAGE: usize = 16384;
impl Pen {
    fn new(size: usize) -> Self {
        let size = size.next_multiple_of(PAGE);
        unsafe {
            let p = libc::mmap(std::ptr::null_mut(), size + 2 * PAGE, libc::PROT_NONE, libc::MAP_PRIVATE | libc::MAP_ANON, -1, 0);
            assert!(p != libc::MAP_FAILED);
            let base = p.cast::<u8>().add(PAGE);
            assert_eq!(libc::mprotect(base.cast(), size, libc::PROT_READ | libc::PROT_WRITE), 0);
            Pen { base, size }
        }
    }
    /// `len` items that touch the end (or the start) of the pen.
    fn at<T>(&self, len: usize, end: bool) -> *mut T {
        let bytes = len * size_of::<T>();
        assert!(bytes <= self.size, "{bytes} {}", self.size);
        unsafe { self.base.add(if end { self.size - bytes } else { 0 }).cast() }
    }
    fn lend<T: Copy>(&self, v: &[T], end: bool) -> S<T> {
        let p = self.at::<T>(v.len(), end);
        unsafe { std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len()) };
        S { data: p, len: v.len() as u64 }
    }
    fn room<T: Copy>(&self, len: usize, end: bool, fill: u8) -> S<T> {
        unsafe { std::ptr::write_bytes(self.base, fill, self.size) };
        S { data: self.at::<T>(len, end), len: len as u64 }
    }
    /// Nothing outside of the lent room changed.
    fn clean(&self, len: usize, end: bool, fill: u8) {
        let all = unsafe { std::slice::from_raw_parts(self.base, self.size) };
        let rest = if end { &all[..self.size - len] } else { &all[len..] };
        assert!(rest.iter().all(|&b| b == fill), "write outside of the slice");
    }
}
unsafe fn view<'a, T>(s: &S<T>) -> &'a [T] { unsafe { std::slice::from_raw_parts(s.data, s.len as usize) } }
struct Pens { a: Pen, b: Pen, c: Pen, d: Pen, e: Pen }

type Rows = Vec<(Vec<u8>, Vec<u8>)>;
pub fn plain(rows: &Rows) -> Vec<u8> {
    let mut out = Vec::new();
    for (k, v) in rows { out.extend((k.len() as u16).to_le_bytes()); out.extend((v.len() as u32).to_le_bytes()); out.extend(k); out.extend(v); }
    out
}
fn rust<T>(f: impl FnOnce() -> T) -> T {
    blocks::REFERENCE.store(true, std::sync::atomic::Ordering::Relaxed);
    let r = f();
    blocks::REFERENCE.store(false, std::sync::atomic::Ordering::Relaxed);
    r
}
fn code(e: &io::Result<()>, op: usize) -> u64 {
    match e {
        Ok(()) => 0,
        Err(e) => { assert_eq!(e.kind(), io::ErrorKind::InvalidData); match (e.to_string().as_str(), op) {
            ("truncated sorted run", _) => 1,
            ("sorted-run row exceeds limits", _) => 2,
            ("invalid sorted-run key prefix or row length", _) => 2,
            ("sorted-run prefix expands past the authenticated length", _) => 3,
            ("sorted-run keys or first boundary differ", _) => 4,
            ("sorted-run prefix expanded length differs", _) => 5,
            ("oversized sorted-run block must contain one row", _) => 5,
            ("sorted-run last boundary differs", _) => 6,
            (m, _) => panic!("{m}"),
        } }
    }
}
fn same(what: &str, a: &io::Result<()>, b: &io::Result<()>) -> bool {
    match (a, b) { (Ok(()), Ok(())) => true, (Err(x), Err(y)) => { assert!(x.kind() == y.kind() && x.to_string() == y.to_string(), "{what}: Makoto {x} Rust {y}"); false } _ => panic!("{what}: Makoto {a:?} Rust {b:?}") }
}
#[derive(Default, Debug)]
pub struct Tally { encode: [u64; 9], decode: [u64; 9], index: [u64; 9], heads: [u64; 2], find: [u64; 3], fallbacks: u64 }

fn try_encode(p: &Pens, t: &mut Tally, rows: &[u8], end: bool) -> Option<Vec<u8>> {
    let mut want = Vec::new();
    let expected = prefix::encode_into(rows, &mut want);
    let mut got = vec![9; 3];
    let actual = blocks::encode_into(rows, &mut got);
    if same("encode", &actual, &expected) { assert!(got == want, "encode bytes"); }
    let bound = rows.len() + 2 * (rows.len() / 6);
    let i = p.a.lend(rows, end);
    let mut o = p.b.room::<u8>(bound, end, 0xa5);
    let r = unsafe { makoto_6kasumi_6blocks_encode(&i, &mut o) };
    p.b.clean(bound, end, 0xa5);
    if rows.len() > 65535 { assert_eq!(r, 7); t.fallbacks += 1; return expected.is_ok().then_some(want); }
    let c = code(&expected, 0);
    t.encode[c as usize] += 1;
    if c == 0 { assert_eq!(r, 8 + want.len() as u64); assert!(unsafe { view(&o) }[..want.len()] == want[..]); Some(want) } else { assert_eq!(r, c); None }
}
fn try_decode(p: &Pens, t: &mut Tally, input: &[u8], raw: usize, first: &[u8], last: &[u8], end: bool) -> bool {
    let (mut wr, mut wo) = (Vec::new(), Vec::new());
    let expected = prefix::decode_into(input, raw, first, last, &mut wr, &mut wo);
    let (mut gr, mut go) = (vec![1u8; 5], vec![1u16; 5]);
    let actual = blocks::decode_into(input, raw, first, last, &mut gr, &mut go);
    if same("decode", &actual, &expected) { assert!(gr == wr && go == wo, "decode output"); }
    let (i, f, l) = (p.a.lend(input, end), p.c.lend(first, end), p.d.lend(last, end));
    let mut r = p.b.room::<u8>(raw, end, 0x5a);
    let mut o = p.e.room::<u16>(raw / 6, end, 0x5a);
    let c = unsafe { makoto_6kasumi_6blocks_decode(&i, &f, &l, &mut r, &mut o) };
    p.b.clean(raw, end, 0x5a); p.e.clean(raw / 6 * 2, end, 0x5a);
    let w = code(&expected, 1); t.decode[w as usize] += 1;
    if w == 0 { assert_eq!(c, 8 + wo.len() as u64); assert!(unsafe { view(&r) } == wr && unsafe { view(&o) }[..wo.len()] == wo[..]); true } else { assert_eq!(c, w, "decode code"); false }
}
fn try_index(p: &Pens, t: &mut Tally, bytes: &[u8], first: &[u8], last: &[u8], end: bool) -> Option<Vec<u16>> {
    let mut want = Vec::new();
    let expected = rust(|| Decoded::index_plain(bytes, first, last, &mut want));
    let mut got = Vec::new();
    let actual = Decoded::index_plain(bytes, first, last, &mut got);
    if same("index", &actual, &expected) { assert!(got == want); }
    if blocks::index_plain(bytes, first, last, &mut Vec::new()).is_none() { t.fallbacks += 1; }
    let most = if bytes.len() > BLOCK_TARGET { 1 } else { bytes.len() / 6 };
    if bytes.len() <= p.a.size {
        let (i, f, l) = (p.a.lend(bytes, end), p.c.lend(first, end), p.d.lend(last, end));
        let mut o = p.e.room::<u16>(most, end, 0x33);
        let c = unsafe { makoto_6kasumi_6blocks_index(&i, &f, &l, &mut o) };
        p.e.clean(most * 2, end, 0x33);
        let w = code(&expected, 2);
        if w == 0 { assert_eq!(c, 8 + want.len() as u64); assert!(unsafe { view(&o) }[..want.len()] == want[..]); } else { assert_eq!(c, w); }
    }
    t.index[code(&expected, 2) as usize] += 1;
    expected.is_ok().then_some(want)
}
fn try_search(p: &Pens, t: &mut Tally, bytes: &[u8], offsets: &[u16], rows: &Rows, all: bool, end: bool, g: &mut Rng) {
    if rows.is_empty() { return; }
    let make = || Decoded { bytes: bytes.to_vec(), offsets: offsets.to_vec(), ..Decoded::empty() };
    let mut m = make(); let mut r = make();
    let (b, o) = (p.a.lend(bytes, end), p.e.lend(offsets, end));
    let mut plans: Vec<(Vec<u32>, u16)> = vec![(vec![], 0)];
    let (sh, hs) = blocks::heads(bytes, offsets).unwrap_or_else(|| { t.fallbacks += 1; panic!("heads fell back") });
    rust(|| r.build_heads()); m.build_heads();
    assert!(m.heads == r.heads && m.shared == r.shared && *hs == *r.heads && sh == r.shared);
    let mut out = p.b.room::<u32>(offsets.len() / 8, end, 7);
    let c = unsafe { makoto_6kasumi_6blocks_heads(&b, &o, &mut out) };
    p.b.clean(offsets.len() / 8 * 4, end, 7);
    assert!(c == u64::from(r.shared) && unsafe { view(&out) } == &r.heads[..]);
    t.heads[1] += 1;
    plans.push((r.heads.to_vec(), r.shared));
    let (first, last) = (&rows[0].0, &rows[rows.len() - 1].0);
    let step = if all { 1 } else { 1 + rows.len() / 24 };
    for (i, (k, _)) in rows.iter().enumerate().skip(if all { 0 } else { g.to(step) }).step_by(step) {
        let mut keys = vec![k.clone()];
        let mut q = k.clone(); q.push(0); keys.push(q);
        let mut q = k.clone(); q.push(255); keys.push(q);
        if !k.is_empty() {
            let mut q = k.clone(); q.pop(); keys.push(q);
            let n = k.len() - 1;
            for d in [1u8, 255] { let mut q = k.clone(); q[n] = q[n].wrapping_add(d); keys.push(q); }
            let at = g.to(k.len()); let mut q = k.clone(); q[at] ^= 1 << g.to(8); keys.push(q);
        }
        for (j, key) in keys.iter().enumerate() {
            if key < first || key > last { continue; }
            let truth = rows.binary_search_by(|x| x.0.cmp(key)).ok().map(|i| offsets[i]);
            if j == 0 { assert_eq!(truth, Some(offsets[i])); }
            for (h, s) in &plans {
                m.heads = h.clone().into(); m.shared = *s; m.point_reads = 4;
                r.heads = h.clone().into(); r.shared = *s; r.point_reads = 4;
                let a = m.find(key); let b2 = rust(|| r.find(key));
                assert!(a == truth && b2 == truth, "find {a:?} {b2:?} {truth:?}");
                let (hh, kk) = (p.c.lend(h, end), p.d.lend(key, end));
                let c = unsafe { makoto_6kasumi_6blocks_find(&b, &o, &hh, u64::from(*s), &kk) };
                assert_eq!(c, truth.map_or(65536, u64::from));
                t.find[usize::from(truth.is_some())] += 1;
            }
        }
    }
}
/// Rows by other rules than the implementer's: a trie walk with long shared runs, nested keys, and lengths near word and move sizes.
pub fn rows(g: &mut Rng, cap: usize) -> Rows {
    let edges = [0, 1, 3, 4, 5, 7, 8, 9, 12, 15, 16, 17, 23, 24, 25, 31, 32, 33, 40, 47, 48, 49, 63, 64, 65, 66, 80, 127, 128, 129, 255, 256, 257, 500];
    let most = [1, 2, 3, 6, 7, 8, 9, 15, 16, 17, 23, 24, 33, 100, 700, 5461][g.to(16)];
    let style = g.to(7);
    let mut keys = std::collections::BTreeSet::new();
    let mut cur: Vec<u8> = (0..edges[g.to(edges.len())]).map(|_| g.next() as u8).collect();
    let stem = cur.clone();
    for i in 0..most {
        match style {
            0 => { let keep = g.to(cur.len() + 1); cur.truncate(keep); for _ in 0..1 + g.to(20) { cur.push([0, 255, 128, 7][g.to(4)]); } }
            1 => { if cur.len() < 600 { cur.push(g.next() as u8); } else { cur.truncate(g.to(8)); } }
            2 => { cur = stem.clone(); cur.extend((i as u16).to_be_bytes()); }
            3 => { cur = (0..edges[g.to(edges.len())]).map(|_| g.next() as u8).collect(); }
            4 => { cur = stem.clone(); let n = edges[g.to(12)]; cur.extend((0..n).map(|_| (g.next() & 1) as u8)); }
            5 => { cur = stem.clone(); let n = cur.len(); if n > 0 { let at = n - 1 - g.to(n.min(20)); cur[at] = g.next() as u8; } else { cur.push(g.next() as u8); } }
            _ => { let n = [4096, 4095, 4090, 2000][g.to(4)]; cur = vec![stem.first().copied().unwrap_or(3); n]; let at = n - 1 - g.to(40.min(n)); cur[at] = g.next() as u8; }
        }
        cur.truncate(4096);
        keys.insert(cur.clone());
    }
    let near = g.to(3) == 0;
    let vmax = [0, 1, 20, 70, 300, 3000][g.to(6)];
    let (mut out, mut size) = (Vec::new(), 0);
    for k in keys {
        let v = if near { edges[g.to(edges.len())] } else { g.to(vmax + 1) };
        if size + 6 + k.len() + v > cap { continue; }
        size += 6 + k.len() + v;
        let fill = g.next();
        out.push((k, (0..v).map(|i| (fill >> (i % 57)) as u8).collect()));
    }
    if out.is_empty() { out.push((vec![], vec![])); }
    // Fill the block to its last byte now and then.
    if g.to(5) == 0 && size < cap { let n = cap - size; if let Some(l) = out.last_mut() { if size > 0 { l.1.extend(std::iter::repeat_n(0xEE, n)); } } }
    out
}
fn put(b: &mut [u8], at: usize, v: &[u8]) { if let Some(f) = b.get_mut(at..at + v.len()) { f.copy_from_slice(v); } }
pub fn differential(seed: u64, n: usize) {
    let p = Pens { a: Pen::new(300_000), b: Pen::new(400_000), c: Pen::new(80_000), d: Pen::new(80_000), e: Pen::new(80_000) };
    let mut g = Rng(seed | 1);
    let mut t = Tally::default();
    for round in 0..n {
        let end = round % 4 != 3;
        let rs = rows(&mut g, if round % 9 == 0 { 400 } else { BLOCK_TARGET });
        let (first, last) = (rs[0].0.clone(), rs[rs.len() - 1].0.clone());
        let raw = plain(&rs);
        assert!(raw.len() <= BLOCK_TARGET);
        let enc = try_encode(&p, &mut t, &raw, end).unwrap();
        assert!(try_decode(&p, &mut t, &enc, raw.len(), &first, &last, end));
        let off = try_index(&p, &mut t, &raw, &first, &last, end).unwrap();
        try_search(&p, &mut t, &raw, &off, &rs, rs.len() < 80 || round % 50 == 0, end, &mut g);
        // Where the coded rows start.
        let mut starts = vec![0usize]; let mut at = 0;
        while at < enc.len() { at += 8 + usize::from(u16::from_le_bytes([enc[at + 2], enc[at + 3]])) + u32::from_le_bytes(enc[at + 4..at + 8].try_into().unwrap()) as usize; starts.push(at); }
        starts.pop();
        for _ in 0..12 {
            // One chosen fault of each class in the coded and the plain form, sometimes two.
            let (mut c, mut b, mut f, mut l, mut r) = (enc.clone(), raw.clone(), first.clone(), last.clone(), raw.len());
            for _ in 0..1 + g.to(2) {
                let j = g.to(starts.len()); let (cs, bs) = (starts[j], usize::from(off[j]));
                let small = [0u16, 1, 2, 4095, 4096, 4097, 65535, 32768, g.next() as u16, g.to(300) as u16][g.to(10)];
                let wide = [0u32, 1, 255, 256, 65535, 65536, MAX_VALUE as u32 - 1, MAX_VALUE as u32, MAX_VALUE as u32 + 1, 1 << 31, u32::MAX, g.to(40000) as u32][g.to(12)];
                match g.to(13) {
                    0 => put(&mut c, cs, &small.to_le_bytes()),
                    1 => put(&mut c, cs + 2, &small.to_le_bytes()),
                    2 => put(&mut c, cs + 4, &wide.to_le_bytes()),
                    3 => { let n = g.to(c.len() + 1); c.truncate(n); let n = g.to(b.len() + 1); b.truncate(n); }
                    4 => { r = [r.saturating_sub(1), (r + 1).min(BLOCK_TARGET), 0, g.to(BLOCK_TARGET + 1), BLOCK_TARGET][g.to(5)]; }
                    5 => { if f.is_empty() || g.to(2) == 0 { f.push(0) } else { let n = f.len() - 1; f[n] ^= 1 } }
                    6 => { if l.is_empty() || g.to(2) == 0 { l.push(0) } else { let n = l.len() - 1; l[n] ^= 1 } }
                    7 => put(&mut b, bs, &small.to_le_bytes()),
                    8 => put(&mut b, bs + 2, &wide.to_le_bytes()),
                    9 => { let n = 1 + g.to(9); for _ in 0..n { c.push(g.next() as u8); b.push(g.next() as u8); } b.truncate(BLOCK_TARGET); }
                    10 => { let at = cs + 8 + g.to(6); if at < c.len() { c[at] ^= 1 << g.to(8); } let at = bs + 6 + g.to(6); if at < b.len() { b[at] ^= 1 << g.to(8); } }
                    11 => { // off by one in a length
                        let at = cs + 2 * g.to(3); if at < c.len() { c[at] = if g.to(2) == 0 { c[at].wrapping_add(1) } else { c[at].wrapping_sub(1) }; }
                        let at = bs + 2 * g.to(2); if at < b.len() { b[at] = if g.to(2) == 0 { b[at].wrapping_add(1) } else { b[at].wrapping_sub(1) }; } }
                    _ => { std::mem::swap(&mut f, &mut l); }
                }
            }
            try_encode(&p, &mut t, &b, end);
            try_decode(&p, &mut t, &c, r, &f, &l, end);
            try_index(&p, &mut t, &b, &f, &l, end);
        }
        // Wholly random short inputs with small numbers.
        for _ in 0..6 {
            let n = g.to(60);
            let b: Vec<u8> = (0..n).map(|_| if g.to(3) == 0 { g.to(12) as u8 } else { 0 }).collect();
            let f: Vec<u8> = (0..g.to(4)).map(|_| 0).collect();
            try_encode(&p, &mut t, &b, end); try_index(&p, &mut t, &b, &f, &f, end);
            let r = g.to(80); try_decode(&p, &mut t, &b, r, &f, &f, end);
        }
    }
    println!("DIFF seed={seed} rounds={n} {t:?}");
}
/// Every sequence of one or two small coded headers, and sizes at the limits.
pub fn exhaustive() {
    let p = Pens { a: Pen::new(300_000), b: Pen::new(400_000), c: Pen::new(80_000), d: Pen::new(80_000), e: Pen::new(80_000) };
    let mut t = Tally::default();
    let q = Pens { a: Pen::new(1), b: Pen::new(1), c: Pen::new(1), d: Pen::new(1), e: Pen::new(1) };
    let keys: [&[u8]; 6] = [b"", b"a", b"ab", b"b", b"\0", b"aa"];
    for s0 in 0..3u16 { for n0 in 0..3u16 { for v0 in 0..2u32 { for s1 in 0..4u16 { for n1 in 0..3u16 { for v1 in 0..2u32 { for k in [0u8, 1, 3] {
        let mut c = Vec::new();
        for (s, n, v, x) in [(s0, n0, v0, b'a'), (s1, n1, v1, b'a' + k % 2)] {
            c.extend(s.to_le_bytes()); c.extend(n.to_le_bytes()); c.extend(v.to_le_bytes());
            for i in 0..n { c.push(if k > 1 && i == 1 { b'b' } else { x }); }
            for _ in 0..v { c.push(1); }
        }
        for cut in [0, 7, 9, 16, 17, c.len()] {
            let c = &c[..cut.min(c.len())];
            for raw in [0, 6, 7, 12, 13, 14, 15, 17] { for f in keys { for l in keys { try_decode(&q, &mut t, c, raw, f, l, true); } } }
        }
    } } } } } } }
    // Sizes at the limits: total of 32,762..=32,768 with the last offset as large as it can be.
    for total in 32_756..=32_768usize {
        let rest = total - 6;
        let v = rest - 6 - 1;
        let rs: Rows = vec![(vec![], vec![7; v - 1]), (vec![1], vec![2; 1])];
        let raw = plain(&rs); let end = total % 2 == 0;
        assert_eq!(raw.len(), total);
        let e = try_encode(&p, &mut t, &raw, end).unwrap();
        assert!(try_decode(&p, &mut t, &e, total, &[], &[1], end));
        let o = try_index(&p, &mut t, &raw, &[], &[1], end).unwrap();
        assert_eq!(o.len(), 2);
        try_search(&p, &mut t, &raw, &o, &rs, true, end, &mut Rng(3));
        let e = plain(&vec![(vec![], vec![7; total - 12]), (vec![], vec![])]); // equal empty keys at the end
        assert!(try_index(&p, &mut t, &e, &[], &[], end).is_none());
    }
    // Maximum rows: 5,461 rows of 6 bytes cannot have distinct keys; 4,096 two-byte keys fill the block, and 256 one-byte ones with the empty key.
    for (width, n) in [(1usize, 256usize), (2, 4096)] {
        let mut rs: Rows = (0..n).map(|i| ((i as u16).to_be_bytes()[2 - width..].to_vec(), vec![])).collect();
        if width == 1 { rs.insert(0, (vec![], vec![])); }
        let raw = plain(&rs); let (f, l) = (rs[0].0.clone(), rs[rs.len() - 1].0.clone());
        let e = try_encode(&p, &mut t, &raw, true).unwrap();
        assert!(try_decode(&p, &mut t, &e, raw.len(), &f, &l, true));
        let o = try_index(&p, &mut t, &raw, &f, &l, true).unwrap();
        try_search(&p, &mut t, &raw, &o, &rs, true, true, &mut Rng(5));
    }
    // Oversized: one row and two rows on both sides of 32,768, 65,535 and 65,536, and the largest row of all.
    for size in [32_767usize, 32_768, 32_769, 65_535, 65_536, 65_537, 200_000] { for k in [0usize, 1, 4096] {
        let one: Rows = vec![(vec![9; k], vec![1; size - 6 - k])];
        let raw = plain(&one); try_encode(&p, &mut t, &raw, true);
        try_index(&p, &mut t, &raw, &one[0].0, &one[0].0, true).unwrap();
        try_index(&p, &mut t, &raw, &one[0].0, &[], true);
        let mut two = raw.clone(); two.extend([1, 0, 0, 0, 0, 0, 10]); two.truncate(300_000);
        try_index(&p, &mut t, &two, &one[0].0, &[10], true);
        let mut cut = raw.clone(); cut.pop(); try_index(&p, &mut t, &cut, &one[0].0, &one[0].0, true); try_encode(&p, &mut t, &cut, true);
    } }
    for extra in [0usize, 1] {
        let raw = plain(&vec![(vec![3; 4096], vec![4; MAX_VALUE + extra])]);
        let r = try_index(&p, &mut t, &raw, &[3; 4096], &[3; 4096], true); assert_eq!(r.is_some(), extra == 0);
    }
    println!("EXHAUSTIVE {t:?}");
}
