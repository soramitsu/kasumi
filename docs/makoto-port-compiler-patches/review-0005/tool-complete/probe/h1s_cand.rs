//@ makoto_2rv_4main_h1
// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_2rv_4main_h1(v0: &[u8], v1: &[u8], v2: usize) -> usize {
    let mut v3: usize;
    let mut v4: usize;
    let mut v5: usize;
    let mut v6: bool;
    let mut v7: usize;
    let mut v8: u8;
    let mut v9: usize;
    let mut v10: u8;
    let mut v11: bool;
    v3 = 0usize;
    {
        let shared = v2.saturating_sub(v3.wrapping_add(1));
        let ranges = v0.get(v3.wrapping_add(1)..).and_then(|s| s.get(..shared)).zip(v1.get(v3.wrapping_add(1)..).and_then(|s| s.get(..shared)));
        if let Some((a, b)) = ranges {
            // Both streams have the same length.
            #[inline(always)]
            fn shared_prefix(a: &[u8], b: &[u8]) -> usize {
                let ((x, s), (y, t)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
                for (i, (l, r)) in x.iter().zip(y).enumerate() {
                    let different = u64::from_le_bytes(*l) ^ u64::from_le_bytes(*r);
                    if different != 0 { return i * 8 + different.trailing_zeros() as usize / 8; }
                }
                x.len() * 8 + s.iter().zip(t).take_while(|(l, r)| l == r).count()
            }
            let skipped = shared_prefix(a, b);
            v3 = v3.wrapping_add(skipped);
            if skipped < shared { return v3.wrapping_add(1); }
        }
    }
    loop {
        v4 = v3;
        v5 = (v4).wrapping_add(1usize);
        v3 = v5;
        v6 = v3 < v2;
        if !v6 { break; }
        v7 = v3;
        v8 = v0[v7];
        v9 = v3;
        v10 = v1[v9];
        v11 = v8 != v10;
        if v11 {
            return v3;
        }
    }
    return v3;
}

//@ makoto_2rv_4main_h5
// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_2rv_4main_h5(v0: &[u8], v1: &[u8], v2: usize) -> usize {
    let mut v3: usize;
    let mut v4: usize;
    let mut v5: usize;
    let mut v6: bool;
    let mut v7: usize;
    let mut v8: u8;
    let mut v9: usize;
    let mut v10: u8;
    let mut v11: bool;
    let mut v12: usize;
    let mut v13: usize;
    v3 = 0usize;
    v4 = v2;
    loop {
        v5 = (v4).wrapping_sub(1usize);
        v4 = v5;
        v6 = v4 != 0usize;
        if !v6 { break; }
        v7 = v3;
        v8 = v0[v7];
        v9 = v3;
        v10 = v1[v9];
        v11 = v8 != v10;
        if v11 {
            return v3;
        }
        v12 = v3;
        v13 = (v12).wrapping_add(1usize);
        v3 = v13;
    }
    return v3;
}

//@ makoto_2rv_4main_h6
// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_2rv_4main_h6(v0: &[u8], v1: &[u8], v2: usize) -> usize {
    let mut v3: usize;
    let mut v4: usize;
    let mut v5: u8;
    let mut v6: usize;
    let mut v7: u8;
    let mut v8: bool;
    let mut v9: usize;
    let mut v10: usize;
    let mut v11: bool;
    let mut v12: bool;
    v3 = 0usize;
    {
        let shared = v2.saturating_sub(v3.wrapping_add(1));
        let ranges = v0.get(v3..).and_then(|s| s.get(..shared)).zip(v1.get(v3..).and_then(|s| s.get(..shared)));
        if let Some((a, b)) = ranges {
            // Both streams have the same length.
            #[inline(always)]
            fn shared_prefix(a: &[u8], b: &[u8]) -> usize {
                let ((x, s), (y, t)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
                for (i, (l, r)) in x.iter().zip(y).enumerate() {
                    let different = u64::from_le_bytes(*l) ^ u64::from_le_bytes(*r);
                    if different != 0 { return i * 8 + different.trailing_zeros() as usize / 8; }
                }
                x.len() * 8 + s.iter().zip(t).take_while(|(l, r)| l == r).count()
            }
            let skipped = shared_prefix(a, b);
            v3 = v3.wrapping_add(skipped);
        }
    }
    loop {
        v4 = v3;
        v5 = v0[v4];
        v6 = v3;
        v7 = v1[v6];
        v8 = v5 == v7;
        v9 = v3;
        v10 = (v9).wrapping_add(1usize);
        v3 = v10;
        if v8 {
            v12 = v3 < v2;
            v11 = v12;
        }
        else {
            v11 = false;
        }
        if !v11 { break; }
    }
    return v3;
}

//@ makoto_2rv_4main_h7
// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_2rv_4main_h7(v0: &[u8], v1: &[u8], v2: usize) -> usize {
    let mut v3: usize;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: usize;
    let mut v7: usize;
    let mut v8: usize;
    let mut v9: usize;
    let mut v10: u8;
    let mut v11: usize;
    let mut v12: usize;
    let mut v13: u8;
    let mut v14: bool;
    v3 = 0usize;
    {
        let shared = v2.saturating_sub(v3);
        let ranges = v0.get(v3..).and_then(|s| s.get(..shared)).zip(v1.get(v3..).and_then(|s| s.get(..shared)));
        if let Some((a, b)) = ranges {
            // Both streams have the same length.
            #[inline(always)]
            fn shared_prefix(a: &[u8], b: &[u8]) -> usize {
                let ((x, s), (y, t)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
                for (i, (l, r)) in x.iter().zip(y).enumerate() {
                    let different = u64::from_le_bytes(*l) ^ u64::from_le_bytes(*r);
                    if different != 0 { return i * 8 + different.trailing_zeros() as usize / 8; }
                }
                x.len() * 8 + s.iter().zip(t).take_while(|(l, r)| l == r).count()
            }
            let skipped = shared_prefix(a, b);
            v3 = v3.wrapping_add(skipped);
        }
    }
    loop {
        v4 = v3 < v2;
        if v4 {
            v6 = v3;
            v7 = (v6).wrapping_add(1usize);
            v3 = v7;
            v8 = (v3).wrapping_sub(1usize);
            v9 = v8;
            v10 = v0[v9];
            v11 = (v3).wrapping_sub(1usize);
            v12 = v11;
            v13 = v1[v12];
            v14 = v10 == v13;
            v5 = v14;
        }
        else {
            v5 = false;
        }
        if !v5 { break; }
    }
    return v3;
}

