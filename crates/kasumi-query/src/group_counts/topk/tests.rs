//! Compare `collect_groups` with the reference on count vectors of whole
//! partitions, at every cancellation check and every refused reservation.
use super::super::{
    Accumulator, Aggregation, FieldIndex, GroupAdmission, GroupOrder, IdSet, Limits, ScalarType,
};
use super::*;
use crate::structured::posting_pairs;
use crate::topk::tests::{Random, SHAPES, agree, counts};
use crate::{
    QueryIndexes, ReadFailure,
    source_test_utils::{FixtureQueries, ResidentSource, pending},
};
use kasumi_types::{
    CollectionDefinition, CollectionRetentionClass, CollectionState, CollectionWriteMode, Document,
    QueryRequest,
};
use serde_json::json;
use std::collections::BTreeMap;

pub(super) fn field(counts: &[usize], stale: usize) -> FieldIndex {
    let entries = counts.iter().enumerate().map(|(i, &count)| {
        let ids: IdSet = (0..count).map(|id| format!("{i:03}-{id:03}")).collect();
        let key = Scalar::String(format!("{i:03}").into());
        (key, Posting::from_set(&ids))
    });
    FieldIndex {
        kind: ScalarType::String,
        share_strings: false,
        max_posting_len: counts.iter().max().unwrap() + stale,
        equal_pairs: counts.iter().map(|&count| posting_pairs(count)).sum(),
        entries: entries.collect(),
        present: IdSet::new(),
    }
}

pub(super) fn order(sort: &[&str], limit: usize) -> GroupOrder {
    let request: QueryRequest = serde_json::from_value(json!({
        "collection": "docs", "group_by": ["/a"], "aggregate": {"n": {"count": "*"}},
        "sort": sort, "limit": limit,
    }))
    .unwrap();
    GroupOrder::new(&request).unwrap()
}

const SORTS: [&[&str]; 4] = [
    &["-/values/n"],
    &["/values/n"],
    &["-/values/n", "-/group/a"],
    &["/values/n", "-/group/a"],
];

/// Collect the groups of `matched` documents over a field, and compare every
/// cancellation and refusal. Returns the checks and whether it was ported.
fn compare(
    field: &FieldIndex,
    matched: usize,
    order: &GroupOrder,
    limits: &Limits,
) -> (usize, bool) {
    let ids: IdSet = (0..matched).map(|id| format!("{id:06}")).collect();
    let count = Aggregation::count();
    let plan = PostingCounts {
        field,
        whole: true,
        filtered: Filtered::Ordered,
        forced: None,
    };
    let lengths: Vec<_> = field.entries.values().map(Posting::len).collect();
    let label = (&lengths, matched, &order.limit, &order.keys.len());
    let checks = agree(&label, |token, memory| {
        let mut admission = GroupAdmission {
            keep: None,
            // Charge the keys in insertion order, which the heap decides.
            check_returned: true,
            returned: 0,
        };
        plan.collect_groups(
            &mut admission,
            order,
            &[&count],
            &ids,
            limits,
            token,
            memory,
        )
        .map(|groups| {
            let row = |(key, values): (Vec<_>, Vec<_>)| {
                let key: Vec<crate::groups::Directed> = key;
                let [Accumulator::Count(count)] = values[..] else {
                    panic!("one count")
                };
                (key[0].value.clone(), count)
            };
            (
                groups.into_iter().map(row).collect::<Vec<_>>(),
                admission.returned,
            )
        })
    });
    (checks, plan.packable(order, matched, limits).is_some())
}

