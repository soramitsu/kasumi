use crate::group_counts::{FORCE, Force};
use crate::source_test_utils::{FixtureRecords, ResidentSource, pending, query_memory};
use crate::*;
use serde_json::json;
use std::{cell::Cell, convert::Infallible};

mod bench;

fn collection(
    fields: &[(&str, ScalarType)],
    bodies: impl IntoIterator<Item = Value>,
) -> CollectionState {
    let mut definition: CollectionDefinition = serde_json::from_value(json!({
        "name":"docs", "schema":{"type":"object"}, "write_mode":"mutable",
        "retention_class":"operational", "strict_read_audit":false, "indexes":[]
    }))
    .unwrap();
    for &(path, kind) in fields {
        definition.indexes.push(IndexDefinition {
            name: format!("i{}", definition.indexes.len()),
            fields: vec![IndexField {
                path: path.into(),
                kind,
            }],
            unique: false,
            text: None,
        });
    }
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
                    version: i as u64 + 1,
                }),
            )
        })
        .collect();
    CollectionState {
        definition: definition.into(),
        documents,
        data_epoch: 0,
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    }
}

struct Source<'a> {
    rows: &'a CollectionState,
    indexes: QueryIndexes,
    reads: Cell<usize>,
    disk: Option<&'a [&'a str]>,
}
impl<'a> Source<'a> {
    fn new(rows: &'a CollectionState) -> Self {
        let indexes = QueryIndexes::build_installed_with_residency(
            [FixtureRecords { collection: rows }],
            TextResidency::Resident,
        )
        .unwrap();
        Self {
            rows,
            indexes,
            reads: Cell::new(0),
            disk: None,
        }
    }
    fn resident(&self) -> ResidentSource<'_> {
        ResidentSource {
            collection: self.rows,
            indexes: &self.indexes,
        }
    }
}
impl CollectionRecords for Source<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.rows, "fixture", "incarnation", "docs")
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.rows.definition
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.resident().visit_records(lend)
    }
}
impl DocumentSource for Source<'_> {
    fn indexes(&self) -> &QueryIndexes {
        &self.indexes
    }
    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        token: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.reads.set(self.reads.get() + 1);
        self.resident().with_record(id, version, token, lend)
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        token: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.resident().header_after(after, token, lend)
    }
    fn visit_field_posting(
        &self,
        _: usize,
        _: FieldPredicate<'_>,
        _: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        let Some(ids) = self.disk else {
            return Ok(false);
        };
        for id in ids {
            lend(id)?;
        }
        Ok(true)
    }
}

type Pinned = (String, u64, Option<f32>);
type Page = (QueryResponse, Vec<Pinned>);
const ONE: PageBound = PageBound {
    rows: 1,
    bytes: usize::MAX,
};

