//! Probe real posting trees with only the tiny ID decisions switched.
use super::super::{FixedTiny, TinyId, lookup};
use super::{
    Budget, FieldIndex, IdSet, MAX_VALUES, Posting, QueryCancellation, QueryMemory, ROWS, counts,
    partition, workspace,
};
use crate::{
    group_counts::intake_queries::tiny::{CASES, MATCHED, Shape},
    paired_bench::{CountTiny, Counts, compare},
};
use equivalent::Comparable;
use std::sync::Arc;

type Batch<'a> = (&'a IdSet, &'a IdSet, usize);

fn lookups<const RUST: bool>(&(ids, set, width): &Batch<'_>) -> [bool; MATCHED] {
    fn probe<'a, K: Comparable<Arc<str>>>(
        ids: &'a IdSet,
        set: &IdSet,
        pack: impl Fn(&'a str) -> Option<K>,
    ) -> [bool; MATCHED] {
        let mut hits = [false; MATCHED];
        for (hit, id) in hits.iter_mut().zip(ids) {
            *hit = match pack(id) {
                Some(key) => set.contains(&key),
                None => set.contains(id.as_ref()),
            };
        }
        hits
    }
    match width {
        4 => probe(ids, set, FixedTiny::<4, false, RUST>::new),
        5 => probe(ids, set, FixedTiny::<5, false, RUST>::new),
        6 => probe(ids, set, FixedTiny::<6, false, RUST>::new),
        7 => probe(ids, set, FixedTiny::<7, false, RUST>::new),
        _ => probe(ids, set, TinyId::<false, RUST>::new),
    }
}

#[test]
fn raw_tiny_keys_preserve_prefixes_and_embedded_zeros() {
    let ids: IdSet = [
        "",
        "\0",
        "\0\0",
        "a",
        "a\0",
        "a\0b",
        "a\0bc",
        "a\0bcd",
        "a\0bcde",
        "a\0bcdef",
        "a\0bcdefg",
    ]
    .into_iter()
    .map(Arc::<str>::from)
    .collect();
    for parity in 0..2 {
        let set: IdSet = ids.iter().skip(parity).step_by(2).cloned().collect();
        let mut expected = [false; MATCHED];
        for (hit, id) in expected.iter_mut().zip(&ids) {
            *hit = set.contains(id.as_ref());
        }
        for width in 3..=7 {
            let batch = (&ids, &set, width);
            assert_eq!(lookups::<false>(&batch), expected);
            assert_eq!(lookups::<true>(&batch), expected);
        }
    }
}

fn run(timed: bool) {
    let cursor = workspace::imbl_iterator_bytes().unwrap();
    let memory = || {
        QueryMemory::new(
            Budget {
                limit: cursor,
                requested: 0,
            },
            cursor,
        )
        .unwrap()
    };
    let cancel = QueryCancellation::default();
    for (name, shape) in CASES {
        let key = |i| Arc::<str>::from(shape.id(i));
        let keys: Vec<_> = (0..ROWS).map(key).collect();
        let field = partition(&keys);
        // Independent owners prevent cursor consumption. The first 96
        // IDs span all four postings. The last 32 are absent from every set.
        let ids: IdSet = (0..96).chain(ROWS..ROWS + 32).map(key).collect();
        assert_eq!(ids.len(), MATCHED);
        let Posting::Many(set) = field.entries.values().next().unwrap() else {
            unreachable!()
        };
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        if matches!(shape, Shape::Mixed) {
            for width in [6, 7, 8] {
                assert!(ids.iter().any(|id| id.len() == width));
                assert!(set.iter().any(|id| id.len() == width));
            }
        }
        let batch = (&ids, set, lo.len());
        let expected: [bool; MATCHED] = std::array::from_fn(|i| i < 96 && i % 4 == 0);
        assert_eq!(lookups::<false>(&batch), expected, "{name}");
        assert_eq!(lookups::<true>(&batch), expected, "{name}");
        let mut bins = [0; MAX_VALUES];
        bins[..4].fill(24);
        for (component, rust) in [(Counts, false), (Counts, true), (CountTiny, true)] {
            component.with_rust(rust, || {
                assert_eq!(
                    lookup(lo.len(), lo.len(), hi.len(), ids.len()),
                    shape.route()
                );
                let mut mem = memory();
                assert_eq!(
                    counts(&field, &ids, None, &cancel, &mut mem).unwrap(),
                    bins,
                    "{name}"
                );
                assert_eq!(mem.workspace().requested, cursor);
                let stop = QueryCancellation::after_checks(8);
                let err = counts(&field, &ids, None, &stop, &mut mem).unwrap_err();
                assert_eq!(err.message, "query work cancelled");
                assert_eq!(mem.live_bytes(), cursor);
            });
        }
        if timed {
            compare(
                &format!("tiny_lookup_{name}"),
                &[batch],
                64,
                lookups::<false>,
                lookups::<true>,
            );
            for (component, prefix) in [(Counts, "tiny"), (CountTiny, "tiny_only")] {
                let measure = |&(tree, keys): &(&FieldIndex, &IdSet), rust| {
                    component.with_rust(rust, || {
                        counts(tree, keys, None, &cancel, &mut memory()).unwrap()
                    })
                };
                compare(
                    &format!("{prefix}_plan_{name}"),
                    &[(&field, &ids)],
                    16,
                    |case| measure(case, false),
                    |case| measure(case, true),
                );
            }
        }
    }
}

#[test]
fn tiny_preserves_member_bits_and_all_bins() {
    run(false);
}

#[test]
#[ignore = "paired release-mode tiny ID decisions in tree lookups and classification"]
fn bench_makoto_tiny_plans() {
    run(true);
}
