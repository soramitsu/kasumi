// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_6cursor_eligible(v0: u64) -> bool {
    v0 >= 64u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6cursor_eligible(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 >= 64u64;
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
pub fn makoto_6kasumi_6cursor_posting(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u64;
    let mut v4: bool;
    let mut v5: u8;
    v2 = v1 > 1152921504606846975u64;
    if v2 {
        return 1u8;
    }
    v3 = (16u64).wrapping_mul(v1);
    v4 = v0 <= v3;
    if v4 {
        v5 = 1u8;
    }
    else {
        v5 = 0u8;
    }
    return v5;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6cursor_lookahead(v0: u64, v1: u64) -> u64 {
    const SCALED: [u64; 16] = [2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32];
    if v1 == 0 || v0 == 0 { return 0; }
    SCALED.get(((v0 - 1) / v1) as usize).copied().unwrap_or(0)
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6cursor_pair(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u8;
    v2 = v0 >= 64u64;
    if v2 {
        v4 = v1 >= 64u64;
        v3 = v4;
    }
    else {
        v3 = false;
    }
    if v3 {
        v5 = 1u8;
    }
    else {
        v5 = 0u8;
    }
    return v5;
}
