//! Confirm which posting checks the resident executor actually reaches.
//! A rejected range falls back to the same counts through document reads.
use super::{
    Aggregation, Document, ErrorCode, FORCE, Filter, Fixture, FixtureQueries, Force, Limits, PATH,
    Path, QueryCancellation, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json,
    pending, query_memory, schedule::Trace,
};
use crate::{
    paired_bench::{CountPostingCoverage, CountPostingCutoff, CountPostingEqual, Counts},
    structured::posting::{Coverage, take_coverage},
};
use Coverage::{Cutoff, Equal, Final};

// Label, matches, distinct filter values and last observed decision.
const CASES: [(&str, usize, usize, Coverage); 9] = [
    ("two", 2, 1, Equal(2, true)),
    ("odd", 17, 1, Equal(17, true)),
    ("large", 256, 1, Equal(256, true)),
    ("single", 256, 1, Final(1, 256, true)),
    ("full", 256, 128, Final(128, 256, true)),
    ("uneven", 257, 128, Final(128, 257, true)),
    ("refill", 258, 129, Final(129, 258, true)),
    ("late", 257, 129, Cutoff(129)),
    ("thin", 3, 3, Cutoff(2)),
];

fn fixture() -> Fixture {
    let mut data = Fixture::new(true);
    let docs = &mut data.rows.get_mut("orders").unwrap().documents;
    docs.clear();
    // The sparse cutoff is 256. At 1,918 distinct tags, ordinary ordered
    // and hash plans still cost more than reading even 258 candidates.
    for (block, (label, n, width, _)) in CASES.into_iter().enumerate() {
        for i in 0..n {
            let id = format!("{block}{i:03}");
            // A hit on the first seed keeps the refill query in posting
            // order all the way through the first entry of the next page.
            let tag = if label == "refill" { i % width } else { i };
            docs.insert(
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body: json!({"bucket":block * 256 + i % width, "tag":format!("{block}{tag:03}")}),
                }),
            );
        }
    }
    for i in docs.len()..2047 {
        let id = format!("9{i}");
        docs.insert(
            id.clone(),
            pending(Document {
                id,
                version: 1,
                body: json!({"bucket":4096,"tag":format!("f{i}")}),
            }),
        );
    }
    assert_eq!(docs.len(), 2047);
    data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
    data
}

fn queries(timed: bool) {
    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    for (block, (label, n, width, decision)) in CASES.into_iter().enumerate() {
        let start = block * 256;
        let equal = matches!(decision, Equal(..));
        let filter = if equal {
            Filter::new().eq("/bucket", start)
        } else {
            Filter::new()
                .gte("/bucket", start)
                .lt("/bucket", start + width)
        };
        let request = QueryRequest::new("orders")
            .filter(filter)
            .group_by(["/tag"])
            .aggregate("rows", Aggregation::count());
        let limits = Limits {
            max_query_candidates: n,
            max_query_groups: n,
            ..Limits::default()
        };
        let tight = Limits {
            max_query_candidates: n - 1,
            ..limits.clone()
        };
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let expected = execute(&request);
        FORCE.set(previous);
        let expected = expected.unwrap();
        let per_group = if label == "refill" { 2 } else { 1 };
        assert_eq!(expected.aggregates.len(), n / per_group);
        assert!(
            expected
                .aggregates
                .iter()
                .all(|g| g["values"]["rows"] == per_group)
        );
        let route = if matches!(decision, Cutoff(_)) {
            Path::Other
        } else {
            Path::Runs
        };
        for (component, scope, reached) in [
            (CountPostingEqual, "equal_query", equal),
            (CountPostingCutoff, "cutoff_query", !equal),
            (
                CountPostingCoverage,
                "final_query",
                matches!(decision, Final(..)),
            ),
            (Counts, "query", true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_coverage();
                    PATH.set(Path::Other);
                    let mut memory = query_memory();
                    let result = data
                        .indexes
                        .execute(&source, &request, &limits, &mut memory)
                        .unwrap();
                    assert_eq!(result, expected, "{scope} {label}");
                    assert_eq!(take_coverage(), Some(decision), "{scope} {label}");
                    assert_eq!(PATH.get(), route, "{label}");
                    let reads = source.reads.take();
                    assert_eq!(reads.len(), n / per_group, "{label}");
                    if label == "refill" {
                        assert!(reads.into_iter().eq((0..width).map(|i| block * 1000 + i)));
                    }

                    for (cap, token, message) in [
                        (
                            &tight,
                            QueryCancellation::default(),
                            "query candidate budget exceeded",
                        ),
                        (
                            &limits,
                            QueryCancellation::after_checks(0),
                            "query work cancelled",
                        ),
                    ] {
                        let mut memory = query_memory();
                        let err = data
                            .indexes
                            .execute_with_cancellation(&source, &request, cap, &token, &mut memory)
                            .map_err(ReadFailure::into_query_error)
                            .unwrap_err();
                        assert_eq!(err.code, ErrorCode::ResourceExhausted);
                        assert_eq!(err.message, message, "{label}");
                        assert_eq!(take_coverage(), None);
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed {
                component.compare(
                    &format!("coverage_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    2,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn posting_coverage_keeps_group_counts_and_refills_after_128() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode equality and range coverage in grouped queries"]
fn bench_makoto_coverage_queries() {
    queries(true);
}
