//! Independent timing (m63check). Own shapes, own order and touch modes, Rust-against-Rust controls, and improved Rust.
use super::*;
use std::hint::black_box;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) }
    fn to(&mut self, n: usize) -> usize { ((self.next() >> 33) as usize) % n.max(1) }
    fn within(&mut self, r: (usize, usize)) -> usize { r.0 + self.to(r.1 - r.0 + 1) }
}
fn cpu() -> u64 { let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 }; unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }; t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64 }
/// Logical processor; 0-3 and 12-15 are E cores on this machine.
fn on_p() -> bool { let mut n = 0usize; unsafe { libc::pthread_cpu_number_np(&mut n) }; !(n < 4 || (12..16).contains(&n)) }

/// Safe Rust, as a careful programmer would write it after a profile.
pub mod safe {
    use super::*;
    #[inline(always)]
    fn copy(to: &mut [u8], p: usize, from: &[u8], q: usize, n: usize) {
        // Fixed-size moves where both sides have room, else memcpy.
        if n <= 64 && let (Some(d), Some(s)) = (to[p..].first_chunk_mut::<64>(), from[q..].first_chunk::<64>()) {
            if n <= 16 { d[..16].copy_from_slice(&s[..16]); return; }
            if n <= 32 { d[..32].copy_from_slice(&s[..32]); return; }
            *d = *s; return;
        }
        to[p..p + n].copy_from_slice(&from[q..q + n]);
    }
    #[inline(always)]
    fn within(rows: &mut [u8], q: usize, p: usize, n: usize) {
        if n <= 64 && p + 64 <= rows.len() && q + 64 <= rows.len() {
            if n <= 16 { let x: [u8; 16] = *rows[q..].first_chunk().unwrap(); *rows[p..].first_chunk_mut().unwrap() = x; return; }
            if n <= 32 { let x: [u8; 32] = *rows[q..].first_chunk().unwrap(); *rows[p..].first_chunk_mut().unwrap() = x; return; }
            let x: [u8; 64] = *rows[q..].first_chunk().unwrap(); *rows[p..].first_chunk_mut().unwrap() = x; return;
        }
        rows.copy_within(q..q + n, p);
    }
    #[inline(always)]
    fn shared(a: &[u8], b: &[u8]) -> usize {
        let n = a.len().min(b.len());
        let (a, b) = (&a[..n], &b[..n]);
        let mut i = 0;
        while let (Some(x), Some(y)) = (a[i..].first_chunk::<8>(), b[i..].first_chunk::<8>()) {
            let d = u64::from_le_bytes(*x) ^ u64::from_le_bytes(*y);
            if d != 0 { return i + d.trailing_zeros() as usize / 8; }
            i += 8;
        }
        if n >= 8 {
            let d = u64::from_le_bytes(*a[n - 8..].first_chunk().unwrap()) ^ u64::from_le_bytes(*b[n - 8..].first_chunk().unwrap());
            return if d != 0 { n - 8 + d.trailing_zeros() as usize / 8 } else { n };
        }
        while i < n && a[i] == b[i] { i += 1; }
        i
    }
    #[inline(always)]
    fn head6(b: &[u8]) -> Option<(usize, usize)> {
        let h: &[u8; 6] = b.first_chunk()?;
        Some((usize::from(u16::from_le_bytes([h[0], h[1]])), u32::from_le_bytes([h[2], h[3], h[4], h[5]]) as usize))
    }
    pub fn encode_into(rows: &[u8], out: &mut Vec<u8>) -> io::Result<()> {
        let bound = prefix::max_encoded_len(rows.len());
        // Every byte up to the length is overwritten: keep the old contents.
        out.reserve_exact(bound.saturating_sub(out.len()));
        out.resize(bound, 0);
        let (mut at, mut pos) = (0, 0);
        let mut previous: &[u8] = &[];
        while at < rows.len() {
            let Some((n, v)) = head6(&rows[at..]) else { return Err(invalid("truncated sorted run")) };
            if n > MAX_KEY || v > MAX_VALUE { return Err(invalid("sorted-run row exceeds limits")); }
            let next = at + 6 + n + v;
            if next > rows.len() { return Err(invalid("truncated sorted run")); }
            let key = &rows[at + 6..at + 6 + n];
            let s = shared(key, previous);
            let h = s as u64 | ((n - s) as u64) << 16 | (v as u64) << 32;
            out[pos..pos + 8].copy_from_slice(&h.to_le_bytes());
            copy(out, pos + 8, rows, at + 6 + s, n - s + v);
            pos += 8 + n - s + v;
            previous = key;
            at = next;
        }
        out.truncate(pos);
        Ok(())
    }
    #[inline(always)]
    fn greater(a: &[u8], b: &[u8]) -> bool {
        if let (Some(x), Some(y)) = (a.first_chunk::<8>(), b.first_chunk::<8>()) {
            let (x, y) = (u64::from_be_bytes(*x), u64::from_be_bytes(*y));
            if x != y { return x > y; }
        }
        a > b
    }
    pub fn decode_into(input: &[u8], raw_len: usize, first: &[u8], last: &[u8], rows: &mut Vec<u8>, offsets: &mut Vec<u16>) -> io::Result<()> {
        rows.reserve_exact(raw_len.saturating_sub(rows.len()));
        rows.resize(raw_len, 0);
        offsets.clear();
        offsets.reserve_exact(raw_len / 6);
        let (mut at, mut pos, mut prior, mut width) = (0, 0, 0, 0);
        while at < input.len() {
            let Some(h) = input[at..].first_chunk::<8>() else { return Err(invalid("truncated sorted run")) };
            let h = u64::from_le_bytes(*h);
            let (s, r, v) = ((h & 0xffff) as usize, (h >> 16 & 0xffff) as usize, (h >> 32) as usize);
            let n = s + r;
            if s > width || n > MAX_KEY || v > MAX_VALUE { return Err(invalid("invalid sorted-run key prefix or row length")); }
            let next = at + 8 + r + v;
            if next > input.len() { return Err(invalid("truncated sorted run")); }
            let end = pos + 6 + n + v;
            if end > raw_len { return Err(invalid("sorted-run prefix expands past the authenticated length")); }
            let suffix = &input[at + 8..at + 8 + r];
            let ordered = if pos == 0 { suffix == first } else { greater(suffix, &rows[prior + s..prior + width]) };
            if !ordered { return Err(invalid("sorted-run keys or first boundary differ")); }
            offsets.push(pos as u16);
            let hd = n as u64 | (v as u64) << 16;
            rows[pos..pos + 6].copy_from_slice(&hd.to_le_bytes()[..6]);
            within(rows, prior, pos + 6, s);
            copy(rows, pos + 6 + s, input, at + 8, r + v);
            prior = pos + 6; width = n; pos = end; at = next;
        }
        if pos != raw_len { return Err(invalid("sorted-run prefix expanded length differs")); }
        if offsets.is_empty() || &rows[prior..prior + width] != last { return Err(invalid("sorted-run last boundary differs")); }
        Ok(())
    }
    pub fn index_plain(bytes: &[u8], first: &[u8], last: &[u8], offsets: &mut Vec<u16>) -> io::Result<()> {
        offsets.reserve(if bytes.len() > BLOCK_TARGET { 1 } else { bytes.len() / 6 });
        let mut at = 0;
        let mut previous: Option<&[u8]> = None;
        while at < bytes.len() {
            let Some((n, v)) = head6(&bytes[at..]) else { return Err(invalid("truncated sorted run")) };
            if n > MAX_KEY || v > MAX_VALUE { return Err(invalid("sorted-run row exceeds limits")); }
            let next = at + 6 + n + v;
            if next > bytes.len() { return Err(invalid("truncated sorted run")); }
            let key = &bytes[at + 6..at + 6 + n];
            let ordered = match previous { None => key == first, Some(p) => greater(key, p) };
            if !ordered { return Err(invalid("sorted-run keys or first boundary differ")); }
            if bytes.len() > BLOCK_TARGET && next < bytes.len() { return Err(invalid("oversized sorted-run block must contain one row")); }
            offsets.push(at as u16);
            previous = Some(key); at = next;
        }
        if previous != Some(last) { return Err(invalid("sorted-run last boundary differs")); }
        Ok(())
    }
    pub fn heads(bytes: &[u8], offsets: &[u16]) -> (u16, Box<[u32]>) {
        let key = |o: u16| { let r = &bytes[usize::from(o)..]; let n = usize::from(u16::from_le_bytes([r[0], r[1]])); &r[6..6 + n] };
        let s = shared(key(offsets[0]), key(*offsets.last().unwrap()));
        let h = offsets.chunks_exact(8).map(|g| {
            let o = usize::from(g[7]);
            let n = usize::from(u16::from_le_bytes([bytes[o], bytes[o + 1]]));
            match bytes[o + 6 + s..].first_chunk::<4>() { Some(w) if n - s >= 4 => u32::from_be_bytes(*w), _ => key_head(&bytes[o + 6 + s..o + 6 + n]) }
        }).collect();
        (s as u16, h)
    }
    #[inline(always)]
    fn order(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
        if let (Some(x), Some(y)) = (a.first_chunk::<8>(), b.first_chunk::<8>()) {
            let (x, y) = (u64::from_be_bytes(*x), u64::from_be_bytes(*y));
            if x != y { return x.cmp(&y); }
        }
        a.cmp(b)
    }
    pub fn find(bytes: &[u8], offsets: &[u16], heads: &[u32], shared: u16, key: &[u8]) -> Option<u16> {
        let skip = usize::from(shared);
        let suffix = &key[skip..];
        let (mut low, mut high) = (0, offsets.len());
        if !heads.is_empty() {
            let h = match suffix.first_chunk::<4>() { Some(w) => u32::from_be_bytes(*w), None => key_head(suffix) };
            let a = heads.partition_point(|&x| x < h);
            let mut b = a;
            if heads.get(a) == Some(&h) { b += 1; if heads.get(b) == Some(&h) { b += heads[b..].partition_point(|&x| x == h); } }
            low = a * 8; high = (8 * (b + 1)).min(high);
        }
        while low < high {
            let mid = low + (high - low) / 2;
            let o = offsets[mid]; let at = usize::from(o);
            let r = &bytes[at..];
            let n = usize::from(u16::from_le_bytes([r[0], r[1]]));
            match order(&r[6 + skip..6 + n], suffix) { std::cmp::Ordering::Equal => return Some(o), std::cmp::Ordering::Less => low = mid + 1, std::cmp::Ordering::Greater => high = mid }
        }
        None
    }
}
/// The same with raw pointers and unchecked indexing behind the validated lengths.
pub mod fast {
    use super::*;
    #[inline(always)] unsafe fn w16(p: *const u8) -> usize { unsafe { usize::from(p.cast::<u16>().read_unaligned().to_le()) } }
    #[inline(always)] unsafe fn copy(d: *mut u8, de: usize, s: *const u8, se: usize, n: usize) {
        // `de` and `se` are the bytes left on each side.
        unsafe { if n <= 64 && de >= 64 && se >= 64 {
            d.cast::<[u8; 16]>().write_unaligned(s.cast::<[u8; 16]>().read_unaligned()); if n <= 16 { return; }
            d.add(16).cast::<[u8; 16]>().write_unaligned(s.add(16).cast::<[u8; 16]>().read_unaligned()); if n <= 32 { return; }
            d.add(32).cast::<[u8; 32]>().write_unaligned(s.add(32).cast::<[u8; 32]>().read_unaligned());
        } else { std::ptr::copy(s, d, n) } }
    }
    #[inline(always)] unsafe fn shared(a: *const u8, b: *const u8, n: usize) -> usize {
        unsafe { let mut i = 0;
            while i + 8 <= n { let d = a.add(i).cast::<u64>().read_unaligned() ^ b.add(i).cast::<u64>().read_unaligned(); if d != 0 { return i + d.to_le().trailing_zeros() as usize / 8; } i += 8; }
            if n >= 8 { let i = n - 8; let d = a.add(i).cast::<u64>().read_unaligned() ^ b.add(i).cast::<u64>().read_unaligned(); return if d != 0 { i + d.to_le().trailing_zeros() as usize / 8 } else { n }; }
            while i < n && *a.add(i) == *b.add(i) { i += 1; } i }
    }
    #[inline(always)] unsafe fn order(a: *const u8, an: usize, b: *const u8, bn: usize) -> std::cmp::Ordering {
        unsafe { if an >= 8 && bn >= 8 { let (x, y) = (u64::from_be_bytes(a.cast::<[u8; 8]>().read_unaligned()), u64::from_be_bytes(b.cast::<[u8; 8]>().read_unaligned())); if x != y { return x.cmp(&y); } }
            std::slice::from_raw_parts(a, an).cmp(std::slice::from_raw_parts(b, bn)) }
    }
    pub fn encode_into(rows: &[u8], out: &mut Vec<u8>) -> io::Result<()> {
        out.clear(); let bound = prefix::max_encoded_len(rows.len()); out.reserve_exact(bound);
        let (r, o, size) = (rows.as_ptr(), out.as_mut_ptr(), rows.len());
        let (mut at, mut pos, mut prior, mut width) = (0, 0, 0, 0);
        while at < size { unsafe {
            if at + 6 > size { return Err(invalid("truncated sorted run")); }
            let (n, v) = (w16(r.add(at)), r.add(at + 2).cast::<u32>().read_unaligned().to_le() as usize);
            if n > MAX_KEY || v > MAX_VALUE { return Err(invalid("sorted-run row exceeds limits")); }
            let next = at + 6 + n + v; if next > size { return Err(invalid("truncated sorted run")); }
            let s = shared(r.add(at + 6), r.add(prior), n.min(width));
            let h = s as u64 | ((n - s) as u64) << 16 | (v as u64) << 32;
            o.add(pos).cast::<u64>().write_unaligned(h.to_le());
            copy(o.add(pos + 8), bound - pos - 8, r.add(at + 6 + s), size - at - 6 - s, n - s + v);
            pos += 8 + n - s + v; prior = at + 6; width = n; at = next;
        } }
        unsafe { out.set_len(pos) }; Ok(())
    }
    pub fn decode_into(input: &[u8], raw_len: usize, first: &[u8], last: &[u8], rows: &mut Vec<u8>, offsets: &mut Vec<u16>) -> io::Result<()> {
        rows.clear(); rows.reserve_exact(raw_len); offsets.clear(); offsets.reserve_exact(raw_len / 6);
        let (i, r, o, size) = (input.as_ptr(), rows.as_mut_ptr(), offsets.as_mut_ptr(), input.len());
        let (mut at, mut pos, mut prior, mut width, mut count) = (0, 0, 0, 0, 0);
        while at < size { unsafe {
            if at + 8 > size { return Err(invalid("truncated sorted run")); }
            let h = i.add(at).cast::<u64>().read_unaligned().to_le();
            let (s, t, v) = ((h & 0xffff) as usize, (h >> 16 & 0xffff) as usize, (h >> 32) as usize); let n = s + t;
            if s > width || n > MAX_KEY || v > MAX_VALUE { return Err(invalid("invalid sorted-run key prefix or row length")); }
            let next = at + 8 + t + v; if next > size { return Err(invalid("truncated sorted run")); }
            let end = pos + 6 + n + v; if end > raw_len { return Err(invalid("sorted-run prefix expands past the authenticated length")); }
            let ordered = if pos == 0 { &input[at + 8..at + 8 + t] == first } else { order(i.add(at + 8), t, r.add(prior + s), width - s).is_gt() };
            if !ordered { return Err(invalid("sorted-run keys or first boundary differ")); }
            o.add(count).write(pos as u16); count += 1;
            r.add(pos).cast::<u16>().write_unaligned((n as u16).to_le()); r.add(pos + 2).cast::<u32>().write_unaligned((v as u32).to_le());
            copy(r.add(pos + 6), raw_len - pos - 6, r.add(prior), raw_len - prior, s);
            copy(r.add(pos + 6 + s), raw_len - pos - 6 - s, i.add(at + 8), size - at - 8, t + v);
            prior = pos + 6; width = n; pos = end; at = next;
        } }
        if pos != raw_len { return Err(invalid("sorted-run prefix expanded length differs")); }
        unsafe { rows.set_len(raw_len); offsets.set_len(count); }
        if count == 0 || &rows[prior..prior + width] != last { return Err(invalid("sorted-run last boundary differs")); }
        Ok(())
    }
    pub fn index_plain(bytes: &[u8], first: &[u8], last: &[u8], offsets: &mut Vec<u16>) -> io::Result<()> {
        offsets.reserve(if bytes.len() > BLOCK_TARGET { 1 } else { bytes.len() / 6 });
        let (b, o, size) = (bytes.as_ptr(), offsets.as_mut_ptr(), bytes.len());
        let (mut at, mut prior, mut width, mut count) = (0, 0, 0, 0);
        while at < size { unsafe {
            if at + 6 > size { return Err(invalid("truncated sorted run")); }
            let (n, v) = (w16(b.add(at)), b.add(at + 2).cast::<u32>().read_unaligned().to_le() as usize);
            if n > MAX_KEY || v > MAX_VALUE { return Err(invalid("sorted-run row exceeds limits")); }
            let next = at + 6 + n + v; if next > size { return Err(invalid("truncated sorted run")); }
            let ordered = if at == 0 { &bytes[6..6 + n] == first } else { order(b.add(at + 6), n, b.add(prior), width).is_gt() };
            if !ordered { return Err(invalid("sorted-run keys or first boundary differ")); }
            if size > BLOCK_TARGET && next < size { return Err(invalid("oversized sorted-run block must contain one row")); }
            o.add(count).write(at as u16); count += 1; prior = at + 6; width = n; at = next;
        } }
        unsafe { offsets.set_len(count) };
        if count == 0 || &bytes[prior..prior + width] != last { return Err(invalid("sorted-run last boundary differs")); }
        Ok(())
    }
    pub fn find(bytes: &[u8], offsets: &[u16], heads: &[u32], shared: u16, key: &[u8]) -> Option<u16> {
        let skip = usize::from(shared); let suffix = &key[skip..]; let (mut low, mut high) = (0, offsets.len());
        unsafe {
            if !heads.is_empty() {
                let h = match suffix.first_chunk::<4>() { Some(w) => u32::from_be_bytes(*w), None => key_head(suffix) };
                let a = heads.partition_point(|&x| x < h); let mut b = a;
                if heads.get(a) == Some(&h) { b += 1; if heads.get(b) == Some(&h) { b += heads[b..].partition_point(|&x| x == h); } }
                low = a * 8; high = (8 * (b + 1)).min(high);
            }
            while low < high { let mid = low + (high - low) / 2; let at = usize::from(*offsets.get_unchecked(mid)); let r = bytes.as_ptr().add(at); let n = w16(r);
                match order(r.add(6 + skip), n - skip, suffix.as_ptr(), suffix.len()) { std::cmp::Ordering::Equal => return Some(at as u16), std::cmp::Ordering::Less => low = mid + 1, std::cmp::Ordering::Greater => high = mid } }
        }
        None
    }
}

