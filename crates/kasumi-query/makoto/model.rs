// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5model_lower(v0: u32, v1: u32) -> u32 {
    let mut v2: bool;
    v2 = v0 <= v1;
    if v2 {
        return v0;
    }
    return v1;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5model_upper(v0: u32, v1: u32) -> u32 {
    let mut v2: bool;
    v2 = v0 >= v1;
    if v2 {
        return v0;
    }
    return v1;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5model_span(v0: u32, v1: u32) -> u32 {
    let mut v2: i64;
    let mut v3: i64;
    let mut v4: bool;
    let mut v5: i64;
    let mut v6: i64;
    let mut v7: i64;
    let mut v8: u32;
    v2 = v0 as i64;
    v3 = v1 as i64;
    v4 = v2 >= v3;
    if v4 {
        v5 = 0i64;
    }
    else {
        v6 = v1 as i64;
        v7 = v0 as i64;
        v5 = (v6).wrapping_sub(v7);
    }
    v8 = v5 as u32;
    return v8;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5model_overlap(v0: u32, v1: u32, v2: u32, v3: u32) -> u32 {
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: bool;
    v4 = v0 > v1;
    if v4 {
        v5 = true;
    }
    else {
        v6 = v2 > v3;
        v5 = v6;
    }
    if v5 {
        v7 = true;
    }
    else {
        v8 = v1 < v2;
        v7 = v8;
    }
    if v7 {
        v9 = true;
    }
    else {
        v10 = v3 < v0;
        v9 = v10;
    }
    if v9 {
        return 0u32;
    }
    return 1u32;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5model_distance(v0: u32, v1: u32, v2: u32) -> u32 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper9(v0: u32, v1: u32) -> u32 {
        let mut v2: i64;
        let mut v3: i64;
        let mut v4: bool;
        let mut v5: i64;
        let mut v6: i64;
        let mut v7: i64;
        let mut v8: u32;
        v2 = v0 as i64;
        v3 = v1 as i64;
        v4 = v2 >= v3;
        if v4 {
            v5 = 0i64;
        }
        else {
            v6 = v1 as i64;
            v7 = v0 as i64;
            v5 = (v6).wrapping_sub(v7);
        }
        v8 = v5 as u32;
        return v8;
    }
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u32;
    let mut v6: u32;
    v3 = v1 > v2;
    if v3 {
        return 0u32;
    }
    v4 = v0 < v1;
    if v4 {
        let arg0 = v0;
        let arg1 = v1;
        v5 = helper9(arg0, arg1);
        return v5;
    }
    let arg0 = v2;
    let arg1 = v0;
    v6 = helper9(arg0, arg1);
    return v6;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5model_outlier(v0: u32, v1: u32, v2: u32) -> u32 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper9(v0: u32, v1: u32) -> u32 {
        let mut v2: i64;
        let mut v3: i64;
        let mut v4: bool;
        let mut v5: i64;
        let mut v6: i64;
        let mut v7: i64;
        let mut v8: u32;
        v2 = v0 as i64;
        v3 = v1 as i64;
        v4 = v2 >= v3;
        if v4 {
            v5 = 0i64;
        }
        else {
            v6 = v1 as i64;
            v7 = v0 as i64;
            v5 = (v6).wrapping_sub(v7);
        }
        v8 = v5 as u32;
        return v8;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper11(v0: u32, v1: u32, v2: u32) -> u32 {
        let mut v3: bool;
        let mut v4: bool;
        let mut v5: u32;
        let mut v6: u32;
        v3 = v1 > v2;
        if v3 {
            return 0u32;
        }
        v4 = v0 < v1;
        if v4 {
            let arg0 = v0;
            let arg1 = v1;
            v5 = helper9(arg0, arg1);
            return v5;
        }
        let arg0 = v2;
        let arg1 = v0;
        v6 = helper9(arg0, arg1);
        return v6;
    }
    let mut v3: u32;
    let mut v4: u32;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: u64;
    let mut v8: u32;
    let mut v9: u64;
    let mut v10: u64;
    let mut v11: bool;
    let arg0 = v0;
    let arg1 = v1;
    let arg2 = v2;
    v3 = helper11(arg0, arg1, arg2);
    v4 = v3;
    v5 = v4 > 4096u32;
    if v5 {
        v7 = v4 as u64;
        let arg0 = v1;
        let arg1 = v2;
        v8 = helper9(arg0, arg1);
        v9 = v8 as u64;
        v10 = (4u64).wrapping_mul(v9);
        v11 = v7 > v10;
        v6 = v11;
    }
    else {
        v6 = false;
    }
    if v6 {
        return 1u32;
    }
    return 0u32;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5model_merge_cost(v0: u32, v1: u32, v2: u32, v3: u32) -> u32 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u32, v1: u32) -> u32 {
        let mut v2: bool;
        v2 = v0 <= v1;
        if v2 {
            return v0;
        }
        return v1;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: u32, v1: u32) -> u32 {
        let mut v2: bool;
        v2 = v0 >= v1;
        if v2 {
            return v0;
        }
        return v1;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper9(v0: u32, v1: u32) -> u32 {
        let mut v2: i64;
        let mut v3: i64;
        let mut v4: bool;
        let mut v5: i64;
        let mut v6: i64;
        let mut v7: i64;
        let mut v8: u32;
        v2 = v0 as i64;
        v3 = v1 as i64;
        v4 = v2 >= v3;
        if v4 {
            v5 = 0i64;
        }
        else {
            v6 = v1 as i64;
            v7 = v0 as i64;
            v5 = (v6).wrapping_sub(v7);
        }
        v8 = v5 as u32;
        return v8;
    }
    let mut v4: u32;
    let mut v5: u32;
    let mut v6: u32;
    let arg0 = v0;
    let arg1 = v2;
    v4 = helper6(arg0, arg1);
    let arg0 = v1;
    let arg1 = v3;
    v5 = helper7(arg0, arg1);
    let arg0 = v4;
    let arg1 = v5;
    v6 = helper9(arg0, arg1);
    return v6;
}
