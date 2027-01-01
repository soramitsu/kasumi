//! Check which ranges the resident planner certified. A rejected range can
//! still give the same counts through the ordinary candidate set.
use super::{
    Aggregation, Document, ErrorCode, FORCE, Filter, Fixture, FixtureQueries, Force, Limits,
    QueryCancellation, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json, pending,
    query_memory, schedule::Trace,
};
use crate::{
    paired_bench::{
        CountSparseBelow, CountSparseCutoff, CountSparseMultiple, CountSparseSingle, Counts,
    },
    structured::sparse::take_decision,
};

// At 4,097 documents the strict cutoff rounds up to 513. Each row gives
// selected IDs, distinct postings and the expected admission decision.
const CASES: [(&str, usize, usize, bool); 11] = [
    ("one", 1, 1, false),
    ("two", 2, 1, true),
    ("rounded", 512, 1, true),
    ("exact", 513, 1, false),
    ("pair", 64, 32, true),
    ("thin", 63, 32, false),
    ("paged", 258, 129, true),
    ("below", 512, 32, true),
    ("edge", 513, 32, false),
    ("above", 514, 32, false),
    ("early", 640, 40, false),
];

fn fixture() -> Fixture {
    let mut data = Fixture::new(true);
    let docs = &mut data.rows.get_mut("orders").unwrap().documents;
    docs.clear();
    // Interleave the postings for each interval and place the remaining
    // documents in a separate bucket beyond the last query.
    let filler = 4097 - CASES.iter().map(|case| case.1).sum::<usize>();
    for (block, (_, rows, width, _)) in CASES
        .into_iter()
        .chain([("filler", filler, 1, false)])
        .enumerate()
    {
        for i in 0..rows {
            let id = format!("{block:02}{i:03}");
            docs.insert(
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body: json!({"bucket":block * 256 + i % width, "tag":format!("g{:02}", i % 64)}),
                }),
            );
        }
    }
    assert_eq!(docs.len(), 4097);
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
    for (block, (label, rows, width, accepted)) in CASES.into_iter().enumerate() {
        let start = block * 256;
        let request = QueryRequest::new("orders")
            .filter(
                Filter::new()
                    .gte("/bucket", start)
                    .lt("/bucket", start + width),
            )
            .group_by(["/tag"])
            .aggregate("rows", Aggregation::count());
        let limits = Limits {
            max_query_candidates: rows,
            max_query_groups: 64,
            ..Limits::default()
        };
        let tight = Limits {
            max_query_candidates: rows - 1,
            ..limits.clone()
        };
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&request);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(oracle.aggregates.len(), rows.min(64));
        for (tag, result) in oracle.aggregates.iter().enumerate() {
            assert_eq!(result["values"]["rows"], json!((rows - tag).div_ceil(64)));
        }

        // Only the early case crosses the cutoff before the last posting.
        let visited = if label == "early" {
            (528, 33)
        } else {
            (rows, width)
        };
        let decision = Some((visited.0, visited.1, accepted));
        for (component, scope, reached) in [
            (CountSparseCutoff, "cutoff_query", true),
            (CountSparseSingle, "single_query", width == 1),
            (CountSparseBelow, "below_query", width > 1),
            (
                CountSparseMultiple,
                "multiple_query",
                width > 1 && rows < 513,
            ),
            (Counts, "query", true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_decision();
                    assert_eq!(execute(&request).unwrap(), oracle, "{scope} {label}");
                    assert_eq!(take_decision(), decision, "{scope} {label}");

                    // The cap must fire before admitting or declining the
                    // final posting. After an early decline the ordinary
                    // candidate path still enforces the full range cap.
                    let mut memory = query_memory();
                    let err = data
                        .indexes
                        .execute(&source, &request, &tight, &mut memory)
                        .map_err(ReadFailure::into_query_error)
                        .unwrap_err();
                    assert_eq!(err.code, ErrorCode::ResourceExhausted);
                    assert_eq!(err.message, "query candidate budget exceeded", "{label}");
                    assert_eq!(
                        take_decision(),
                        if label == "early" { decision } else { None }
                    );
                    assert!(source.reads.take().is_empty());
                    assert_eq!(memory.live_bytes(), 0);

                    if label == "paged" {
                        let err = data
                            .indexes
                            .execute_with_cancellation(
                                &source,
                                &request,
                                &limits,
                                &QueryCancellation::after_checks(64),
                                &mut memory,
                            )
                            .map_err(ReadFailure::into_query_error)
                            .unwrap_err();
                        assert_eq!(err.message, "query work cancelled");
                        assert_eq!(take_decision(), None);
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed {
                component.compare(
                    &format!("sparse_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    2,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn sparse_range_eligibility_keeps_counts_and_candidate_caps() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode sparse posting eligibility in grouped queries"]
fn bench_makoto_sparse_queries() {
    queries(true);
}
