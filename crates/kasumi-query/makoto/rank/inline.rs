// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_4rank_score(v0: u32, v1: u32) -> u8 {
    let v0 = (v0 ^ (((v0 as i32 >> 31) as u32) >> 1)) as i32;
    let v1 = (v1 ^ (((v1 as i32 >> 31) as u32) >> 1)) as i32;
    (v1.cmp(&v0) as i8 + 1) as u8
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
pub fn ordering_makoto_6kasumi_4rank_id(v0: &[u8], v1: &[u8]) -> ::core::cmp::Ordering {
    v0.cmp(v1)
}
#[inline(always)]
pub fn makoto_6kasumi_4rank_id(v0: &[u8], v1: &[u8]) -> u8 {
    (ordering_makoto_6kasumi_4rank_id(v0, v1) as i8 + 1) as u8
}
