use crate::group_counts::{FORCE, Force};
use crate::source_test_utils::{
    FixtureQueries, ResidentSource, pending, pending_document_mut, query_memory,
};
use crate::*;
use serde_json::json;
use std::{cell::Cell, convert::Infallible};

mod bench;

type Rows = BTreeMap<String, CollectionState>;

fn fixture(bodies: impl IntoIterator<Item = Value>) -> Rows {
    let definition: CollectionDefinition = serde_json::from_value(json!({
        "name":"docs", "schema":{"type":"object"}, "write_mode":"mutable",
        "retention_class":"operational", "strict_read_audit":false,
        "indexes":[
            {"name":"seq","unique":true,"fields":[{"path":"/seq","kind":"number"}]},
            {"name":"pair","unique":true,"fields":[
                {"path":"/bucket","kind":"string"},{"path":"/n","kind":"number"}
            ]},
            {"name":"fields","fields":[
                {"path":"/d","kind":"decimal"},{"path":"/enabled","kind":"boolean"},
                {"path":"/tags","kind":"string_array"},{"path":"/codes","kind":"number_array"}
            ]}
        ]
    }))
    .unwrap();
    let documents = bodies
        .into_iter()
        .enumerate()
        .map(|(i, body)| {
            let id = format!("d{i:05}");
            (
                id.clone(),
                pending(Document {
                    id,
                    body,
                    version: 1,
                }),
            )
        })
        .collect();
    BTreeMap::from([(
        "docs".into(),
        CollectionState {
            definition: definition.into(),
            documents,
            data_epoch: 1,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
        },
    )])
}

fn documents<T>(run: impl FnOnce() -> T) -> T {
    let previous = FORCE.replace(Some(Force::Documents));
    let result = run();
    FORCE.set(previous);
    result
}

struct Counted<'a> {
    source: ResidentSource<'a>,
    reads: Cell<usize>,
}

impl CollectionRecords for Counted<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.source.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.source.definition()
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.source.visit_records(lend)
    }
}

impl DocumentSource for Counted<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.source.indexes()
    }
    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        token: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.reads.set(self.reads.get() + 1);
        self.source.with_record(id, version, token, lend)
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        token: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.source.header_after(after, token, lend)
    }
}

fn compare(
    indexes: &QueryIndexes,
    rows: &Rows,
    query: &QueryRequest,
    reads: usize,
) -> QueryResponse {
    let source = Counted {
        source: ResidentSource {
            collection: &rows["docs"],
            indexes,
        },
        reads: Cell::new(0),
    };
    let run = || {
        indexes
            .execute(&source, query, &Limits::default(), &mut query_memory())
            .unwrap()
    };
    let result = run();
    assert_eq!(source.reads.replace(0), reads);
    let reference = documents(run);
    if query.filter.is_all() {
        assert_eq!(
            source.reads.get(),
            indexes.collections["docs"].structured.ids.len()
        );
    }
    assert_eq!(
        serde_json::to_vec(&result).unwrap(),
        serde_json::to_vec(&reference).unwrap()
    );
    result
}

