// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5joint_rebuild(v0: u64, v1: u64, v2: u64) -> bool {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: u64;
    let mut v8: u64;
    let mut v9: bool;
    let mut v10: u64;
    let mut v11: u64;
    let mut v12: bool;
    v3 = v1 >= 128u64;
    if v3 {
        v5 = v0 < 128u64;
        if v5 {
            v6 = true;
        }
        else {
            v7 = v1 / 4u64;
            v8 = v1 % 4u64;
            v9 = v8 == 0u64;
            if v9 {
                v10 = 0u64;
            }
            else {
                v10 = 1u64;
            }
            v11 = (v7).wrapping_add(v10);
            v12 = v2 >= v11;
            v6 = v12;
        }
        v4 = v6;
    }
    else {
        v4 = false;
    }
    return v4;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5joint_others(v0: u64, v1: u64) -> u64 {
    let mut v2: bool;
    let mut v3: u64;
    let mut v4: u32;
    let mut v5: u64;
    let mut v6: u64;
    v2 = v1 >= 64u64;
    if v2 {
        v3 = v0 ^ 18446744073709551615u64;
    }
    else {
        v4 = v1 as u32;
        v5 = 1u64 << v4;
        v6 = (v5).wrapping_sub(1u64);
        v3 = v0 ^ v6;
    }
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5joint_highest(v0: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper19(v0: u64) -> u64 {
        (u64::BITS - v0.leading_zeros()) as u64
    }
    let mut v1: u64;
    let mut v2: u64;
    let mut v3: bool;
    let mut v4: u64;
    let arg0 = v0;
    v1 = helper19(arg0);
    v2 = v1;
    v3 = v2 == 0u64;
    if v3 {
        v4 = 64u64;
    }
    else {
        v4 = (v2).wrapping_sub(1u64);
    }
    return v4;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5joint_fold_row(v0: u64, v1: u64, v2: u64, v3: u64, v4: u64, v5: u64, v6: u64, v7: u64, v8: u64, v9: u64, v10: &mut u64, v11: &mut u64, v12: &mut u64, v13: &mut u64, v14: &mut u64, v15: &mut u64, v16: &mut u64, v17: &mut u64, v18: &mut u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper24(v0: u64) -> u64 {
        let mut v1: u64;
        let mut v2: u64;
        let mut v3: bool;
        let mut v4: u64;
        let mut v5: u64;
        let mut v6: u32;
        let mut v7: u64;
        let arg0 = v0;
        v1 = helper19(arg0);
        v2 = v1;
        v3 = v2 == 0u64;
        if v3 {
            v4 = 0u64;
        }
        else {
            v5 = (v2).wrapping_sub(1u64);
            v6 = v5 as u32;
            v7 = 1u64 << v6;
            v4 = v0 ^ v7;
        }
        return v4;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper19(v0: u64) -> u64 {
        (u64::BITS - v0.leading_zeros()) as u64
    }
    let mut v19: u64;
    let mut v20: u64;
    let mut v21: u64;
    let mut v22: u64;
    let mut v23: u64;
    let mut v24: u64;
    let mut v25: u64;
    let mut v26: u64;
    let mut v27: u64;
    let mut v28: u64;
    v19 = (*v10).wrapping_add(v1);
    *v10 = v19;
    v20 = (*v11).wrapping_add(v2);
    *v11 = v20;
    v21 = (*v12).wrapping_add(v3);
    *v12 = v21;
    v22 = (*v13).wrapping_add(v4);
    *v13 = v22;
    v23 = (*v14).wrapping_add(v5);
    *v14 = v23;
    v24 = (*v15).wrapping_add(v6);
    *v15 = v24;
    v25 = (*v16).wrapping_add(v7);
    *v16 = v25;
    v26 = (*v17).wrapping_add(v8);
    *v17 = v26;
    v27 = (*v18).wrapping_add(v9);
    *v18 = v27;
    let arg0 = v0;
    v28 = helper24(arg0);
    return v28;
}
