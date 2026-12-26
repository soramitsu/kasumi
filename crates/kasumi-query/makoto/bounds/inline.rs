// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6bounds_pairs(v0: u64, v1: &mut u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u128 {
        let mut v1: bool;
        let mut v2: u128;
        let mut v3: u64;
        let mut v4: u128;
        let mut v5: u128;
        let mut v6: u128;
        v2 = v0 as u128;
        v3 = (v0).wrapping_sub(1u64);
        v4 = v3 as u128;
        v5 = (v2).wrapping_mul(v4);
        v6 = v5 >> 1u32;
        return v6;
    }
    let mut v2: bool;
    let mut v3: u128;
    let mut v4: u128;
    let mut v5: u128;
    let mut v6: u64;
    let mut v7: u64;
    v2 = v0 <= 1u64;
    if v2 {
        *v1 = 0u64;
        return 0u64;
    }
    let arg0 = v0;
    v3 = helper6(arg0);
    v4 = v3;
    v5 = v4 >> 64u32;
    v6 = v5 as u64;
    *v1 = v6;
    v7 = v4 as u64;
    return v7;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6bounds_whole(v0: u64, v1: u64, v2: u64, v3: u64, v4: u64, v5: &mut u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u128 {
        let mut v1: bool;
        let mut v2: u128;
        let mut v3: u64;
        let mut v4: u128;
        let mut v5: u128;
        let mut v6: u128;
        v2 = v0 as u128;
        v3 = (v0).wrapping_sub(1u64);
        v4 = v3 as u128;
        v5 = (v2).wrapping_mul(v4);
        v6 = v5 >> 1u32;
        return v6;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64) -> u64 {
        v0.saturating_mul(v1)
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper9(v0: u64, v1: u64) -> u64 {
        v0.saturating_sub(v1)
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper10(v0: u64, v1: u64) -> u64 {
        let mut v2: bool;
        let mut v3: bool;
        let mut v4: bool;
        let mut v5: u64;
        v2 = v1 == 0u64;
        if v2 {
            v3 = true;
        }
        else {
            v4 = v0 == 18446744073709551615u64;
            v3 = v4;
        }
        if v3 {
            v5 = v0;
        }
        else {
            v5 = (v0).wrapping_add(1u64);
        }
        return v5;
    }
    let mut v6: u64;
    let mut v7: u64;
    let mut v8: u64;
    let mut v9: u64;
    let mut v10: u64;
    let mut v11: bool;
    let mut v12: bool;
    let mut v13: bool;
    let mut v14: u64;
    let mut v15: u64;
    let mut v16: u128;
    let mut v17: u128;
    let mut v18: u128;
    let mut v19: u64;
    let mut v20: u128;
    let mut v21: u128;
    let mut v22: u128;
    let mut v23: u128;
    let mut v24: u128;
    let mut v25: u128;
    let mut v26: bool;
    let mut v27: u64;
    let mut v28: bool;
    let mut v29: u64;
    let arg0 = v1;
    let arg1 = 1u64;
    v6 = helper9(arg0, arg1);
    let arg0 = v6;
    let arg1 = v2;
    v7 = helper8(arg0, arg1);
    v8 = v7;
    let arg0 = v0;
    let arg1 = v8;
    v9 = helper9(arg0, arg1);
    v10 = v9;
    v11 = v10 != v2;
    if v11 {
        v13 = v1 != 0u64;
        v12 = v13;
    }
    else {
        v12 = false;
    }
    if v12 {
        v14 = v0 / v1;
        v15 = v0 % v1;
        v16 = v1 as u128;
        let arg0 = v14;
        v17 = helper6(arg0);
        v18 = (v16).wrapping_mul(v17);
        v19 = (v15).wrapping_mul(v14);
        v20 = v19 as u128;
        v21 = (v18).wrapping_add(v20);
        v22 = v3 as u128;
        v23 = v22 << 64u32;
        v24 = v4 as u128;
        v25 = v23 | v24;
        v26 = v25 == v21;
        if v26 {
            let arg0 = v14;
            let arg1 = v15;
            v27 = helper10(arg0, arg1);
            *v5 = v27;
            return v14;
        }
    }
    *v5 = v2;
    v28 = v10 == 0u64;
    if v28 {
        v29 = 1u64;
    }
    else {
        v29 = v10;
    }
    return v29;
}
