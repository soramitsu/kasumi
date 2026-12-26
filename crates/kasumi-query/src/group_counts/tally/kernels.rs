//! The raw exports are total. The classifier fills a valid slot before stepping.
use super::{Slot, inline, prepared, step};
use crate::paired_bench::compare;
use inline::{
    makoto_6kasumi_5tally_accumulate as accumulate, makoto_6kasumi_5tally_advance as advance,
};

// SAFETY: Regeneration checks both signatures. All inputs are unsigned values.
unsafe extern "C" {
    safe fn makoto_6kasumi_5tally_advance(distinct: u64) -> u64;
    safe fn makoto_6kasumi_5tally_accumulate(matched: u64, length: u64) -> u64;
}

#[test]
fn tally_preserves_the_last_slot_and_saturates_without_wrapping() {
    let words = || (0..=16).chain([1 << 32, 1 << 63, u64::MAX - 1, u64::MAX]);
    for n in words() {
        let expected = if n < 8 { n + 1 } else { n };
        assert_eq!(advance(n), expected);
        assert_eq!(makoto_6kasumi_5tally_advance(n), expected);
        assert_eq!(Slot::new(n).map(Slot::index), (n < 8).then_some(n));
        assert_eq!(Slot::new(n).map(Slot::advance), (n < 8).then_some(expected));
    }
    for matched in words() {
        for length in words() {
            let exact = u128::from(matched) + u128::from(length);
            let total = exact.min(u128::from(u64::MAX)) as u64;
            assert_eq!(accumulate(matched, length), total);
            assert_eq!(makoto_6kasumi_5tally_accumulate(matched, length), total);
            for slot in 0..8 {
                let check = |f: fn(usize, usize, usize) -> (usize, usize)| {
                    assert_eq!(
                        f(slot, matched as usize, length as usize),
                        (slot + 1, total as usize)
                    );
                };
                check(step::<false>);
                check(step::<true>);
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode distinct posting and match counters"]
fn bench_makoto_tally_kernels() {
    let mix = |i: usize| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61;
    for (name, n) in [("first", 0), ("last", 7), ("full", 8), ("mixed", 0)] {
        let cases: Vec<u64> = (0..4096)
            .map(|i| {
                if name == "mixed" {
                    [0, 1, 2, 4, 6, 7, 8, u64::MAX][mix(i)]
                } else {
                    n
                }
            })
            .collect();
        let rust = |&n: &u64| if n < 8 { n + 1 } else { n };
        compare(
            &format!("tally_advance_{name}"),
            &cases,
            32,
            |&n| advance(n),
            rust,
        );
        compare(
            &format!("tally_c_advance_{name}"),
            &cases,
            32,
            |&n| makoto_6kasumi_5tally_advance(n),
            rust,
        );
    }
    let max = u64::MAX;
    let sums = [
        (0, 1),
        (7, 89),
        (35, 29),
        (max - 7, 7),
        (max - 7, 8),
        (max, 1),
        (max, max),
        (1 << 63, 1 << 63),
    ];
    for (name, pair) in [
        ("empty", sums[0]),
        ("ordinary", sums[1]),
        ("limit", sums[3]),
        ("overflow", sums[4]),
        ("saturated", sums[5]),
        ("mixed", sums[6]),
    ] {
        let cases: Vec<_> = (0..4096)
            .map(|i| if name == "mixed" { sums[mix(i)] } else { pair })
            .collect();
        let rust = |&(m, n): &(u64, u64)| m.saturating_add(n);
        compare(
            &format!("tally_accumulate_{name}"),
            &cases,
            32,
            |&(m, n)| accumulate(m, n),
            rust,
        );
        compare(
            &format!("tally_c_accumulate_{name}"),
            &cases,
            32,
            |&(m, n)| makoto_6kasumi_5tally_accumulate(m, n),
            rust,
        );
    }
    // The original Rust step increments unconditionally after indexing.
    for (name, slot, pair) in [
        ("first", 0, sums[0]),
        ("last", 7, sums[2]),
        ("overflow", 6, sums[4]),
        ("mixed", 0, sums[0]),
    ] {
        let cases: Vec<_> = (0..4096)
            .map(|i| {
                let (d, (m, n)) = if name == "mixed" {
                    (mix(i), sums[mix(i)])
                } else {
                    (slot, pair)
                };
                (d, m as usize, n as usize)
            })
            .collect();
        compare(
            &format!("tally_step_{name}"),
            &cases,
            32,
            |&(d, m, n)| step::<false>(d, m, n),
            |&(d, m, n)| step::<true>(d, m, n),
        );
        // Measure the same update when the caller already holds a valid slot.
        // The raw-input benchmark above includes the constructor in the loop.
        let slots: Vec<_> = cases
            .into_iter()
            .map(|(d, m, n)| (Slot::new(d as u64).unwrap(), m, n))
            .collect();
        compare(
            &format!("tally_prepared_{name}"),
            &slots,
            32,
            |&(slot, m, n)| prepared(slot, m, n),
            |&(slot, m, n)| step::<true>(slot.index() as usize, m, n),
        );
    }
}