#[test]
fn whole_pages_agree_at_every_check() {
    let mut random = Random(56);
    let (mut cases, mut ported, mut checks) = (0, 0, 0);
    for n in [2, 3, 5, 9, 33, 34, 70, 170] {
        for shape in 0..SHAPES {
            let counts = counts(shape, n, &mut random);
            let field = field(&counts, random.below(3));
            let matched = counts.iter().sum();
            for sort in SORTS {
                for limit in [1, 2, 3, 1 + random.below(n), n - 1, n] {
                    let limit = limit.max(1);
                    let order = order(sort, limit);
                    let (made, used) = compare(&field, matched, &order, &Limits::default());
                    cases += 1;
                    checks += made;
                    ported += usize::from(used);
                }
            }
        }
    }
    println!("{cases} pages, {ported} ported, {checks} checks");
    assert!(ported > cases / 2);
}

#[test]
fn pages_beyond_the_stack_grow_like_the_reference() {
    let mut random = Random(5604);
    for shape in [1, 2, 3, 4] {
        let counts = counts(shape, 300, &mut random);
        let field = field(&counts, 0);
        let matched = counts.iter().sum();
        for sort in SORTS {
            for limit in [32, 33, 64, 65, 200] {
                let order = order(sort, limit);
                assert!(compare(&field, matched, &order, &Limits::default()).1);
            }
        }
    }
}

#[test]
fn result_bytes_run_out_at_the_same_group() {
    let mut random = Random(5605);
    for shape in 0..SHAPES {
        let counts = counts(shape, 40, &mut random);
        let mut field = field(&counts, 0);
        // Keys of different lengths, so that the order of insertion decides
        // which group no longer fits.
        let entries = std::mem::take(&mut field.entries);
        field.entries = entries
            .into_iter()
            .enumerate()
            .map(|(i, (_, posting))| {
                let key = format!("{i:03}{}", "+".repeat(random.below(9)));
                (Scalar::String(key.into()), posting)
            })
            .collect();
        let matched = counts.iter().sum();
        for sort in SORTS {
            for (bytes, groups) in (0..75)
                .step_by(5)
                .map(|bytes| (bytes, 40))
                .chain([(99, 39)])
            {
                let limits = Limits {
                    max_result_bytes: bytes,
                    max_query_groups: groups,
                    ..Limits::default()
                };
                compare(&field, matched, &order(sort, 7), &limits);
            }
        }
    }
}

#[test]
fn counts_above_the_matches_left_are_corruption() {
    let mut random = Random(5606);
    let mut refused = 0;
    for n in [3, 9, 40, 140] {
        for shape in 0..SHAPES {
            let counts = counts(shape, n, &mut random);
            let field = field(&counts, 0);
            let sum: usize = counts.iter().sum();
            for sort in SORTS {
                for limit in [1, 2, n - 1] {
                    // Too few matches for the postings, or too many.
                    for matched in [n, n + random.below(sum), sum - 1, sum + 5] {
                        let order = order(sort, limit);
                        refused += usize::from(
                            compare(&field, matched.max(n), &order, &Limits::default()).1,
                        );
                    }
                }
            }
        }
    }
    assert!(refused > 0);
}

#[test]
fn an_ascending_page_subtracts_what_cannot_enter_it() {
    // The search for two groups of one stops after 37 of 2,048 values. The
    // page is full by then, and the 35th count exceeds the matches left.
    let mut counts = vec![1; 2_048];
    counts[..35].fill(2);
    counts[34] = 3_000;
    let field = field(&counts, 0);
    let sum = counts.iter().sum();
    for (matched, corrupt) in [(sum, false), (2_100, true)] {
        let order = order(&["/values/n"], 2);
        assert!(compare(&field, matched, &order, &Limits::default()).1);
        let left = matched - 2 * 34;
        assert_eq!(counts[34] > left, corrupt);
    }
}

#[test]
fn empty_postings_count_as_checks_only() {
    let mut random = Random(5607);
    for n in [4, 35, 100] {
        for shape in 0..SHAPES {
            let mut counts = counts(shape, n, &mut random);
            for _ in 0..n / 3 {
                counts[random.below(n)] = 0;
            }
            let field = field(&counts, 0);
            let sum: usize = counts.iter().sum();
            for sort in SORTS {
                for limit in [1, 2, 5, n - 1] {
                    let limit = limit.min(n);
                    compare(&field, sum.max(n), &order(sort, limit), &Limits::default());
                }
            }
        }
    }
}

