//! Time individual additions and the eight-bin updates on admitted inputs.
use super::{MAX_VALUES, add, increment, inline, merge_bins};
use crate::paired_bench::compare;

// SAFETY: Regeneration checks the C signatures. All arguments are by value.
unsafe extern "C" {
    safe fn makoto_6kasumi_9histogram_merge(total: u64, count: u64) -> u64;
    safe fn makoto_6kasumi_9histogram_increment(total: u64) -> u64;
}

const HALF: usize = usize::MAX / 2;
type Bins = [usize; MAX_VALUES];

#[test]
fn histogram_exports_are_total_and_exact_on_admitted_counts() {
    let words = || {
        (0..=16).chain([
            1 << 32,
            HALF - 1,
            HALF,
            HALF + 1,
            usize::MAX - 1,
            usize::MAX,
        ])
    };
    for x in words() {
        let next = x.saturating_add(1) as u64;
        assert_eq!(inline::makoto_6kasumi_9histogram_increment(x as u64), next);
        assert_eq!(makoto_6kasumi_9histogram_increment(x as u64), next);
        assert_eq!(
            inline::overflowing_makoto_6kasumi_9histogram_increment(x as u64),
            ((x as u128 + 1) as u64, x == usize::MAX)
        );
        if x < usize::MAX {
            assert_eq!(increment::<false>(x), increment::<true>(x));
        }
        for y in words() {
            let sum = x as u128 + y as u128;
            let expected = sum.min(u64::MAX as u128) as u64;
            assert_eq!(
                inline::makoto_6kasumi_9histogram_merge(x as u64, y as u64),
                expected
            );
            assert_eq!(
                inline::overflowing_makoto_6kasumi_9histogram_merge(x as u64, y as u64),
                (sum as u64, sum > u64::MAX as u128)
            );
            assert_eq!(
                makoto_6kasumi_9histogram_merge(x as u64, y as u64),
                expected
            );
            if sum <= usize::MAX as u128 {
                assert_eq!(add::<true>(x, y), add::<false>(x, y));
            }
        }
    }
}

#[test]
fn histogram_merges_and_singletons_preserve_every_other_bin() {
    for i in 0..MAX_VALUES {
        for j in 0..MAX_VALUES {
            let mut bins = [0; MAX_VALUES];
            bins[i] = HALF - 2;
            let mut partial = [0; MAX_VALUES];
            partial[j] = 1;
            let mut expected = bins;
            expected[j] += 1;
            super::merge(&mut bins, partial);
            assert_eq!(bins, expected);
            expected[i] += 1;
            super::singleton(&mut bins[i]);
            assert_eq!(bins, expected);
            assert_eq!(bins.iter().sum::<usize>(), HALF);
        }
    }
}

fn merged<const RUST: bool>(&(mut bins, partial): &(Bins, Bins)) -> Bins {
    merge_bins::<RUST>(&mut bins, partial);
    bins
}

fn bumped<const RUST: bool>(&(mut bins, index): &(Bins, usize)) -> Bins {
    bins[index] = increment::<RUST>(bins[index]);
    bins
}

#[test]
#[ignore = "paired release-mode partial histogram and singleton updates"]
fn bench_makoto_histogram_kernels() {
    let mix = |i: usize| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61;
    let sums = [
        (0, 0),
        (13, 29),
        (HALF - 1, 1),
        (0, 1),
        (21, 0),
        (7, 7),
        (3, 5),
        (1 << 32, 8),
    ];
    for (name, pair) in [
        ("zero", sums[0]),
        ("ordinary", sums[1]),
        ("limit", sums[2]),
        ("mixed", sums[3]),
    ] {
        let cases: Vec<_> = (0..4096)
            .map(|i| if name == "mixed" { sums[mix(i)] } else { pair })
            .collect();
        let rust = |&(x, y): &_| add::<true>(x, y);
        compare(
            &format!("histogram_add_{name}"),
            &cases,
            32,
            |&(x, y)| add::<false>(x, y),
            rust,
        );
        compare(
            &format!("histogram_c_add_{name}"),
            &cases,
            32,
            |&(x, y)| makoto_6kasumi_9histogram_merge(x as u64, y as u64) as usize,
            rust,
        );
        let totals: Vec<_> = cases.iter().map(|&(x, _)| x).collect();
        let rust = |&x: &usize| increment::<true>(x);
        compare(
            &format!("histogram_increment_{name}"),
            &totals,
            32,
            |&x| increment::<false>(x),
            rust,
        );
        compare(
            &format!("histogram_c_increment_{name}"),
            &totals,
            32,
            |&x| makoto_6kasumi_9histogram_increment(x as u64) as usize,
            rust,
        );
    }
    for name in ["empty", "sparse", "dense", "skewed", "limit"] {
        let inputs: Vec<_> = (0..256)
            .map(|i| {
                let j = mix(i);
                let mut bins = [0; MAX_VALUES];
                let mut partial = [0; MAX_VALUES];
                match name {
                    "empty" => (),
                    "sparse" => {
                        bins[j] = 7;
                        partial[(j + 1) % MAX_VALUES] = 2;
                    }
                    "dense" => {
                        bins = std::array::from_fn(|k| k + j);
                        partial = [3; MAX_VALUES];
                    }
                    "skewed" => {
                        bins[j] = 91;
                        partial[j] = 13;
                    }
                    "limit" => {
                        bins[j] = HALF - 5;
                        partial[j] = 5;
                    }
                    _ => unreachable!(),
                }
                (bins, partial)
            })
            .collect();
        compare(
            &format!("histogram_merge_{name}"),
            &inputs,
            128,
            merged::<false>,
            merged::<true>,
        );
    }
    for name in ["first", "last", "mixed"] {
        let inputs: Vec<_> = (0..256)
            .map(|i| {
                let index = match name {
                    "first" => 0,
                    "last" => MAX_VALUES - 1,
                    _ => mix(i),
                };
                ([i; MAX_VALUES], index)
            })
            .collect();
        compare(
            &format!("histogram_singleton_{name}"),
            &inputs,
            128,
            bumped::<false>,
            bumped::<true>,
        );
    }
}
