//! Check how boolean and posting estimates affect the first candidate set.
use super::{
    Aggregation, ErrorCode, Filter, FixtureQueries, Limits, QueryIndexes, QueryRequest,
    ReadFailure, ResidentSource, candidate::fixture, json, pending_document_mut, query_memory,
    schedule::Trace,
};
use crate::{
    paired_bench::{
        CountCardAbsent, CountCardCap, CountCardList, CountCardMin, CountCardMissing,
        CountCardRoute, CountCardSum, Counts,
    },
    structured::sparse::card::take_card,
};
use std::sync::Arc;

const MIN: u8 = 1;
const SUM: u8 = 2;
const CAP: u8 = 4;
const LIST: u8 = 8;
const ROUTE: u8 = 16;
const MISSING: u8 = 32;
const ABSENT: u8 = 64;
const UNION: u8 = SUM | CAP;
// Stored planning first subtracts the present count. The source has no stored
// postings, so resident planning then looks up the missing posting.
const BOTH: u8 = ROUTE | MISSING | ABSENT;

fn queries(timed: bool) {
    let mut data = fixture();
    let docs = &mut data.rows.get_mut("orders").unwrap().documents;
    for i in 48..64 {
        let doc = pending_document_mut(docs.get_mut(&format!("{i:03}")).unwrap());
        doc.body.as_object_mut().unwrap().remove("tags");
    }
    data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // The oracle evaluates each filter over every document body.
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
    let present = || Filter::new().exists("/tags");
    let missing = || Filter::new().missing("/tags");
    let in_bucket = |alternatives| bucket(1).and(Filter::or(alternatives));
    for (label, filter, cap, matches, mask) in [
        // The nested AND falls from 24 to 4, so the union of five IDs
        // runs before the twelve-ID bucket. Only serial 5 survives.
        (
            "nested",
            in_bucket(vec![
                tag("left").and(Filter::or([bucket(0)])),
                Filter::new().eq("/serial", 5),
            ]),
            5,
            vec![5usize],
            MIN | UNION,
        ),
        // An unestimated complement leaves the known minimum intact.
        (
            "skip",
            in_bucket(vec![
                tag("right").and(tag("left")).and(!tag("even")),
                bucket(0),
            ]),
            12,
            vec![9, 11, 13, 15],
            MIN | UNION,
        ),
        // Each tag has 24 postings. Two lists fit the 64-ID universe,
        // three cross it, and both unions overlap.
        (
            "overlap",
            in_bucket(vec![tag("left"), tag("right")]),
            12,
            (4..16).collect(),
            UNION,
        ),
        (
            "capped",
            in_bucket(vec![tag("left"), tag("right"), tag("even")]),
            12,
            (4..16).collect(),
            UNION,
        ),
        // Even after 3 × 24 exceeds the universe, the unknown alternative
        // must still stop the sum before the IN list and cap.
        (
            "unknown",
            in_bucket(vec![
                tag("right"),
                tag("right"),
                tag("right"),
                !tag("even"),
                Filter::new().is_in("/serial", [6, 6]),
            ]),
            12,
            (5..16).collect(),
            SUM,
        ),
        // The repeated 3 counts twice for ordering. The tie keeps /bucket
        // first and charges four IDs, even though IN selects only three.
        (
            "duplicate",
            bucket(0).is_in("/serial", [2, 3, 3, 0]),
            4,
            vec![0, 2, 3],
            LIST,
        ),
        (
            "miss",
            bucket(0).is_in("/serial", [0, 1, 100, 200]),
            2,
            vec![0, 1],
            LIST,
        ),
        (
            "wide",
            bucket(1).is_in("/serial", 0..64),
            12,
            (4..16).collect(),
            LIST,
        ),
        // Empty arrays in bucket 3 are present. Bucket 4 lacks the field.
        (
            "present",
            bucket(3).and(present()),
            16,
            (32..48).collect(),
            ROUTE,
        ),
        (
            "missing",
            bucket(4).and(missing()),
            16,
            (48..64).collect(),
            BOTH,
        ),
        (
            "mixed",
            Filter::new()
                .is_in("/serial", 44..52)
                .and(Filter::or([missing(), tag("even").and(present())])),
            8,
            vec![44, 46, 48, 49, 50, 51],
            MIN | UNION | LIST | BOTH,
        ),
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
        for (component, scope, bit) in [
            (CountCardMin, "min_query", MIN),
            (CountCardSum, "sum_query", SUM),
            (CountCardCap, "cap_query", CAP),
            (CountCardList, "list_query", LIST),
            (CountCardRoute, "route_query", ROUTE),
            (CountCardMissing, "missing_query", MISSING),
            (CountCardAbsent, "absent_query", ABSENT),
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
                    let _ = take_card();
                    for (q, expected, reads) in [
                        (&page, &expected_page, matches.as_slice()),
                        (&count, &expected_count, &[]),
                    ] {
                        let result = run(q, &limits, &mut query_memory()).unwrap();
                        assert_eq!(&result, expected, "{scope} {label}");
                        assert_eq!(take_card(), mask, "{scope} {label}");
                        assert_eq!(source.reads.take(), reads, "{scope} {label}");

                        let tight = Limits {
                            max_query_candidates: cap - 1,
                            ..limits.clone()
                        };
                        let mut memory = query_memory();
                        let error = run(q, &tight, &mut memory).unwrap_err();
                        assert_eq!(error.code, ErrorCode::ResourceExhausted);
                        assert_eq!(error.message, "query candidate budget exceeded");
                        assert_eq!(take_card(), mask, "{scope} {label} short");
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
                    &format!("card_{scope}_{label}"),
                    std::slice::from_ref(&count),
                    32,
                    |q| execute(q),
                );
            }
        }
    }
}

#[test]
fn card_queries_preserve_pages_counts_and_read_order() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode boolean and posting estimates in resident queries"]
fn bench_makoto_card_queries() {
    queries(true);
}
