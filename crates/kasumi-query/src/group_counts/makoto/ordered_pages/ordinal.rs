//! The final page can hide a wrong cutoff or a sampled string left in
//! the deferred list. Observe the list length and decision before timing.
use super::{
    Aggregation, Cell, ErrorCode, Filter, Fixture, FixtureQueries, Limits, PATH, Path,
    QueryCancellation, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json,
    pending_document_mut, query_memory,
};
use crate::paired_bench::{CountOrdinal, CountPartition, Counts};

thread_local! {
    static DECISION: Cell<Option<(usize, bool)>> = const { Cell::new(None) };
}

pub(in crate::group_counts) fn observed_ordinals(used: usize, partition: bool) {
    DECISION.set(Some((used, partition)));
}

const SPARSE: [usize; 6] = [4, 8, 12, 19, 23, 31];

// Each block selects 32 interleaved postings of eight IDs. The first
// posting cycles through four keys twice. All four also occur after
// the sample, so their pending counts must be drained before ranking.
fn fixture(strings_only: bool, used: &[usize]) -> Fixture {
    let mut data = Fixture::new(true);
    let docs = &mut data.rows.get_mut("orders").unwrap().documents;
    let end = if strings_only { 4096 } else { used.len() * 256 };
    for id in 0..end {
        let slot = id % 256;
        let key = if let Some(&count) = used.get(id / 256) {
            let repeats = if strings_only { 4 } else { 32 };
            let index = slot - slot.div_ceil(32);
            if slot.is_multiple_of(32) {
                slot / 32 % 4
            } else if index < count * repeats {
                let next = index / repeats;
                if strings_only { next + 4 } else { SPARSE[next] }
            } else {
                index % 4
            }
        } else {
            id % 64
        };
        let doc = pending_document_mut(docs.get_mut(&format!("{id:04}")).unwrap());
        match (strings_only, key) {
            (false, 0) => {
                doc.body.as_object_mut().unwrap().remove("tag");
            }
            (false, 1) => doc.body["tag"] = json!(null),
            _ => doc.body["tag"] = json!(format!("g{key:02}")),
        }
    }
    data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
    data
}

fn queries(timed: bool) {
    let mixed = fixture(false, &[0, 4, 5, 6]);
    let strings = fixture(true, &[60]);
    let limits = Limits {
        max_query_candidates: 256,
        max_query_groups: 256,
        ..Limits::default()
    };
    let route = Path::Bins { ranked: true };
    for (label, block, used, partition, winners) in [
        ("empty", 0, 0, false, &[0, 1, 2, 3][..]),
        ("below", 1, 4, false, &[0, 1, 2, 3, 4]),
        ("equal", 2, 5, false, &[4, 8, 12, 19, 23]),
        ("above", 3, 6, true, &[4, 8, 12, 19, 23]),
        ("forward", 0, 60, true, &[0, 1, 2, 3, 4]),
        ("reverse", 0, 60, true, &[63, 62, 61, 60, 59]),
    ] {
        let strings_only = used == 60;
        let data = if strings_only { &strings } else { &mixed };
        let start = block * 32;
        let request = QueryRequest::new("orders")
            .filter(
                Filter::new()
                    .gte("/bucket", start)
                    .lt("/bucket", start + 32),
            )
            .group_by(["/tag"])
            .aggregate("rows", Aggregation::count())
            .limit(5);
        let request = if label == "reverse" {
            request.sort_asc("/values/rows").sort_desc("/group/tag")
        } else {
            request.sort_desc("/values/rows").sort_asc("/group/tag")
        };
        let oracle = data.check(false, label, &request, &limits, route).unwrap();
        assert_eq!(oracle.aggregates.len(), winners.len(), "{label}");
        let count = match used {
            0 => 64,
            60 => 4,
            _ => 32,
        };
        for (row, &key) in oracle.aggregates.iter().zip(winners) {
            let group = match (strings_only, key) {
                (false, 0) => json!({}),
                (false, 1) => json!({"tag":null}),
                _ => json!({"tag":format!("g{key:02}")}),
            };
            assert_eq!(
                row,
                &json!({"group":group,"values":{"rows":count}}),
                "{label}"
            );
        }
        let source = ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        };
        let execute =
            |q: &QueryRequest, cap: &Limits| data.indexes.execute_fixture(&data.rows, q, cap);
        // Even a five-row page cannot hide a group outside the budget.
        let tight = Limits {
            max_query_groups: 4 + used - 1,
            ..limits.clone()
        };
        for (component, scope) in [
            (CountOrdinal, "only_query"),
            (CountPartition, "partition_query"),
            (Counts, "query"),
        ] {
            for rust in [false, true] {
                component.with_rust(rust, || {
                    PATH.set(Path::Other);
                    DECISION.set(None);
                    assert_eq!(execute(&request, &limits).unwrap(), oracle, "{label}");
                    assert_eq!(PATH.get(), route, "{label}");
                    assert_eq!(DECISION.get(), Some((used, partition)), "{label} {scope}");
                    let err = execute(&request, &tight).unwrap_err();
                    assert_eq!(err.code, ErrorCode::ResourceExhausted);
                    assert_eq!(err.message, "query group budget exceeded", "{label}");

                    PATH.set(Path::Other);
                    let mut memory = query_memory();
                    let error = data
                        .indexes
                        .execute_with_cancellation(
                            &source,
                            &request,
                            &limits,
                            &QueryCancellation::after_checks(640),
                            &mut memory,
                        )
                        .map_err(ReadFailure::into_query_error)
                        .unwrap_err();
                    assert_eq!(PATH.get(), route, "{label}");
                    assert_eq!(error.message, "query work cancelled");
                    assert_eq!(memory.live_bytes(), 0);
                });
            }
            if timed {
                component.compare(
                    &format!("ordinal_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    4,
                    |q| execute(q, &limits).unwrap(),
                );
            }
        }
    }
}

#[test]
fn ranked_bins_partition_only_above_the_page_limit() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode deferred ordinal collection and partition in grouped queries"]
fn bench_makoto_ordinal_queries() {
    queries(true);
}
