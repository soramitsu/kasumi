// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_9direction_lead(v0: u8, v1: u8) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u8;
    v2 = v0 != 2u8;
    if v2 {
        return 0u8;
    }
    v3 = v1 == 1u8;
    if v3 {
        v4 = 2u8;
    }
    else {
        v4 = 1u8;
    }
    return v4;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_9direction_tie(v0: u8, v1: u8) -> u8 {
    match (v0, v1) {
        (2, _) => 0,
        (1, 1) => 2,
        _ => 1,
    }
}
