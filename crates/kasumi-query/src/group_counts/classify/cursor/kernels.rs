//! Test both generated forms against the classifier's original arithmetic.
use super::{makoto, rust};
use crate::paired_bench::compare;

// SAFETY: All four exports are total functions of scalar inputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_6cursor_eligible(total: u64) -> u8;
    safe fn makoto_6kasumi_6cursor_posting(length: u64, total: u64) -> u8;
    safe fn makoto_6kasumi_6cursor_lookahead(length: u64, total: u64) -> u64;
    safe fn makoto_6kasumi_6cursor_pair(left: u64, right: u64) -> u8;
}

#[test]
fn cursor_cutoffs_rounding_and_saturation() {
    let mut totals: Vec<usize> = (0..=129).collect();
    for bit in 7..usize::BITS {
        let n = 1usize << bit;
        totals.extend([n - 1, n, n + 1]);
    }
    totals.push(usize::MAX);
    for &total in &totals {
        let n = total as u64;
        let eligible = rust::eligible(total);
        assert_eq!(makoto::eligible(total), eligible);
        assert_eq!(makoto_6kasumi_6cursor_eligible(n), u8::from(eligible));
        for &other in &totals {
            let pair = rust::pair(total, other);
            assert_eq!(makoto::pair(total, other), pair);
            assert_eq!(makoto_6kasumi_6cursor_pair(n, other as u64), u8::from(pair));
        }

        // Exercise both neighbors of every spacing boundary, including
        // the final admitted gap and the first rejected gap.
        for multiple in 0..=17 {
            let p = total.saturating_mul(multiple);
            for length in [p.saturating_sub(1), p, p.saturating_add(1), usize::MAX] {
                let admitted = length as u128 <= 16 * total as u128;
                assert_eq!(rust::posting(length, total), admitted);
                assert_eq!(makoto::posting(length, total), admitted);
                assert_eq!(
                    makoto_6kasumi_6cursor_posting(length as u64, n),
                    u8::from(admitted)
                );
                let steps = makoto::lookahead(length, total);
                assert_eq!(
                    makoto_6kasumi_6cursor_lookahead(length as u64, n),
                    steps as u64
                );
                if admitted && eligible {
                    assert_eq!(steps, rust::lookahead(length, total));
                }
                if length == 0 || !admitted {
                    assert_eq!(steps, 0);
                } else {
                    assert!((2..=32).contains(&steps) && steps.is_multiple_of(2));
                    let spacing = (steps / 2) as u128;
                    assert!((spacing - 1) * (total as u128) < length as u128);
                    assert!(length as u128 <= spacing * (total as u128));
                }
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode cursor decisions and C controls"]
fn bench_makoto_cursor_kernels() {
    macro_rules! measure {
        ($label:literal, $cases:expr, $makoto:expr, $c:expr, $rust:expr) => {{
            compare(concat!("cursor_", $label), $cases, 32, $makoto, $rust);
            compare(concat!("cursor_c_", $label), $cases, 32, $c, $rust);
        }};
    }
    let totals: Vec<_> = (0..4096usize).map(|i| (i * 73) % 128).collect();
    let pairs: Vec<_> = totals
        .iter()
        .enumerate()
        .map(|(i, &left)| (left, (i / 32) % 128))
        .collect();
    let mut postings = Vec::new();
    let mut admitted = Vec::new();
    for i in 0..4096usize {
        let n = 64 + (i * 997) % 16384;
        let length = n * (1 + i % 16) - (i / 16) % 2;
        admitted.push((length, n));
        postings.push(match i % 8 {
            0 => (16 * n, n),
            1 => (16 * n + 1, n),
            2 => (usize::MAX, usize::MAX / 16),
            3 => (usize::MAX, usize::MAX / 16 + 1),
            4 | 5 => (length, n),
            _ => (length + 16 * n, n),
        });
    }
    measure!(
        "eligible",
        &totals,
        |&n| makoto::eligible(n),
        |&n| makoto_6kasumi_6cursor_eligible(n as u64) == 1,
        |&n| rust::eligible(n)
    );
    measure!(
        "posting",
        &postings,
        |&(p, n)| makoto::posting(p, n),
        |&(p, n)| makoto_6kasumi_6cursor_posting(p as u64, n as u64) == 1,
        |&(p, n)| rust::posting(p, n)
    );
    measure!(
        "lookahead",
        &admitted,
        |&(p, n)| makoto::lookahead(p, n),
        |&(p, n)| makoto_6kasumi_6cursor_lookahead(p as u64, n as u64) as usize,
        |&(p, n)| rust::lookahead(p, n)
    );
    measure!(
        "pair",
        &pairs,
        |&(a, b)| makoto::pair(a, b),
        |&(a, b)| makoto_6kasumi_6cursor_pair(a as u64, b as u64) == 1,
        |&(a, b)| rust::pair(a, b)
    );
}
