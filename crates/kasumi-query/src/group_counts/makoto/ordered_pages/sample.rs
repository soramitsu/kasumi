//! Keep exactly one matching pair in each hit case. All subsequent probes
//! miss, so restarting the sample would visibly change the document order.
use super::{
    Aggregation, Filter, Fixture, FixtureQueries, Limits, PATH, Path, QueryCancellation,
    QueryIndexes, QueryRequest, ResidentSource, json, pending_document_mut, query_memory,
    schedule::Trace,
};
use crate::paired_bench::{CountSample, Counts};

fn queries(timed: bool) {
    let mut data = Fixture::new(true);
    let docs = &mut data.rows.get_mut("orders").unwrap().documents;
    let mut cases = Vec::new();
    for (name, matched, pair) in [
        ("seven", 7, None),
        ("eight", 8, None),
        ("nine", 9, None),
        ("first", 256, Some(1)),
        ("eighth", 256, Some(8)),
        ("fallback", 256, None),
    ] {
        // The original buckets end at 511. Give each query a separate
        // range and interleave its postings in document order. The tags
        // repeat every 32 IDs, so successive rows in a posting differ.
        let start = 1024 + cases.len() * 8;
        let base = 2 + cases.len() * 256;
        let width = if matched <= 9 { 2 } else { 8 };
        let skipped = pair.map(|seed| seed * width);
        for i in 0..matched {
            let id = base + i;
            let doc = pending_document_mut(docs.get_mut(&format!("{id:04}")).unwrap());
            doc.body["bucket"] = json!(start + i % width);
            if Some(i) == skipped {
                // The preceding ID in posting zero has a string tag.
                doc.body["tag"] = json!(format!("g{:02}", (id - width) % 32));
            }
        }
        let mut reads: Vec<_> = (0..width)
            .flat_map(|bucket| (bucket..matched).step_by(width))
            .filter(|&i| Some(i) != skipped)
            .map(|i| base + i)
            .collect();
        let route = if matched > 8 && pair.is_none() {
            // One ID remains at nine. The large fallback uses string bins.
            reads[8..].sort_unstable();
            if matched == 9 {
                Path::Runs
            } else {
                Path::Bins { ranked: false }
            }
        } else {
            Path::Runs
        };
        let request = QueryRequest::new("orders")
            .filter(
                Filter::new()
                    .gte("/bucket", start)
                    .lt("/bucket", start + width),
            )
            .group_by(["/tag"])
            .aggregate("rows", Aggregation::count());
        cases.push((name, matched, request, reads, route));
    }
    data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    for (name, matched, request, reads, route) in cases {
        let limits = Limits {
            max_query_candidates: matched,
            max_query_groups: 32,
            ..Limits::default()
        };
        let oracle = data.check(false, name, &request, &limits, route).unwrap();
        for (component, rust) in [(Counts, false), (CountSample, true), (Counts, true)] {
            component.with_rust(rust, || {
                PATH.set(Path::Other);
                let result = data
                    .indexes
                    .execute_with_cancellation(
                        &source,
                        &request,
                        &limits,
                        &QueryCancellation::default(),
                        &mut query_memory(),
                    )
                    .unwrap();
                assert_eq!(result, oracle, "{name}");
                assert_eq!(PATH.get(), route, "{name}");
                assert_eq!(source.reads.take(), reads, "{name}");
                let tight = Limits {
                    max_query_candidates: matched - 1,
                    ..limits.clone()
                };
                let err = data
                    .indexes
                    .execute_fixture(&data.rows, &request, &tight)
                    .unwrap_err();
                assert_eq!(err.message, "query candidate budget exceeded", "{name}");
            });
        }
        if timed {
            let execute = |q: &QueryRequest| {
                data.indexes
                    .execute_fixture(&data.rows, q, &limits)
                    .unwrap()
            };
            for (component, scope) in [(CountSample, "only_query"), (Counts, "query")] {
                component.compare(
                    &format!("sample_{scope}_{name}"),
                    std::slice::from_ref(&request),
                    4,
                    |q| execute(q),
                );
            }
        }
    }
}

#[test]
fn sampling_preserves_document_order_and_candidate_budget() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode run sampling in complete grouped queries"]
fn bench_makoto_sample_queries() {
    queries(true);
}
