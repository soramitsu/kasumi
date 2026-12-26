// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_6sample_start(v0: u64) -> bool {
    v0 > 8u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sample_start(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 > 8u64;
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
pub fn makoto_6kasumi_6sample_record(v0: u64, v1: u64) -> u64 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u64;
    v2 = v1 > 1u64;
    if v2 {
        v3 = true;
    }
    else {
        v4 = v0 >= 8u64;
        v3 = v4;
    }
    if v3 {
        return 0u64;
    }
    v5 = (v0).wrapping_add(1u64);
    return v5;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_6sample_full(v0: u64) -> bool {
    v0 == 8u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sample_full(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 == 8u64;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}