fn page<W: QueryWorkspace>(
    source: &Source<'_>,
    query: &QueryRequest,
    bound: PageBound,
    cap: usize,
    token: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Page> {
    let limits = Limits {
        max_query_candidates: cap,
        ..Limits::default()
    };
    source.reads.set(0);
    source
        .indexes
        .execute_page(
            source,
            query,
            &limits,
            bound,
            token,
            memory,
            |remaining, memory| {
                let mut bytes = vec_bytes::<Pinned>(remaining.len())?;
                memory.reserve(bytes)?;
                let mut pinned = Vec::with_capacity(remaining.len());
                for (id, score) in remaining {
                    token.check()?;
                    let version = source.rows.documents[id].version();
                    let claim = allocation::string_clone_bytes(id)?;
                    memory.reserve(claim)?;
                    bytes += claim;
                    pinned.push((id.to_owned(), version, score));
                }
                Ok((pinned, bytes))
            },
        )
        .map_err(ReadFailure::into_query_error)
}

// execute_in disables resident_filter under the existing test-only document
// plan. Everything else, including the source and retain callback, is identical.
fn reference<T>(run: impl FnOnce() -> T) -> T {
    let previous = FORCE.replace(Some(Force::Documents));
    let result = run();
    FORCE.set(previous);
    result
}

fn compare(source: &Source<'_>, query: &QueryRequest, reads: usize) -> Page {
    let run = || {
        page(
            source,
            query,
            ONE,
            source.rows.documents.len(),
            &Default::default(),
            &mut query_memory(),
        )
        .unwrap()
    };
    let result = run();
    assert_eq!(source.reads.get(), reads);
    assert_eq!(result, reference(run));
    result
}

#[test]
fn missing_null_exact_decimal_and_id_ties_cross_the_page_boundary() {
    let rows = collection(
        &[
            ("/d", ScalarType::Decimal),
            ("/s", ScalarType::String),
            ("/b", ScalarType::Boolean),
        ],
        [
            json!({}),
            json!({"d":null}),
            json!({"d":"10000000000000000000.100001","s":"é","b":true}),
            json!({"d":"10000000000000000000.1000010","s":"é","b":false}),
            json!({"d":"10000000000000000000.100000","s":"aa","b":true}),
            json!({"d":null}),
            json!({}),
            json!({"d":"-9","s":"東京"}),
        ],
    );
    let source = Source::new(&rows);
    let query = QueryRequest::new("docs").select(["/s"]);
    for (sorted, expected) in [
        (query.clone().sort_asc("/d"), [1, 7, 2, 6, 8, 5, 3, 4]),
        (query.clone().sort_desc("/d"), [3, 4, 5, 8, 2, 6, 1, 7]),
    ] {
        let (first, tail) = compare(&source, &sorted, 1);
        assert_eq!(first.rows[0].version, expected[0]);
        assert_eq!(
            tail.iter().map(|row| row.1).collect::<Vec<_>>(),
            expected[1..]
        );
    }
    for path in ["/s", "/b"] {
        compare(&source, &query.clone().sort_desc(path), 1);
        compare(&source, &query.clone().sort_asc(path), 1);
    }
}

#[test]
fn a_unique_index_still_orders_missing_rows_before_and_after_a_delta() {
    use crate::source_test_utils::FixtureChanges;
    let mut rows = collection(&[("/n", ScalarType::Number)], (0..4).map(|_| json!({})));
    Arc::make_mut(&mut rows.definition).indexes[0].unique = true;
    let old = Source::new(&rows);
    let query = QueryRequest::new("docs").sort_desc("/n");
    let original = compare(&old, &query, 1);
    let mut next = rows.clone();
    next.documents.remove("d00001");
    for (id, body) in [("d00000", json!({"n":null})), ("new", json!({"n":-1}))] {
        next.documents.insert(
            id.into(),
            pending(Document {
                id: id.into(),
                body,
                version: 5,
            }),
        );
    }
    let delta = FixtureChanges {
        previous: &rows,
        next: &next,
        changed: &BTreeSet::from(["d00000".into(), "d00001".into(), "new".into()]),
        indexes: &old.indexes,
    };
    let updated = Source {
        rows: &next,
        indexes: old
            .indexes
            .update::<FixtureRecords<'_>, _>([IndexUpdate::Delta(delta)])
            .unwrap(),
        reads: Cell::new(0),
        disk: None,
    };
    let (first, tail) = compare(&updated, &query, 1);
    assert_eq!(first.rows[0].id, "new");
    assert_eq!(tail[0].0, "d00000");
    assert_eq!(compare(&old, &query, 1), original);
}

#[test]
fn only_a_broad_resident_single_scalar_sort_skips_key_loans() {
    const ROWS: usize = 16;
    let mut rows = collection(
        &[
            ("/n", ScalarType::Number),
            ("/s", ScalarType::String),
            ("/a", ScalarType::NumberArray),
        ],
        (0..ROWS).map(|n| json!({"n":n,"s":"find me","u":ROWS-n,"a":[n]})),
    );
    Arc::make_mut(&mut rows.definition).indexes[1].text = Some(TextIndex {
        analyzer: Analyzer::UnicodeV1,
    });
    let mut source = Source::new(&rows);
    let query = QueryRequest::new("docs").sort_desc("/n");
    compare(&source, &query, 1);
    compare(&source, &query.clone().sort_asc("/s"), ROWS + 1);
    compare(
        &source,
        &query.clone().search(TextSearch::new("i1", "find")),
        ROWS + 1,
    );
    compare(
        &source,
        &QueryRequest::new("docs").sort_asc("/u").allow_scan(),
        ROWS + 1,
    );
    // A filter keeps the index order until it selects fewer than one row in
    // eight. Its own sort keys are then cheaper than the walk.
    let from = |n: usize| query.clone().filter(Filter::new().gte("/n", n));
    compare(&source, &from(0), 1);
    compare(&source, &from(ROWS - 2), 1);
    // A single candidate fits the whole page. The document plan copies
    // the row while reading its key, so a read count alone cannot tell
    // the plans apart. Check the exact selectivity boundary directly.
    let structured = &source.indexes.collections["docs"].structured;
    for (count, indexed) in [(1, false), (2, true)] {
        let ids = (ROWS - count..ROWS)
            .map(|n| Arc::<str>::from(format!("d{n:05}")))
            .collect();
        let ordered = super::rows(
            structured,
            &query.sort[0],
            &ids,
            &QueryCancellation::default(),
            &mut query_memory(),
        )
        .unwrap();
        assert_eq!(ordered.is_some(), indexed);
    }
    let (first, tail) = compare(&source, &from(ROWS - 1), 1);
    assert_eq!(first.rows[0].version, ROWS as u64);
    assert!(tail.is_empty());
    source.disk = Some(&["d00014", "d00015"]);
    compare(&source, &from(ROWS - 2), 1);
    source.disk = None;
    for (path, code) in [
        ("/u", ErrorCode::IndexRequired),
        ("/a", ErrorCode::InvalidArgument),
    ] {
        let request = QueryRequest::new("docs").sort_asc(path);
        assert_eq!(
            page(
                &source,
                &request,
                ONE,
                ROWS,
                &Default::default(),
                &mut query_memory()
            )
            .unwrap_err()
            .code,
            code
        );
    }
    // A partial dictionary cannot publish an incomplete cursor.
    Arc::make_mut(source.indexes.collections.get_mut("docs").unwrap())
        .structured
        .fields
        .get_mut("/n")
        .unwrap()
        .entries
        .remove(&Scalar::Number(0.into()));
    compare(&source, &query, ROWS + 1);
    // Row zero was outside the filtered result. Supply the candidates
    // independently, then remove a required posting from the sort index.
    compare(&source, &from(ROWS - 2), 1);
    source.disk = Some(&["d00014", "d00015"]);
    assert!(
        Arc::make_mut(source.indexes.collections.get_mut("docs").unwrap())
            .structured
            .fields
            .get_mut("/n")
            .unwrap()
            .entries
            .remove(&Scalar::Number(14.into()))
            .is_some()
    );
    let (first, tail) = compare(&source, &from(ROWS - 2), 3);
    assert_eq!(first.rows[0].version, 16);
    assert_eq!(tail, [("d00014".into(), 15, None)]);

    let logical = collection(&[], (0..4).map(|n| json!({"n":n})));
    let source = Source::new(&logical);
    assert!(source.indexes.collections["docs"].logical_ids.is_some());
    compare(&source, &query.allow_scan(), 5);
}

#[test]
fn an_archive_after_the_first_page_still_requires_hydration() {
    let mut rows = collection(&[("/n", ScalarType::Number)], [json!({"n":1})]);
    let definition = Arc::make_mut(&mut rows.definition);
    definition.retention_class = CollectionRetentionClass::ArchivableHistory;
    definition.write_mode = CollectionWriteMode::AppendOnly;
    rows.archived_documents.insert(
        "last".into(),
        Arc::new(ArchivedDocument {
            version: 2,
            archive_id: "cold".into(),
            chunk_index: 0,
            document_sha256: "x".repeat(64),
            document_bytes: 10,
            indexed_fields: BTreeMap::from([("/n".into(), json!(2))]),
        }),
    );
    let source = Source::new(&rows);
    let query = QueryRequest::new("docs").sort_asc("/n");
    let run = || {
        page(
            &source,
            &query,
            ONE,
            2,
            &Default::default(),
            &mut query_memory(),
        )
        .unwrap_err()
    };
    let error = run();
    assert_eq!(error.code, ErrorCode::Unavailable);
    assert_eq!(error, reference(run));
}

struct Budget(u64);
impl QueryWorkspace for Budget {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if bytes > self.0 {
            return Err(exhausted("sort fixture budget"));
        }
        Ok(())
    }
}

