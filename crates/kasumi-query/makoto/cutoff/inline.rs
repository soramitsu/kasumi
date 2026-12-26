// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6cutoff_eligible(v0: u64, v1: u64, v2: u64) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u64;
    let mut v6: bool;
    let mut v7: u8;
    v3 = v0 >= 2u64;
    if v3 {
        v5 = v2 / 2u64;
        v6 = v1 <= v5;
        v4 = v6;
    }
    else {
        v4 = false;
    }
    if v4 {
        v7 = 1u8;
    }
    else {
        v7 = 0u8;
    }
    return v7;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6cutoff_budget(v0: u64, v1: u64, v2: u64, v3: u64) -> u64 {
    let i = v2.wrapping_sub(1);
    let indices = i | v3.wrapping_sub(1);
    let product = i.wrapping_mul(v3);
    let limit = if v0 < v1 { v0 } else { v1.wrapping_sub(1) };
    if (v1 > product) & (indices < 8) & (limit > product) { limit - product } else { 0 }
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6cutoff_step(v0: u64, v1: u64, v2: u64, v3: &mut u64) -> u8 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper9(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    let mut v4: u64;
    let mut v5: bool;
    let mut v6: u8;
    let arg0 = v0;
    let arg1 = v1;
    v4 = helper9(arg0, arg1);
    *v3 = v4;
    v5 = *v3 > v2;
    if v5 {
        v6 = 1u8;
    }
    else {
        v6 = 0u8;
    }
    return v6;
}
