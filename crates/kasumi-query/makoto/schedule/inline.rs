// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_8schedule_probe(v0: u64) -> u8 {
    let mut v1: u64;
    let mut v2: u64;
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: u8;
    v1 = (v0).wrapping_sub(1u64);
    v2 = v0 & v1;
    v3 = v2 == 0u64;
    if v3 {
        v5 = v0 != 0u64;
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

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_8schedule_seed(v0: u64) -> u64 {
    let mut v1: u64;
    v1 = (v0).wrapping_add(1u64);
    return v1;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_8schedule_advance(v0: u64, v1: u64) -> u64 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u64;
    v2 = v1 != 1u64;
    if v2 {
        return 1u64;
    }
    v3 = v0 == 18446744073709551615u64;
    if v3 {
        v4 = v0;
    }
    else {
        v4 = (v0).wrapping_add(1u64);
    }
    return v4;
}
