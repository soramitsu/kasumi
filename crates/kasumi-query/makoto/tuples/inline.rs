// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5tuple_inclusive(v0: u8, v1: u8, v2: u8) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    v3 = v0 == 0u8;
    if v3 {
        v4 = v2 == 0u8;
        if v4 {
            return 1u8;
        }
        return 0u8;
    }
    return v1;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
pub fn ordering_makoto_6kasumi_5tuple_compare(v0: &[u8], v1: &[u8]) -> ::core::cmp::Ordering {
    v0.cmp(v1)
}
#[inline(always)]
pub fn makoto_6kasumi_5tuple_compare(v0: &[u8], v1: &[u8]) -> u8 {
    (ordering_makoto_6kasumi_5tuple_compare(v0, v1) as i8 + 1) as u8
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5tuple_valid_row(v0: &[u8], v1: &[u8], v2: u8, v3: &[u8], v4: u8, v5: &[u8], v6: u8) -> u8 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: &[u8], v1: &[u8]) -> u8 {
        (v0.cmp(v1) as i8 + 1) as u8
    }
    let mut v7: usize;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: usize;
    let mut v11: bool;
    let mut v12: bool;
    let mut v13: u8;
    let mut v14: u8;
    let mut v15: bool;
    let mut v16: bool;
    let mut v17: bool;
    let mut v18: bool;
    let mut v19: bool;
    let mut v20: bool;
    let mut v21: u8;
    let mut v22: u8;
    let mut v23: bool;
    let mut v24: bool;
    let mut v25: bool;
    let mut v26: bool;
    let mut v27: bool;
    let mut v28: usize;
    let mut v29: bool;
    let mut v30: u8;
    let mut v31: u8;
    let mut v32: bool;
    let mut v33: bool;
    let mut v34: bool;
    let mut v35: bool;
    let mut v36: bool;
    let mut v37: bool;
    v7 = v0.len();
    v8 = v7 == 0usize;
    if v8 {
        v9 = true;
    }
    else {
        v10 = v0.len();
        v11 = v10 > 720usize;
        v9 = v11;
    }
    if v9 {
        return 0u8;
    }
    v12 = v2 != 0u8;
    if v12 {
        v13 = helper7(v0, v1);
        v14 = v13;
        v15 = v14 == 0u8;
        if v15 {
            v16 = true;
        }
        else {
            v17 = v2 == 2u8;
            if v17 {
                v19 = v14 == 1u8;
                v18 = v19;
            }
            else {
                v18 = false;
            }
            v16 = v18;
        }
        if v16 {
            return 0u8;
        }
    }
    v20 = v4 != 0u8;
    if v20 {
        v21 = helper7(v0, v3);
        v22 = v21;
        v23 = v22 == 2u8;
        if v23 {
            v24 = true;
        }
        else {
            v25 = v4 == 2u8;
            if v25 {
                v27 = v22 == 1u8;
                v26 = v27;
            }
            else {
                v26 = false;
            }
            v24 = v26;
        }
        if v24 {
            return 0u8;
        }
    }
    v28 = v5.len();
    v29 = v28 != 0usize;
    if v29 {
        v30 = helper7(v0, v5);
        v31 = v30;
        v32 = v6 == 0u8;
        if v32 {
            v34 = v31 != 2u8;
            v33 = v34;
        }
        else {
            v33 = false;
        }
        if v33 {
            return 0u8;
        }
        v35 = v6 != 0u8;
        if v35 {
            v37 = v31 != 0u8;
            v36 = v37;
        }
        else {
            v36 = false;
        }
        if v36 {
            return 0u8;
        }
    }
    return 1u8;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5tuple_valid_step(v0: &[u8], v1: &[u8], v2: u8) -> u8 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: &[u8], v1: &[u8], v2: u8, v3: &[u8], v4: u8, v5: &[u8], v6: u8) -> u8 {
        let mut v7: usize;
        let mut v8: bool;
        let mut v9: bool;
        let mut v10: usize;
        let mut v11: bool;
        let mut v12: bool;
        let mut v13: u8;
        let mut v14: u8;
        let mut v15: bool;
        let mut v16: bool;
        let mut v17: bool;
        let mut v18: bool;
        let mut v19: bool;
        let mut v20: bool;
        let mut v21: u8;
        let mut v22: u8;
        let mut v23: bool;
        let mut v24: bool;
        let mut v25: bool;
        let mut v26: bool;
        let mut v27: bool;
        let mut v28: usize;
        let mut v29: bool;
        let mut v30: u8;
        let mut v31: u8;
        let mut v32: bool;
        let mut v33: bool;
        let mut v34: bool;
        let mut v35: bool;
        let mut v36: bool;
        let mut v37: bool;
        v7 = v0.len();
        v8 = v7 == 0usize;
        if v8 {
            v9 = true;
        }
        else {
            v10 = v0.len();
            v11 = v10 > 720usize;
            v9 = v11;
        }
        if v9 {
            return 0u8;
        }
        v12 = v2 != 0u8;
        if v12 {
            v13 = helper7(v0, v1);
            v14 = v13;
            v15 = v14 == 0u8;
            if v15 {
                v16 = true;
            }
            else {
                v17 = v2 == 2u8;
                if v17 {
                    v19 = v14 == 1u8;
                    v18 = v19;
                }
                else {
                    v18 = false;
                }
                v16 = v18;
            }
            if v16 {
                return 0u8;
            }
        }
        v20 = v4 != 0u8;
        if v20 {
            v21 = helper7(v0, v3);
            v22 = v21;
            v23 = v22 == 2u8;
            if v23 {
                v24 = true;
            }
            else {
                v25 = v4 == 2u8;
                if v25 {
                    v27 = v22 == 1u8;
                    v26 = v27;
                }
                else {
                    v26 = false;
                }
                v24 = v26;
            }
            if v24 {
                return 0u8;
            }
        }
        v28 = v5.len();
        v29 = v28 != 0usize;
        if v29 {
            v30 = helper7(v0, v5);
            v31 = v30;
            v32 = v6 == 0u8;
            if v32 {
                v34 = v31 != 2u8;
                v33 = v34;
            }
            else {
                v33 = false;
            }
            if v33 {
                return 0u8;
            }
            v35 = v6 != 0u8;
            if v35 {
                v37 = v31 != 0u8;
                v36 = v37;
            }
            else {
                v36 = false;
            }
            if v36 {
                return 0u8;
            }
        }
        return 1u8;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: &[u8], v1: &[u8]) -> u8 {
        (v0.cmp(v1) as i8 + 1) as u8
    }
    let mut v3: u8;
    let arg2 = 0u8;
    let arg4 = 0u8;
    let arg6 = v2;
    v3 = helper8(v0, v0, arg2, v0, arg4, v1, arg6);
    return v3;
}
