// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7primary_admit(v0: &[u8], v1: &[u8], v2: u64, v3: u64, v4: u64) -> u8 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper12(v0: u8) -> u8 {
        let mut v1: bool;
        let mut v2: u8;
        v1 = v0 == 0u8;
        if v1 {
            v2 = 1u8;
        }
        else {
            v2 = 0u8;
        }
        return v2;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper15(v0: u64, v1: u64) -> u8 {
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
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper32(v0: &[u8], v1: &[u8]) -> u8 {
        (v0.cmp(v1) as i8 + 1) as u8
    }
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: u8;
    let mut v8: u8;
    let mut v9: bool;
    let mut v10: u8;
    let mut v11: bool;
    let mut v12: bool;
    let mut v13: u8;
    v5 = v2 != 0u64;
    if v5 {
        v7 = helper32(v0, v1);
        let arg0 = v7;
        v8 = helper12(arg0);
        v9 = v8 == 0u8;
        v6 = v9;
    }
    else {
        v6 = false;
    }
    if v6 {
        return 0u8;
    }
    let arg0 = v2;
    let arg1 = v4;
    v10 = helper15(arg0, arg1);
    v11 = v10 == 0u8;
    if v11 {
        return 1u8;
    }
    v12 = v2 == v3;
    if v12 {
        v13 = 2u8;
    }
    else {
        v13 = 3u8;
    }
    return v13;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7primary_grow(v0: u64, v1: u64) -> u64 {
    let mut v2: bool;
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: u64;
    let mut v6: bool;
    let mut v7: u64;
    v2 = v0 < 16u64;
    if v2 {
        v3 = 16u64;
    }
    else {
        v3 = v0;
    }
    v4 = v3;
    v5 = v1 / 2u64;
    v6 = v4 > v5;
    if v6 {
        v7 = v1;
    }
    else {
        v7 = (v4).wrapping_mul(2u64);
    }
    return v7;
}
