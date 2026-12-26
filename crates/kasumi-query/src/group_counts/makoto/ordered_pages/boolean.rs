//! Compare the Boolean planner with a scan, then time resident counts.
use super::{
    Aggregation, ErrorCode, Filter, FixtureQueries, Limits, QueryIndexes, QueryRequest,
    ReadFailure, ResidentSource, candidate::fixture, json, query_memory, schedule::Trace,
};
use crate::{
    paired_bench::{
        CountBooleanHalf, CountBooleanLimit, CountBooleanMinus, CountBooleanStop, CountBooleanSwap,
        CountBooleanWalk, Counts,
    },
    structured::posting::take_boolean,
};
use std::sync::Arc;

fn queries(timed: bool) {
    const SWAP: u8 = 1;
    const WALK: u8 = 2;
    const LIMIT: u8 = 4;
    const MINUS: u8 = 8;
    const HALF: u8 = 16;
    const STOP: u8 = 32;
    const UNION: u8 = SWAP | WALK | LIMIT;
    const NEGATE: u8 = MINUS | LIMIT | HALF;

    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // Evaluate the filter over document bodies with no indexes or learned bounds.
    let mut rows = data.rows.clone();
    Arc::make_mut(&mut rows.get_mut("orders").unwrap().definition)
        .indexes
        .clear();
    let build = || QueryIndexes::build_fixture(&rows).unwrap();
    #[cfg(feature = "learned-scan")]
    let scan = QueryIndexes::without_learning_for_test(build);
    #[cfg(not(feature = "learned-scan"))]
    let scan = build();
    let oracle = |q: QueryRequest| {
        scan.execute_fixture(&rows, &q.allow_scan(), &Limits::default())
            .unwrap()
    };
    let bucket = |i: usize| Filter::new().eq("/bucket", i);
    let tag = |name: &str| Filter::new().contains("/tags", name);
    let union = |i, j| Filter::or([bucket(i), bucket(j)]);
    // The last two columns record the branches reached at the exact
    // budget and one below it. A child may reject before its parent runs.
    for (label, filter, charged, count, mask, failed) in [
        ("grow", union(0, 1), 16, 16, UNION, UNION),
        ("keep", union(1, 0), 16, 16, UNION, UNION),
        ("tie", union(2, 3), 32, 32, UNION, UNION),
        // Two 24-ID postings share 16 members. Charge the 32 distinct IDs.
        (
            "overlap",
            Filter::or([tag("left"), tag("right")]),
            32,
            32,
            UNION,
            UNION,
        ),
        (
            "shared",
            Filter::or([tag("left"), tag("left")]),
            24,
            24,
            UNION,
            0,
        ),
        (
            "empty",
            Filter::or([!Filter::new(), bucket(0)]),
            4,
            4,
            UNION,
            UNION,
        ),
        // Exclude 24, 32 or 48 of 64. Only the first result is larger
        // than its excluded child, so a short cap reaches its subtraction.
        ("small", !tag("left"), 40, 40, NEGATE, MINUS | LIMIT),
        ("half", !tag("even"), 32, 32, NEGATE, 0),
        (
            "large",
            Filter::new().not_in("/bucket", [2, 3, 4]),
            48,
            16,
            NEGATE,
            0,
        ),
        (
            "nested",
            !union(0, 1),
            48,
            48,
            UNION | NEGATE,
            UNION | MINUS,
        ),
        ("survive", tag("left").and(tag("right")), 24, 16, STOP, 0),
        // Disjoint buckets must stop the conjunction before the negation.
        (
            "halt",
            bucket(0).and(bucket(1)).and(!tag("even")),
            4,
            0,
            STOP,
            0,
        ),
        // Both complements exclude exactly half of the 24 survivors.
        (
            "subset",
            tag("left").and(!tag("even")),
            24,
            12,
            STOP | NEGATE,
            0,
        ),
        (
            "mixed",
            tag("left").and(!union(0, 2)),
            24,
            12,
            STOP | UNION | NEGATE,
            0,
        ),
    ] {
        let page = QueryRequest::new("orders").filter(filter);
        let request = page.clone().aggregate("rows", Aggregation::count());
        let expected_page = oracle(page.clone());
        let expected = oracle(request.clone());
        assert_eq!(expected_page.rows.len(), count, "{label}");
        assert_eq!(
            expected.aggregates,
            [json!({"group": {}, "values": {"rows": count}})],
            "{label}"
        );
        let limits = Limits {
            max_query_candidates: charged,
            ..Limits::default()
        };
        let tight = Limits {
            max_query_candidates: charged - 1,
            ..limits.clone()
        };
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        for (component, scope, bit) in [
            (CountBooleanSwap, "swap_query", SWAP),
            (CountBooleanWalk, "nonempty_query", WALK),
            (CountBooleanLimit, "limit_query", LIMIT),
            (CountBooleanMinus, "minus_query", MINUS),
            (CountBooleanHalf, "half_query", HALF),
            (CountBooleanStop, "stop_query", STOP),
            (Counts, "query", mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_boolean();
                    assert_eq!(execute(&page).unwrap(), expected_page, "{scope} {label}");
                    assert_eq!(take_boolean(), mask, "{scope} {label} page");
                    let run = |limits, memory: &mut _| {
                        data.indexes
                            .execute(&source, &request, limits, memory)
                            .map_err(ReadFailure::into_query_error)
                    };
                    assert_eq!(
                        run(&limits, &mut query_memory()).unwrap(),
                        expected,
                        "{scope} {label}"
                    );
                    assert_eq!(take_boolean(), mask, "{scope} {label} count");
                    assert!(source.reads.take().is_empty(), "{scope} {label}");
                    let mut memory = query_memory();
                    let error = run(&tight, &mut memory).unwrap_err();
                    assert_eq!(error.code, ErrorCode::ResourceExhausted);
                    assert_eq!(error.message, "query candidate budget exceeded");
                    assert_eq!(take_boolean(), failed, "{scope} {label} short");
                    assert!(source.reads.take().is_empty());
                    assert_eq!(memory.live_bytes(), 0);
                });
            }
            if timed {
                component.compare(
                    &format!("boolean_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    32,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn boolean_queries_preserve_ids_counts_and_budget_failure_order() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode Boolean decisions in resident queries"]
fn bench_makoto_boolean_queries() {
    queries(true);
}
