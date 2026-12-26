//! Compare the two decisions independently because cancellation is checked
//! between testing the saved cutoff and reading the next posting.
use super::{replace, stop};
use crate::paired_bench::compare;

// regenerate.py verifies the two value-only C signatures.
unsafe extern "C" {
    safe fn makoto_6kasumi_6lowest_stop(cutoff: u64) -> u8;
    safe fn makoto_6kasumi_6lowest_replace(count: u64, cutoff: u64) -> u8;
}

#[test]
fn lowest_decisions_match_through_ties_and_word_boundaries() {
    let words = || (0..=256).chain([1 << 32, 1 << 63, usize::MAX - 1, usize::MAX]);
    for cutoff in words() {
        let done = stop::<true>(cutoff);
        assert_eq!(stop::<false>(cutoff), done);
        assert_eq!(makoto_6kasumi_6lowest_stop(cutoff as u64), u8::from(done));
        for count in words() {
            let enter = replace::<true>(count, cutoff);
            assert_eq!(replace::<false>(count, cutoff), enter);
            assert_eq!(
                makoto_6kasumi_6lowest_replace(count as u64, cutoff as u64),
                u8::from(enter)
            );
        }
    }
}

#[test]
#[ignore = "paired release-mode lowest-count heap decisions"]
fn bench_makoto_lowest_kernels() {
    for name in ["one", "continue", "mixed"] {
        let cases: Vec<_> = (0..4096usize)
            .map(|i| {
                let x = i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                if name == "one" || (name == "mixed" && x >> 63 == 0) {
                    1
                } else {
                    2 + x % 4095
                }
            })
            .collect();
        let reference = |&cutoff: &usize| stop::<true>(cutoff);
        compare(
            &format!("lowest_stop_{name}"),
            &cases,
            32,
            |&c| stop::<false>(c),
            reference,
        );
        compare(
            &format!("lowest_c_stop_{name}"),
            &cases,
            32,
            |&c| makoto_6kasumi_6lowest_stop(c as u64) == 1,
            reference,
        );
    }
    for name in ["smaller", "tie", "larger", "mixed"] {
        let cases: Vec<_> = (0..4096usize)
            .map(|i| {
                let cutoff = i + 2;
                let shape = if name == "mixed" {
                    ["smaller", "tie", "larger", "larger"]
                        [i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 62]
                } else {
                    name
                };
                let count = match shape {
                    "smaller" => cutoff - 1,
                    "tie" => cutoff,
                    "larger" => cutoff + 1,
                    _ => unreachable!(),
                };
                (count, cutoff)
            })
            .collect();
        let reference = |&(n, c): &_| replace::<true>(n, c);
        compare(
            &format!("lowest_replace_{name}"),
            &cases,
            32,
            |&(n, c)| replace::<false>(n, c),
            reference,
        );
        compare(
            &format!("lowest_c_replace_{name}"),
            &cases,
            32,
            |&(n, c)| makoto_6kasumi_6lowest_replace(n as u64, c as u64) == 1,
            reference,
        );
    }
}
