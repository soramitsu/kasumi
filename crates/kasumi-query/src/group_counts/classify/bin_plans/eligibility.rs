//! Hold the interval fixed while switching only the per-key checks.
use super::super::{Lookup, PrefixId, SuffixId, lookup, shared_interval_offset};
use super::{
    Budget, FieldIndex, IdSet, MAX_VALUES, Posting, QueryCancellation, QueryMemory, ROWS, counts,
    partition, workspace,
};
use crate::{
    group_counts::intake_queries::eligibility::{CASES, MATCHED, Shape},
    paired_bench::{CountEligibility, Counts, compare},
};
use equivalent::Comparable;
use std::sync::Arc;

type Batch<'a> = (&'a IdSet, &'a IdSet, usize, bool);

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

fn lookups<const RUST: bool>(&(ids, set, offset, suffix): &Batch<'_>) -> [bool; MATCHED] {
    // Keep the Makoto word comparison on both sides of this measurement.
    if suffix {
        probe(ids, set, |id| SuffixId::<false, RUST>::new(id, offset + 8))
    } else {
        probe(ids, set, |id| PrefixId::<false, RUST>::new(id, offset))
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
        let postings: Vec<_> = field
            .entries
            .values()
            .enumerate()
            .map(|(i, p)| (p, i))
            .collect();
        let Posting::Many(set) = postings[0].0 else {
            unreachable!()
        };
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        let offset = shared_interval_offset(lo, hi, &postings).unwrap();
        assert_eq!(offset, 8);
        let width = offset + 8;
        let suffix = lo.len() == width;
        assert_eq!(suffix, shape.suffix(false));
        match shape {
            Shape::Short => {
                assert!(lo.len() > width && hi.len() > width);
                assert!(ids.iter().any(|id| id.len() == width - 1));
                assert!(set.iter().any(|id| id.len() == width - 1));
            }
            Shape::Ties => {
                assert_eq!(
                    keys[0].as_bytes()[offset..width],
                    keys[1].as_bytes()[offset..width]
                );
                assert_ne!(keys[0], keys[1]);
            }
            Shape::Mixed => {
                assert!(ids.iter().any(|id| id.len() < width));
                assert!(ids.iter().any(|id| id.len() > width));
            }
            Shape::Switch => assert!(ids.iter().skip(1).all(|id| id.len() > width)),
            Shape::Suffix | Shape::Prefix => {}
        }
        let batch = (&ids, set, offset, suffix);
        let mut expected = [false; MATCHED];
        for (hit, id) in expected.iter_mut().zip(&ids) {
            *hit = set.contains(id.as_ref());
        }
        assert_eq!(expected.iter().filter(|&&hit| hit).count(), 24);
        assert_eq!(lookups::<false>(&batch), expected, "{name}");
        assert_eq!(lookups::<true>(&batch), expected, "{name}");
        let mut bins = [0; MAX_VALUES];
        bins[..4].fill(24);
        for (component, rust) in [(Counts, false), (Counts, true), (CountEligibility, true)] {
            component.with_rust(rust, || {
                assert_eq!(
                    lookup(lo.len(), lo.len(), hi.len(), ids.len()),
                    Lookup::Inspect
                );
                assert_eq!(shared_interval_offset(lo, hi, &postings), Some(offset));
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
                &format!("eligibility_lookup_{name}"),
                &[batch],
                64,
                lookups::<false>,
                lookups::<true>,
            );
            for (component, prefix) in [
                (Counts, "eligibility"),
                (CountEligibility, "eligibility_only"),
            ] {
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
fn eligibility_preserves_member_bits_and_all_bins() {
    run(false);
}

#[test]
#[ignore = "paired release-mode word eligibility in tree lookups and classification"]
fn bench_makoto_eligibility_plans() {
    run(true);
}
