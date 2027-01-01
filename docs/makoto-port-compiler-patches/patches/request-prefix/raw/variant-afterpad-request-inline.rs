// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn prefix_makoto_6kasumi_7request_ranks<'a>(v0: bool, v1: impl FnOnce() -> Option<&'a [u8]>) -> bool {
    #[inline]
    fn matches(b: &[u8]) -> bool {
        b.first_chunk::<8>().is_some_and(|h| *h == 3420028085488415535u64.to_be_bytes())
    }
    !v0 || v1().is_some_and(matches)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7request_ranks(v0: u8, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u8;
    v2 = v0 == 0u8;
    if v2 {
        v3 = true;
    }
    else {
        v4 = v1 == 3420028085488415535u64;
        v3 = v4;
    }
    if v3 {
        v5 = 1u8;
    }
    else {
        v5 = 0u8;
    }
    return v5;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7request_complete(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u8;
    v2 = v0 == 0u64;
    if v2 {
        v3 = true;
    }
    else {
        v4 = v0 == v1;
        v3 = v4;
    }
    if v3 {
        v5 = 1u8;
    }
    else {
        v5 = 0u8;
    }
    return v5;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7request_within(v0: u64, v1: u64) -> bool {
    v0 <= v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7request_within(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u8;
    v2 = v0 <= v1;
    if v2 {
        v3 = 1u8;
    }
    else {
        v3 = 0u8;
    }
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn predicate_makoto_6kasumi_7request_selective(v0: u64, v1: u64, v2: bool) -> bool {
    v2 && v0 <= v1 / 2u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7request_selective(v0: u64, v1: u64, v2: u8) -> u8 {
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u64;
    let mut v6: bool;
    let mut v7: u8;
    v3 = v2 == 1u8;
    if v3 {
        v5 = v1 / 2u64;
        v6 = v0 <= v5;
        v4 = v6;
    }
    else {
        v4 = false;
    }
    if v4 {
        v7 = 1u8;
    }
    else {
        v7 = 0u8;
    }
    return v7;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7request_small_page(v0: u64) -> bool {
    v0 <= 1024u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7request_small_page(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 <= 1024u64;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Placement control only: unrelated code that moves the functions after it.
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn placement_pad(a: u64, b: u64) -> u64 {
    let mut x = a;
    x ^= b.rotate_left(7).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = x.wrapping_add(b ^ 0x1234_5678_9abc_def1).rotate_right(11);
    x ^= x >> 29;
    x
}
