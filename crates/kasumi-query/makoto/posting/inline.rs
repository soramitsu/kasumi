// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_bounded(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u64;
    let mut v5: bool;
    let mut v6: u8;
    v2 = v0 >= 2u64;
    if v2 {
        v4 = v1 / 2u64;
        v5 = v0 <= v4;
        v3 = v5;
    }
    else {
        v3 = false;
    }
    if v3 {
        v6 = 1u8;
    }
    else {
        v6 = 0u8;
    }
    return v6;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_repeated(v0: u64, v1: u64) -> bool {
    v0 != v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_repeated(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u8;
    v2 = v0 != v1;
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
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_scalar(v0: u8) -> bool {
    v0 < 4u8
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_scalar(v0: u8) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 < 4u8;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_covers(v0: u64, v1: u64) -> bool {
    v0 == v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_covers(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u8;
    v2 = v0 == v1;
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
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_too_many(v0: u64, v1: u64) -> u8 {
    let mut v2: u64;
    let mut v3: bool;
    let mut v4: u8;
    v2 = v1 / 2u64;
    v3 = v0 > v2;
    if v3 {
        v4 = 1u8;
    }
    else {
        v4 = 0u8;
    }
    return v4;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[allow(dead_code)]
pub mod slot_makoto_6kasumi_7posting_full {
    #[derive(Clone, Copy)]
    #[repr(transparent)]
    pub struct Slot(u64);
    impl Slot {
        #[inline(always)]
        pub fn new(index: u64) -> Option<Self> {
            (index < 18446744073709551615u64).then_some(Self(index))
        }
        #[inline(always)]
        pub fn index(self) -> u64 {
            self.0
        }
        #[inline(always)]
        pub fn advance(self) -> u64 {
            self.0 + 1
        }
    }
}
#[allow(dead_code)]
impl slot_makoto_6kasumi_7posting_full::Slot {
    #[inline(always)]
    pub fn precedes(self, end: u64) -> bool {
        self.advance() == end
    }
    #[inline(always)]
    pub fn check<const N: usize>(pairs: [(u64, u64); N]) -> [bool; N] {
        let mut results = [false; N];
        #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
        if N == 2 || N == 4 {
            use ::core::arch::aarch64::*;
            // SAFETY: NEON is enabled for this target. Only register operations
            // are used. The indices below are checked by ordinary Rust indexing.
            unsafe {
                let lanes = |i: usize| {
                    let a = vcombine_u64(vcreate_u64(pairs[i].0), vcreate_u64(pairs[i + 1].0));
                    let b = vcombine_u64(vcreate_u64(pairs[i].1), vcreate_u64(pairs[i + 1].1));
                    let one = vdupq_n_u64(1);
                    let hit = vceqq_u64(vqsubq_u64(b, a), one);
                    vreinterpretq_u8_u64(hit)
                };
                let low = lanes(0);
                if N == 2 {
                    let packed = vshr_n_u8::<7>(vqtbl1_u8(low, vcreate_u8(0x0f07)));
                    let bytes = vget_lane_u16::<0>(vreinterpret_u16_u8(packed)).to_le_bytes();
                    results[0] = bytes[0] != 0;
                    results[1] = bytes[1] != 0;
                } else {
                    let both = uint8x16x2_t(low, lanes(2));
                    let packed = vshr_n_u8::<7>(vqtbl2_u8(both, vcreate_u8(0x1f17_0f07)));
                    let bytes = vget_lane_u32::<0>(vreinterpret_u32_u8(packed)).to_le_bytes();
                    results[0] = bytes[0] != 0;
                    results[1] = bytes[1] != 0;
                    results[2] = bytes[2] != 0;
                    results[3] = bytes[3] != 0;
                }
            }
            return results;
        }
        let width = if N == 4 || N == 8 { N / 2 } else if N > 32 && N.is_multiple_of(16) { 16 } else { N };
        let mut stop = N;
        while stop > 0 {
            let start = stop.saturating_sub(width);
            let mut i = start;
            while i < stop {
                let (index, end) = pairs[i];
                if N < 4 {
                    results[i] = index < end && index + 1 == end;
                }
                else {
                    results[i] = end.saturating_sub(index) == 1;
                }
                i += 1;
            }
            stop = start;
        }
        results
    }
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_full(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u64;
    let mut v5: bool;
    let mut v6: u8;
    v2 = v0 < v1;
    if v2 {
        v4 = (v0).wrapping_add(1u64);
        v5 = v4 == v1;
        v3 = v5;
    }
    else {
        v3 = false;
    }
    if v3 {
        v6 = 1u8;
    }
    else {
        v6 = 0u8;
    }
    return v6;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_resume(v0: u8) -> bool {
    v0 == 0u8
}
#[inline(always)]
#[allow(dead_code)]
pub fn order_makoto_6kasumi_7posting_resume(order: ::core::cmp::Ordering) -> bool {
    order.is_lt()
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_resume(v0: u8) -> u8 {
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

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_nonempty(v0: u64) -> bool {
    v0 != 0u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_nonempty(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 != 0u64;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_smaller(v0: u64, v1: u64) -> bool {
    v0 <= v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_smaller(v0: u64, v1: u64) -> u8 {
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
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_visit(v0: u64, v1: u64) -> bool {
    v0 < v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_visit(v0: u64, v1: u64) -> u8 {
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

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn checked_makoto_6kasumi_7posting_rows(v0: u64, v1: u64) -> Option<u64> {
    v0.checked_add(v1)
}
#[inline(always)]
#[allow(dead_code)]
pub fn overflowing_makoto_6kasumi_7posting_rows(v0: u64, v1: u64) -> (u64, bool) {
    v0.overflowing_add(v1)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_rows(v0: u64, v1: u64) -> u64 {
    v0.saturating_add(v1)
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn checked_makoto_6kasumi_7posting_values(v0: u64) -> Option<u64> {
    v0.checked_add(1u64)
}
#[inline(always)]
#[allow(dead_code)]
pub fn overflowing_makoto_6kasumi_7posting_values(v0: u64) -> (u64, bool) {
    v0.overflowing_add(1u64)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_values(v0: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper16(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    let mut v1: u64;
    let arg0 = v0;
    let arg1 = 1u64;
    v1 = helper16(arg0, arg1);
    return v1;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_over(v0: u64, v1: u64) -> bool {
    v0 > v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_over(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u8;
    v2 = v0 > v1;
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
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_batch(v0: u64) -> bool {
    v0 < 32u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_batch(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 < 32u64;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_route(v0: u8, v1: u8) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u8;
    v2 = v0 == 1u8;
    if v2 {
        return 1u8;
    }
    v3 = v1 == 1u8;
    if v3 {
        v4 = 2u8;
    }
    else {
        v4 = 0u8;
    }
    return v4;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_edge(v0: u64) -> bool {
    v0 < 8u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_edge(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 < 8u64;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_present(v0: u8) -> bool {
    v0 == 2u8
}
#[inline(always)]
#[allow(dead_code)]
pub fn order_makoto_6kasumi_7posting_present(order: ::core::cmp::Ordering) -> bool {
    order.is_gt()
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_present(v0: u8) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 == 2u8;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_net(v0: u64, v1: u64, v2: u64) -> u64 {
    let mut v3: bool;
    let mut v4: u64;
    let mut v5: bool;
    let mut v6: u64;
    v3 = v1 > v0;
    if v3 {
        return 0u64;
    }
    v4 = (v0).wrapping_sub(v1);
    v5 = v2 > v4;
    if v5 {
        return 0u64;
    }
    v6 = (v4).wrapping_sub(v2);
    return v6;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_estimate(v0: u64, v1: u64, v2: u64) -> u64 {
    #[inline(always)]
    #[allow(unused_mut, unused_variables, unused_assignments)]
    #[allow(clippy::needless_return, clippy::too_many_arguments)]
    fn helper16(v0: u64, v1: u64) -> u64 {
        v0.saturating_add(v1)
    }
    let mut v3: u64;
    let mut v4: u64;
    let mut v5: bool;
    let mut v6: u64;
    let arg0 = v0;
    let arg1 = v1;
    v3 = helper16(arg0, arg1);
    v4 = v3;
    v5 = v4 > v2;
    if v5 {
        v6 = v2;
    }
    else {
        v6 = v4;
    }
    return v6;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_replace(v0: u64, v1: u64) -> bool {
    v0 < v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_replace(v0: u64, v1: u64) -> u8 {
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

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_minus(v0: u64, v1: u64) -> u64 {
    let mut v2: bool;
    let mut v3: u64;
    v2 = v1 > v0;
    if v2 {
        return 0u64;
    }
    v3 = (v0).wrapping_sub(v1);
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_half(v0: u64, v1: u64) -> u8 {
    let mut v2: u64;
    let mut v3: bool;
    let mut v4: u8;
    v2 = v1 / 2u64;
    v3 = v0 <= v2;
    if v3 {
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
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_empty(v0: u64) -> bool {
    v0 == 0u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_empty(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 == 0u64;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7posting_by_value(v0: u8) -> bool {
    v0 >= 2u8
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_by_value(v0: u8) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 >= 2u8;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7posting_incomplete(v0: u8, v1: u8) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: bool;
    let mut v5: u8;
    v2 = v0 == 0u8;
    if v2 {
        v4 = v1 != 0u8;
        v3 = v4;
    }
    else {
        v3 = false;
    }
    if v3 {
        v5 = 1u8;
    }
    else {
        v5 = 0u8;
    }
    return v5;
}
