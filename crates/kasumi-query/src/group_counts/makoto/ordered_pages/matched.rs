//! Time the matched tail after each seed in a page of ordered postings.
use super::{
    Aggregation, FORCE, Filter, Fixture, FixtureQueries, Force, Limits, PATH, Path,
    QueryCancellation, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json,
    pending_document_mut, query_memory,
};
use crate::paired_bench::{CountTail, Counts};

fn run(timed: bool) {
    let mut data = Fixture::new(true);
    let query = QueryRequest::new("orders")
        .filter(Filter::new().gte("/bucket", 0).lt("/bucket", 32))
        .group_by(["/tag"])
        .aggregate("rows", Aggregation::count());
    let limits = Limits {
        max_query_candidates: 256,
        max_query_groups: 32,
        ..Limits::default()
    };
    for (name, runs) in [
        ("miss", [1usize; 4]),
        ("pair", [2; 4]),
        ("partial", [4; 4]),
        ("last", [7; 4]),
        ("full", [8; 4]),
        ("mixed", [2, 4, 7, 8]),
    ] {
        // Each bucket contributes eight IDs spaced 32 apart. A hit on the
        // first probe disables the sample fallback. In the miss case the
        // first eight seeds differ and the remaining IDs use string bins.
        let docs = &mut data.rows.get_mut("orders").unwrap().documents;
        let mut totals = [0usize; 32];
        for i in 0..256 {
            let (bucket, slot) = (i % 32, i / 32);
            let first = runs[bucket % 4];
            let tag = if first == 1 {
                (bucket + slot) % 32
            } else if slot < first {
                bucket
            } else {
                (bucket + 1) % 32
            };
            totals[tag] += 1;
            let doc = pending_document_mut(docs.get_mut(&format!("{i:04}")).unwrap());
            match tag {
                0 => {
                    doc.body.as_object_mut().unwrap().remove("tag");
                }
                1 => doc.body["tag"] = json!(null),
                _ => doc.body["tag"] = json!(format!("g{tag:02}")),
            }
        }
        data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
        let tree = &data.indexes.collections["orders"].structured;
        assert_eq!(tree.fields["/tag"].entries.len(), 32);
        let buckets = tree.fields["/bucket"].entries.values().take(32);
        for (bucket, posting) in buckets.enumerate() {
            assert_eq!(posting.len(), 8);
            let group = tree.fields["/tag"].entries.values().nth(bucket).unwrap();
            let run = posting.iter().take_while(|id| group.contains(id)).count();
            assert_eq!(run, runs[bucket % 4], "{name}");
        }
        let expected = if runs[0] == 1 {
            Path::Bins { ranked: false }
        } else {
            Path::Runs
        };
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        PATH.set(Path::Other);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(PATH.get(), Path::Other);
        assert_eq!(oracle.aggregates.len(), 32);
        for (row, count) in oracle.aggregates.iter().zip(totals) {
            assert_eq!(row["values"]["rows"], json!(count), "{name}");
        }
        for (component, rust) in [(Counts, false), (Counts, true), (CountTail, true)] {
            component.with_rust(rust, || {
                PATH.set(Path::Other);
                assert_eq!(execute(&query).unwrap(), oracle, "{name}");
                assert_eq!(PATH.get(), expected, "{name}");
                let tight = Limits {
                    max_query_groups: 31,
                    ..limits.clone()
                };
                let err = data
                    .indexes
                    .execute_fixture(&data.rows, &query, &tight)
                    .unwrap_err();
                assert_eq!(err.message, "query group budget exceeded");
                let mut memory = query_memory();
                let source = ResidentSource {
                    collection: &data.rows["orders"],
                    indexes: &data.indexes,
                };
                let err = data
                    .indexes
                    .execute_with_cancellation(
                        &source,
                        &query,
                        &limits,
                        &QueryCancellation::after_checks(128),
                        &mut memory,
                    )
                    .map_err(ReadFailure::into_query_error)
                    .unwrap_err();
                assert_eq!(err.message, "query work cancelled");
                assert_eq!(memory.live_bytes(), 0);
            });
        }
        if timed {
            for (component, scope) in [(Counts, "query"), (CountTail, "only_query")] {
                component.compare(
                    &format!("matched_tail_{scope}_{name}"),
                    std::slice::from_ref(&query),
                    4,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn matched_tail_counts_preserve_sample_fallback_and_group_budgets() {
    run(false);
}

#[test]
#[ignore = "paired release-mode matched tail counts in ordered queries"]
fn bench_makoto_matched_tail_queries() {
    run(true);
}
