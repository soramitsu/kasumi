//! Updates on a selected classifier bin, including single-set bounds above
//! the direct IN cutoff. Cursor work and posting lookup are timed separately.
use super::{MAX_VALUES, add, hits, increment, prefix};
use crate::paired_bench::{CountPrefix, CountRemaining, Counts, compare};

type Bins = [usize; MAX_VALUES];

#[test]
fn cursor_updates_preserve_all_other_bins_and_fit_the_stream() {
    for (selector, rust) in [
        (Counts, false),
        (Counts, true),
        (CountPrefix, true),
        (CountRemaining, true),
    ] {
        selector.with_rust(rust, || {
            for first in 0..MAX_VALUES {
                for second in 0..MAX_VALUES {
                    let mut bins = [0; MAX_VALUES];
                    let mut expected = bins;
                    prefix(&mut bins[first], 0);
                    assert_eq!(bins, expected);
                    for (index, length) in [(first, usize::MAX - 65), (second, 64)] {
                        prefix(&mut bins[index], length);
                        expected[index] += length;
                        assert_eq!(bins, expected);
                    }
                    hits()(&mut bins[first]);
                    expected[first] += 1;
                    assert_eq!(bins, expected);
                    assert_eq!(bins.iter().sum::<usize>(), usize::MAX);
                }
            }
        });
    }
}

fn run<const RUST: bool>(&(mut bins, index, length): &(Bins, usize, usize)) -> Bins {
    bins[index] = add::<RUST>(bins[index], length);
    bins
}

fn remaining<const RUST: bool>(&(mut bins, index): &(Bins, usize)) -> Bins {
    bins[index] = increment::<RUST>(bins[index]);
    bins
}

#[test]
#[ignore = "paired release-mode run addition and remaining candidate hit"]
fn bench_makoto_bins_kernels() {
    let mix = |i: usize| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61;
    let runs = [
        (7, 0),
        (13, 32),
        (0, 128),
        (usize::MAX - 64, 64),
        (0, 1),
        (64, 64),
        (1 << 32, 1 << 32),
        (12, 9),
    ];
    for (case, name) in ["empty", "partial", "full", "limit", "mixed"]
        .into_iter()
        .enumerate()
    {
        let inputs: Vec<_> = (0..256)
            .map(|i| {
                let j = mix(i);
                let (before, length) = runs[if name == "mixed" { mix(i * 3) } else { case }];
                let mut bins = [0; MAX_VALUES];
                bins[j] = before;
                (bins, j, length)
            })
            .collect();
        compare(
            &format!("bins_prefix_{name}"),
            &inputs,
            128,
            run::<false>,
            run::<true>,
        );
    }

    for (case, name) in ["first", "ordinary", "last", "limit", "mixed"]
        .into_iter()
        .enumerate()
    {
        let inputs: Vec<_> = (0..256)
            .map(|i| {
                let j = [0, 3, MAX_VALUES - 1, 2, mix(i)][case];
                let mut bins = [0; MAX_VALUES];
                bins[j] = [0, 47, 17, usize::MAX - 1, i][case];
                (bins, j)
            })
            .collect();
        compare(
            &format!("bins_remaining_{name}"),
            &inputs,
            128,
            remaining::<false>,
            remaining::<true>,
        );
    }
}
