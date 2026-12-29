//! Time the complete resident query. Check the route outside the measured
//! batches so a change to the planner cannot silently benchmark a different path.
use super::super::{FORCE, Force};
use crate::{
    QueryCancellation, QueryIndexes, ReadFailure,
    paired_bench::Counts,
    source_test_utils::{
        FixtureQueries, ResidentSource, pending, pending_document_mut, query_memory,
    },
};
use kasumi_types::{
    Aggregation, CollectionState, Document, ErrorCode, Filter, Limits, QueryRequest, QueryResponse,
    Result,
};
use serde_json::json;
use std::{cell::Cell, collections::BTreeMap};

mod boolean;
mod candidate;
mod card;
mod conjunct;
mod coverage;
mod estimate;
mod leaf;
mod matched;
mod narrow;
mod ordinal;
mod posting;
mod probe;
mod range;
mod refill;
mod row;
mod runpage;
mod sample;
mod schedule;
mod sparse;
mod stored;
mod totals;

pub(in crate::group_counts) use ordinal::observed_ordinals;
pub(in crate::group_counts) use runpage::observed_page;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    Other,
    Runs,
    Bins { ranked: bool },
}

thread_local! {
    static PATH: Cell<Path> = const { Cell::new(Path::Other) };
}

pub(in crate::group_counts) fn entered_runs() {
    PATH.set(Path::Runs);
}

pub(in crate::group_counts) fn entered_bins(ranked: bool) {
    PATH.set(Path::Bins { ranked });
}

struct Fixture {
    rows: BTreeMap<String, CollectionState>,
    indexes: QueryIndexes,
}

impl Fixture {
    fn new(clustered: bool) -> Self {
        let definition = serde_json::from_value::<kasumi_types::CollectionDefinition>(json!({
            "name":"orders", "schema":{"type":"object"}, "retention_class":"operational",
            "write_mode":"mutable", "strict_read_audit":false,
            "indexes":[
                {"name":"bucket","fields":[{"path":"/bucket","kind":"number"}]},
                {"name":"tag","fields":[{"path":"/tag","kind":"string"}]}
            ]
        }))
        .unwrap();
        // The first 32 filter postings select 256 interleaved IDs. Each
        // posting has either eight equal keys or eight different keys.
        let documents = (0..4096)
            .map(|i| {
                let bucket = i / 256 * 32 + i % 32;
                let group = if clustered {
                    i % 32
                } else if (15..=20).contains(&i) {
                    // Six groups with seven hits and six with nine. The
                    // fifth-place ties are outside the first eight seeds.
                    i + 9
                } else {
                    (i % 32 + i / 32) % 32
                };
                let mut body = json!({"bucket":bucket});
                match group {
                    0 => {}
                    1 => body["tag"] = json!(null),
                    _ => body["tag"] = json!(format!("g{group:02}")),
                }
                let id = format!("{i:04}");
                (
                    id.clone(),
                    pending(Document {
                        id,
                        version: 1,
                        body,
                    }),
                )
            })
            .collect();
        let rows = BTreeMap::from([(
            "orders".into(),
            CollectionState {
                definition: definition.into(),
                documents,
                data_epoch: 1,
                archived_documents: Default::default(),
                archived_document_bytes: 0,
            },
        )]);
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        Self { rows, indexes }
    }

    fn check(
        &self,
        timed: bool,
        label: &str,
        request: &QueryRequest,
        limits: &Limits,
        expected: Path,
    ) -> Result<QueryResponse> {
        let execute = |q: &QueryRequest| self.indexes.execute_fixture(&self.rows, q, limits);
        PATH.set(Path::Other);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(request);
        FORCE.set(previous);
        assert_eq!(PATH.get(), Path::Other);
        for rust in [false, true] {
            PATH.set(Path::Other);
            assert_eq!(
                Counts.with_rust(rust, || execute(request)),
                oracle,
                "{label}"
            );
            assert_eq!(PATH.get(), expected, "{label}");
        }
        if timed {
            Counts.compare(
                &format!("cost_query_runs_{label}"),
                std::slice::from_ref(request),
                4,
                |q| execute(q),
            );
        }
        oracle
    }
}

