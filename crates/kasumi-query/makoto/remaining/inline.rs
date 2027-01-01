// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_9remaining_empty(v0: u64) -> bool {
    v0 == 0u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_9remaining_empty(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 == 0u64;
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
pub fn makoto_6kasumi_9remaining_consume(v0: u64, v1: u64, v2: &mut u64) -> u8 {
    let mut v3: bool;
    let mut v4: u64;
    v3 = v1 > v0;
    if v3 {
        *v2 = v0;
        return 0u8;
    }
    v4 = (v0).wrapping_sub(v1);
    *v2 = v4;
    return 1u8;
}
