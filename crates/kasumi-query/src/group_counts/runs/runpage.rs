//! Start with the borrowed posting iterator the executor already has. Keep
//! the index build and range walk out of the page construction timings.
use super::{
    Arc, FieldIndex, GroupPostings, IdSet, OrderedRunIds, Posting, QueryCancellation, Scalar,
    ScalarType, allocation,
};
use crate::{
    paired_bench::{CountPageSort, CountPrepaid, Counts},
    source_test_utils::query_memory,
    structured::{Node, Structured, Test, posting_pairs},
};
use kasumi_types::{ErrorCode, Result};
use std::ops::Bound;

fn cases(mut run: impl FnMut(&str, GroupPostings<'_>, usize)) {
    run("empty", GroupPostings::Single(None), 0);
    let id = |i: usize| Arc::<str>::from(format!("d{i:08}"));
    let single = Posting::from_set(&(0..64).map(id).collect());
    run("single", GroupPostings::Single(Some(&single)), 64);

    for (name, len, parts) in [
        ("below", 1023, 8),
        ("equal", 1024, 8),
        ("above", 1025, 8),
        ("refill", 2048, 129),
    ] {
        // Half the collection is missing the field. The other half is
        // striped across postings, including one past the 128-slot page.
        let present: IdSet = (0..len).map(id).collect();
        let missing: IdSet = (len..2 * len).map(id).collect();
        let mut ids = present.clone();
        let mut sets = vec![IdSet::new(); parts];
        for (i, key) in present.iter().enumerate() {
            sets[i % parts].insert(key.clone());
        }
        for key in &missing {
            ids.insert(key.clone());
        }
        let mut field = FieldIndex {
            kind: ScalarType::String,
            share_strings: false,
            max_posting_len: missing.len(),
            equal_pairs: sets.iter().map(|s| posting_pairs(s.len())).sum::<u128>()
                + posting_pairs(missing.len()),
            entries: sets
                .iter()
                .enumerate()
                .map(|(i, set)| {
                    (
                        Scalar::String(format!("{i:03}").into()),
                        Posting::from_set(set),
                    )
                })
                .collect(),
            present,
        };
        field
            .entries
            .insert(Scalar::Missing, Posting::from_set(&missing));
        let index = Structured {
            fields: [("/bucket".into(), field)].into(),
            ids,
            joint: None,
            unique: Default::default(),
        };
        let filter = Node::Leaf {
            path: "/bucket",
            test: Test::Range {
                lower: Bound::Unbounded,
                upper: Bound::Unbounded,
            },
        };
        let page = index
            .group_postings(
                &filter,
                len,
                &QueryCancellation::default(),
                &mut query_memory(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(page.clone().count(), parts);
        run(name, page, len);
    }
}

fn build<'a>(
    page: GroupPostings<'a>,
    matched: usize,
    prepaid: u64,
    token: &QueryCancellation,
) -> Result<Option<Vec<&'a Arc<str>>>> {
    Ok(
        OrderedRunIds::from_page(page, matched, prepaid, token)?.map(|ids| match ids {
            OrderedRunIds::Page(ids) => ids,
            OrderedRunIds::Set(_) => panic!("unexpected candidate union"),
        }),
    )
}

#[test]
fn exact_allowance_borrows_sorted_ids_and_preserves_sort_cancellation() {
    cases(|name, page, len| {
        let required = allocation::vec_bytes::<&Arc<str>>(len).unwrap();
        let mut expected: Vec<_> = page.clone().flatten().collect();
        assert_eq!(expected.len(), len);
        expected.sort();
        for (i, &id) in expected.iter().enumerate() {
            assert_eq!(id.as_ref(), format!("d{i:08}"));
        }
        for component in [Counts, CountPrepaid, CountPageSort] {
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let run = |token: &QueryCancellation| build(page.clone(), len, required, token);
                    let actual = run(&QueryCancellation::default()).unwrap().unwrap();
                    assert_eq!(actual.len(), len, "{name}");
                    for (&found, &owner) in actual.iter().zip(&expected) {
                        assert!(std::ptr::eq(found, owner), "{name}");
                    }

                    // Both sorts must observe cancellation after the last
                    // gather. Only the small sort can finish on one check.
                    for checks in [0, len / 2, len, len + 1] {
                        let token = QueryCancellation::after_checks(checks);
                        let result = run(&token);
                        if checks == len + 1 && len <= 1024 {
                            assert_eq!(result.unwrap().unwrap(), expected, "{name}");
                            assert!(!token.is_cancelled());
                            assert!(token.check().is_err(), "unused cancellation check");
                        } else {
                            let err = result.unwrap_err();
                            assert_eq!(err.code, ErrorCode::ResourceExhausted);
                            assert_eq!(err.message, "query work cancelled", "{name}");
                        }
                    }
                });
            }
        }
    });
}

#[test]
fn declines_and_allocation_overflow_precede_gather_and_cancellation() {
    let posting = Posting::One("first".into());
    let required = allocation::vec_bytes::<&Arc<str>>(1).unwrap();
    for component in [Counts, CountPrepaid] {
        for rust in [false, true] {
            component.with_rust(rust, || {
                let token = QueryCancellation::after_checks(0);
                let run = |len, prepaid| {
                    build(GroupPostings::Single(Some(&posting)), len, prepaid, &token)
                };
                for prepaid in [0, required - 1] {
                    assert!(run(1, prepaid).unwrap().is_none());
                }
                for prepaid in [0, u64::MAX] {
                    let err = run(usize::MAX, prepaid).unwrap_err();
                    assert_eq!(err.code, ErrorCode::ResourceExhausted);
                    assert_eq!(err.message, "query allocation size overflow");
                }
                assert!(!token.is_cancelled());
            });
        }
    }
}

fn measure(name: &str, page: GroupPostings<'_>, len: usize, prepaid: u64) {
    let token = QueryCancellation::default();
    let admitted = prepaid >= allocation::vec_bytes::<&Arc<str>>(len).unwrap();
    let result = build(page.clone(), len, prepaid, &token).unwrap();
    assert_eq!(result.as_ref().map(Vec::len), admitted.then_some(len));
    let repeats = match (admitted, len) {
        (false, _) | (_, 0) => 4096,
        (_, 64) => 256,
        (_, 1025..) => 2,
        _ => 8,
    };
    let cases = [(page, len, prepaid)];
    for (scope, component) in [
        ("prepaid_build", CountPrepaid),
        ("sort_build", CountPageSort),
        ("build", Counts),
    ] {
        if !admitted && component == CountPageSort {
            continue;
        }
        component.compare(
            &format!("runpage_{scope}_{name}"),
            &cases,
            repeats,
            |(p, n, bytes)| build(p.clone(), *n, *bytes, &token).unwrap(),
        );
    }
}

#[test]
#[ignore = "paired release-mode ordered candidate page construction"]
fn bench_makoto_runpage_build() {
    cases(|name, page, len| {
        let required = allocation::vec_bytes::<&Arc<str>>(len).unwrap();
        if name == "single" {
            measure("zero", page.clone(), len, 0);
            measure("short", page.clone(), len, required - 1);
        }
        measure(name, page, len, required);
    });
}
