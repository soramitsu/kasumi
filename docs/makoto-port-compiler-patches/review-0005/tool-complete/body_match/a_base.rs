//@ makoto_2rv_4main_l1
// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_2rv_4main_l1(v0: &[u8], v1: &[u8], v2: usize, v3: &mut usize) -> usize {
    let mut v4: usize;
    let mut v5: bool;
    let mut v6: usize;
    let mut v7: u8;
    let mut v8: usize;
    let mut v9: u8;
    let mut v10: bool;
    let mut v11: usize;
    let mut v12: usize;
    let mut v13: bool;
    v4 = 0usize;
    loop {
        v5 = v4 != v2;
        if !v5 { break; }
        v6 = v4;
        v7 = v0[v6];
        v8 = v4;
        v9 = v1[v8];
        v10 = v7 != v9;
        if v10 {
            return v4;
        }
        v11 = v4;
        v12 = (v11).wrapping_add(1usize);
        v4 = v12;
        v13 = v4 > v2;
        if v13 {
            return 77usize;
        }
    }
    *v3 = v4;
    return v4;
}

//@ makoto_2rv_4main_l2
// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_2rv_4main_l2(v0: &[u8], v1: &[u8], v2: usize, v3: &mut usize) -> usize {
    let mut v4: usize;
    let mut v5: bool;
    let mut v6: usize;
    let mut v7: usize;
    let mut v8: u8;
    let mut v9: usize;
    let mut v10: usize;
    let mut v11: u8;
    let mut v12: bool;
    let mut v13: usize;
    let mut v14: usize;
    v4 = v2;
    loop {
        v5 = v4 != 0usize;
        if !v5 { break; }
        v6 = (v2).wrapping_sub(v4);
        v7 = v6;
        v8 = v0[v7];
        v9 = (v2).wrapping_sub(v4);
        v10 = v9;
        v11 = v1[v10];
        v12 = v8 != v11;
        if v12 {
            return v4;
        }
        v13 = v4;
        v14 = (v13).wrapping_sub(1usize);
        v4 = v14;
    }
    *v3 = v4;
    return 0usize;
}

//@ makoto_2rv_4main_l3
// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_2rv_4main_l3(v0: &[u8], v1: &[u8], v2: usize, v3: &mut usize) -> usize {
    let mut v4: usize;
    let mut v5: usize;
    let mut v6: bool;
    let mut v7: usize;
    let mut v8: usize;
    let mut v9: u8;
    let mut v10: usize;
    let mut v11: usize;
    let mut v12: u8;
    let mut v13: bool;
    let mut v14: usize;
    let mut v15: usize;
    let mut v16: usize;
    v4 = v2;
    v5 = 18446744073709551615usize;
    {
        let shared = v4.saturating_sub(0usize);
        let left = v5.wrapping_add(1);
        let right = v5.wrapping_add(1);
        if shared != 0 && left <= v0.len() && shared <= v0.len() - left && right <= v1.len() && shared <= v1.len() - right {
            let (a, b) = (&v0[left..left + shared], &v1[right..right + shared]);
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
            v4 = v4.wrapping_sub(skipped);
            v5 = v5.wrapping_add(skipped);
            if skipped < shared { return v5; }
        }
    }
    loop {
        v6 = v4 > 0usize;
        if !v6 { break; }
        v7 = (v5).wrapping_add(1usize);
        v8 = v7;
        v9 = v0[v8];
        v10 = (v5).wrapping_add(1usize);
        v11 = v10;
        v12 = v1[v11];
        v13 = v9 != v12;
        if v13 {
            return v5;
        }
        v14 = (v5).wrapping_add(1usize);
        v5 = v14;
        v15 = v4;
        v16 = (v15).wrapping_sub(1usize);
        v4 = v16;
    }
    *v3 = v5;
    return v4;
}