pub(super) type Collections = (BTreeMap<String, CollectionState>, QueryIndexes);

/// A collection whose field `/a` has the given counts, spread over the IDs.
pub(super) fn collection(counts: &[usize]) -> Collections {
    let definition = CollectionDefinition {
        name: "docs".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type": "object"}),
        strict_read_audit: false,
        indexes: serde_json::from_value(json!([
            {"name": "a", "fields": [{"path": "/a", "kind": "string"}]},
            {"name": "b", "fields": [{"path": "/b", "kind": "number"}]},
        ]))
        .unwrap(),
    };
    let most = counts.iter().copied().max().unwrap_or(0);
    let documents = (0..most)
        .flat_map(|round| (0..counts.len()).filter(move |&key| round < counts[key]))
        .enumerate()
        .map(|(i, key)| {
            let id = format!("{i:05}");
            let body = json!({"a": format!("key-{key:04}"), "b": i % 10});
            let version = 1;
            (id.clone(), pending(Document { id, version, body }))
        })
        .collect();
    let state = CollectionState {
        definition: definition.into(),
        documents,
        data_epoch: 1,
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    };
    let collections = BTreeMap::from([("docs".into(), state)]);
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    (collections, indexes)
}

#[test]
fn complete_queries_agree_at_every_check() {
    let mut random = Random(5608);
    let (mut queries, mut checks) = (0, 0);
    for shape in 0..SHAPES {
        let counts = counts(shape, 45, &mut random);
        let (collections, indexes) = collection(&counts);
        let source = ResidentSource {
            collection: &collections["docs"],
            indexes: &indexes,
        };
        for sort in SORTS {
            for (filter, limit) in [
                (json!({}), Some(1)),
                (json!({}), Some(10)),
                (json!({}), None),
                (json!({"/b": 3}), Some(4)),
                (json!({"/b": {"in": [1, 2, 8]}}), Some(4)),
            ] {
                let mut request = json!({
                    "collection": "docs", "filter": filter, "group_by": ["/a"],
                    "aggregate": {"n": {"count": "*"}}, "sort": sort,
                });
                if let Some(limit) = limit {
                    request["limit"] = json!(limit);
                }
                let request: QueryRequest = serde_json::from_value(request).unwrap();
                let label = (&counts, &request);
                checks += agree(&label, |token, memory| {
                    indexes
                        .execute_with_cancellation(
                            &source,
                            &request,
                            &Limits::default(),
                            token,
                            memory,
                        )
                        .map_err(ReadFailure::into_query_error)
                        .map(|response| serde_json::to_string(&response).unwrap())
                });
                queries += 1;
            }
        }
    }
    println!("{queries} queries with {checks} checks");
}

/// The limits of a packed word: counts below 2^28, 2^20 places and 2^16 slots.
#[test]
fn pages_whose_words_could_overflow_stay_with_the_reference() {
    let one = Posting::from_set(&["id".to_string()].into_iter().collect());
    let entries =
        |n: usize| (0..n).map(|i| (Scalar::String(format!("{i:07}").into()), one.clone()));
    let mut large = field(&[1], 0);
    large.entries = entries(1 << 20).collect();
    let descending = |limit| order(&["-/values/n"], limit);
    let limits = Limits {
        max_query_groups: usize::MAX,
        ..Limits::default()
    };
    let ported = |field: &FieldIndex, limit, matched| {
        let plan = PostingCounts {
            field,
            whole: true,
            filtered: Filtered::Ordered,
            forced: None,
        };
        plan.packable(&descending(limit), matched, &limits)
            .is_some()
    };
    const MOST: usize = (1 << 28) - 1;
    assert!(ported(&large, 1 << 16, MOST));
    assert!(!ported(&large, (1 << 16) + 1, MOST));
    assert!(!ported(&large, 1 << 16, MOST + 1));
    // Every posting has a match of its own, so fewer matches are corrupt.
    assert!(ported(&large, 9, 1 << 20));
    assert!(!ported(&large, 9, (1 << 20) - 1));
    large.max_posting_len = MOST;
    assert!(ported(&large, 9, MOST));
    large.max_posting_len = MOST + 1;
    assert!(!ported(&large, 9, MOST));
    large.max_posting_len = 1;
    large.entries.extend(entries((1 << 20) + 1).skip(1 << 20));
    assert!(!ported(&large, 9, MOST));
}

