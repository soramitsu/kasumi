// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_4tiny_admit(v0: u64) -> bool {
    v0 <= 7u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4tiny_admit(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 <= 7u64;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4tiny_fixed(v0: u64, v1: u64, v2: u64) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: u8;
    v3 = v0 == v2;
    if v3 {
        v5 = v1 == v2;
        v4 = v5;
    }
    else {
        v4 = false;
    }
    if v4 {
        v6 = 1u8;
    }
    else {
        v6 = 0u8;
    }
    return v6;
}
