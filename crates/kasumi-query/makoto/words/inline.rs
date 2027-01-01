// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5words_join(v0: u32, v1: u32) -> u64 {
    let mut v2: u64;
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: u64;
    v2 = v0 as u64;
    v3 = v2 << 32u32;
    v4 = v1 as u64;
    v5 = v3 | v4;
    return v5;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn ordering_makoto_6kasumi_5words_word(v0: u64, v1: u64) -> ::core::cmp::Ordering {
    v0.cmp(&v1)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5words_word(v0: u64, v1: u64) -> u8 {
    (v0.cmp(&v1) as i8 + 1) as u8
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
pub fn ordering_makoto_6kasumi_5words_pair(v0: u64, v2: u64, tails: Option<(u64, u64)>) -> ::core::cmp::Ordering {
    let Some((v1, v3)) = tails else { return v0.cmp(&v2); };
    let tied = v0 == v2;
    let left = if tied { v1 } else { v0 };
    let right = if tied { v3 } else { v2 };
    left.cmp(&right)
}
#[inline(always)]
#[allow(dead_code)]
pub fn lazy_ordering_makoto_6kasumi_5words_pair(v0: u64, v2: u64, tails: Option<impl FnOnce() -> (u64, u64)>) -> ::core::cmp::Ordering {
    let order = v0.cmp(&v2);
    let Some(tails) = tails else { return order; };
    if order.is_ne() { return order; }
    let (v1, v3) = tails();
    v1.cmp(&v3)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_5words_pair(v0: u64, v1: u64, v2: u64, v3: u64) -> u8 {
    let tied = v0 == v2;
    let left = if tied { v1 } else { v0 };
    let right = if tied { v3 } else { v2 };
    (left.cmp(&right) as i8 + 1) as u8
}
