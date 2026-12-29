// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn checked_makoto_6kasumi_9histogram_merge(v0: u64, v1: u64) -> Option<u64> {
    v0.checked_add(v1)
}
#[inline(always)]
#[allow(dead_code)]
pub fn overflowing_makoto_6kasumi_9histogram_merge(v0: u64, v1: u64) -> (u64, bool) {
    v0.overflowing_add(v1)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_9histogram_merge(v0: u64, v1: u64) -> u64 {
    v0.saturating_add(v1)
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn checked_makoto_6kasumi_9histogram_increment(v0: u64) -> Option<u64> {
    v0.checked_add(1u64)
}
#[inline(always)]
#[allow(dead_code)]
pub fn overflowing_makoto_6kasumi_9histogram_increment(v0: u64) -> (u64, bool) {
    v0.overflowing_add(1u64)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_9histogram_increment(v0: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper6(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    let mut v1: u64;
    let arg0 = v0;
    let arg1 = 1u64;
    v1 = helper6(arg0, arg1);
    return v1;
}
