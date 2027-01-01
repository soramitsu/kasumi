// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_cutoff(v0: u64) -> u64 {
    let mut v1: u64;
    let mut v2: u64;
    let mut v3: bool;
    let mut v4: u64;
    v1 = v0 / 8u64;
    v2 = v0 % 8u64;
    v3 = v2 == 0u64;
    if v3 {
        v4 = v1;
    }
    else {
        v4 = (v1).wrapping_add(1u64);
    }
    return v4;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_single(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u8;
    v2 = v0 >= 2u64;
    if v2 {
        v4 = v0 < v1;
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

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_6sparse_below(v0: u64, v1: u64) -> bool {
    v0 < v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_below(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u8;
    v2 = v0 < v1;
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
pub fn makoto_6kasumi_6sparse_multiple(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u64;
    let mut v5: bool;
    let mut v6: u8;
    v2 = v0 != 0u64;
    if v2 {
        v4 = v1 / 2u64;
        v5 = v0 <= v4;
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

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_narrow(v0: u64, v1: u64) -> u8 {
    u8::from(v0.saturating_mul(8) < v1)
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_limit(v0: u64) -> u64 {
    let mut v1: bool;
    let mut v2: u64;
    v1 = v0 < 4096u64;
    if v1 {
        v2 = v0;
    }
    else {
        v2 = 4096u64;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_stop(v0: u64, v1: u64, v2: u64) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: u8;
    v3 = v0 > v2;
    if v3 {
        v4 = true;
    }
    else {
        v5 = v1 >= v2;
        v4 = v5;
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
pub fn makoto_6kasumi_6sparse_broad(v0: u64, v1: u64) -> u64 {
    let mut v2: bool;
    let mut v3: u64;
    v2 = v0 > v1;
    if v2 {
        v3 = v0;
    }
    else {
        v3 = v1;
    }
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_minimum(v0: u64, v1: u64) -> u64 {
    v0.min(v1)
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn flags_makoto_6kasumi_6sparse_existence(v0: bool, v1: bool) -> u8 {
    if v0 { 0 } else if v1 { 1 } else { 2 }
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_existence(v0: u8, v1: u8) -> u8 {
    if v0 != 0 { 0 } else { 2 - u8::from(v1 != 0) }
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_6sparse_scheduled(v0: u8, v1: u8) -> bool {
    v0 == v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_scheduled(v0: u8, v1: u8) -> u8 {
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
#[allow(dead_code, clippy::too_many_arguments)]
pub fn flag_order_makoto_6kasumi_6sparse_priority(v0: bool, v1: u64, v2: u64, v3: bool, v4: u64, v5: u64) -> ::core::cmp::Ordering {
    (v0, v1, v2).cmp(&(v3, v4, v5))
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6sparse_priority(v0: u8, v1: u64, v2: u64, v3: u8, v4: u64, v5: u64) -> u8 {
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: bool;
    let mut v11: bool;
    let mut v12: u8;
    v6 = v0 < v3;
    if v6 {
        return 0u8;
    }
    v7 = v0 > v3;
    if v7 {
        return 2u8;
    }
    v8 = v1 < v4;
    if v8 {
        return 0u8;
    }
    v9 = v1 > v4;
    if v9 {
        return 2u8;
    }
    v10 = v2 < v5;
    if v10 {
        return 0u8;
    }
    v11 = v2 > v5;
    if v11 {
        v12 = 2u8;
    }
    else {
        v12 = 1u8;
    }
    return v12;
}
