// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_width(v0: u64) -> u64 {
    (u64::BITS - v0.leading_zeros()) as u64
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_intersection(v0: u64, v1: u64, v2: &mut u64) -> u32 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u64 {
        (u64::BITS - v0.leading_zeros()) as u64
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64) -> u64 {
        v0.saturating_mul(v1)
    }
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: u64;
    let mut v6: u64;
    let mut v7: u64;
    let mut v8: u64;
    let mut v9: u64;
    let mut v10: u64;
    let mut v11: bool;
    let mut v12: bool;
    let mut v13: bool;
    let mut v14: bool;
    let arg0 = v1;
    v3 = helper6(arg0);
    let arg0 = v0;
    let arg1 = v3;
    v4 = helper8(arg0, arg1);
    v5 = v4;
    let arg0 = v0;
    v6 = helper6(arg0);
    let arg0 = v1;
    let arg1 = v6;
    v7 = helper8(arg0, arg1);
    v8 = v7;
    let arg0 = v0;
    let arg1 = v1;
    v9 = helper7(arg0, arg1);
    v10 = v9;
    let best = if v8 < v5 { (1u32, v8) } else { (0u32, v5) };
    let best = if v10 < best.1 { (2u32, v10) } else { best };
    *v2 = best.1;
    best.0
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_documents(v0: u64, v1: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u64 {
        (u64::BITS - v0.leading_zeros()) as u64
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64) -> u64 {
        v0.saturating_mul(v1)
    }
    let mut v2: bool;
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: u64;
    let arg0 = v1;
    v3 = helper6(arg0);
    v4 = (v3).wrapping_add(32u64);
    let arg0 = v0;
    let arg1 = v4;
    v5 = helper8(arg0, arg1);
    return v5;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_hash_steps(v0: u64, v1: u64, v2: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64) -> u64 {
        v0.saturating_mul(v1)
    }
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: u64;
    let arg0 = v1;
    let arg1 = v2;
    v3 = helper7(arg0, arg1);
    let arg0 = v3;
    let arg1 = 4u64;
    v4 = helper8(arg0, arg1);
    let arg0 = v0;
    let arg1 = v4;
    v5 = helper7(arg0, arg1);
    return v5;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_packed(v0: u64, v1: u64, v2: u64) -> u32 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: u64;
    let mut v9: bool;
    let mut v10: bool;
    let mut v11: u64;
    let mut v12: bool;
    let mut v13: bool;
    let mut v14: u64;
    let mut v15: bool;
    let mut v16: u32;
    v3 = v0 < 3u64;
    if v3 {
        v4 = true;
    }
    else {
        v5 = v0 > 256u64;
        v4 = v5;
    }
    if v4 {
        v6 = true;
    }
    else {
        v7 = v1 < 1024u64;
        v6 = v7;
    }
    if v6 {
        return 0u32;
    }
    v8 = v2 / 8u64;
    v9 = v1 >= v8;
    if v9 {
        v11 = v2 / 8u64;
        v12 = v1 > v11;
        if v12 {
            v13 = true;
        }
        else {
            v14 = v2 % 8u64;
            v15 = v14 == 0u64;
            v13 = v15;
        }
        v10 = v13;
    }
    else {
        v10 = false;
    }
    if v10 {
        v16 = 1u32;
    }
    else {
        v16 = 0u32;
    }
    return v16;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_ordered(v0: u64, v1: u64, v2: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u64 {
        (u64::BITS - v0.leading_zeros()) as u64
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64) -> u64 {
        v0.saturating_mul(v1)
    }
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: u64;
    let mut v6: u64;
    let mut v7: u64;
    let mut v8: u64;
    let mut v9: bool;
    let mut v10: u64;
    let mut v11: u64;
    let arg0 = v1;
    v3 = helper6(arg0);
    let arg0 = v2;
    let arg1 = v3;
    v4 = helper8(arg0, arg1);
    v5 = v4;
    let arg0 = v0;
    let arg1 = v1;
    v6 = helper8(arg0, arg1);
    let arg0 = v2;
    let arg1 = v6;
    v7 = helper7(arg0, arg1);
    v8 = v7;
    v9 = v5 < v8;
    if v9 {
        v10 = v5;
    }
    else {
        v10 = v8;
    }
    let arg0 = v0;
    let arg1 = v10;
    v11 = helper7(arg0, arg1);
    return v11;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_route(v0: u64, v1: u64, v2: u8, v3: u8, v4: u8) -> u8 {
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: u64;
    let mut v10: bool;
    v5 = v2 == 1u8;
    if v5 {
        return 1u8;
    }
    v6 = v0 == 0u64;
    if v6 {
        return 0u8;
    }
    v7 = v3 == 1u8;
    if v7 {
        v8 = v4 == 1u8;
        if v8 {
            return 2u8;
        }
        v9 = v1 / 2u64;
        v10 = v0 <= v9;
        if v10 {
            return 3u8;
        }
    }
    return 4u8;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_alternative(v0: u64, v1: u64, v2: u64, v3: u64, v4: u64) -> u8 {
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: bool;
    let mut v11: u64;
    let mut v12: u64;
    let mut v13: u64;
    let mut v14: bool;
    let mut v15: bool;
    let mut v16: bool;
    let mut v17: bool;
    let mut v18: u8;
    v5 = v1 > 0u64;
    if v5 {
        v7 = v1 >= v0;
        v6 = v7;
    }
    else {
        v6 = false;
    }
    if v6 {
        v8 = v1 <= v3;
        if v8 {
            v10 = v1 < v4;
            v9 = v10;
        }
        else {
            v9 = false;
        }
        if v9 {
            return 2u8;
        }
        v11 = (v1).wrapping_sub(v0);
        v12 = v11 / 2u64;
        v13 = (v1).wrapping_sub(v12);
        v14 = v13 <= v3;
        if v14 {
            v16 = v13 < v4;
            v15 = v16;
        }
        else {
            v15 = false;
        }
        if v15 {
            return 3u8;
        }
    }
    v17 = v2 <= v3;
    if v17 {
        v18 = 1u8;
    }
    else {
        v18 = 0u8;
    }
    return v18;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_lower(v0: u64, v1: u64, v2: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u64 {
        (u64::BITS - v0.leading_zeros()) as u64
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64) -> u64 {
        v0.saturating_mul(v1)
    }
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: u64;
    let mut v6: bool;
    let mut v7: u64;
    let mut v8: u64;
    let mut v9: bool;
    let mut v10: u64;
    let mut v11: u64;
    let arg0 = v1;
    v3 = helper6(arg0);
    let arg0 = v0;
    let arg1 = v3;
    v4 = helper8(arg0, arg1);
    v5 = v4;
    v6 = v1 < v2;
    if v6 {
        v7 = v1;
    }
    else {
        v7 = v2;
    }
    v8 = v7;
    v9 = v5 > v8;
    if v9 {
        v10 = v5;
    }
    else {
        v10 = v8;
    }
    let arg0 = v0;
    let arg1 = v10;
    v11 = helper7(arg0, arg1);
    return v11;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_decision(v0: u64, v1: u64, v2: u64) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u8;
    v3 = v0 > v2;
    if v3 {
        return 0u8;
    }
    v4 = v1 <= v2;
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
pub fn makoto_6kasumi_4cost_classification(v0: u64, v1: u64, v2: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u64 {
        (u64::BITS - v0.leading_zeros()) as u64
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64) -> u64 {
        v0.saturating_mul(v1)
    }
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: u64;
    let mut v11: u64;
    let mut v12: u64;
    let mut v13: u64;
    let mut v14: u64;
    let mut v15: u64;
    let mut v16: u64;
    let mut v17: u64;
    let mut v18: u64;
    let mut v19: u64;
    v3 = v0 == 0u64;
    if v3 {
        v4 = true;
    }
    else {
        v5 = v0 > 8u64;
        v4 = v5;
    }
    if v4 {
        v6 = true;
    }
    else {
        v7 = v1 > v2;
        v6 = v7;
    }
    if v6 {
        v8 = true;
    }
    else {
        v9 = v0 > v2;
        v8 = v9;
    }
    if v8 {
        return 0u64;
    }
    v10 = (v2).wrapping_sub(1u64);
    v11 = v10 / v0;
    v12 = (1u64).wrapping_add(v11);
    v13 = (v0).wrapping_add(1u64);
    let arg0 = v12;
    v14 = helper6(arg0);
    v15 = (v13).wrapping_mul(v14);
    v16 = (v15).wrapping_add(1u64);
    v17 = v16 / 2u64;
    let arg0 = v1;
    let arg1 = v17;
    v18 = helper8(arg0, arg1);
    let arg0 = v0;
    let arg1 = v18;
    v19 = helper7(arg0, arg1);
    return v19;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_allowance(v0: u64, v1: u64, v2: u64) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: u64;
    let mut v8: u64;
    let mut v9: u64;
    let mut v10: bool;
    let mut v11: u8;
    v3 = v1 == 0u64;
    if v3 {
        v4 = true;
    }
    else {
        v5 = v1 < v0;
        v4 = v5;
    }
    if v4 {
        return 0u8;
    }
    v6 = v1 <= v2;
    if v6 {
        return 1u8;
    }
    v7 = (v1).wrapping_sub(v0);
    v8 = v7 / 2u64;
    v9 = (v1).wrapping_sub(v8);
    v10 = v9 <= v2;
    if v10 {
        v11 = 2u8;
    }
    else {
        v11 = 0u8;
    }
    return v11;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_endpoint(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u8;
    v2 = v0 != v1;
    if v2 {
        return 0u8;
    }
    v3 = v0 <= 16u64;
    if v3 {
        v4 = 1u8;
    }
    else {
        v4 = 2u8;
    }
    return v4;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_lookup(v0: u64, v1: u64, v2: u64, v3: u64) -> u8 {
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: bool;
    let mut v11: u8;
    v4 = v0 <= 7u64;
    if v4 {
        v5 = v0 >= 4u64;
        if v5 {
            v7 = v1 == v0;
            v6 = v7;
        }
        else {
            v6 = false;
        }
        if v6 {
            v9 = v2 == v0;
            v8 = v9;
        }
        else {
            v8 = false;
        }
        if v8 {
            return 1u8;
        }
        return 0u8;
    }
    v10 = v3 >= 64u64;
    if v10 {
        v11 = 2u8;
    }
    else {
        v11 = 3u8;
    }
    return v11;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_short_key(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u8;
    v1 = v0 >= 8u64;
    if v1 {
        v3 = v0 <= 16u64;
        v2 = v3;
    }
    else {
        v2 = false;
    }
    if v2 {
        v4 = 1u8;
    }
    else {
        v4 = 0u8;
    }
    return v4;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_bins(v0: u64, v1: u64, v2: u8, v3: u8) -> u8 {
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: u64;
    let mut v7: u64;
    let mut v8: u64;
    let mut v9: bool;
    let mut v10: u64;
    let mut v11: u64;
    let mut v12: bool;
    let mut v13: bool;
    let mut v14: bool;
    let mut v15: u8;
    v4 = v0 > 64u64;
    if v4 {
        return 0u8;
    }
    v5 = v3 == 1u8;
    if v5 {
        v7 = (v0).wrapping_add(1u64);
        v6 = v7 / 2u64;
    }
    else {
        v6 = v0;
    }
    v8 = v6;
    v9 = v8 < 8u64;
    if v9 {
        v10 = 8u64;
    }
    else {
        v10 = v8;
    }
    v11 = v10;
    v12 = v2 == 1u8;
    if v12 {
        v14 = v1 >= v11;
        v13 = v14;
    }
    else {
        v13 = false;
    }
    if v13 {
        v15 = 1u8;
    }
    else {
        v15 = 0u8;
    }
    return v15;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_record(v0: u64, v1: u64, v2: u8) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: u8;
    v3 = v2 == 1u8;
    if v3 {
        v5 = v0 < 64u64;
        v4 = v5;
    }
    else {
        v4 = false;
    }
    if v4 {
        v6 = true;
    }
    else {
        v7 = v1 > 1u64;
        v6 = v7;
    }
    if v6 {
        v8 = 1u8;
    }
    else {
        v8 = 0u8;
    }
    return v8;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_pending(v0: u64, v1: u64, v2: u8) -> u64 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: u64;
    v3 = v2 == 1u8;
    if v3 {
        v5 = v0 < 64u64;
        v4 = v5;
    }
    else {
        v4 = false;
    }
    if v4 {
        return v1;
    }
    v6 = v1 > 0u64;
    if v6 {
        v7 = (v1).wrapping_sub(1u64);
    }
    else {
        v7 = 0u64;
    }
    return v7;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_count_key(v0: u64, v1: u8) -> u64 {
    let mut v2: bool;
    let mut v3: u64;
    v2 = v1 == 1u8;
    if v2 {
        v3 = (18446744073709551615u64).wrapping_sub(v0);
    }
    else {
        v3 = v0;
    }
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_priority(v0: u64, v1: u8, v2: u8, v3: u8, v4: &mut u8) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper26(v0: u64, v1: u8) -> u64 {
        let mut v2: bool;
        let mut v3: u64;
        v2 = v1 == 1u8;
        if v2 {
            v3 = (18446744073709551615u64).wrapping_sub(v0);
        }
        else {
            v3 = v0;
        }
        return v3;
    }
    let mut v5: bool;
    let mut v6: u8;
    let mut v7: u64;
    v5 = v3 == 1u8;
    if v5 {
        v6 = (255u8).wrapping_sub(v1);
    }
    else {
        v6 = v1;
    }
    *v4 = v6;
    let arg0 = v0;
    let arg1 = v2;
    v7 = helper26(arg0, arg1);
    return v7;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_frontier(v0: u64, v1: u64, v2: u64, v3: u8) -> u8 {
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: bool;
    let mut v11: bool;
    let mut v12: bool;
    let mut v13: bool;
    let mut v14: u8;
    v4 = v3 == 1u8;
    if v4 {
        v6 = v0 <= v2;
        v5 = v6;
    }
    else {
        v5 = false;
    }
    if v5 {
        v7 = true;
    }
    else {
        v8 = v3 != 1u8;
        if v8 {
            v10 = v2 == 1u64;
            v9 = v10;
        }
        else {
            v9 = false;
        }
        v7 = v9;
    }
    if v7 {
        return 2u8;
    }
    v11 = v3 == 1u8;
    if v11 {
        v13 = v1 <= v2;
        v12 = v13;
    }
    else {
        v12 = false;
    }
    if v12 {
        v14 = 1u8;
    }
    else {
        v14 = 0u8;
    }
    return v14;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4cost_rankable(v0: u64, v1: u64, v2: u64, v3: u64) -> u8 {
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: u8;
    v4 = v0 <= v1;
    if v4 {
        v6 = v3 < v2;
        v5 = v6;
    }
    else {
        v5 = false;
    }
    if v5 {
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
pub fn makoto_6kasumi_4cost_prefix(v0: u64, v1: u64, v2: u64, v3: u64, v4: u8, v5: &mut u64, v6: &mut u64) -> u8 {
    let mut v7: bool;
    let mut v8: u64;
    let mut v9: bool;
    let mut v10: u64;
    let mut v11: u64;
    let mut v12: bool;
    let mut v13: bool;
    let mut v14: u64;
    *v5 = 0u64;
    *v6 = 0u64;
    v7 = v2 == v3;
    if v7 {
        return 1u8;
    }
    v8 = v0 / 32u64;
    v9 = v8 < 64u64;
    if v9 {
        v10 = v8;
    }
    else {
        v10 = 64u64;
    }
    v11 = v10;
    v12 = v11 < v1;
    if v12 {
        return 0u8;
    }
    *v5 = v11;
    v13 = v4 == 1u8;
    if v13 {
        v14 = v3;
    }
    else {
        v14 = v2;
    }
    *v6 = v14;
    return 2u8;
}
