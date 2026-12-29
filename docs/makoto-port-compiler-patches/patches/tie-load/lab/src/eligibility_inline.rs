// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_11eligibility_exact(v0: u64, v1: u64) -> bool {
    v0 == v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_11eligibility_exact(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u8;
    v2 = v0 == v1;
    if v2 {
        v3 = 1u8;
    }
    else {
        v3 = 0u8;
    }
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_11eligibility_fits(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u64;
    let mut v5: bool;
    let mut v6: u8;
    v2 = v1 <= v0;
    if v2 {
        v4 = (v0).wrapping_sub(v1);
        v5 = v4 >= 8u64;
        v3 = v5;
    }
    else {
        v3 = false;
    }
    if v3 {
        v6 = 1u8;
    }
    else {
        v6 = 0u8;
    }
    return v6;
}
