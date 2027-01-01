// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_9admission_admit(v0: u64, v1: u64, v2: u64) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u8;
    v3 = v0 == 0u64;
    if v3 {
        return 0u8;
    }
    v4 = v1 < v2;
    if v4 {
        v5 = 1u8;
    }
    else {
        v5 = 2u8;
    }
    return v5;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_9admission_grow(v0: u64, v1: u64) -> u64 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u64;
    let mut v5: bool;
    let mut v6: u64;
    v2 = v1 == 0u64;
    if v2 {
        return 0u64;
    }
    v3 = v0 == 0u64;
    if v3 {
        return 1u64;
    }
    v4 = v1 / 2u64;
    v5 = v0 > v4;
    if v5 {
        return v1;
    }
    v6 = (v0).wrapping_mul(2u64);
    return v6;
}
