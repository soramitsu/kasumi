// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6packed_compact(v0: u64) -> u32 {
    let mut v1: u64;
    let mut v2: u64;
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: u64;
    let mut v6: u64;
    let mut v7: u64;
    let mut v8: u64;
    let mut v9: u64;
    let mut v10: u32;
    v1 = v0 & 1085102592571150095u64;
    v2 = v1 >> 4u32;
    v3 = v1 | v2;
    v4 = v3 & 71777214294589695u64;
    v5 = v4 >> 8u32;
    v6 = v4 | v5;
    v7 = v6 & 281470681808895u64;
    v8 = v7 >> 16u32;
    v9 = v7 | v8;
    v10 = v9 as u32;
    return v10;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6packed_high(v0: u64) -> u64 {
    let mut v1: u64;
    v1 = v0 & 17361641481138401520u64;
    return v1;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6packed_words(v0: u32, v1: u32, v2: u64) -> u64 {
    let mut v3: bool;
    let mut v4: u32;
    let mut v5: u64;
    let mut v6: u64;
    let mut v7: u64;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: bool;
    let mut v11: u64;
    v3 = v1 < v0;
    if v3 {
        return 0u64;
    }
    v4 = (v1).wrapping_sub(v0);
    v5 = v4 as u64;
    v6 = v5 / 64u64;
    v7 = (v6).wrapping_add(1u64);
    v8 = v7 > v2;
    if v8 {
        v9 = true;
    }
    else {
        v10 = v7 > 131072u64;
        v9 = v10;
    }
    if v9 {
        v11 = 0u64;
    }
    else {
        v11 = v7;
    }
    return v11;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6packed_layout(v0: u64, v1: u64, v2: u64, v3: &mut u32, v4: &mut u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u32 {
        let mut v1: u64;
        let mut v2: u64;
        let mut v3: u64;
        let mut v4: u64;
        let mut v5: u64;
        let mut v6: u64;
        let mut v7: u64;
        let mut v8: u64;
        let mut v9: u64;
        let mut v10: u32;
        v1 = v0 & 1085102592571150095u64;
        v2 = v1 >> 4u32;
        v3 = v1 | v2;
        v4 = v3 & 71777214294589695u64;
        v5 = v4 >> 8u32;
        v6 = v4 | v5;
        v7 = v6 & 281470681808895u64;
        v8 = v7 >> 16u32;
        v9 = v7 | v8;
        v10 = v9 as u32;
        return v10;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: u64) -> u64 {
        let mut v1: u64;
        v1 = v0 & 17361641481138401520u64;
        return v1;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u32, v1: u32, v2: u64) -> u64 {
        let mut v3: bool;
        let mut v4: u32;
        let mut v5: u64;
        let mut v6: u64;
        let mut v7: u64;
        let mut v8: bool;
        let mut v9: bool;
        let mut v10: bool;
        let mut v11: u64;
        v3 = v1 < v0;
        if v3 {
            return 0u64;
        }
        v4 = (v1).wrapping_sub(v0);
        v5 = v4 as u64;
        v6 = v5 / 64u64;
        v7 = (v6).wrapping_add(1u64);
        v8 = v7 > v2;
        if v8 {
            v9 = true;
        }
        else {
            v10 = v7 > 131072u64;
            v9 = v10;
        }
        if v9 {
            v11 = 0u64;
        }
        else {
            v11 = v7;
        }
        return v11;
    }
    let mut v5: u64;
    let mut v6: u64;
    let mut v7: u64;
    let mut v8: bool;
    let mut v9: u32;
    let mut v10: u32;
    let mut v11: u32;
    let mut v12: u64;
    let mut v13: u64;
    let mut v14: bool;
    let arg0 = v0;
    v5 = helper7(arg0);
    v6 = v5;
    let arg0 = v1;
    v7 = helper7(arg0);
    v8 = v6 != v7;
    if v8 {
        return 0u64;
    }
    let arg0 = v0;
    v9 = helper6(arg0);
    v10 = v9;
    let arg0 = v1;
    v11 = helper6(arg0);
    let arg0 = v10;
    let arg1 = v11;
    let arg2 = v2;
    v12 = helper8(arg0, arg1, arg2);
    v13 = v12;
    v14 = v13 != 0u64;
    if v14 {
        *v3 = v10;
        *v4 = v6;
    }
    return v13;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6packed_offset(v0: u64, v1: u64, v2: u32) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64) -> u32 {
        let mut v1: u64;
        let mut v2: u64;
        let mut v3: u64;
        let mut v4: u64;
        let mut v5: u64;
        let mut v6: u64;
        let mut v7: u64;
        let mut v8: u64;
        let mut v9: u64;
        let mut v10: u32;
        v1 = v0 & 1085102592571150095u64;
        v2 = v1 >> 4u32;
        v3 = v1 | v2;
        v4 = v3 & 71777214294589695u64;
        v5 = v4 >> 8u32;
        v6 = v4 | v5;
        v7 = v6 & 281470681808895u64;
        v8 = v7 >> 16u32;
        v9 = v7 | v8;
        v10 = v9 as u32;
        return v10;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: u64) -> u64 {
        let mut v1: u64;
        v1 = v0 & 17361641481138401520u64;
        return v1;
    }
    let mut v3: u64;
    let mut v4: bool;
    let mut v5: u32;
    let mut v6: u32;
    let mut v7: u64;
    let arg0 = v0;
    v3 = helper7(arg0);
    v4 = v3 != v1;
    if v4 {
        return 18446744073709551615u64;
    }
    let arg0 = v0;
    v5 = helper6(arg0);
    v6 = (v5).wrapping_sub(v2);
    v7 = v6 as u64;
    return v7;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6packed_mask(v0: u64) -> u64 {
    let mut v1: u64;
    let mut v2: u32;
    let mut v3: u64;
    v1 = v0 % 64u64;
    v2 = v1 as u32;
    v3 = 1u64 << v2;
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6packed_mark(v0: u64, v1: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper11(v0: u64) -> u64 {
        let mut v1: u64;
        let mut v2: u32;
        let mut v3: u64;
        v1 = v0 % 64u64;
        v2 = v1 as u32;
        v3 = 1u64 << v2;
        return v3;
    }
    let mut v2: u64;
    let mut v3: u64;
    let arg0 = v1;
    v2 = helper11(arg0);
    v3 = v0 | v2;
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6packed_member(v0: u64, v1: u64) -> u8 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper11(v0: u64) -> u64 {
        let mut v1: u64;
        let mut v2: u32;
        let mut v3: u64;
        v1 = v0 % 64u64;
        v2 = v1 as u32;
        v3 = 1u64 << v2;
        return v3;
    }
    let mut v2: u64;
    let mut v3: u64;
    let mut v4: bool;
    let mut v5: u8;
    let arg0 = v1;
    v2 = helper11(arg0);
    v3 = v0 & v2;
    v4 = v3 != 0u64;
    if v4 {
        v5 = 1u8;
    }
    else {
        v5 = 0u8;
    }
    return v5;
}