/// Rust as it stands, kept out of the binding: the text of `prefix.rs`, `index_plain`, `build_heads` and `find`.
fn rust_index(bytes: &[u8], first: &[u8], last: &[u8], offsets: &mut Vec<u16>) -> io::Result<()> {
    let mut input = bytes; let mut previous = None;
    while !input.is_empty() {
        offsets.push((bytes.len() - input.len()) as u16);
        let mut header = take(&mut input, ROW_HEADER)?; let key_len = u16_from(&mut header)?; let value_len = u32_from(&mut header)?;
        if key_len > MAX_KEY || value_len > MAX_VALUE { return Err(invalid("sorted-run row exceeds limits")); }
        let row = take(&mut input, key_len + value_len)?; let key = &row[..key_len];
        let ordered = match previous { None => key == first, Some(prior) => key > prior };
        if !ordered { return Err(invalid("sorted-run keys or first boundary differ")); }
        previous = Some(key);
        if bytes.len() > BLOCK_TARGET && !input.is_empty() { return Err(invalid("oversized sorted-run block must contain one row")); }
    }
    if previous != Some(last) { return Err(invalid("sorted-run last boundary differs")); }
    Ok(())
}
struct Block2 { raw: Vec<u8>, coded: Vec<u8>, first: Vec<u8>, last: Vec<u8>, keys: Vec<Vec<u8>> }
#[derive(Clone, Copy, PartialEq)] enum Kind { Fixed, Nested, Mixed, Tail }
struct Shape { name: &'static str, kind: Kind, key: (usize, usize), common: usize, value: (usize, usize), cap: usize }
fn build(s: &Shape, g: &mut Rng) -> Block2 {
    let mut keys = std::collections::BTreeMap::new(); let mut size = 0;
    let stem: Vec<u8> = (0..4096).map(|_| g.next() as u8).collect();
    let mut i = 0usize;
    loop {
        i += 1;
        let k: Vec<u8> = match s.kind {
            Kind::Nested => stem[..(i - 1).min(4096)].to_vec(),
            Kind::Tail => { let n = s.key.0; let mut k = stem[..n].to_vec(); k[n - 2..].copy_from_slice(&(i as u16).to_be_bytes()); k }
            _ => { let n = g.within(s.key).max(s.common); let c = if s.kind == Kind::Mixed { g.to(s.common + 1) } else { s.common }; let mut k = stem[..c].to_vec(); k.extend((c..n).map(|_| g.next() as u8)); k }
        };
        let v = g.within(s.value);
        let len = 6 + k.len() + v;
        if size + len > s.cap || i > 20000 { break; }
        if keys.contains_key(&k) { continue; }
        size += len; keys.insert(k, (0..v).map(|_| g.next() as u8).collect::<Vec<u8>>());
    }
    let mut raw = Vec::new();
    for (k, v) in &keys { raw.extend((k.len() as u16).to_le_bytes()); raw.extend((v.len() as u32).to_le_bytes()); raw.extend(k); raw.extend(v); }
    let mut coded = Vec::new(); prefix::encode_into(&raw, &mut coded).unwrap();
    let keys: Vec<_> = keys.into_keys().collect();
    Block2 { raw, coded, first: keys[0].clone(), last: keys[keys.len() - 1].clone(), keys }
}
const PAIRS: usize = 30;
fn median(v: &mut [f64]) -> f64 { v.sort_by(f64::total_cmp); if v.is_empty() { f64::NAN } else { (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0 } }
struct Mode { order: u8, split: bool }
fn mode() -> Mode { Mode { order: std::env::var("OWN_ORDER").map_or(0, |v| v.parse().unwrap()), split: std::env::var("OWN_SPLIT").map_or(true, |v| v == "1") } }
/// ratio = b / a, paired. `order`: 0 alternate, 1 a first, 2 b first. `split`: both sides use different halves of the inputs in turn.
fn pairs(units: usize, reps: usize, a: &mut dyn FnMut(usize), b: &mut dyn FnMut(usize)) -> (f64, f64, f64, usize, f64) {
    let m = mode(); let half = units / 2;
    let run = |f: &mut dyn FnMut(usize), part: usize| { let r = if m.split { part * half..(part + 1) * half } else { 0..units }; let p = on_p(); let t = cpu(); for _ in 0..reps { for i in r.clone() { f(i); } } let d = cpu() - t; (d as f64 / (r.len() * reps) as f64, p && on_p()) };
    let (mut ra, mut rb, mut q, mut qp) = (vec![], vec![], vec![], vec![]);
    for k in 0..4 + PAIRS {
        let first_a = match m.order { 0 => k % 2 == 0, 1 => true, _ => false };
        let (x, y) = if first_a { let x = run(a, 0); let y = run(b, 1); (x, y) } else { let y = run(b, 0); let x = run(a, 1); (x, y) };
        if k < 4 { continue; }
        ra.push(x.0); rb.push(y.0); q.push(y.0 / x.0); if x.1 && y.1 { qp.push(y.0 / x.0); }
    }
    let n = qp.len(); (median(&mut ra), median(&mut rb), median(&mut q), n, median(&mut qp))
}
fn report(op: &str, shape: &str, what: &str, r: (f64, f64, f64, usize, f64)) { println!("OWN {op} {shape} {what} a_ns={:.1} b_ns={:.1} ratio={:.3} p_pairs={} p_ratio={:.3}", r.0, r.1, r.2, r.3, r.4); }

pub fn run(only: &str) {
    #[cfg(target_os = "macos")] unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
    let f = |name, kind, key, common, value, cap| Shape { name, kind, key, common, value, cap };
    use Kind::*;
    let shapes = [
        f("short-keys", Fixed, (10, 14), 4, (0, 8), 32768), f("k24-v32", Fixed, (24, 24), 16, (32, 32), 32768),
        f("k64-same56", Fixed, (64, 64), 56, (8, 8), 32768), f("k64-same0", Fixed, (64, 64), 0, (8, 8), 32768),
        f("k256-same250", Fixed, (256, 256), 250, (4, 4), 32768), f("v300", Fixed, (20, 20), 8, (250, 350), 32768),
        f("v2000", Fixed, (20, 20), 8, (1500, 2500), 32768), f("k4000", Tail, (4000, 4000), 0, (0, 0), 32768),
        f("nested", Nested, (0, 0), 0, (0, 3), 32768), f("k33-v33", Fixed, (33, 33), 0, (32, 33), 32768),
        f("rest65", Fixed, (40, 40), 8, (33, 34), 32768), f("mixed", Mixed, (1, 200), 60, (0, 200), 32768),
        f("v64-99", Fixed, (16, 16), 12, (60, 99), 32768), f("tail2", Tail, (12, 12), 0, (0, 0), 32768),
        f("two-rows", Fixed, (30, 30), 10, (20, 60), 180), f("rows12", Fixed, (24, 40), 12, (0, 40), 700),
    ];
    for (seed, s) in shapes.iter().enumerate() {
        if !only.is_empty() && !s.name.contains(only) { continue; }
        let mut g = Rng(0x9e37 + seed as u64 * 7919);
        let count = (2 * (1 << 20) / s.cap).clamp(2, 4096) & !1;
        let bs: Vec<Block2> = (0..count).map(|_| build(s, &mut g)).collect();
        let bs = &bs[..];
        println!("SHAPE {} blocks={count} rows={} raw={} coded={}", s.name, bs[0].keys.len(), bs[0].raw.len(), bs[0].coded.len());
        #[cfg(feature = "makoto-blocks")] let makoto = true;
        #[cfg(not(feature = "makoto-blocks"))] let makoto = false;
        // encode
        {
            let (mut o1, mut o2) = (Vec::new(), Vec::new());
            let mut m = |i: usize| { let r = blocks::encode_into(&bs[i].raw, &mut o1); black_box((r.is_ok(), o1.len())); };
            let mut r = |i: usize| { let r = prefix::encode_into(&bs[i].raw, &mut o2); black_box((r.is_ok(), o2.len())); };
            if makoto { report("encode", s.name, "rust/makoto", pairs(count, 2, &mut m, &mut r)); }
            let mut o3 = Vec::new(); let mut r2 = |i: usize| { let r = prefix::encode_into(&bs[i].raw, &mut o3); black_box((r.is_ok(), o3.len())); };
            report("encode", s.name, "control", pairs(count, 2, &mut r2, &mut r));
            let mut o4 = Vec::new(); let mut sf = |i: usize| { let r = safe::encode_into(&bs[i].raw, &mut o4); black_box((r.is_ok(), o4.len())); };
            for i in 0..count { sf(i); let mut w = Vec::new(); prefix::encode_into(&bs[i].raw, &mut w).unwrap(); let mut x = Vec::new(); safe::encode_into(&bs[i].raw, &mut x).unwrap(); assert!(x == w); fast::encode_into(&bs[i].raw, &mut x).unwrap(); assert!(x == w); }
            report("encode", s.name, "safe/makoto", pairs(count, 2, &mut m, &mut sf));
            let mut o5 = Vec::new(); let mut fs = |i: usize| { let r = fast::encode_into(&bs[i].raw, &mut o5); black_box((r.is_ok(), o5.len())); };
            report("encode", s.name, "unsafe/makoto", pairs(count, 2, &mut m, &mut fs));
        }
        // decode
        {
            macro_rules! dec { ($f:path) => {{ let (mut a, mut b) = (Vec::new(), Vec::new()); move |i: usize| { let x = &bs[i]; let r = $f(&x.coded, x.raw.len(), &x.first, &x.last, &mut a, &mut b); black_box((r.is_ok(), a.len(), b.len())); } }} }
            let (mut m, mut r, mut r2, mut sf, mut fs) = (dec!(blocks::decode_into), dec!(prefix::decode_into), dec!(prefix::decode_into), dec!(safe::decode_into), dec!(fast::decode_into));
            for x in bs { for f in [safe::decode_into, fast::decode_into] { let (mut a, mut b) = (vec![], vec![]); f(&x.coded, x.raw.len(), &x.first, &x.last, &mut a, &mut b).unwrap(); assert!(a == x.raw && b.len() == x.keys.len()); } }
            if makoto { report("decode", s.name, "rust/makoto", pairs(count, 2, &mut m, &mut r)); }
            report("decode", s.name, "control", pairs(count, 2, &mut r2, &mut r));
            report("decode", s.name, "safe/makoto", pairs(count, 2, &mut m, &mut sf));
            report("decode", s.name, "unsafe/makoto", pairs(count, 2, &mut m, &mut fs));
        }
        // index
        {
            macro_rules! idx { ($f:path) => {{ let mut b = Vec::new(); move |i: usize| { let x = &bs[i]; b.clear(); let r = $f(&x.raw, &x.first, &x.last, &mut b); black_box((r.is_ok(), b.len())); } }} }
            let (mut m, mut r, mut r2, mut sf, mut fs) = (idx!(Decoded::index_plain), idx!(rust_index), idx!(rust_index), idx!(safe::index_plain), idx!(fast::index_plain));
            for x in bs { let mut w = vec![]; rust_index(&x.raw, &x.first, &x.last, &mut w).unwrap(); for f in [safe::index_plain, fast::index_plain] { let mut b = vec![]; f(&x.raw, &x.first, &x.last, &mut b).unwrap(); assert!(b == w); } }
            if makoto { report("index", s.name, "rust/makoto", pairs(count, 3, &mut m, &mut r)); }
            report("index", s.name, "control", pairs(count, 3, &mut r2, &mut r));
            report("index", s.name, "safe/makoto", pairs(count, 3, &mut m, &mut sf));
            report("index", s.name, "unsafe/makoto", pairs(count, 3, &mut m, &mut fs));
        }
        if bs.iter().any(|b| b.keys.len() < 2) { continue; }
        let ready = |head: bool| -> Vec<RefCell2> { bs.iter().map(|b| { let mut d = Decoded { bytes: b.raw.clone(), ..Decoded::empty() }; rust_index(&b.raw, &b.first, &b.last, &mut d.offsets).unwrap(); if head && d.offsets.len() >= 16 { d.build_heads(); d.point_reads = 4; } RefCell2(d) }).collect() };
        // heads
        if bs.iter().all(|b| b.keys.len() >= 16) {
            let mut d = ready(false); let mut d2 = ready(false); let mut d3 = ready(false); let d4 = ready(false);
            let mut m = |i: usize| { d[i].0.build_heads(); black_box(d[i].0.heads.len()); };
            #[cfg(feature = "makoto-blocks")] let set = |on: bool| blocks::REFERENCE.store(on, std::sync::atomic::Ordering::Relaxed);
            #[cfg(not(feature = "makoto-blocks"))] let set = |_: bool| {};
            let mut r = |i: usize| { set(true); d2[i].0.build_heads(); black_box(d2[i].0.heads.len()); set(false); };
            let mut r2 = |i: usize| { set(true); d3[i].0.build_heads(); black_box(d3[i].0.heads.len()); set(false); };
            let mut sf = |i: usize| { black_box(safe::heads(&d4[i].0.bytes, &d4[i].0.offsets)); };
            if makoto { report("heads", s.name, "rust/makoto", pairs(count, 6, &mut m, &mut r)); }
            report("heads", s.name, "control", pairs(count, 6, &mut r2, &mut r));
            report("heads", s.name, "safe/makoto", pairs(count, 6, &mut m, &mut sf));
        }
        // find: hits at the first, a middle and the last row, random hits, misses; with heads (if any) and without
        let n = 8192;
        for (label, head) in [("heads", true), ("plain", false)] {
            if head && bs.iter().any(|b| b.keys.len() < 16) { continue; }
            for pos in ["first", "last", "hit", "miss"] {
                let half = bs.len() / 2;
                let probes: Vec<(usize, Vec<u8>)> = (0..n).map(|i| { let b = i * 2 / n * half + g.to(half); let k = &bs[b].keys;
                    let key = match pos { "first" => k[0].clone(), "last" => k[k.len() - 1].clone(), "hit" => k[g.to(k.len())].clone(),
                        _ => loop { let mut q = k[g.to(k.len() - 1)].clone(); if g.to(2) == 0 || q.is_empty() { q.push(g.next() as u8); } else { let n = q.len() - 1; q[n] = q[n].wrapping_add(1); } if q > k[0] && q < k[k.len() - 1] && k.binary_search(&q).is_err() { break q; } } }; (b, key) }).collect();
                let dd = ready(head); let dd: Vec<Decoded> = dd.into_iter().map(|d| d.0).collect();
                let probes = &probes; let dd = &dd;
                macro_rules! fnd { ($f:expr) => {{ let f = $f; move |i: usize| { let (b, k) = &probes[i]; let d = &dd[*b]; black_box(f(&d.bytes[..], &d.offsets[..], &d.heads[..], d.shared, &k[..])); } }} }
                fn rust_find(bytes: &[u8], offsets: &[u16], heads: &[u32], shared: u16, key: &[u8]) -> Option<u16> {
                    let at = |o: u16| -> &[u8] { let r = &bytes[o as usize..]; let len = u16::from_le_bytes(r[..2].try_into().unwrap()) as usize; &r[ROW_HEADER..ROW_HEADER + len] };
                    let skip = shared as usize; let suffix = &key[skip..]; let mut offsets = offsets;
                    if !heads.is_empty() { let head = key_head(suffix); let low = heads.partition_point(|&h| h < head);
                        let high = if heads.get(low) == Some(&head) { low + heads[low..].partition_point(|&h| h == head) } else { low };
                        let start = low * HEAD_STRIDE; offsets = &offsets[start..((high + 1) * HEAD_STRIDE).min(offsets.len())]; }
                    let index = offsets.binary_search_by(|&o| at(o)[skip..].cmp(suffix)).ok()?; Some(offsets[index])
                }
                for i in 0..n { let (b, k) = &probes[i]; let d = &dd[*b]; let w = rust_find(&d.bytes, &d.offsets, &d.heads, d.shared, k); assert_eq!(w, safe::find(&d.bytes, &d.offsets, &d.heads, d.shared, k)); assert_eq!(w, fast::find(&d.bytes, &d.offsets, &d.heads, d.shared, k)); assert_eq!(w.is_some(), pos != "miss");
                    #[cfg(feature = "makoto-blocks")] assert_eq!(Some(w), blocks::find(&d.bytes, &d.offsets, &d.heads, d.shared, k)); }
                let op = format!("find-{label}-{pos}");
                #[cfg(feature = "makoto-blocks")] let mut m = fnd!(|a: &[u8], b: &[u16], c: &[u32], d: u16, e: &[u8]| blocks::find(a, b, c, d, e).unwrap());
                #[cfg(not(feature = "makoto-blocks"))] let mut m = fnd!(rust_find);
                let (mut r, mut r2, mut sf, mut fs) = (fnd!(rust_find), fnd!(rust_find), fnd!(safe::find), fnd!(fast::find));
                if makoto { report(&op, s.name, "rust/makoto", pairs(n, 1, &mut m, &mut r)); }
                report(&op, s.name, "control", pairs(n, 1, &mut r2, &mut r));
                if pos == "hit" || pos == "miss" { report(&op, s.name, "safe/makoto", pairs(n, 1, &mut m, &mut sf)); report(&op, s.name, "unsafe/makoto", pairs(n, 1, &mut m, &mut fs)); }
            }
        }
    }
}
struct RefCell2(Decoded);
