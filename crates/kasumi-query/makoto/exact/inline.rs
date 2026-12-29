// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5exact_scaled(v0: u64, v1: u64, v2: u64, v3: &mut u64, v4: &mut u64) -> u32 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64, v1: u64) -> i128 {
        let mut v2: i128;
        let mut v3: i128;
        let mut v4: i128;
        let mut v5: i128;
        v2 = v0 as i128;
        v3 = v2 << 64u32;
        v4 = v1 as i128;
        v5 = v3 | v4;
        return v5;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: i128, v1: u64, v2: &mut i128) -> u32 {
        const POWERS: [(i128, u128, i128); 39] = [
            (-170141183460469231731687303715884105728, 340282366920938463463374607431768211455, 1),
            (-17014118346046923173168730371588410572, 34028236692093846346337460743176821144, 10),
            (-1701411834604692317316873037158841057, 3402823669209384634633746074317682114, 100),
            (-170141183460469231731687303715884105, 340282366920938463463374607431768210, 1000),
            (-17014118346046923173168730371588410, 34028236692093846346337460743176820, 10000),
            (-1701411834604692317316873037158841, 3402823669209384634633746074317682, 100000),
            (-170141183460469231731687303715884, 340282366920938463463374607431768, 1000000),
            (-17014118346046923173168730371588, 34028236692093846346337460743176, 10000000),
            (-1701411834604692317316873037158, 3402823669209384634633746074316, 100000000),
            (-170141183460469231731687303715, 340282366920938463463374607430, 1000000000),
            (-17014118346046923173168730371, 34028236692093846346337460742, 10000000000),
            (-1701411834604692317316873037, 3402823669209384634633746074, 100000000000),
            (-170141183460469231731687303, 340282366920938463463374606, 1000000000000),
            (-17014118346046923173168730, 34028236692093846346337460, 10000000000000),
            (-1701411834604692317316873, 3402823669209384634633746, 100000000000000),
            (-170141183460469231731687, 340282366920938463463374, 1000000000000000),
            (-17014118346046923173168, 34028236692093846346336, 10000000000000000),
            (-1701411834604692317316, 3402823669209384634632, 100000000000000000),
            (-170141183460469231731, 340282366920938463462, 1000000000000000000),
            (-17014118346046923173, 34028236692093846346, 10000000000000000000),
            (-1701411834604692317, 3402823669209384634, 100000000000000000000),
            (-170141183460469231, 340282366920938462, 1000000000000000000000),
            (-17014118346046923, 34028236692093846, 10000000000000000000000),
            (-1701411834604692, 3402823669209384, 100000000000000000000000),
            (-170141183460469, 340282366920938, 1000000000000000000000000),
            (-17014118346046, 34028236692092, 10000000000000000000000000),
            (-1701411834604, 3402823669208, 100000000000000000000000000),
            (-170141183460, 340282366920, 1000000000000000000000000000),
            (-17014118346, 34028236692, 10000000000000000000000000000),
            (-1701411834, 3402823668, 100000000000000000000000000000),
            (-170141183, 340282366, 1000000000000000000000000000000),
            (-17014118, 34028236, 10000000000000000000000000000000),
            (-1701411, 3402822, 100000000000000000000000000000000),
            (-170141, 340282, 1000000000000000000000000000000000),
            (-17014, 34028, 10000000000000000000000000000000000),
            (-1701, 3402, 100000000000000000000000000000000000),
            (-170, 340, 1000000000000000000000000000000000000),
            (-17, 34, 10000000000000000000000000000000000000),
            (-1, 2, 100000000000000000000000000000000000000),
        ];
        let Some(&(low, span, factor)) = POWERS.get(v1 as usize) else { return 0; };
        if v0.wrapping_sub(low) as u128 > span { return 0; }
        *v2 = v0.wrapping_mul(factor);
        1
    }
    let mut v5: bool;
    let mut v6: i128;
    let mut v7: i128;
    let mut v8: u32;
    let mut v9: u32;
    let mut v10: bool;
    let mut v11: i128;
    let mut v12: u64;
    let mut v13: u64;
    v5 = v2 == 0u64;
    if v5 {
        *v3 = v0;
        *v4 = v1;
        return 1u32;
    }
    v6 = 0i128;
    let arg0 = v0;
    let arg1 = v1;
    v7 = helper6(arg0, arg1);
    let arg0 = v7;
    let arg1 = v2;
    v8 = helper7(arg0, arg1, &mut v6);
    v9 = v8;
    v10 = v9 == 0u32;
    if v10 {
        return 0u32;
    }
    v11 = v6 >> 64u32;
    v12 = v11 as u64;
    *v3 = v12;
    v13 = v6 as u64;
    *v4 = v13;
    return 1u32;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5exact_add(v0: u64, v1: u64, v2: u64, v3: u64, v4: u64, v5: u64, v6: &mut u64, v7: &mut u64) -> u32 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64, v1: u64) -> i128 {
        let mut v2: i128;
        let mut v3: i128;
        let mut v4: i128;
        let mut v5: i128;
        v2 = v0 as i128;
        v3 = v2 << 64u32;
        v4 = v1 as i128;
        v5 = v3 | v4;
        return v5;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64, v2: u64, v3: &mut u64, v4: &mut u64) -> u32 {
        let mut v5: bool;
        let mut v6: i128;
        let mut v7: i128;
        let mut v8: u32;
        let mut v9: u32;
        let mut v10: bool;
        let mut v11: i128;
        let mut v12: u64;
        let mut v13: u64;
        v5 = v2 == 0u64;
        if v5 {
            *v3 = v0;
            *v4 = v1;
            return 1u32;
        }
        v6 = 0i128;
        let arg0 = v0;
        let arg1 = v1;
        v7 = helper6(arg0, arg1);
        let arg0 = v7;
        let arg1 = v2;
        v8 = helper7(arg0, arg1, &mut v6);
        v9 = v8;
        v10 = v9 == 0u32;
        if v10 {
            return 0u32;
        }
        v11 = v6 >> 64u32;
        v12 = v11 as u64;
        *v3 = v12;
        v13 = v6 as u64;
        *v4 = v13;
        return 1u32;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: i128, v1: u64, v2: &mut i128) -> u32 {
        const POWERS: [(i128, u128, i128); 39] = [
            (-170141183460469231731687303715884105728, 340282366920938463463374607431768211455, 1),
            (-17014118346046923173168730371588410572, 34028236692093846346337460743176821144, 10),
            (-1701411834604692317316873037158841057, 3402823669209384634633746074317682114, 100),
            (-170141183460469231731687303715884105, 340282366920938463463374607431768210, 1000),
            (-17014118346046923173168730371588410, 34028236692093846346337460743176820, 10000),
            (-1701411834604692317316873037158841, 3402823669209384634633746074317682, 100000),
            (-170141183460469231731687303715884, 340282366920938463463374607431768, 1000000),
            (-17014118346046923173168730371588, 34028236692093846346337460743176, 10000000),
            (-1701411834604692317316873037158, 3402823669209384634633746074316, 100000000),
            (-170141183460469231731687303715, 340282366920938463463374607430, 1000000000),
            (-17014118346046923173168730371, 34028236692093846346337460742, 10000000000),
            (-1701411834604692317316873037, 3402823669209384634633746074, 100000000000),
            (-170141183460469231731687303, 340282366920938463463374606, 1000000000000),
            (-17014118346046923173168730, 34028236692093846346337460, 10000000000000),
            (-1701411834604692317316873, 3402823669209384634633746, 100000000000000),
            (-170141183460469231731687, 340282366920938463463374, 1000000000000000),
            (-17014118346046923173168, 34028236692093846346336, 10000000000000000),
            (-1701411834604692317316, 3402823669209384634632, 100000000000000000),
            (-170141183460469231731, 340282366920938463462, 1000000000000000000),
            (-17014118346046923173, 34028236692093846346, 10000000000000000000),
            (-1701411834604692317, 3402823669209384634, 100000000000000000000),
            (-170141183460469231, 340282366920938462, 1000000000000000000000),
            (-17014118346046923, 34028236692093846, 10000000000000000000000),
            (-1701411834604692, 3402823669209384, 100000000000000000000000),
            (-170141183460469, 340282366920938, 1000000000000000000000000),
            (-17014118346046, 34028236692092, 10000000000000000000000000),
            (-1701411834604, 3402823669208, 100000000000000000000000000),
            (-170141183460, 340282366920, 1000000000000000000000000000),
            (-17014118346, 34028236692, 10000000000000000000000000000),
            (-1701411834, 3402823668, 100000000000000000000000000000),
            (-170141183, 340282366, 1000000000000000000000000000000),
            (-17014118, 34028236, 10000000000000000000000000000000),
            (-1701411, 3402822, 100000000000000000000000000000000),
            (-170141, 340282, 1000000000000000000000000000000000),
            (-17014, 34028, 10000000000000000000000000000000000),
            (-1701, 3402, 100000000000000000000000000000000000),
            (-170, 340, 1000000000000000000000000000000000000),
            (-17, 34, 10000000000000000000000000000000000000),
            (-1, 2, 100000000000000000000000000000000000000),
        ];
        let Some(&(low, span, factor)) = POWERS.get(v1 as usize) else { return 0; };
        if v0.wrapping_sub(low) as u128 > span { return 0; }
        *v2 = v0.wrapping_mul(factor);
        1
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper9(v0: i128, v1: i128, v2: &mut i128) -> u32 {
        if let Some(sum) = v0.checked_add(v1) {
            *v2 = sum;
            1
        }
        else {
            0
        }
    }
    let mut v8: u64;
    let mut v9: u64;
    let mut v10: u64;
    let mut v11: u64;
    let mut v12: u32;
    let mut v13: u32;
    let mut v14: bool;
    let mut v15: u32;
    let mut v16: u32;
    let mut v17: bool;
    let mut v18: i128;
    let mut v19: i128;
    let mut v20: i128;
    let mut v21: i128;
    let mut v22: i128;
    let mut v23: u32;
    let mut v24: u32;
    let mut v25: bool;
    let mut v26: i128;
    let mut v27: u64;
    let mut v28: u64;
    v8 = 0u64;
    v9 = 0u64;
    v10 = 0u64;
    v11 = 0u64;
    let arg0 = v0;
    let arg1 = v1;
    let arg2 = v2;
    v12 = helper8(arg0, arg1, arg2, &mut v8, &mut v9);
    v13 = v12;
    v14 = v13 == 0u32;
    if v14 {
        return 0u32;
    }
    let arg0 = v3;
    let arg1 = v4;
    let arg2 = v5;
    v15 = helper8(arg0, arg1, arg2, &mut v10, &mut v11);
    v16 = v15;
    v17 = v16 == 0u32;
    if v17 {
        return 0u32;
    }
    let arg0 = v8;
    let arg1 = v9;
    v18 = helper6(arg0, arg1);
    v19 = v18;
    let arg0 = v10;
    let arg1 = v11;
    v20 = helper6(arg0, arg1);
    v21 = v20;
    v22 = 0i128;
    let arg0 = v19;
    let arg1 = v21;
    v23 = helper9(arg0, arg1, &mut v22);
    v24 = v23;
    v25 = v24 == 0u32;
    if v25 {
        return 0u32;
    }
    v26 = v22 >> 64u32;
    v27 = v26 as u64;
    *v6 = v27;
    v28 = v22 as u64;
    *v7 = v28;
    return 1u32;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5exact_compare(v0: u64, v1: u64, v2: u64, v3: u64, v4: u64, v5: u64) -> u32 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64, v1: u64) -> i128 {
        let mut v2: i128;
        let mut v3: i128;
        let mut v4: i128;
        let mut v5: i128;
        v2 = v0 as i128;
        v3 = v2 << 64u32;
        v4 = v1 as i128;
        v5 = v3 | v4;
        return v5;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64, v2: u64, v3: &mut u64, v4: &mut u64) -> u32 {
        let mut v5: bool;
        let mut v6: i128;
        let mut v7: i128;
        let mut v8: u32;
        let mut v9: u32;
        let mut v10: bool;
        let mut v11: i128;
        let mut v12: u64;
        let mut v13: u64;
        v5 = v2 == 0u64;
        if v5 {
            *v3 = v0;
            *v4 = v1;
            return 1u32;
        }
        v6 = 0i128;
        let arg0 = v0;
        let arg1 = v1;
        v7 = helper6(arg0, arg1);
        let arg0 = v7;
        let arg1 = v2;
        v8 = helper7(arg0, arg1, &mut v6);
        v9 = v8;
        v10 = v9 == 0u32;
        if v10 {
            return 0u32;
        }
        v11 = v6 >> 64u32;
        v12 = v11 as u64;
        *v3 = v12;
        v13 = v6 as u64;
        *v4 = v13;
        return 1u32;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: i128, v1: u64, v2: &mut i128) -> u32 {
        const POWERS: [(i128, u128, i128); 39] = [
            (-170141183460469231731687303715884105728, 340282366920938463463374607431768211455, 1),
            (-17014118346046923173168730371588410572, 34028236692093846346337460743176821144, 10),
            (-1701411834604692317316873037158841057, 3402823669209384634633746074317682114, 100),
            (-170141183460469231731687303715884105, 340282366920938463463374607431768210, 1000),
            (-17014118346046923173168730371588410, 34028236692093846346337460743176820, 10000),
            (-1701411834604692317316873037158841, 3402823669209384634633746074317682, 100000),
            (-170141183460469231731687303715884, 340282366920938463463374607431768, 1000000),
            (-17014118346046923173168730371588, 34028236692093846346337460743176, 10000000),
            (-1701411834604692317316873037158, 3402823669209384634633746074316, 100000000),
            (-170141183460469231731687303715, 340282366920938463463374607430, 1000000000),
            (-17014118346046923173168730371, 34028236692093846346337460742, 10000000000),
            (-1701411834604692317316873037, 3402823669209384634633746074, 100000000000),
            (-170141183460469231731687303, 340282366920938463463374606, 1000000000000),
            (-17014118346046923173168730, 34028236692093846346337460, 10000000000000),
            (-1701411834604692317316873, 3402823669209384634633746, 100000000000000),
            (-170141183460469231731687, 340282366920938463463374, 1000000000000000),
            (-17014118346046923173168, 34028236692093846346336, 10000000000000000),
            (-1701411834604692317316, 3402823669209384634632, 100000000000000000),
            (-170141183460469231731, 340282366920938463462, 1000000000000000000),
            (-17014118346046923173, 34028236692093846346, 10000000000000000000),
            (-1701411834604692317, 3402823669209384634, 100000000000000000000),
            (-170141183460469231, 340282366920938462, 1000000000000000000000),
            (-17014118346046923, 34028236692093846, 10000000000000000000000),
            (-1701411834604692, 3402823669209384, 100000000000000000000000),
            (-170141183460469, 340282366920938, 1000000000000000000000000),
            (-17014118346046, 34028236692092, 10000000000000000000000000),
            (-1701411834604, 3402823669208, 100000000000000000000000000),
            (-170141183460, 340282366920, 1000000000000000000000000000),
            (-17014118346, 34028236692, 10000000000000000000000000000),
            (-1701411834, 3402823668, 100000000000000000000000000000),
            (-170141183, 340282366, 1000000000000000000000000000000),
            (-17014118, 34028236, 10000000000000000000000000000000),
            (-1701411, 3402822, 100000000000000000000000000000000),
            (-170141, 340282, 1000000000000000000000000000000000),
            (-17014, 34028, 10000000000000000000000000000000000),
            (-1701, 3402, 100000000000000000000000000000000000),
            (-170, 340, 1000000000000000000000000000000000000),
            (-17, 34, 10000000000000000000000000000000000000),
            (-1, 2, 100000000000000000000000000000000000000),
        ];
        let Some(&(low, span, factor)) = POWERS.get(v1 as usize) else { return 0; };
        if v0.wrapping_sub(low) as u128 > span { return 0; }
        *v2 = v0.wrapping_mul(factor);
        1
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper11(v0: i128, v1: i128) -> u32 {
        (v0.cmp(&v1) as i8 + 2) as u32
    }
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: i128;
    let mut v10: i128;
    let mut v11: u32;
    let mut v12: u64;
    let mut v13: u64;
    let mut v14: u64;
    let mut v15: u64;
    let mut v16: u32;
    let mut v17: u32;
    let mut v18: bool;
    let mut v19: u32;
    let mut v20: u32;
    let mut v21: bool;
    let mut v22: i128;
    let mut v23: i128;
    let mut v24: i128;
    let mut v25: i128;
    let mut v26: u32;
    v6 = v2 == 0u64;
    if v6 {
        v8 = v5 == 0u64;
        v7 = v8;
    }
    else {
        v7 = false;
    }
    if v7 {
        let arg0 = v0;
        let arg1 = v1;
        v9 = helper6(arg0, arg1);
        let arg0 = v3;
        let arg1 = v4;
        v10 = helper6(arg0, arg1);
        let arg0 = v9;
        let arg1 = v10;
        v11 = helper11(arg0, arg1);
        return v11;
    }
    v12 = 0u64;
    v13 = 0u64;
    v14 = 0u64;
    v15 = 0u64;
    let arg0 = v0;
    let arg1 = v1;
    let arg2 = v2;
    v16 = helper8(arg0, arg1, arg2, &mut v12, &mut v13);
    v17 = v16;
    v18 = v17 == 0u32;
    if v18 {
        return 0u32;
    }
    let arg0 = v3;
    let arg1 = v4;
    let arg2 = v5;
    v19 = helper8(arg0, arg1, arg2, &mut v14, &mut v15);
    v20 = v19;
    v21 = v20 == 0u32;
    if v21 {
        return 0u32;
    }
    let arg0 = v12;
    let arg1 = v13;
    v22 = helper6(arg0, arg1);
    v23 = v22;
    let arg0 = v14;
    let arg1 = v15;
    v24 = helper6(arg0, arg1);
    v25 = v24;
    let arg0 = v23;
    let arg1 = v25;
    v26 = helper11(arg0, arg1);
    return v26;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5exact_average(v0: u64, v1: u64, v2: u64, v3: u64, v4: &mut u64, v5: &mut u64, v6: &mut u64) -> u32 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64, v1: u64) -> i128 {
        let mut v2: i128;
        let mut v3: i128;
        let mut v4: i128;
        let mut v5: i128;
        v2 = v0 as i128;
        v3 = v2 << 64u32;
        v4 = v1 as i128;
        v5 = v3 | v4;
        return v5;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper8(v0: u64, v1: u64, v2: u64, v3: &mut u64, v4: &mut u64) -> u32 {
        let mut v5: bool;
        let mut v6: i128;
        let mut v7: i128;
        let mut v8: u32;
        let mut v9: u32;
        let mut v10: bool;
        let mut v11: i128;
        let mut v12: u64;
        let mut v13: u64;
        v5 = v2 == 0u64;
        if v5 {
            *v3 = v0;
            *v4 = v1;
            return 1u32;
        }
        v6 = 0i128;
        let arg0 = v0;
        let arg1 = v1;
        v7 = helper6(arg0, arg1);
        let arg0 = v7;
        let arg1 = v2;
        v8 = helper7(arg0, arg1, &mut v6);
        v9 = v8;
        v10 = v9 == 0u32;
        if v10 {
            return 0u32;
        }
        v11 = v6 >> 64u32;
        v12 = v11 as u64;
        *v3 = v12;
        v13 = v6 as u64;
        *v4 = v13;
        return 1u32;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper7(v0: i128, v1: u64, v2: &mut i128) -> u32 {
        const POWERS: [(i128, u128, i128); 39] = [
            (-170141183460469231731687303715884105728, 340282366920938463463374607431768211455, 1),
            (-17014118346046923173168730371588410572, 34028236692093846346337460743176821144, 10),
            (-1701411834604692317316873037158841057, 3402823669209384634633746074317682114, 100),
            (-170141183460469231731687303715884105, 340282366920938463463374607431768210, 1000),
            (-17014118346046923173168730371588410, 34028236692093846346337460743176820, 10000),
            (-1701411834604692317316873037158841, 3402823669209384634633746074317682, 100000),
            (-170141183460469231731687303715884, 340282366920938463463374607431768, 1000000),
            (-17014118346046923173168730371588, 34028236692093846346337460743176, 10000000),
            (-1701411834604692317316873037158, 3402823669209384634633746074316, 100000000),
            (-170141183460469231731687303715, 340282366920938463463374607430, 1000000000),
            (-17014118346046923173168730371, 34028236692093846346337460742, 10000000000),
            (-1701411834604692317316873037, 3402823669209384634633746074, 100000000000),
            (-170141183460469231731687303, 340282366920938463463374606, 1000000000000),
            (-17014118346046923173168730, 34028236692093846346337460, 10000000000000),
            (-1701411834604692317316873, 3402823669209384634633746, 100000000000000),
            (-170141183460469231731687, 340282366920938463463374, 1000000000000000),
            (-17014118346046923173168, 34028236692093846346336, 10000000000000000),
            (-1701411834604692317316, 3402823669209384634632, 100000000000000000),
            (-170141183460469231731, 340282366920938463462, 1000000000000000000),
            (-17014118346046923173, 34028236692093846346, 10000000000000000000),
            (-1701411834604692317, 3402823669209384634, 100000000000000000000),
            (-170141183460469231, 340282366920938462, 1000000000000000000000),
            (-17014118346046923, 34028236692093846, 10000000000000000000000),
            (-1701411834604692, 3402823669209384, 100000000000000000000000),
            (-170141183460469, 340282366920938, 1000000000000000000000000),
            (-17014118346046, 34028236692092, 10000000000000000000000000),
            (-1701411834604, 3402823669208, 100000000000000000000000000),
            (-170141183460, 340282366920, 1000000000000000000000000000),
            (-17014118346, 34028236692, 10000000000000000000000000000),
            (-1701411834, 3402823668, 100000000000000000000000000000),
            (-170141183, 340282366, 1000000000000000000000000000000),
            (-17014118, 34028236, 10000000000000000000000000000000),
            (-1701411, 3402822, 100000000000000000000000000000000),
            (-170141, 340282, 1000000000000000000000000000000000),
            (-17014, 34028, 10000000000000000000000000000000000),
            (-1701, 3402, 100000000000000000000000000000000000),
            (-170, 340, 1000000000000000000000000000000000000),
            (-17, 34, 10000000000000000000000000000000000000),
            (-1, 2, 100000000000000000000000000000000000000),
        ];
        let Some(&(low, span, factor)) = POWERS.get(v1 as usize) else { return 0; };
        if v0.wrapping_sub(low) as u128 > span { return 0; }
        *v2 = v0.wrapping_mul(factor);
        1
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper13(v0: i128, v1: i128, v2: &mut i128) -> u32 {
        let mut v3: bool;
        let mut v4: bool;
        let mut v5: bool;
        let mut v6: i128;
        let mut v7: u32;
        let mut v8: u32;
        v3 = v0 < -17014118346046923173168730371588410572i128;
        if v3 {
            v4 = true;
        }
        else {
            v5 = v0 > 17014118346046923173168730371588410572i128;
            v4 = v5;
        }
        if v4 {
            return 0u32;
        }
        v6 = (v0).wrapping_mul(10i128);
        let arg0 = v6;
        let arg1 = v1;
        v7 = helper9(arg0, arg1, &mut *v2);
        v8 = v7;
        return v8;
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper9(v0: i128, v1: i128, v2: &mut i128) -> u32 {
        if let Some(sum) = v0.checked_add(v1) {
            *v2 = sum;
            1
        }
        else {
            0
        }
    }
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper14(v0: i128, v1: i128, v2: i128, v3: &mut i128) -> u32 {
        let mut v4: bool;
        let mut v5: bool;
        let mut v6: i128;
        let mut v7: i128;
        let mut v8: u128;
        let mut v9: u128;
        let mut v10: u128;
        let mut v11: bool;
        let mut v12: bool;
        let mut v13: bool;
        let mut v14: bool;
        let mut v15: i128;
        let mut v16: bool;
        let mut v17: bool;
        let mut v18: bool;
        let mut v19: i128;
        let mut v20: bool;
        let mut v21: i128;
        v4 = v1 == -170141183460469231731687303715884105728i128;
        if v4 {
            return 0u32;
        }
        v5 = v1 < 0i128;
        if v5 {
            v6 = (v1).wrapping_neg();
        }
        else {
            v6 = v1;
        }
        v7 = v6;
        v8 = v7 as u128;
        v9 = (v8).wrapping_mul(2u128);
        v10 = v2 as u128;
        v11 = v9 > v10;
        if v11 {
            v12 = true;
        }
        else {
            v13 = v9 == v10;
            if v13 {
                v15 = v0 % 2i128;
                v16 = v15 != 0i128;
                v14 = v16;
            }
            else {
                v14 = false;
            }
            v12 = v14;
        }
        if v12 {
            v17 = v1 < 0i128;
            if v17 {
                v18 = v0 == -170141183460469231731687303715884105728i128;
                if v18 {
                    return 0u32;
                }
                v19 = (v0).wrapping_sub(1i128);
                *v3 = v19;
            }
            else {
                v20 = v0 == 170141183460469231731687303715884105727i128;
                if v20 {
                    return 0u32;
                }
                v21 = (v0).wrapping_add(1i128);
                *v3 = v21;
            }
        }
        else {
            *v3 = v0;
        }
        return 1u32;
    }
    let mut v7: bool;
    let mut v8: i64;
    let mut v9: i128;
    let mut v10: bool;
    let mut v11: u64;
    let mut v12: u64;
    let mut v13: u64;
    let mut v14: u32;
    let mut v15: u32;
    let mut v16: bool;
    let mut v17: i128;
    let mut v18: bool;
    let mut v19: i128;
    let mut v20: i128;
    let mut v21: i128;
    let mut v22: i128;
    let mut v23: bool;
    let mut v24: i64;
    let mut v25: i64;
    let mut v26: bool;
    let mut v27: bool;
    let mut v28: bool;
    let mut v29: bool;
    let mut v30: bool;
    let mut v31: bool;
    let mut v32: i128;
    let mut v33: i128;
    let mut v34: i128;
    let mut v35: u32;
    let mut v36: u32;
    let mut v37: bool;
    let mut v38: i128;
    let mut v39: i64;
    let mut v40: i64;
    let mut v41: i128;
    let mut v42: u32;
    let mut v43: u32;
    let mut v44: bool;
    let mut v45: i128;
    let mut v46: u64;
    let mut v47: u64;
    let mut v48: u64;
    v7 = v2 == 0u64;
    if v7 {
        return 0u32;
    }
    v8 = v3 as i64;
    v9 = v2 as i128;
    v10 = v8 < 0i64;
    if v10 {
        v11 = 0u64;
        v12 = 0u64;
        v13 = (0u64).wrapping_sub(v3);
        let arg0 = 0u64;
        let arg1 = v2;
        let arg2 = v13;
        v14 = helper8(arg0, arg1, arg2, &mut v11, &mut v12);
        v15 = v14;
        v16 = v15 == 0u32;
        if v16 {
            return 0u32;
        }
        let arg0 = v11;
        let arg1 = v12;
        v17 = helper6(arg0, arg1);
        v9 = v17;
    }
    v18 = v9 <= 0i128;
    if v18 {
        return 0u32;
    }
    let arg0 = v0;
    let arg1 = v1;
    v19 = helper6(arg0, arg1);
    v20 = v19;
    v21 = v20 / v9;
    v22 = v20 % v9;
    v23 = v8 < 0i64;
    if v23 {
        v24 = v8;
    }
    else {
        v24 = 0i64;
    }
    v25 = v24;
    loop {
        v26 = v25 < v8;
        if v26 {
            v28 = v22 != 0i128;
            v27 = v28;
        }
        else {
            v27 = false;
        }
        if !v27 { break; }
        v29 = v22 < -18446744073709551615i128;
        if v29 {
            v30 = true;
        }
        else {
            v31 = v22 > 18446744073709551615i128;
            v30 = v31;
        }
        if v30 {
            return 0u32;
        }
        v32 = (v22).wrapping_mul(10i128);
        v33 = v32 / v9;
        v34 = v21;
        let arg0 = v34;
        let arg1 = v33;
        v35 = helper13(arg0, arg1, &mut v21);
        v36 = v35;
        v37 = v36 == 0u32;
        if v37 {
            return 0u32;
        }
        v38 = v32 % v9;
        v22 = v38;
        v39 = v25;
        v40 = (v39).wrapping_add(1i64);
        v25 = v40;
    }
    v41 = 0i128;
    let arg0 = v21;
    let arg1 = v22;
    let arg2 = v9;
    v42 = helper14(arg0, arg1, arg2, &mut v41);
    v43 = v42;
    v44 = v43 == 0u32;
    if v44 {
        return 0u32;
    }
    v45 = v41 >> 64u32;
    v46 = v45 as u64;
    *v4 = v46;
    v47 = v41 as u64;
    *v5 = v47;
    v48 = v25 as u64;
    *v6 = v48;
    return 1u32;
}
