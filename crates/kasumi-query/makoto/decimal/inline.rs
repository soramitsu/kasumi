// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7decimal_short_parts(v0: &[u8], v1: &mut i64, v2: &mut i64) -> u32 {
    let mut v3: usize;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: usize;
    let mut v7: bool;
    let mut v8: usize;
    let mut v9: u8;
    let mut v10: bool;
    let mut v11: usize;
    let mut v12: usize;
    let mut v13: usize;
    let mut v14: u64;
    let mut v15: u32;
    let mut v16: u32;
    let mut v17: usize;
    let mut v18: bool;
    let mut v19: usize;
    let mut v20: u8;
    let mut v21: bool;
    let mut v22: bool;
    let mut v23: bool;
    let mut v24: u64;
    let mut v25: u8;
    let mut v26: u64;
    let mut v27: u64;
    let mut v28: u32;
    let mut v29: u32;
    let mut v30: bool;
    let mut v31: bool;
    let mut v32: bool;
    let mut v33: bool;
    let mut v34: bool;
    let mut v35: usize;
    let mut v36: usize;
    let mut v37: bool;
    let mut v38: bool;
    let mut v39: bool;
    let mut v40: bool;
    let mut v41: bool;
    let mut v42: bool;
    let mut v43: bool;
    let mut v44: i64;
    let mut v45: u32;
    let mut v46: i64;
    let mut v47: u64;
    let mut v48: bool;
    let mut v49: bool;
    let mut v50: u64;
    let mut v51: i64;
    let mut v52: i64;
    let mut v53: i64;
    let mut v54: i64;
    v3 = v0.len();
    v4 = v3 == 0usize;
    if v4 {
        v5 = true;
    }
    else {
        v6 = v0.len();
        v7 = v6 > 20usize;
        v5 = v7;
    }
    if v5 {
        return 0u32;
    }
    v8 = 0usize;
    v9 = v0[v8];
    v10 = v9 == 45u8;
    if v10 {
        v11 = 1usize;
    }
    else {
        v11 = 0usize;
    }
    v12 = v11;
    v13 = v12;
    v14 = 0u64;
    v15 = 0u32;
    v16 = 0u32;
    loop {
        v17 = v0.len();
        v18 = v13 < v17;
        if !v18 { break; }
        v19 = v13;
        v20 = v0[v19];
        v21 = v20 >= 48u8;
        if v21 {
            v23 = v20 <= 57u8;
            v22 = v23;
        }
        else {
            v22 = false;
        }
        if v22 {
            v24 = (v14).wrapping_mul(10u64);
            v25 = (v20).wrapping_sub(48u8);
            v26 = v25 as u64;
            v27 = (v24).wrapping_add(v26);
            v14 = v27;
            v28 = v15;
            v29 = (v28).wrapping_add(1u32);
            v15 = v29;
        }
        else {
            v30 = v20 == 46u8;
            if v30 {
                v32 = v16 == 0u32;
                v31 = v32;
            }
            else {
                v31 = false;
            }
            if v31 {
                v34 = v15 > 0u32;
                v33 = v34;
            }
            else {
                v33 = false;
            }
            if v33 {
                v16 = v15;
            }
            else {
                return 0u32;
            }
        }
        v35 = v13;
        v36 = (v35).wrapping_add(1usize);
        v13 = v36;
    }
    v37 = v16 == v15;
    if v37 {
        v38 = true;
    }
    else {
        v39 = v15 > 18u32;
        v38 = v39;
    }
    if v38 {
        v40 = true;
    }
    else {
        v41 = v14 >= 1000000000000000000u64;
        v40 = v41;
    }
    if v40 {
        return 0u32;
    }
    v42 = v14 == 0u64;
    if v42 {
        *v1 = 0i64;
        *v2 = 0i64;
        return 1u32;
    }
    v43 = v16 == 0u32;
    if v43 {
        v44 = 0i64;
    }
    else {
        v45 = (v15).wrapping_sub(v16);
        v44 = v45 as i64;
    }
    v46 = v44;
    loop {
        v47 = v14 % 10u64;
        v48 = v47 == 0u64;
        if !v48 { break; }
        v49 = v46 == -17i64;
        if v49 {
            return 0u32;
        }
        v50 = v14 / 10u64;
        v14 = v50;
        v51 = v46;
        v52 = (v51).wrapping_sub(1i64);
        v46 = v52;
    }
    v53 = v14 as i64;
    if v10 {
        v54 = (v53).wrapping_neg();
    }
    else {
        v54 = v53;
    }
    *v1 = v54;
    *v2 = v46;
    return 1u32;
}