#[test]
fn cancellation_candidate_cap_and_workspace_stop_before_any_loans() {
    let rows = collection(
        &[("/n", ScalarType::Number)],
        (0..256).map(|_| json!({"n":1})),
    );
    let source = Source::new(&rows);
    let query = QueryRequest::new("docs").sort_desc("/n");
    let token = QueryCancellation::default();
    let mut memory = query_memory();
    let result = page(&source, &query, ONE, 256, &token, &mut memory).unwrap();
    let mut exact = QueryMemory::empty(Budget(memory.peak_bytes()));
    assert_eq!(
        result,
        page(&source, &query, ONE, 256, &token, &mut exact).unwrap()
    );
    assert_eq!(memory.live_bytes(), exact.live_bytes());

    let cancelled = QueryCancellation::after_checks(128);
    let ordered = vec_bytes::<OrderedRow<'_>>(256).unwrap();
    let baseline = 256 * 128
        + vec_bytes::<Option<ScalarType>>(1).unwrap()
        + vec_bytes::<QueryRow>(1).unwrap()
        + workspace::imbl_iterator_bytes().unwrap();
    for (cap, token, limit, message) in [
        (255, &token, u64::MAX, "query candidate budget exceeded"),
        (256, &cancelled, u64::MAX, "query work cancelled"),
        (256, &token, baseline + ordered - 1, "sort fixture budget"),
    ] {
        let mut memory = QueryMemory::empty(Budget(limit));
        let error = page(&source, &query, ONE, cap, token, &mut memory).unwrap_err();
        assert_eq!(error.code, ErrorCode::ResourceExhausted);
        assert_eq!(error.message, message);
        assert_eq!(memory.live_bytes(), 0);
        assert_eq!(source.reads.get(), 0);
    }
    assert!(cancelled.is_cancelled());
}