#[test]
fn sparse_compound_components_and_arrays_survive_updates() {
    let rows = fixture([
        json!({"bucket":"x","n":-12,"d":"1.2300","enabled":false,"tags":["x","x","y"],"codes":[]}),
        json!({"n":5,"d":"-1.20e3","tags":[],"codes":[1,1]}),
        json!({"n":null,"d":null,"enabled":null,"tags":null,"codes":null}),
        json!({}),
    ]);
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let query = QueryRequest::new("docs")
        .aggregate("rows", Aggregation::count())
        .aggregate("numbers", Aggregation::count_of("/n"))
        .aggregate("flags", Aggregation::count_of("/enabled"))
        .aggregate("strings", Aggregation::count_of("/tags"))
        .aggregate("arrays", Aggregation::count_of("/codes"))
        .aggregate("low", Aggregation::min("/n"))
        .aggregate("high", Aggregation::max("/n"))
        .aggregate("least", Aggregation::min("/d"))
        .aggregate("greatest", Aggregation::max("/d"));
    let result = compare(&indexes, &rows, &query, 0);
    assert_eq!(
        result.aggregates[0]["values"],
        json!({
            "rows":4,"numbers":2,"flags":1,"strings":2,"arrays":2,
            "low":-12,"high":5,"least":"-1200","greatest":"1.23"
        })
    );

    let mut next = rows.clone();
    let docs = &mut next.get_mut("docs").unwrap().documents;
    docs.remove("d00000");
    pending_document_mut(docs.get_mut("d00002").unwrap()).body = json!({"n":27,"codes":[]});
    let changed = BTreeMap::from([(
        "docs".into(),
        BTreeSet::from(["d00000".into(), "d00002".into()]),
    )]);
    let updated = indexes.update_fixture(&rows, &next, &changed).unwrap();
    let result = compare(&updated, &next, &query, 0);
    assert_eq!(
        result.aggregates[0]["values"],
        json!({
            "rows":3,"numbers":2,"flags":0,"strings":1,"arrays":2,
            "low":5,"high":27,"least":"-1200","greatest":"-1200"
        })
    );
}

#[test]
fn repeated_values_keep_exact_totals_and_round_each_average_independently() {
    let rows = fixture((0..48).map(|i| match i % 6 {
        0 => json!({"n":2,"d":"1e900"}),
        1 => json!({"n":2.0,"d":"-1e900"}),
        2 => json!({"n":2,"d":"9007199254740993.2500"}),
        3 => json!({"n":4,"d":"9007199254740993.25"}),
        4 => json!({"n":null,"d":null}),
        _ => json!({}),
    }));
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let query = QueryRequest::new("docs")
        .aggregate("nearest", Aggregation::avg("/n", 0))
        .aggregate("tenths", Aggregation::avg("/n", 1))
        .aggregate("total", Aggregation::sum("/n"))
        .aggregate("sum", Aggregation::sum("/d"))
        .aggregate("mean", Aggregation::avg("/d", 1000))
        .sort_desc("/values/mean")
        .limit(1);
    let result = compare(&indexes, &rows, &query, 0);
    assert_eq!(
        result.aggregates[0]["values"],
        json!({
            "nearest":2,"tenths":2.5,"total":80,"sum":"144115188075855892","mean":"4503599627370496.625"
        })
    );
}

#[test]
fn empty_and_all_absent_inputs_produce_one_group() {
    let query = QueryRequest::new("docs")
        .aggregate("count", Aggregation::count_of("/n"))
        .aggregate("min", Aggregation::min("/d"))
        .aggregate("max", Aggregation::max("/n"))
        .aggregate("sum", Aggregation::sum("/d"))
        .aggregate("avg", Aggregation::avg("/n", 2));
    for size in [0, 16] {
        let rows = fixture((0..size).map(|i| {
            if i % 2 == 0 {
                json!({})
            } else {
                json!({"n":null,"d":null})
            }
        }));
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let result = compare(&indexes, &rows, &query, 0);
        assert_eq!(
            result.aggregates,
            [json!({"group":{},"values":{
                "count":0,"min":null,"max":null,"sum":"0","avg":null
            }})]
        );
    }
}

#[test]
fn archivable_aggregates_still_visit_the_selected_records() {
    let mut rows = fixture([json!({"n":1}), json!({"n":3})]);
    let definition = Arc::make_mut(&mut rows.get_mut("docs").unwrap().definition);
    definition.retention_class = CollectionRetentionClass::ArchivableHistory;
    definition.write_mode = CollectionWriteMode::AppendOnly;
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let query = QueryRequest::new("docs").aggregate("maximum", Aggregation::max("/n"));
    compare(&indexes, &rows, &query, 2);
}

