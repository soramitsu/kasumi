//! Run complete requests on an unindexed collection through its selected
//! primary directory. Compare them with forced scans of the resident ID set.
use super::primary::{FINISH, GROW, LIST, RESIDENT, SET, UNIVERSE, take_primary};
use crate::{
    CollectionRecords, DocumentSource, Header, QueryCancellation, QueryIndexes, ReadFailure,
    ReadResult, Record, SourceIdentity,
    paired_bench::{
        Component, CountPrimaryFinish, CountPrimaryGrow, CountPrimaryList, CountPrimaryResident,
        CountPrimarySet, CountPrimaryUniverse, Counts,
    },
    source_test_utils::{FixtureQueries, ResidentSource, pending, query_memory},
};
use kasumi_types::{
    Aggregation, CollectionDefinition, CollectionState, Document, ErrorCode, Filter, Limits,
    QueryRequest, Result,
};
use serde_json::json;
use std::{cell::Cell, collections::BTreeMap, convert::Infallible};

const ROWS: usize = 512;
const COLLECT: u8 = SET | FINISH | UNIVERSE | RESIDENT;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Selected,
    /// Decline before the first ID.
    Declined,
    /// Decline after lending this many IDs.
    Partial(usize),
    /// Lend one ID twice.
    Repeated(usize),
}

struct Source<'a> {
    rows: ResidentSource<'a>,
    ids: &'a [String],
    mode: Cell<Mode>,
}

impl CollectionRecords for Source<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.rows.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.rows.definition()
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.rows.visit_records(lend)
    }
}

impl DocumentSource for Source<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.rows.indexes
    }
    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        token: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.rows.with_record(id, version, token, lend)
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        token: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.rows.header_after(after, token, lend)
    }
    fn visit_primary_ids(
        &self,
        token: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        let mode = self.mode.get();
        for (i, id) in self.ids.iter().enumerate() {
            if mode == Mode::Declined || mode == Mode::Partial(i) {
                return Ok(false);
            }
            token.check()?;
            lend(id)?;
            if mode == Mode::Repeated(i) {
                lend(id)?;
            }
        }
        Ok(true)
    }
}

fn rows() -> BTreeMap<String, CollectionState> {
    let definition: CollectionDefinition = serde_json::from_value(json!({
        "name": "docs", "schema": {"type": "object"}, "write_mode": "mutable",
        "retention_class": "operational", "strict_read_audit": false, "indexes": []
    }))
    .unwrap();
    let documents = (0..ROWS)
        .map(|i| {
            let id = format!("doc-{i:05}");
            let body = json!({"n": i, "group": i % 8});
            let document = Document {
                id: id.clone(),
                version: 1,
                body,
            };
            (id, pending(document))
        })
        .collect();
    let state = CollectionState {
        definition: definition.into(),
        documents,
        archived_documents: Default::default(),
        archived_document_bytes: 0,
        data_epoch: 1,
    };
    BTreeMap::from([("docs".into(), state)])
}

