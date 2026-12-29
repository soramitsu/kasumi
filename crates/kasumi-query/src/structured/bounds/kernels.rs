//! Check both generated interfaces against explicit partitions and the Rust reference.
use super::{RangeInclusive, makoto, rust};
use crate::paired_bench::compare;

// The signatures are checked by regenerate.py. Each mutable reference
// supplies one aligned, writable output word for the duration of the call.
unsafe extern "C" {
    safe fn makoto_6kasumi_6bounds_pairs(n: u64, high: &mut u64) -> u64;
    safe fn makoto_6kasumi_6bounds_whole(
        rows: u64,
        values: u64,
        maximum: u64,
        hi: u64,
        lo: u64,
        upper: &mut u64,
    ) -> u64;
}

fn c_pairs(n: usize) -> u128 {
    let mut high = 0;
    let low = makoto_6kasumi_6bounds_pairs(n as u64, &mut high);
    (u128::from(high) << 64) | u128::from(low)
}

fn c_whole(rows: usize, values: usize, max: usize, pairs: u128) -> RangeInclusive<usize> {
    let mut upper = 0;
    let lower = makoto_6kasumi_6bounds_whole(
        rows as u64,
        values as u64,
        max as u64,
        (pairs >> 64) as u64,
        pairs as u64,
        &mut upper,
    );
    lower as usize..=upper as usize
}

fn check(rows: usize, values: usize, max: usize, pairs: u128) -> RangeInclusive<usize> {
    let expected = rust::whole(rows, values, max, pairs);
    assert_eq!(makoto::whole(rows, values, max, pairs), expected);
    assert_eq!(c_whole(rows, values, max, pairs), expected);
    expected
}

#[test]
fn bounds_contain_every_posting_and_recognize_balanced_partitions() {
    // Enumerate all ordered positive partitions with up to 16 rows.
    for rows in 1usize..=16 {
        for cuts in 0..1 << (rows - 1) {
            let mut lengths = vec![1usize];
            let mut pairs = 0u128;
            for i in 0..rows - 1 {
                if cuts & (1 << i) == 0 {
                    let tail = lengths.last_mut().unwrap();
                    pairs += *tail as u128;
                    *tail += 1;
                } else {
                    lengths.push(1);
                }
            }
            let low = *lengths.iter().min().unwrap();
            let high = *lengths.iter().max().unwrap();
            for max in [high, high + 1, usize::MAX] {
                let bounds = check(rows, lengths.len(), max, pairs);
                assert!(bounds.contains(&low) && bounds.contains(&high));
                if high - low <= 1 {
                    assert_eq!(bounds, low..=high);
                } else {
                    assert_eq!(*bounds.end(), max);
                }
            }
        }
    }
}

#[test]
fn bounds_preserve_wide_counts_and_saturate_stale_peaks() {
    for n in (0..=4096).chain([1 << 32, 1 << 33, 1 << 63, usize::MAX - 1, usize::MAX]) {
        // Divide the even factor before multiplying.
        let other = n.saturating_sub(1);
        let expect = (n / 2) as u128 * other as u128 + ((n % 2) * (other / 2)) as u128;
        assert_eq!(rust::pairs(n), expect);
        assert_eq!(makoto::pairs(n), expect);
        assert_eq!(c_pairs(n), expect);
    }
    assert!(check(0, 0, 0, 0).is_empty());
    for rows in [0, 1, 3, 1 << 34, usize::MAX - 1, usize::MAX] {
        for values in [0, 1, 2, 3, 64, 1 << 32, usize::MAX] {
            for max in [0, 1, rows, usize::MAX] {
                for count in [0, 1, 1 << 64, u128::MAX] {
                    check(rows, values, max, count);
                }
            }
        }
    }
    // Perturb just the high word or just the low word. Neither may
    // erroneously certify a balanced partition.
    let n = usize::MAX / 3;
    let pairs = 3 * rust::pairs(n);
    assert_eq!(check(3 * n, 3, usize::MAX, pairs), n..=n);
    for bit in [0, 64, 127] {
        assert_eq!(
            check(3 * n, 3, usize::MAX, pairs ^ (1 << bit)),
            1..=usize::MAX
        );
    }
}

#[test]
#[ignore = "paired release-mode pair counts and whole-collection bounds"]
fn bench_makoto_bounds_kernels() {
    let sizes: Vec<_> = (0..4096usize)
        .map(|i| match i % 4 {
            0 => i,
            1 => i << 32,
            2 => usize::MAX - i,
            _ => i.wrapping_mul(0x9e37_79b9_7f4a_7c15),
        })
        .collect();
    compare(
        "bounds_pairs",
        &sizes,
        32,
        |&n| makoto::pairs(n),
        |&n| rust::pairs(n),
    );
    compare(
        "bounds_c_pairs",
        &sizes,
        32,
        |&n| c_pairs(n),
        |&n| rust::pairs(n),
    );
    for name in [
        "uniform", "stale", "balanced", "almost", "skew", "wide", "mixed",
    ] {
        let cases: Vec<_> = (0..4096usize)
            .map(|i| {
                let values = 4 + i % 125;
                let size = 2 + (i / 125) % 32;
                let extra = 1 + i % (values - 1);
                let rows = values * size;
                let pairs = values as u128 * rust::pairs(size);
                let shape = if name == "mixed" {
                    ["uniform", "stale", "balanced", "almost", "skew", "wide"]
                        [(i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) % 6]
                } else {
                    name
                };
                match shape {
                    "uniform" => (rows, values, size, pairs),
                    "stale" => (rows, values, size + 8, pairs),
                    "balanced" => (
                        rows + extra,
                        values,
                        size + 1,
                        pairs + (extra * size) as u128,
                    ),
                    "almost" => (rows, values, size + 1, pairs + 1),
                    "skew" => {
                        let peak = rows - values + 1;
                        (rows, values, peak, rust::pairs(peak))
                    }
                    "wide" => {
                        let n = usize::MAX / values;
                        (
                            values * n,
                            values,
                            usize::MAX,
                            values as u128 * rust::pairs(n),
                        )
                    }
                    _ => unreachable!(),
                }
            })
            .collect();
        let reference = |&(n, d, m, p): &_| rust::whole(n, d, m, p);
        compare(
            &format!("bounds_{name}"),
            &cases,
            32,
            |&(n, d, m, p)| makoto::whole(n, d, m, p),
            reference,
        );
        compare(
            &format!("bounds_c_{name}"),
            &cases,
            32,
            |&(n, d, m, p)| c_whole(n, d, m, p),
            reference,
        );
    }
}
