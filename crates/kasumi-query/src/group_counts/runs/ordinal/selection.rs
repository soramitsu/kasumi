//! Measure compaction and selection before constructing group keys. The
//! collector consumes just the returned prefix of its stack buffer.
use super::{CountRank, MAX_STRINGS, collect, winners};
use crate::paired_bench::{CountOrdinal, CountPartition, Counts, compare};

#[derive(Debug)]
struct Output {
    ordinals: [u8; MAX_STRINGS],
    len: usize,
}

impl Output {
    fn collected(counts: &[u64], rust: bool) -> Self {
        let mut ordinals = [0; MAX_STRINGS];
        let len = collect(counts, &mut ordinals, rust);
        Self { ordinals, len }
    }

    fn selected(counts: &[u64], rank: CountRank) -> Self {
        let mut ordinals = [0; MAX_STRINGS];
        let len = winners(counts, rank, &mut ordinals).len();
        Self { ordinals, len }
    }

    fn prefix(&self) -> &[u8] {
        &self.ordinals[..self.len]
    }
}

impl PartialEq for Output {
    fn eq(&self, other: &Self) -> bool {
        self.prefix() == other.prefix()
    }
}

fn nonempty(counts: &[u64]) -> Vec<u8> {
    (0..counts.len())
        .filter(|&i| counts[i] != 0)
        .map(|i| i as u8)
        .collect()
}

fn check_winners(counts: &[u64], rank: CountRank) {
    let mut expected = nonempty(counts);
    // Reproduce the original loop's partition and truncation, including
    // the unpartitioned visit order when all nonempty slots fit.
    let mut reference = expected.clone();
    if rank.limit < reference.len() {
        reference.select_nth_unstable_by_key(rank.limit, |&i| {
            let count = counts[usize::from(i)];
            (
                if rank.descending { !count } else { count },
                if rank.reverse_ties { !i } else { i },
            )
        });
        reference.truncate(rank.limit);
    }

    // Full sort with explicit directions, independent of the priority
    // encoding and the partial selection used by the collector.
    expected.sort_unstable_by(|&a, &b| {
        let order = counts[usize::from(a)].cmp(&counts[usize::from(b)]);
        let order = if rank.descending {
            order.reverse()
        } else {
            order
        };
        order.then_with(|| {
            if rank.reverse_ties {
                b.cmp(&a)
            } else {
                a.cmp(&b)
            }
        })
    });
    expected.truncate(rank.limit);
    expected.sort_unstable();

    // In addition to winning the same set of keys, each switch must keep
    // the Rust visit order, including when the cutoff skips partitioning.
    for component in [Counts, CountOrdinal, CountPartition] {
        for rust in [false, true] {
            component.with_rust(rust, || {
                let mut out = [u8::MAX; MAX_STRINGS];
                let selected = winners(counts, rank, &mut out);
                assert_eq!(selected, reference);
                let mut actual = selected.to_vec();
                actual.sort_unstable();
                assert_eq!(actual, expected);
            });
        }
    }
}

#[test]
fn every_dictionary_width_excludes_empty_and_special_slots() {
    for len in 0..=MAX_STRINGS {
        for shape in ["empty", "sparse", "full", "ties", "sampled", "mixed"] {
            // Only the first len entries are dictionary strings. Poison
            // the remaining slots, including the missing and null bins.
            let mut bins = [u64::MAX; MAX_STRINGS + 2];
            bins[..len].copy_from_slice(&distribution(shape, len)[..len]);
            let counts = &bins[..len];
            let expected = nonempty(counts);
            for rust in [false, true] {
                let mut out = [u8::MAX; MAX_STRINGS];
                let used = collect(counts, &mut out, rust);
                assert_eq!(&out[..used], expected);
            }
            let used = expected.len();
            for limit in [
                0,
                used / 2,
                used.saturating_sub(1),
                used,
                used + 1,
                usize::MAX,
            ] {
                for descending in [false, true] {
                    for reverse_ties in [false, true] {
                        check_winners(
                            counts,
                            CountRank {
                                limit,
                                descending,
                                reverse_ties,
                            },
                        );
                    }
                }
            }
        }
    }
}

fn distribution(shape: &str, row: usize) -> [u64; MAX_STRINGS] {
    let mut state = row as u64 + 1;
    std::array::from_fn(|i| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let value = 1 + ((state >> 32) % 17);
        match shape {
            "absent" | "empty" => 0,
            "sparse" if i == 63 => u64::MAX,
            "sparse" if !matches!(i, 0 | 15 | 32) => 0,
            // The mixed collector has already drained eight sample keys.
            "sampled" if i % 8 == row % 8 => 0,
            "alternating" if i % 2 == row % 2 => 0,
            "mixed" if state >> 63 == 0 => 0,
            "ties" => u64::MAX,
            "sparse" | "sampled" | "alternating" | "full" | "mixed" => value,
            _ => unreachable!(),
        }
    })
}

fn inputs(shape: &str) -> Vec<[u64; MAX_STRINGS]> {
    (0..256).map(|row| distribution(shape, row)).collect()
}

#[test]
#[ignore = "paired release-mode positive string ordinal collection"]
fn bench_makoto_ordinal_collect() {
    for shape in [
        "absent",
        "empty",
        "sparse",
        "sampled",
        "alternating",
        "ties",
        "full",
        "mixed",
    ] {
        let rows = inputs(shape);
        let width = if shape == "absent" { 0 } else { MAX_STRINGS };
        let cases: Vec<_> = rows.iter().map(|row| &row[..width]).collect();
        for &counts in &cases {
            assert_eq!(Output::collected(counts, false).prefix(), nonempty(counts));
        }
        compare(
            &format!("ordinal_collect_{shape}"),
            &cases,
            16,
            |&counts| Output::collected(counts, false),
            |&counts| Output::collected(counts, true),
        );
    }
}

#[test]
#[ignore = "paired release-mode deferred string winner selection"]
fn bench_makoto_ordinal_winners() {
    for (label, shape, limit, descending, reverse_ties) in [
        ("empty", "empty", 4, true, false),
        ("sparse", "sparse", 2, false, true),
        ("sampled", "sampled", 5, true, false),
        ("ties", "ties", 8, true, false),
        ("reverse", "ties", 8, true, true),
        ("below", "alternating", 31, true, false),
        ("equal", "alternating", 32, true, false),
        ("above", "alternating", 33, true, false),
    ] {
        let rank = CountRank {
            limit,
            descending,
            reverse_ties,
        };
        let rows = inputs(shape);
        for counts in &rows {
            check_winners(counts, rank);
        }
        for (scope, component) in [
            ("only_winners", CountOrdinal),
            ("partition_winners", CountPartition),
            ("winners", Counts),
        ] {
            component.compare(&format!("ordinal_{scope}_{label}"), &rows, 4, |counts| {
                Output::selected(counts, rank)
            });
        }
    }
}