fn run(timed: bool) {
    let rows = rows();
    let build = || QueryIndexes::build_fixture(&rows).unwrap();
    // A learned scan would answer before the directory is opened.
    #[cfg(feature = "learned-scan")]
    let resident = QueryIndexes::without_learning_for_test(build);
    #[cfg(not(feature = "learned-scan"))]
    let resident = build();
    let logical = resident.with_collection_id_sources(&rows).unwrap();
    let ids: Vec<_> = rows["docs"].documents.keys().cloned().collect();
    let source = |indexes| Source {
        rows: ResidentSource {
            collection: &rows["docs"],
            indexes,
        },
        ids: &ids,
        mode: Cell::new(Mode::Selected),
    };
    let (selected, direct) = (source(&logical), source(&resident));
    let exact = Limits {
        max_query_candidates: ROWS,
        ..Limits::default()
    };
    let short = Limits {
        max_query_candidates: ROWS - 1,
        ..Limits::default()
    };
    let token = QueryCancellation::default();
    let controls: [(Component, &str, u8); 7] = [
        (CountPrimarySet, "set_", SET),
        (CountPrimaryList, "list_", LIST),
        (CountPrimaryGrow, "grow_", GROW),
        (CountPrimaryFinish, "finish_", FINISH),
        (CountPrimaryUniverse, "universe_", UNIVERSE),
        (CountPrimaryResident, "resident_", RESIDENT),
        (Counts, "", u8::MAX),
    ];

    let docs = || QueryRequest::new("docs").allow_scan();
    let count = |q: QueryRequest| q.aggregate("rows", Aggregation::count());
    let requests = [
        ("page", docs(), Mode::Selected),
        ("all", count(docs()), Mode::Selected),
        (
            "equal",
            count(docs().filter(Filter::new().eq("/group", 3))),
            Mode::Selected,
        ),
        (
            "absent",
            count(docs().filter(Filter::new().eq("/n", ROWS))),
            Mode::Selected,
        ),
        ("declined", count(docs()), Mode::Declined),
    ];
    for (label, request, mode) in &requests {
        let expected = resident
            .execute_fixture(&rows, request, &Limits::default())
            .unwrap();
        for (component, op, bit) in controls {
            if COLLECT & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let run = |limits: &Limits, mode| {
                        selected.mode.set(mode);
                        let mut memory = query_memory();
                        let _ = take_primary();
                        let result = selected
                            .indexes()
                            .execute(&selected, request, limits, &mut memory)
                            .map_err(ReadFailure::into_query_error);
                        if result.is_err() {
                            assert_eq!(memory.live_bytes(), 0, "{op}{label}");
                        }
                        (result, take_primary())
                    };
                    let (response, reached) = run(&exact, *mode);
                    assert_eq!(response.unwrap(), expected, "{op}{label}");
                    assert_eq!(reached, COLLECT, "{op}{label}");
                    let corrupt = ErrorCode::Corruption;
                    let limited = (
                        ErrorCode::ResourceExhausted,
                        "query candidate budget exceeded",
                    );
                    for (limits, mode, reached, error) in [
                        (&short, *mode, None, limited),
                        (
                            &exact,
                            Mode::Partial(1),
                            Some(COLLECT & !RESIDENT),
                            (corrupt, "partial primary directory"),
                        ),
                        (
                            &exact,
                            Mode::Partial(ROWS - 1),
                            Some(COLLECT & !RESIDENT),
                            (corrupt, "partial primary directory"),
                        ),
                        (
                            &exact,
                            Mode::Repeated(0),
                            Some(SET | UNIVERSE),
                            (corrupt, "unordered primary directory"),
                        ),
                        (
                            &exact,
                            Mode::Repeated(ROWS - 1),
                            Some(SET | UNIVERSE),
                            (corrupt, "unordered primary directory"),
                        ),
                    ] {
                        let (result, steps) = run(limits, mode);
                        let found = result.unwrap_err();
                        assert_eq!(
                            (found.code, found.message.as_str()),
                            error,
                            "{op}{label} {mode:?}"
                        );
                        if let Some(reached) = reached {
                            assert_eq!(steps, reached, "{op}{label} {mode:?}");
                        }
                    }
                });
            }
            if timed {
                selected.mode.set(*mode);
                let execute = |request: &QueryRequest| {
                    selected
                        .indexes()
                        .execute(&selected, request, &exact, &mut query_memory())
                        .unwrap()
                };
                component.compare(
                    &format!("primary_{op}query_{label}"),
                    std::slice::from_ref(request),
                    8,
                    |q| execute(q),
                );
            }
        }
    }

    // Copy every ID without evaluating a document.
    let request = QueryRequest::new("docs");
    for (label, source, mode, mask) in [
        ("ids", &direct, Mode::Selected, LIST | GROW | FINISH),
        (
            "ids_logical",
            &selected,
            Mode::Selected,
            LIST | GROW | FINISH,
        ),
        ("ids_rows", &selected, Mode::Declined, LIST | GROW | FINISH),
        (
            "ids_declined",
            &direct,
            Mode::Declined,
            FINISH | UNIVERSE | RESIDENT,
        ),
    ] {
        for (component, op, bit) in controls {
            if mask & bit == 0 {
                continue;
            }
            let list = |limits: &Limits, mode| {
                source.mode.set(mode);
                source
                    .indexes()
                    .indexed_candidate_ids(source, &request, limits, &token, &mut query_memory())
                    .map_err(ReadFailure::into_query_error)
            };
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_primary();
                    assert_eq!(list(&exact, mode).unwrap(), ids, "{op}{label}");
                    assert_eq!(take_primary(), mask, "{op}{label}");
                    for (limits, mode, message) in [
                        (&short, mode, "query candidate budget exceeded"),
                        (&exact, Mode::Partial(1), "partial primary directory"),
                        (
                            &exact,
                            Mode::Repeated(ROWS - 1),
                            "unordered primary directory",
                        ),
                    ] {
                        let error = list(limits, mode).unwrap_err();
                        assert_eq!(error.message, message, "{op}{label} {mode:?}");
                    }
                });
            }
            if timed {
                component.compare(
                    &format!("primary_{op}query_{label}"),
                    std::slice::from_ref(&mode),
                    32,
                    |&mode| list(&exact, mode),
                );
            }
        }
    }
}

#[test]
fn directory_queries_match_scans_and_report_the_first_failure() {
    run(false);
}

#[test]
#[ignore = "paired release-mode queries through the primary directory"]
fn bench_makoto_primary_queries() {
    run(true);
}