/// The kernel accepts every word that the host can pack, and no other.
#[test]
fn offers_reach_the_limits_of_a_word() {
    for (count, place, fits) in [
        ((1 << 28) - 1, (1 << 20) - 1, true),
        ((1 << 28) - 1, 0, true),
        (1, (1 << 20) - 1, true),
        (1 << 28, 0, false),
        (1, 1 << 20, false),
    ] {
        for descending in [false, true] {
            let mut scan = Scan {
                limit: 1,
                descending: descending.into(),
                left: u64::MAX,
                ..Scan::default()
            };
            let mut heap = [MaybeUninit::uninit()];
            let mut notes = [MaybeUninit::uninit()];
            let offers = [count << 32 | place];
            let (code, _) = offer(&mut heap, &offers, &mut notes, &mut scan);
            // A page of the smallest counts is final once it holds only ones.
            let expected = match fits {
                true => u8::from(count == 1 && !descending),
                // The offer is invalid, not the state, which would give 4.
                false => 5,
            };
            assert_eq!(code, expected, "{count} {place} {descending}");
            if fits {
                // SAFETY: The kernel counts the word that it wrote.
                assert_eq!(scan.len, 1);
                let word = unsafe { heap[0].assume_init() };
                assert_eq!(documents(word, descending), count as usize);
                assert_eq!(word >> 16 & 0xf_ffff, place);
            }
        }
    }
}

/// A token that does not count its checks is read as in the library. The scan
/// may go on for at most 128 entries after a cancellation.
#[test]
fn a_cancelled_scan_ends_within_a_batch() {
    let falling: Vec<_> = (1..=1_000).rev().collect();
    let count = Aggregation::count();
    for (counts, sort) in [
        (&vec![2; 1_000], "-/values/n"),
        (&vec![2; 1_000], "/values/n"),
        (&falling, "-/values/n"),
        (&falling, "/values/n"),
    ] {
        let field = field(counts, 0);
        let order = order(&[sort], 5);
        let matched = counts.iter().sum();
        let limits = Limits::default();
        let rank = CountRank::from_order(&order, counts.len(), counts.len(), &limits).unwrap();
        for at in [0, 1, 31, 32, 33, 150, 400] {
            let token = crate::QueryCancellation::default();
            let mut memory = crate::QueryMemory::empty(crate::topk::tests::Ledger {
                limit: u64::MAX,
                calls: Vec::new(),
            });
            let mut admission = GroupAdmission {
                keep: None,
                check_returned: true,
                returned: 0,
            };
            let mut groups = BTreeMap::new();
            let mut fill = Fill {
                count: |_, posting: &Posting| Ok(posting.len()),
                matched,
                groups: &mut groups,
                admission: &mut admission,
                descending: false,
                aggregates: &[&count],
                limits: &limits,
                cancellation: &token,
                memory: &mut memory,
            };
            let mut taken = 0;
            let entries = field.entries.iter().inspect(|_| {
                if taken == at {
                    token.cancel();
                }
                taken += 1;
            });
            let result = fill.select(entries, counts.len(), rank, rank.descending, 0);
            assert!(result.is_err(), "{sort} at {at}");
            assert!(groups.is_empty());
            assert!(taken - at <= 128, "{sort} at {at}: {taken}");
        }
    }
}
