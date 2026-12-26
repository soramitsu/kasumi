//! Compare the three counting operations independently on real resident
//! queries. The first eight mixed seeds alternate missing and null, so
//! both groups must combine several seed counts with later bin entries.
use super::{
    Aggregation, ErrorCode, Filter, Fixture, FixtureQueries, Limits, PATH, Path, QueryCancellation,
    QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json, pending_document_mut,
    query_memory, schedule::Trace,
};
use crate::paired_bench::{CountBin, CountMixed, CountRun, Counts};

fn queries(timed: bool) {
    let mut mixed = Fixture::new(false);
    let docs = &mut mixed.rows.get_mut("orders").unwrap().documents;
    for slot in 0usize..8 {
        let doc = pending_document_mut(docs.get_mut(&format!("{:04}", slot * 32)).unwrap());
        doc.body = if slot.is_multiple_of(2) {
            json!({"bucket":0})
        } else {
            json!({"bucket":0, "tag":null})
        };
    }
    mixed.indexes = QueryIndexes::build_fixture(&mixed.rows).unwrap();
    let clustered = Fixture::new(true);

    let page = |end: usize| {
        QueryRequest::new("orders")
            .filter(Filter::new().gte("/bucket", 0).lt("/bucket", end))
            .group_by(["/tag"])
            .aggregate("rows", Aggregation::count())
    };
    let aliases = |end| {
        page(end)
            .aggregate("also", Aggregation::count())
            .aggregate("total", Aggregation::count())
            .aggregate("again", Aggregation::count())
    };
    let top = |end| {
        aliases(end)
            .sort_desc("/values/total")
            .sort_asc("/group/tag")
            .limit(5)
    };
    let bottom = aliases(32)
        .sort_asc("/values/again")
        .sort_desc("/group/tag")
        .limit(5);
    let by_key = Path::Bins { ranked: false };
    let ranked = Path::Bins { ranked: true };
    for (name, data, request, route) in [
        ("plain", &mixed, page(32), by_key),
        ("aliases", &mixed, aliases(32), by_key),
        ("top", &mixed, top(32), ranked),
        ("bottom", &mixed, bottom, ranked),
        ("clustered", &clustered, aliases(32), Path::Runs),
        ("short", &mixed, top(2), Path::Runs),
    ] {
        let limits = Limits {
            max_query_candidates: 256,
            max_query_groups: 256,
            ..Limits::default()
        };
        let oracle = data.check(false, name, &request, &limits, route).unwrap();
        // The ranked page includes deferred winners outside the eight seeds.
        // With just two postings, the second posting is counted by add_seed
        // in global ID order without a bin dictionary.
        let expected: Vec<(usize, usize)> = match name {
            "top" => vec![(0, 11), (1, 11), (24, 9), (25, 9), (26, 9)],
            "bottom" => (16..=20).rev().map(|key| (key, 7)).collect(),
            "short" => vec![(1, 5), (0, 4), (2, 1), (3, 1), (4, 1)],
            "clustered" => (0..32).map(|key| (key, 8)).collect(),
            _ => (0..32)
                .map(|key| {
                    let count = match key {
                        0 | 1 => 11,
                        2..=7 | 15..=20 => 7,
                        24..=29 => 9,
                        _ => 8,
                    };
                    (key, count)
                })
                .collect(),
        };
        assert_eq!(oracle.aggregates.len(), expected.len(), "{name}");
        for (row, (key, n)) in oracle.aggregates.iter().zip(expected) {
            let group = match key {
                0 => json!({}),
                1 => json!({"tag":null}),
                _ => json!({"tag":format!("g{key:02}")}),
            };
            assert_eq!(row["group"], group, "{name}");
            let values = if name == "plain" {
                json!({"rows":n})
            } else {
                json!({"rows":n,"also":n,"total":n,"again":n})
            };
            assert_eq!(row["values"], values, "{name}");
        }
        let source = Trace {
            resident: ResidentSource {
                collection: &data.rows["orders"],
                indexes: &data.indexes,
            },
            reads: Default::default(),
        };
        let reads: Vec<usize> = match name {
            "clustered" => (0..32).collect(),
            "short" => (0..2)
                .flat_map(|bucket| (0..8).map(move |i| bucket + 32 * i))
                .collect(),
            _ => (0..256)
                .step_by(32)
                .chain((0usize..256).filter(|id| !id.is_multiple_of(32)))
                .collect(),
        };
        let tight = Limits {
            max_query_groups: if name == "short" { 8 } else { 31 },
            ..limits.clone()
        };
        let execute =
            |q: &QueryRequest, cap: &Limits| data.indexes.execute_fixture(&data.rows, q, cap);
        for (component, label) in [
            (CountRun, "run_query"),
            (CountBin, "bin_query"),
            (CountMixed, "mixed_query"),
            (Counts, "query"),
        ] {
            if route == Path::Runs && matches!(component, CountBin | CountMixed) {
                continue;
            }
            for rust in [false, true] {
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
                    assert_eq!(result, oracle, "{name} {label}");
                    assert_eq!(PATH.get(), route, "{name}");
                    assert_eq!(source.reads.take(), reads, "{name}");
                    let err = execute(&request, &tight).unwrap_err();
                    assert_eq!(err.code, ErrorCode::ResourceExhausted);
                    assert_eq!(err.message, "query group budget exceeded", "{name}");
                    if name != "short" {
                        PATH.set(Path::Other);
                        let mut memory = query_memory();
                        let checks = if route == Path::Runs { 128 } else { 640 };
                        let error = data
                            .indexes
                            .execute_with_cancellation(
                                &source.resident,
                                &request,
                                &limits,
                                &QueryCancellation::after_checks(checks),
                                &mut memory,
                            )
                            .map_err(ReadFailure::into_query_error)
                            .unwrap_err();
                        assert_eq!(PATH.get(), route, "{name}");
                        assert_eq!(error.message, "query work cancelled");
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed {
                component.compare(
                    &format!("totals_{label}_{name}"),
                    std::slice::from_ref(&request),
                    4,
                    |q| execute(q, &limits).unwrap(),
                );
            }
        }
    }
}

#[test]
fn totals_preserve_aliases_ranked_winners_and_limits() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode checked run totals and string bins in grouped queries"]
fn bench_makoto_totals_queries() {
    queries(true);
}
