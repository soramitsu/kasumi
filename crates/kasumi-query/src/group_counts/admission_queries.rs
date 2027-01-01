//! Complete selective count pages. Check the heap's actual growth sequence
//! before timing each request with the observer disabled.
use super::{
    CountRank, FORCE, Filtered, Force, GroupOrder, makoto::query_bench::fixture_by_id, plan,
};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::Counts,
    scalar::Scalar,
    source_test_utils::{FixtureQueries, pending_document_mut, query_memory},
    structured::Posting,
};
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest};
use serde_json::json;
use std::cell::Cell;

const GROUPS: usize = 64;
const MATCHES: usize = 1024;
const LIMIT: usize = 13;

thread_local! {
    static GROWTH: Cell<Option<&'static [usize]>> = const { Cell::new(None) };
}

#[inline]
pub(super) fn observe_growth(next: usize) {
    if let Some(path) = GROWTH.get() {
        let (&expected, rest) = path.split_first().expect("unexpected heap growth");
        assert_eq!(next, expected);
        GROWTH.set(Some(rest));
    }
}

fn pages(shape: &str, counts: [usize; GROUPS], timed: bool) {
    let id = |n| format!("{n:08}");
    let mut rows = fixture_by_id(Some((GROUPS, MATCHES)), id);
    let docs = &mut rows.get_mut("orders").unwrap().documents;
    assert_eq!(counts.iter().sum::<usize>(), MATCHES);
    // The first 1,024 orders match. Another 48 per group keep the
    // dictionary complete even when very few groups have matches.
    let selected = counts
        .iter()
        .enumerate()
        .flat_map(|(key, &count)| std::iter::repeat_n(key, count));
    for (i, key) in selected
        .chain((MATCHES..docs.len()).map(|i| i % GROUPS))
        .enumerate()
    {
        let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
        doc.body["region"] = json!(format!("g{key:02}"));
    }
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let tree = &indexes.collections["orders"].structured;
    assert!(tree.joint.is_none());
    let Posting::Many(ids) = &tree.fields["/segment"].entries[&Scalar::String("selected".into())]
    else {
        panic!("expected the selected posting");
    };
    assert_eq!(ids.len(), MATCHES);
    assert!(
        tree.fields["/region"]
            .entries
            .values()
            .map(Posting::len)
            .eq(counts.map(|n| n + 48))
    );

    let groups = counts.iter().filter(|&&n| n != 0).count();
    let growth: &'static [usize] = match groups {
        5 => &[1, 2, 4, 8],
        GROUPS => &[1, 2, 4, 8, LIMIT],
        _ => unreachable!(),
    };
    let limits = Limits {
        max_query_groups: GROUPS,
        max_query_candidates: MATCHES,
        ..Limits::default()
    };
    let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
    let base = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .limit(LIMIT);
    let high = base.clone().sort_desc("/values/rows");
    let low = base.sort_asc("/values/rows");
    for (label, query, descending, reverse) in [
        ("high", high.clone(), true, false),
        (
            "low_reverse",
            low.clone().sort_desc("/group/region"),
            false,
            true,
        ),
        ("high_reverse", high.sort_desc("/group/region"), true, true),
        ("low", low, false, false),
    ] {
        // On the ramp, also start with the best counts instead of the worst.
        if shape != "ramp" && descending == reverse {
            continue;
        }
        let name = format!("admission_query_{shape}_{label}");
        let order = GroupOrder::new(&query).unwrap();
        let mut keys: Vec<_> = (0..GROUPS).filter(|&key| counts[key] > 0).collect();
        if reverse {
            keys.reverse();
        }
        // A stable full sort in tie order is independent of the heap.
        keys.sort_by_key(|&key| {
            if descending {
                !counts[key]
            } else {
                counts[key]
            }
        });
        let expected: Vec<_> = keys.into_iter().take(LIMIT).map(|key| {
            json!({"group":{"region":format!("g{key:02}")},"values":{"rows":counts[key]}})
        }).collect();
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(oracle.aggregates, expected, "{name}");

        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let mut memory = query_memory();
                let selected = plan(
                    tree,
                    &query,
                    ids,
                    true,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap()
                .expect("selective posting plan");
                assert!(
                    !selected.whole && matches!(&selected.filtered, Filtered::Packed(_)),
                    "{name}"
                );
                selected.release(&mut memory).unwrap();
                assert_eq!(memory.live_bytes(), 0);
                let rank = CountRank::from_order(&order, GROUPS, GROUPS, &limits).unwrap();
                assert_eq!(
                    (rank.limit, rank.descending, rank.reverse_ties),
                    (LIMIT, descending, reverse)
                );
                GROWTH.set(Some(growth));
                let response = execute(&query);
                assert_eq!(GROWTH.take(), Some([].as_slice()), "{name}");
                assert_eq!(response.unwrap(), oracle, "{name}");

                // With fewer slots than the dictionary, sparse requests
                // must fall back to counting all groups before trimming.
                if groups < GROUPS {
                    let exact = Limits {
                        max_query_groups: groups,
                        ..limits.clone()
                    };
                    GROWTH.set(Some(&[]));
                    let response = indexes.execute_fixture(&rows, &query, &exact);
                    assert_eq!(GROWTH.take(), Some([].as_slice()), "{name}");
                    assert_eq!(response.unwrap(), oracle, "{name}");
                }
                let short = Limits {
                    max_query_groups: groups - 1,
                    ..limits.clone()
                };
                let err = indexes.execute_fixture(&rows, &query, &short).unwrap_err();
                assert_eq!(err.message, "query group budget exceeded", "{name}");
                let short = Limits {
                    max_query_candidates: MATCHES - 1,
                    ..limits.clone()
                };
                let err = indexes.execute_fixture(&rows, &query, &short).unwrap_err();
                assert_eq!(err.message, "query candidate budget exceeded", "{name}");
            });
        }
        if timed {
            Counts.compare(&name, std::slice::from_ref(&query), 4, |q| {
                execute(q).unwrap()
            });
        }
    }
}

fn run(timed: bool) {
    pages("ties", [16; GROUPS], timed);
    // Pairs from 1 through 31 with four groups at 16.
    pages(
        "ramp",
        std::array::from_fn(|key| 1 + key / 2 - usize::from(key >= 32)),
        timed,
    );
    let mut sparse = [0; GROUPS];
    for (key, n) in [(0, 32), (10, 96), (20, 128), (30, 256), (63, 512)] {
        sparse[key] = n;
    }
    pages("sparse", sparse, timed);
}

#[test]
fn selective_heap_queries_grow_only_for_admitted_groups_and_respect_caps() {
    run(false);
}

#[test]
#[ignore = "paired release-mode selective count pages with heap growth"]
fn bench_makoto_admission_queries() {
    run(true);
}
