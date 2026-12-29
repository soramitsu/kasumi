//! Check ordered range estimation and its effect on direct document reads.
use super::{
    Aggregation, Document, ErrorCode, Filter, Fixture, FixtureQueries, Limits, QueryIndexes,
    QueryRequest, ReadFailure, ResidentSource, candidate::fixture, json, pending, query_memory,
    schedule::Trace,
};
use crate::{
    paired_bench::{
        CountEstimateAdd, CountEstimateBroad, CountEstimateLimit, CountEstimateStop, Counts,
    },
    structured::sparse::estimate::take_estimate,
};
use std::{ops::Range, sync::Arc};

const LIMIT: u8 = 1;
const ADD: u8 = 2;
const STOP: u8 = 4;
const BROAD: u8 = 8;
const EXACT: u8 = LIMIT | ADD | STOP;
const EXCESS: u8 = EXACT | BROAD;

enum Stage {
    Planned(u8),
    Deferred(u8),
}

type Case = (
    &'static str,
    Filter,
    usize,
    Range<usize>,
    Stage,
    Range<usize>,
);

fn queries(timed: bool) {
    use Stage::{Deferred, Planned};
    let first = || Filter::new().eq("/bucket", 0);
    let range = |span: Range<usize>| {
        Filter::new()
            .gte("/serial", span.start)
            .lt("/serial", span.end)
    };
    let plan = |span| first().and(range(span));
    let defer = |span| first().and(!range(span));
    let serials = |end: usize| Filter::new().is_in("/serial", 12..end).lt("/bucket", 2);
    let single = Filter::new().is_in("/serial", 1..4).lt("/bucket", 1);
    check(
        &fixture(),
        timed,
        [
            // The four-ID posting sets the budget. A shorter range runs first,
            // a tie keeps /bucket first, and a fifth ID triggers direct reads.
            ("short", plan(1..4), 3, 1..4, Planned(EXACT), 0..0),
            ("tie", plan(0..4), 4, 0..4, Planned(EXACT), 0..0),
            ("cross", plan(0..5), 4, 0..4, Planned(EXCESS), 0..4),
            // A single posting crosses three. Two postings of lengths four
            // and twelve exactly fit sixteen but cross fifteen.
            ("single", single, 3, 1..4, Planned(EXCESS), 1..4),
            ("multi", serials(28), 16, 12..16, Planned(EXACT), 0..0),
            ("late", serials(27), 15, 12..16, Planned(EXCESS), 0..0),
            // NOT postpones estimation until direct-read selection. Distinguish
            // a dictionary miss from bounds rejected before the walk.
            ("deferred", defer(1..20), 4, 0..1, Deferred(EXCESS), 0..4),
            ("absent", defer(72..80), 4, 0..4, Deferred(LIMIT), 0..0),
            ("empty", defer(1..1), 4, 0..4, Deferred(0), 0..0),
        ],
    );

    // /bucket is estimated first against all 4,098 rows. The planner then
    // chooses the empty /serial range, so only the estimator visits the
    // large posting and no candidates need to be materialized.
    let mut data = fixture();
    data.rows.get_mut("orders").unwrap().documents = (0usize..4098)
        .map(|i| {
            let id = format!("{i:04}");
            let bucket = i.saturating_sub(4094);
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body: json!({"serial": i, "bucket": bucket, "tags": []}),
                }),
            )
        })
        .collect();
    data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
    let large = |end: usize| Filter::new().lt("/bucket", end).gte("/serial", 4098);
    check(
        &data,
        timed,
        [
            ("cap_below", large(1), 0, 0..0, Planned(EXACT), 0..0),
            ("cap_equal", large(2), 0, 0..0, Planned(EXACT), 0..0),
            ("cap_above", large(3), 0, 0..0, Planned(EXCESS), 0..0),
        ],
    );
}

fn check(data: &Fixture, timed: bool, cases: impl IntoIterator<Item = Case>) {
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // The oracle evaluates both predicates over every document body.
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

    for (label, filter, cap, matches, stage, loans) in cases {
        // A one-short budget fails after planning but before direct reads.
        let (mask, short_mask) = match stage {
            Stage::Planned(bits) => (bits, bits),
            Stage::Deferred(bits) => (bits, 0),
        };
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
            max_query_candidates: cap.max(1),
            ..Limits::default()
        };
        // The page borrows each matching document again to copy it.
        // COUNT only reads the range inputs on the direct path.
        let count_reads: Vec<usize> = loans.collect();
        let page_reads: Vec<usize> = count_reads.iter().copied().chain(matches).collect();
        for (component, scope, bit) in [
            (CountEstimateLimit, "limit_query", LIMIT),
            (CountEstimateAdd, "add_query", ADD),
            (CountEstimateStop, "stop_query", STOP),
            (CountEstimateBroad, "broad_query", BROAD),
            (Counts, "query", 0),
        ] {
            if bit != 0 && mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let run = |q: &QueryRequest, limits: &Limits, memory: &mut _| {
                        data.indexes
                            .execute(&source, q, limits, memory)
                            .map_err(ReadFailure::into_query_error)
                    };
                    let _ = take_estimate();
                    for (q, expected, reads) in [
                        (&page, &expected_page, &page_reads),
                        (&count, &expected_count, &count_reads),
                    ] {
                        let result = run(q, &limits, &mut query_memory()).unwrap();
                        assert_eq!(&result, expected, "{scope} {label}");
                        assert_eq!(take_estimate(), mask, "{scope} {label}");
                        assert_eq!(&source.reads.take(), reads, "{scope} {label}");

                        if cap == 0 {
                            continue;
                        }
                        let tight = Limits {
                            max_query_candidates: cap - 1,
                            ..limits.clone()
                        };
                        let mut memory = query_memory();
                        let error = run(q, &tight, &mut memory).unwrap_err();
                        assert_eq!(error.code, ErrorCode::ResourceExhausted);
                        assert_eq!(error.message, "query candidate budget exceeded");
                        assert_eq!(take_estimate(), short_mask, "{scope} {label} short");
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed && mask != 0 {
                let execute = |q: &QueryRequest| {
                    data.indexes
                        .execute_fixture(&data.rows, q, &limits)
                        .unwrap()
                };
                component.compare(
                    &format!("estimate_{scope}_{label}"),
                    std::slice::from_ref(&count),
                    32,
                    |q| execute(q),
                );
            }
        }
    }
}

#[test]
fn estimate_queries_preserve_pages_counts_and_read_order() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode range estimates in resident queries"]
fn bench_makoto_estimate_queries() {
    queries(true);
}