#[test]
fn ineligible_queries_keep_the_scan_and_validation() {
    let rows = fixture((0..32).map(|i| json!({"seq":i,"n":i%2,"other":"text"})));
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let query = QueryRequest::new("docs")
        .aggregate("count", Aggregation::count_of("/seq"))
        .aggregate("max", Aggregation::max("/seq"));
    compare(
        &indexes,
        &rows,
        &query.clone().filter(Filter::new().lt("/seq", 3)),
        3,
    );
    compare(&indexes, &rows, &query.clone().group_by(["/n"]), 32);
    compare(
        &indexes,
        &rows,
        &query.clone().aggregate("total", Aggregation::sum("/seq")),
        32,
    );
    let mixed = query
        .clone()
        .allow_scan()
        .aggregate("other", Aggregation::count_of("/other"));
    compare(&indexes, &rows, &mixed, 32);
    for invalid in [
        query
            .clone()
            .allow_scan()
            .aggregate("bad", Aggregation::sum("/other")),
        query.clone().aggregate("bad", Aggregation::min("/codes")),
        query.clone().aggregate("bad", Aggregation::avg("/n", 1001)),
    ] {
        let run = || indexes.execute_fixture(&rows, &invalid, &Limits::default());
        let error = run().unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
        assert_eq!(error, documents(run).unwrap_err());
    }

    // A seek projection retains /seq postings without the ID or presence root.
    let projection = indexes.published_seek_projection("docs").unwrap();
    let result = compare(&projection, &rows, &query, 0);
    assert_eq!(
        result.aggregates[0]["values"],
        json!({"count":0,"max":null})
    );

    // Even with all candidate IDs, incomplete presence cannot answer a
    // count. The whole request must fall back before changing either result.
    let mut partial = indexes.for_query_collection("docs").unwrap();
    let collection = Arc::make_mut(partial.collections.get_mut("docs").unwrap());
    collection
        .structured
        .fields
        .get_mut("/seq")
        .unwrap()
        .present
        .clear();
    compare(&partial, &rows, &query, 32);
}

#[test]
fn budgets_and_cancellation_apply_before_and_during_posting_walks() {
    let rows = fixture((0..256).map(|i| json!({"n":i%64})));
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let query = QueryRequest::new("docs").aggregate("total", Aggregation::sum("/n"));
    compare(&indexes, &rows, &query, 0);
    for limits in [
        Limits {
            max_query_candidates: 255,
            ..Limits::default()
        },
        Limits {
            max_query_groups: 0,
            ..Limits::default()
        },
        Limits {
            max_result_bytes: 1,
            ..Limits::default()
        },
    ] {
        let run = || indexes.execute_fixture(&rows, &query, &limits);
        let error = run().unwrap_err();
        assert_eq!(error.code, ErrorCode::ResourceExhausted);
        assert_eq!(error, documents(run).unwrap_err());
    }
    let source = ResidentSource {
        collection: &rows["docs"],
        indexes: &indexes,
    };
    let mut memory = query_memory();
    let error = indexes
        .execute_with_cancellation(
            &source,
            &query,
            &Limits::default(),
            &QueryCancellation::after_checks(24),
            &mut memory,
        )
        .unwrap_err()
        .into_query_error();
    assert_eq!(error.message, "query work cancelled");
    assert_eq!(memory.live_bytes(), 0);

    // One iterator allowance covers both plans. A denial must still unwind.
    let mut reference = query_memory();
    documents(|| indexes.execute(&source, &query, &Limits::default(), &mut reference)).unwrap();
    let mut planned = query_memory();
    indexes
        .execute(&source, &query, &Limits::default(), &mut planned)
        .unwrap();
    assert_eq!(planned.peak_bytes(), reference.peak_bytes());
    assert_eq!(planned.live_bytes(), reference.live_bytes());
    struct Cap(u64);
    impl QueryWorkspace for Cap {
        fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
            if bytes > self.0 {
                return Err(exhausted("aggregate workspace denied"));
            }
            Ok(())
        }
    }
    let mut denied = QueryMemory::empty(Cap(planned.peak_bytes() - 1));
    let error = indexes
        .execute(&source, &query, &Limits::default(), &mut denied)
        .unwrap_err()
        .into_query_error();
    assert_eq!(error.message, "aggregate workspace denied");
    assert_eq!(denied.live_bytes(), 0);
}
