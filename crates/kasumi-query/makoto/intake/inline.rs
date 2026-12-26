// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6intake_operands(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u8;
    v1 = v0 >= 2u64;
    if v1 {
        v3 = v0 <= 8u64;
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
#[allow(dead_code)]
pub fn predicate_makoto_6kasumi_6intake_dictionary(v0: u64, v1: bool, v2: u64) -> bool {
    !v1 && (1u64..=8u64).contains(&v0) && v2 != 0
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6intake_dictionary(v0: u64, v1: u8, v2: u64) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: bool;
    let mut v9: bool;
    let mut v10: u8;
    v3 = v0 >= 1u64;
    if v3 {
        v5 = v0 <= 8u64;
        v4 = v5;
    }
    else {
        v4 = false;
    }
    if v4 {
        v7 = v1 == 0u8;
        v6 = v7;
    }
    else {
        v6 = false;
    }
    if v6 {
        v9 = v2 != 0u64;
        v8 = v9;
    }
    else {
        v8 = false;
    }
    if v8 {
        v10 = 1u8;
    }
    else {
        v10 = 0u8;
    }
    return v10;
}
