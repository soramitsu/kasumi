//! Check the exact loans for a range over survivors of a preceding conjunct.
use super::{
    Aggregation, ErrorCode, Filter, FixtureQueries, Limits, QueryIndexes, QueryRequest,
    ReadFailure, ResidentSource, candidate::fixture, json, query_memory, schedule::Trace,
};
use crate::{
    paired_bench::{CountNarrowCutoff, CountNarrowEstimate, Counts},
    structured::sparse::take_narrow,
};
use std::sync::Arc;

fn queries(timed: bool) {
    const CUTOFF: u8 = 1;
    const ESTIMATE: u8 = 2;
    const BOTH: u8 = CUTOFF | ESTIMATE;

    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // The oracle evaluates both predicates over all 64 document bodies.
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

    // The first posting must run before the range. A cardinality tie
    // keeps /bucket before /serial. Wrapping a shorter range in Not
    // delays it until after the four-ID posting.
    let prefix = |n: usize| Filter::new().is_in("/serial", 0..n).gte("/bucket", 1);
    let first = || Filter::new().eq("/bucket", 0);
    let range = |start: usize, end: usize| Filter::new().gte("/serial", start).lt("/serial", end);
    for (label, filter, cap, matches, mask, loans) in [
        ("below", prefix(7), 7, 4..7, BOTH, 0..7),
        ("eighth", prefix(8), 8, 4..8, CUTOFF, 0..0),
        ("above", prefix(9), 9, 4..9, CUTOFF, 0..0),
        ("smaller", first().and(!range(2, 5)), 4, 0..2, BOTH, 0..0),
        ("equal", first().and(range(2, 6)), 4, 2..4, BOTH, 0..0),
        ("larger", first().and(range(2, 7)), 4, 2..4, BOTH, 0..4),
        ("all", first().and(range(0, 64)), 4, 0..4, BOTH, 0..4),
        ("miss", first().and(range(4, 64)), 4, 0..0, BOTH, 0..4),
    ] {
        let page = QueryRequest::new("orders").filter(filter);
        let count = page.clone().aggregate("rows", Aggregation::count());
        let expected_page = oracle(page.clone());
        let expected_count = oracle(count.clone());
        assert_eq!(expected_page.rows.len(), matches.len(), "{label}");
        assert_eq!(
            expected_count.aggregates,
            [json!({"group": {}, "values": {"rows": matches.len()}})],
            "{label}"
        );
        let limits = Limits {
            max_query_candidates: cap,
            ..Limits::default()
        };
        let tight = Limits {
            max_query_candidates: cap - 1,
            ..limits.clone()
        };
        // The page borrows each matching document again to copy it.
        // COUNT only reads the range inputs on the direct path.
        let count_reads: Vec<usize> = loans.collect();
        let page_reads: Vec<usize> = count_reads.iter().copied().chain(matches).collect();
        for (component, scope, bit) in [
            (CountNarrowCutoff, "cutoff_query", CUTOFF),
            (CountNarrowEstimate, "estimate_query", ESTIMATE),
            (Counts, "query", BOTH),
        ] {
            if mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let run = |q: &QueryRequest, limits: &Limits, memory: &mut _| {
                        data.indexes
                            .execute(&source, q, limits, memory)
                            .map_err(ReadFailure::into_query_error)
                    };
                    let _ = take_narrow();
                    for (q, expected, reads) in [
                        (&page, &expected_page, &page_reads),
                        (&count, &expected_count, &count_reads),
                    ] {
                        let result = run(q, &limits, &mut query_memory()).unwrap();
                        assert_eq!(&result, expected, "{scope} {label}");
                        assert_eq!(take_narrow(), mask, "{scope} {label}");
                        assert_eq!(&source.reads.take(), reads, "{scope} {label}");

                        // The initial posting exhausts a one-short cap before
                        // either range decision or any source read.
                        let mut memory = query_memory();
                        let error = run(q, &tight, &mut memory).unwrap_err();
                        assert_eq!(error.code, ErrorCode::ResourceExhausted);
                        assert_eq!(error.message, "query candidate budget exceeded");
                        assert_eq!(take_narrow(), 0, "{scope} {label} short");
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed {
                let execute = |q: &QueryRequest| {
                    data.indexes
                        .execute_fixture(&data.rows, q, &limits)
                        .unwrap()
                };
                component.compare(
                    &format!("narrow_{scope}_{label}"),
                    std::slice::from_ref(&count),
                    32,
                    |q| execute(q),
                );
            }
        }
    }
}

#[test]
fn narrow_queries_preserve_pages_counts_and_read_order() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode narrow-subset decisions in resident queries"]
fn bench_makoto_narrow_queries() {
    queries(true);
}