#[test]
fn a_denied_nested_iterator_can_still_use_document_order() {
    let rows = collection(
        &[("/b", ScalarType::Boolean)],
        (0..3).map(|_| json!({"b":true})),
    );
    let source = Source::new(&rows);
    let query = QueryRequest::new("docs").sort_asc("/b").select(["/absent"]);
    let token = QueryCancellation::default();
    let mut old = query_memory();
    let expected = reference(|| page(&source, &query, ONE, 3, &token, &mut old)).unwrap();
    let mut tight = QueryMemory::empty(Budget(old.peak_bytes()));
    assert_eq!(
        page(&source, &query, ONE, 3, &token, &mut tight).unwrap(),
        expected
    );
    assert_eq!(source.reads.get(), 4);
    assert_eq!(tight.live_bytes(), old.live_bytes());
}

#[test]
fn page_bytes_can_shorten_or_refuse_an_indexed_page() {
    let rows = collection(
        &[("/n", ScalarType::Number)],
        [3000, 2, 3000, 2]
            .into_iter()
            .enumerate()
            .map(|(n, len)| json!({"n":n,"s":"x".repeat(len)})),
    );
    let source = Source::new(&rows);
    for (sort, reads) in [(Sort::desc("/n"), 2), (Sort::asc("/n"), 1)] {
        let mut query = QueryRequest::new("docs");
        query.sort.push(sort);
        let run = || {
            page(
                &source,
                &query,
                PageBound {
                    rows: 3,
                    bytes: 1024,
                },
                4,
                &Default::default(),
                &mut query_memory(),
            )
        };
        let result = run();
        assert_eq!(source.reads.get(), reads);
        assert_eq!(result, reference(run));
        if reads == 1 {
            assert_eq!(result.unwrap_err().code, ErrorCode::ResourceExhausted);
        } else {
            let (first, tail) = result.unwrap();
            assert_eq!(first.rows.len(), 1);
            assert_eq!(tail.len(), 3);
            assert_eq!(tail[0].1, 3);
        }
    }
}
