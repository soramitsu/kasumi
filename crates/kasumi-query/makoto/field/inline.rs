// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5field_allowance(v0: u64, v1: u64, v2: u32, v3: u32) -> u32 {
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: u32;
    let mut v9: u32;
    let mut v10: u32;
    let mut v11: u32;
    v4 = v0 < 256u64;
    if v4 {
        v5 = true;
    }
    else {
        v6 = v0 > v1;
        v5 = v6;
    }
    if v5 {
        return 0u32;
    }
    v7 = v2 <= v3;
    if v7 {
        v8 = (v3).wrapping_sub(v2);
    }
    else {
        v8 = 0u32;
    }
    v9 = v8;
    v10 = v9 / 2u32;
    v11 = (v10).wrapping_add(1u32);
    return v11;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5field_domain(v0: u32, v1: u32, v2: u32, v3: u32, v4: &mut u32, v5: &mut u32) -> u8 {
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: bool;
    let mut v11: bool;
    let mut v12: bool;
    let mut v13: bool;
    let mut v14: bool;
    let mut v15: bool;
    let mut v16: u32;
    let mut v17: bool;
    let mut v18: u32;
    let mut v19: u32;
    let mut v20: bool;
    let mut v21: u32;
    let mut v22: bool;
    let mut v23: u32;
    let mut v24: u32;
    v6 = v0 > 2u32;
    if v6 {
        v7 = true;
    }
    else {
        v8 = v2 > 2u32;
        v7 = v8;
    }
    if v7 {
        return 0u8;
    }
    v9 = v0 == 2u32;
    if v9 {
        v11 = v1 == 4294967295u32;
        v10 = v11;
    }
    else {
        v10 = false;
    }
    if v10 {
        return 0u8;
    }
    v12 = v2 == 2u32;
    if v12 {
        v14 = v3 == 0u32;
        v13 = v14;
    }
    else {
        v13 = false;
    }
    if v13 {
        return 0u8;
    }
    v15 = v0 == 0u32;
    if v15 {
        v16 = 0u32;
    }
    else {
        v17 = v0 == 1u32;
        if v17 {
            v18 = v1;
        }
        else {
            v18 = (v1).wrapping_add(1u32);
        }
        v16 = v18;
    }
    v19 = v16;
    v20 = v2 == 0u32;
    if v20 {
        v21 = 4294967295u32;
    }
    else {
        v22 = v2 == 1u32;
        if v22 {
            v23 = v3;
        }
        else {
            v23 = (v3).wrapping_sub(1u32);
        }
        v21 = v23;
    }
    v24 = v21;
    *v4 = v19;
    *v5 = v24;
    return 1u8;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5field_prefer(v0: u32, v1: u32, v2: &mut u32) -> u8 {
    let mut v3: bool;
    let mut v4: u32;
    let mut v5: u32;
    let mut v6: bool;
    v3 = v0 <= v1;
    if v3 {
        v4 = (v1).wrapping_sub(v0);
    }
    else {
        v4 = 0u32;
    }
    v5 = v4;
    v6 = v5 >= *v2;
    if v6 {
        return 0u8;
    }
    *v2 = v5;
    return 1u8;
}
