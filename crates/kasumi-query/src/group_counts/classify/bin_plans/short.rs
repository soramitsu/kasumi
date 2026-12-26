//! Measure the short-key width check inside posting probes and real bin counts.
use super::super::contains_with;
use super::{
    Budget, FieldIndex, IdSet, MAX_VALUES, Posting, QueryCancellation, QueryMemory, ROWS, counts,
    partition, workspace,
};
use crate::{
    group_counts::intake_queries::short::{CASES, MAX_IDS, Shape},
    paired_bench::{CountShort, Counts, compare},
};
use std::sync::Arc;

fn lookups<const RUST: bool>(&(ids, posting): &(&IdSet, &Posting)) -> [bool; MAX_IDS] {
    let mut hits = [false; MAX_IDS];
    for (hit, id) in hits.iter_mut().zip(ids) {
        // Keep both short-key admission and word order on the Makoto path.
        *hit = contains_with::<false, RUST>(posting, id);
    }
    hits
}

#[test]
fn short_probes_distinguish_prefixes_and_zero_bytes() {
    // The first eight bytes of the last pair end inside a UTF-8 character.
    let keys = [
        "",
        "1234567",
        "12345678",
        "12345678\0",
        "12345678\0\0",
        "12345678abcdefgh",
        "12345678abcdefgh\0",
        "1234567è",
        "1234567é",
    ];
    let ids: IdSet = keys.into_iter().map(Arc::<str>::from).collect();
    for parity in 0..2 {
        let set = ids.iter().skip(parity).step_by(2).cloned().collect();
        for posting in [
            Posting::Many(set),
            Posting::One(Arc::from(keys[parity + 2])),
        ] {
            for id in keys {
                let expected = posting.contains(id);
                assert_eq!(contains_with::<false, false>(&posting, id), expected);
                assert_eq!(contains_with::<false, true>(&posting, id), expected);
                assert_eq!(contains_with::<true, true>(&posting, id), expected);
            }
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
        let posting = field.entries.values().next().unwrap();
        let Posting::Many(set) = posting else {
            unreachable!()
        };
        // Independent owners leave every candidate for the lookup tail.
        // Three quarters hit the four interleaved postings in equal numbers.
        let misses = shape.selected() / 4;
        let hits = 3 * misses;
        let ids: IdSet = (0..hits).chain(ROWS..ROWS + misses).map(key).collect();
        assert_eq!(ids.len(), shape.selected());
        assert!(!Arc::ptr_eq(ids.get_min().unwrap(), set.get_min().unwrap()));
        if matches!(shape, Shape::Mixed) {
            for width in [7, 9, 12, 17] {
                assert!(ids.iter().any(|id| id.len() == width));
                assert!(set.iter().any(|id| id.len() == width));
            }
        }
        let batch = (&ids, posting);
        let expected = std::array::from_fn(|i| i < hits && i % 4 == 0);
        assert_eq!(lookups::<false>(&batch), expected, "{name}");
        assert_eq!(lookups::<true>(&batch), expected, "{name}");
        let mut bins = [0; MAX_VALUES];
        bins[..4].fill(hits / 4);
        for (component, rust) in [(Counts, false), (Counts, true), (CountShort, true)] {
            component.with_rust(rust, || {
                shape.check_route(&ids, 0);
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
                &format!("short_lookup_{name}"),
                &[batch],
                64,
                lookups::<false>,
                lookups::<true>,
            );
            for (component, prefix) in [(Counts, "short"), (CountShort, "short_only")] {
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
fn short_preserves_member_bits_and_all_bins() {
    run(false);
}

#[test]
#[ignore = "paired release-mode short-key decisions in posting probes and classification"]
fn bench_makoto_short_plans() {
    run(true);
}
