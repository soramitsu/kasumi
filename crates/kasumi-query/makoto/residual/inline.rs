// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn reduced_makoto_6kasumi_8residual_limit(v0: u64, v1: u64, v2: u64) -> Option<u64> {
    (v0 != 0 && v1 == v0 && v2 != 0).then_some(v2.wrapping_sub(1))
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_8residual_limit(v0: u64, v1: u64, v2: u64) -> u64 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: u64;
    v3 = v0 == 0u64;
    if v3 {
        v4 = true;
    }
    else {
        v5 = v1 != v0;
        v4 = v5;
    }
    if v4 {
        v6 = true;
    }
    else {
        v7 = v2 == 0u64;
        v6 = v7;
    }
    if v6 {
        return v2;
    }
    v8 = (v2).wrapping_sub(1u64);
    return v8;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn optional_makoto_6kasumi_8residual_prefer(index: Option<u64>, fallback: Option<u64>) -> Option<u64> {
    index.or(fallback)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_8residual_prefer(v0: u8, v1: u64, v2: u64) -> u64 {
    let mut v3: bool;
    v3 = v0 == 0u8;
    if v3 {
        return v2;
    }
    return v1;
}
