//! Check the chosen interval, every membership result, and the resulting bins.
use super::super::{
    Lookup, PrefixId, SuffixId, lookup, shared_interval_offset, shared_interval_offset_with,
};
use super::{
    Budget, FieldIndex, IdSet, MAX_VALUES, Posting, QueryCancellation, QueryMemory, ROWS, ShortId,
    counts, partition, workspace,
};
use crate::paired_bench::{CountOffset, Counts, compare};
use equivalent::Comparable;
use std::sync::Arc;

const CANDIDATES: usize = 128;
type Batch<'a> = (&'a IdSet, &'a [(&'a Posting, usize)], &'a IdSet);
type Shape = (&'static str, Option<usize>, fn(usize) -> String);

fn probe<'a, K: Comparable<Arc<str>>>(
    ids: &'a IdSet,
    set: &IdSet,
    pack: impl Fn(&'a str) -> Option<K>,
) -> [bool; CANDIDATES] {
    let mut hits = [false; CANDIDATES];
    for (hit, id) in hits.iter_mut().zip(ids) {
        *hit = match pack(id) {
            Some(key) => set.contains(&key),
            None => set.contains(id.as_ref()),
        };
    }
    hits
}

// One offset decision per candidate batch, then one real tree walk per ID.
// Include key packing and the per-ID fallback but omit bin updates and swaps.
fn lookups<const RUST: bool>(&(ids, postings, set): &Batch<'_>) -> [bool; CANDIDATES] {
    Counts.with_rust(RUST, || {
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        match shared_interval_offset_with::<RUST>(lo, hi, postings) {
            Some(n) if lo.len() == n + 8 => probe(ids, set, |id| SuffixId::<RUST>::new(id, n + 8)),
            Some(n) => probe(ids, set, |id| PrefixId::<RUST>::new(id, n)),
            None => probe(ids, set, ShortId::<RUST>::new),
        }
    })
}

fn run(timed: bool) {
    let shapes: [Shape; 7] = [
        ("eight", Some(0), |i| format!("{i:08}")),
        ("suffix", Some(12), |i| format!("tenant/0001/{i:08}")),
        // The word after the prefix ties within each 64-row block.
        ("prefix", Some(8), |i| {
            format!("tenant01{:02}suffix{i:08}", i / 64)
        }),
        ("reject_candidate", None, |i| {
            let prefix = if i >= ROWS { "zzzzzzzz" } else { "tenant01" };
            format!("{prefix}{i:08}")
        }),
        ("reject_posting", None, |i| {
            let prefix = if i == ROWS - 1 {
                "zzzzzzzz"
            } else {
                "tenant01"
            };
            format!("{prefix}{i:08}")
        }),
        ("mixed", Some(8), |i| match i % 11 {
            1 => format!("tenant01{i:04}"),
            2 => format!("tenant01{i:08}z"),
            _ => format!("tenant01{i:08}"),
        }),
        ("utf8", Some(9), |i| {
            let ch = if i.is_multiple_of(3) { 'è' } else { 'é' };
            format!("tenant01{ch}{i:08}")
        }),
    ];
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
    for (name, offset, render) in shapes {
        // Equal bytes with independent owners leave all 128 IDs for Inspect.
        let key = |i| Arc::<str>::from(render(i));
        let keys: Vec<_> = (0..ROWS).map(key).collect();
        let field = partition(&keys);
        let ids: IdSet = (0..96).chain(ROWS..ROWS + 32).map(key).collect();
        assert_eq!(ids.len(), CANDIDATES);
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        if name == "utf8" {
            assert!(!lo.is_char_boundary(offset.unwrap()));
        }
        let postings: Vec<_> = field
            .entries
            .values()
            .enumerate()
            .map(|(i, p)| (p, i))
            .collect();
        let Posting::Many(set) = postings[0].0 else {
            unreachable!()
        };
        let batch = (&ids, postings.as_slice(), set);
        let mut expected_hits = [false; CANDIDATES];
        let mut bins = [0; MAX_VALUES];
        for &(posting, ordinal) in &postings {
            for (i, id) in ids.iter().enumerate() {
                let hit = posting.contains(id);
                bins[ordinal] += usize::from(hit);
                if ordinal == 0 {
                    expected_hits[i] = hit;
                }
            }
        }
        assert_eq!(&bins[..4], &[24; 4], "{name}");
        assert_eq!(lookups::<false>(&batch), expected_hits, "{name}");
        assert_eq!(lookups::<true>(&batch), expected_hits, "{name}");
        for (component, rust) in [(Counts, false), (Counts, true), (CountOffset, true)] {
            component.with_rust(rust, || {
                assert_eq!(
                    lookup(lo.len(), lo.len(), hi.len(), ids.len()),
                    Lookup::Inspect
                );
                assert_eq!(shared_interval_offset(lo, hi, &postings), offset, "{name}");
                let mut mem = memory();
                assert_eq!(
                    counts(&field, &ids, None, &cancel, &mut mem).unwrap(),
                    bins,
                    "{name}"
                );
                assert_eq!(mem.workspace().requested, cursor);
                let stop = QueryCancellation::after_checks(8);
                let error = counts(&field, &ids, None, &stop, &mut mem).unwrap_err();
                assert_eq!(error.message, "query work cancelled");
                assert_eq!(mem.live_bytes(), cursor);
            });
        }
        if timed {
            compare(
                &format!("offset_lookup_{name}"),
                &[batch],
                64,
                lookups::<false>,
                lookups::<true>,
            );
            for (component, prefix) in [(Counts, "offset"), (CountOffset, "offset_only")] {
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
fn offset_plans_preserve_membership_and_classification() {
    run(false);
}

#[test]
#[ignore = "paired release-mode prefix interval lookup and classification"]
fn bench_makoto_offset_plans() {
    run(true);
}