fn pages(timed: bool) {
    let mut data = Fixture::new(false);
    let limits = Limits {
        max_query_candidates: 256,
        max_query_groups: 256,
        ..Limits::default()
    };
    let range = |end: i32| {
        QueryRequest::new("orders")
            .filter(Filter::new().gte("/bucket", 0).lt("/bucket", end))
            .group_by(["/tag"])
            .aggregate("rows", Aggregation::count())
    };
    let ranked = Path::Bins { ranked: true };
    let by_key = Path::Bins { ranked: false };
    let page = range(32);
    let keys = data
        .check(timed, "keys", &page, &limits, by_key)
        .unwrap()
        .aggregates;
    assert_eq!(keys.len(), 32);
    assert_eq!(keys[0], json!({"group":{}, "values":{"rows":8}}));
    assert_eq!(keys[1], json!({"group":{"tag":null}, "values":{"rows":8}}));
    let reverse = page.clone().sort_desc("/group/tag");
    let reversed = data
        .check(timed, "reverse", &reverse, &limits, by_key)
        .unwrap();
    assert!(keys.iter().rev().eq(&reversed.aggregates));

    let top = page
        .clone()
        .sort_desc("/values/rows")
        .sort_asc("/group/tag")
        .limit(5);
    let bottom = page
        .sort_asc("/values/rows")
        .sort_desc("/group/tag")
        .limit(5);
    for (label, query, tags, count) in [
        ("top", &top, [24, 25, 26, 27, 28], 9),
        ("bottom", &bottom, [20, 19, 18, 17, 16], 7),
    ] {
        let result = data.check(timed, label, query, &limits, ranked).unwrap();
        assert_eq!(
            result.aggregates,
            tags.map(|i| json!({"group":{"tag":format!("g{i}")},"values":{"rows":count}}))
        );
    }
    // Only eight candidates remain after the sample, below the ranked
    // threshold of 16. Clustered postings never need to resume in ID order.
    let short = range(2).sort_desc("/values/rows").limit(5);
    data.check(timed, "short", &short, &limits, Path::Runs)
        .unwrap();
    let clustered = Fixture::new(true);
    let result = clustered
        .check(timed, "clustered", &bottom, &limits, Path::Runs)
        .unwrap();
    assert_eq!(
        result.aggregates[0],
        json!({"group":{"tag":"g31"},"values":{"rows":8}})
    );

    // A limit on the output cannot hide an extra group. At these caps
    // the full candidate count no longer certifies safe rank pruning.
    let exact = Limits {
        max_query_groups: 32,
        ..limits.clone()
    };
    data.check(timed, "exact", &top, &exact, by_key).unwrap();
    let tight = Limits {
        max_query_groups: 31,
        ..exact
    };
    let error = data
        .check(timed, "exhausted", &top, &tight, by_key)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ResourceExhausted);
    assert_eq!(error.message, "query group budget exceeded");
    let bytes = Limits {
        max_result_bytes: 1,
        ..limits.clone()
    };
    let error = data
        .check(false, "bytes", &top, &bytes, ranked)
        .unwrap_err();
    assert_eq!(error.message, "query result byte budget exceeded");

    for rust in [false, true] {
        PATH.set(Path::Other);
        let mut memory = query_memory();
        let source = ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        };
        let error = Counts.with_rust(rust, || {
            data.indexes
                .execute_with_cancellation(
                    &source,
                    &top,
                    &limits,
                    &QueryCancellation::after_checks(640),
                    &mut memory,
                )
                .map_err(ReadFailure::into_query_error)
                .unwrap_err()
        });
        assert_eq!(PATH.get(), ranked);
        assert_eq!(error.message, "query work cancelled");
        assert_eq!(memory.live_bytes(), 0);
    }

    // Model a loan outside the grouping dictionary. The range index is
    // unchanged and every altered row follows the seed sample.
    let docs = &mut data.rows.get_mut("orders").unwrap().documents;
    for i in 8..20 {
        pending_document_mut(docs.get_mut(&format!("{i:04}")).unwrap()).body["tag"] = json!("東京");
    }
    let result = data.check(timed, "unknown", &top, &limits, ranked).unwrap();
    assert_eq!(
        result.aggregates[0],
        json!({"group":{"tag":"東京"},"values":{"rows":12}})
    );
}

#[test]
fn ordered_runs_match_document_walk_and_preserve_budgets() {
    pages(false);
}

#[test]
#[ignore = "paired release-mode ordered grouped-count pages"]
fn bench_makoto_ordered_pages() {
    pages(true);
}
