//! Check the two exports, including rejection before unsigned subtraction.
use super::{consume, empty, inline};
use crate::paired_bench::compare;

// SAFETY: Regeneration checks both scalar signatures. The exclusive reference
// provides an aligned writable output for the duration of the call.
unsafe extern "C" {
    safe fn makoto_6kasumi_9remaining_empty(left: u64) -> u8;
    safe fn makoto_6kasumi_9remaining_consume(left: u64, count: u64, next: &mut u64) -> u8;
}

#[test]
fn remaining_matches_checked_subtraction_and_preserves_bound_on_error() {
    let words = || (0..=256usize).chain([1 << 32, 1 << 63, usize::MAX - 1, usize::MAX]);
    for left in words() {
        assert_eq!(empty::<false>(left), empty::<true>(left));
        let tag = u8::from(left == 0);
        assert_eq!(inline::makoto_6kasumi_9remaining_empty(left as u64), tag);
        assert_eq!(makoto_6kasumi_9remaining_empty(left as u64), tag);
        for count in words() {
            let expected = left.checked_sub(count);
            assert_eq!(consume::<false>(left, count), expected);
            assert_eq!(consume::<true>(left, count), expected);
            // A failed call must write the old bound, even with stale output.
            let mut native = !(left as u64);
            let mut c = native;
            let ok =
                inline::makoto_6kasumi_9remaining_consume(left as u64, count as u64, &mut native);
            let status = makoto_6kasumi_9remaining_consume(left as u64, count as u64, &mut c);
            let result = (
                u8::from(expected.is_some()),
                expected.unwrap_or(left) as u64,
            );
            assert_eq!((ok, native), result);
            assert_eq!((status, c), result);
        }
    }
}

#[test]
#[ignore = "paired release-mode remaining-match decisions"]
fn bench_makoto_remaining_kernels() {
    for shape in ["zero", "nonzero", "mixed"] {
        let inputs: Vec<_> = (1..=4096usize)
            .map(|n| match shape {
                "zero" => 0,
                "nonzero" => n,
                _ => n * (n.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 63),
            })
            .collect();
        let rust = |&n: &usize| empty::<true>(n);
        compare(
            &format!("remaining_empty_{shape}"),
            &inputs,
            32,
            |&n| empty::<false>(n),
            rust,
        );
        compare(
            &format!("remaining_c_empty_{shape}"),
            &inputs,
            32,
            |&n| makoto_6kasumi_9remaining_empty(n as u64) == 1,
            rust,
        );
    }
    for shape in ["zero", "partial", "last", "invalid", "mixed"] {
        let inputs: Vec<_> = (2..4098usize)
            .map(|n| {
                let kind = if shape == "mixed" {
                    ["zero", "partial", "partial", "last"]
                        [n.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 62]
                } else {
                    shape
                };
                let count = match kind {
                    "zero" => 0,
                    "partial" => n / 2,
                    "last" => n,
                    "invalid" => n + 1,
                    _ => unreachable!(),
                };
                (n, count)
            })
            .collect();
        let rust = |&(n, count): &_| consume::<true>(n, count);
        compare(
            &format!("remaining_consume_{shape}"),
            &inputs,
            32,
            |&(n, count)| consume::<false>(n, count),
            rust,
        );
        compare(
            &format!("remaining_c_consume_{shape}"),
            &inputs,
            32,
            |&(n, count)| {
                let mut next = 0;
                let ok = makoto_6kasumi_9remaining_consume(n as u64, count as u64, &mut next);
                (ok == 1).then_some(next as usize)
            },
            rust,
        );
    }
}
