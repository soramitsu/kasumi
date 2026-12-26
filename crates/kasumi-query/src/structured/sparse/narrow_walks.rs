//! Exercise the indexed range leaf after a preceding conjunct has narrowed the IDs.
use super::take_narrow;
use crate::{
    CollectionRecords, DocumentSource, Header, QueryCancellation, QueryIndexes, QueryMemory,
    ReadFailure, ReadResult, Record, SourceIdentity,
    paired_bench::{CountNarrowCutoff, CountNarrowEstimate, Counts, compare},
    source_test_utils::{FixtureQueries, FixtureWorkspace, ResidentSource, pending},
    structured::{IdSet, Node, Structured, Test, prepared_leaves_for_test},
};
use kasumi_types::{
    ArchivedDocument, CollectionDefinition, CollectionState, Document, ErrorCode, Result,
};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap, convert::Infallible, ops::Bound};

const CUTOFF: u8 = 1;
const ESTIMATE: u8 = 2;

// The recorder is only used in the correctness pass. Time ResidentSource directly.
struct Trace<'a> {
    source: &'a ResidentSource<'a>,
    reads: RefCell<Vec<usize>>,
}

impl CollectionRecords for Trace<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.source.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.source.definition()
    }
    fn visit_records(
        &self,
        _: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        unreachable!()
    }
}

impl DocumentSource for Trace<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.source.indexes()
    }
    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        assert_eq!(version, None);
        self.reads.borrow_mut().push(id.parse().unwrap());
        self.source.with_record(id, version, cancellation, lend)
    }
    fn header_after<T>(
        &self,
        _: Option<&str>,
        _: &QueryCancellation,
        _: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        unreachable!()
    }
}

#[derive(Clone, Copy)]
enum Storage {
    Live,
    Archived,
    Mixed,
}

fn fixture(rows: usize, storage: Storage) -> (CollectionState, QueryIndexes) {
    let definition = serde_json::from_value::<CollectionDefinition>(json!({
        "name":"orders", "schema":{"type":"object"}, "retention_class":"operational",
        "write_mode":"mutable", "strict_read_audit":false,
        "indexes":[{"name":"serial","fields":[{"path":"/serial","kind":"number"}]}]
    }))
    .unwrap();
    let mut collection = CollectionState {
        definition: definition.into(),
        data_epoch: 1,
        documents: Default::default(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    };
    for i in 0..rows {
        let id = format!("{i:03}");
        if matches!(storage, Storage::Archived)
            || matches!(storage, Storage::Mixed) && i.is_multiple_of(2)
        {
            let archived = ArchivedDocument {
                version: 1,
                archive_id: "archive".into(),
                chunk_index: i,
                document_sha256: "digest".into(),
                document_bytes: 64,
                indexed_fields: BTreeMap::from([("/serial".into(), json!(i))]),
            };
            collection.archived_document_bytes += archived.document_bytes;
            collection.archived_documents.insert(id, archived.into());
        } else {
            let document = Document {
                id: id.clone(),
                version: 1,
                body: json!({"serial":i}),
            };
            collection.documents.insert(id, pending(document));
        }
    }
    let indexes =
        QueryIndexes::build_fixture(&BTreeMap::from([("orders".into(), collection.clone())]))
            .unwrap();
    (collection, indexes)
}

fn range<'a>(path: &'a str, upper: &'a Value) -> Node<'a> {
    Node::Leaf {
        path,
        test: Test::Range {
            lower: Bound::Unbounded,
            upper: Bound::Excluded(upper),
        },
    }
}

struct Walk<'a> {
    tree: &'a Structured,
    node: Node<'a>,
    survivors: &'a IdSet,
}

impl Walk<'_> {
    fn collect(
        &self,
        source: &impl DocumentSource<Failure = Infallible>,
        token: &QueryCancellation,
        allow_index_reads: bool,
    ) -> Result<IdSet> {
        let mut memory = QueryMemory::empty(FixtureWorkspace);
        self.tree
            .candidates(
                source,
                &self.node,
                self.survivors,
                true,
                false,
                allow_index_reads,
                self.survivors.len(),
                token,
                &mut memory,
            )
            .map_err(ReadFailure::into_query_error)
    }

    fn check(&self, label: &str, source: &ResidentSource<'_>, mask: u8, end: usize) {
        let trace = Trace {
            source,
            reads: RefCell::default(),
        };
        let expected: IdSet = self
            .survivors
            .iter()
            .filter(|id| id.parse::<usize>().unwrap() < end)
            .cloned()
            .collect();
        let n = self.survivors.len();
        let direct = mask & ESTIMATE != 0 && end > n;
        // Each value has a single posting. Once the running count exceeds
        // the budget the estimator returns the entire collection size.
        let total = self.tree.ids.len();
        assert_eq!(
            self.tree.estimate(&self.node, total, n, true).unwrap(),
            Some(if end > n { total } else { end }),
            "{label}"
        );
        let reads: Vec<usize> = if direct {
            self.survivors
                .iter()
                .map(|id| id.parse().unwrap())
                .collect()
        } else {
            vec![]
        };
        // Entry costs one poll. ResidentSource polls three times per read,
        // and the callback and prepared predicate each poll once. The
        // posting path instead polls once for every singleton visited.
        let polls = 1 + if direct { 5 * n } else { end };
        let _ = take_narrow();
        let prepared = prepared_leaves_for_test();
        let token = QueryCancellation::after_checks(polls);
        assert_eq!(
            self.collect(&trace, &token, true).unwrap(),
            expected,
            "{label}"
        );
        assert_eq!(take_narrow(), mask, "{label}");
        assert_eq!(
            prepared_leaves_for_test() - prepared,
            usize::from(direct),
            "{label}"
        );
        assert_eq!(trace.reads.take(), reads, "{label}");
        assert!(token.check().is_err(), "{label}");
        // At each interruption only the corresponding prefix may have
        // reached the source, including the call checking cancellation.
        for checks in 0..polls {
            let stop = QueryCancellation::after_checks(checks);
            let error = self.collect(&trace, &stop, true).unwrap_err();
            assert_eq!(error.message, "query work cancelled", "{label} {checks}");
            assert_eq!(take_narrow(), if checks == 0 { 0 } else { mask }, "{label}");
            let attempted = if direct { checks.div_ceil(5) } else { 0 };
            assert_eq!(trace.reads.take(), reads[..attempted], "{label} {checks}");
        }
        // Denying index reads forces posting lookup even for archived IDs.
        assert_eq!(
            self.collect(&trace, &QueryCancellation::default(), false)
                .unwrap(),
            expected,
            "{label}"
        );
        assert_eq!(take_narrow(), 0, "{label}");
        assert!(trace.reads.take().is_empty(), "{label}");
    }
}

fn run(timed: bool) {
    use Storage::{Archived, Live, Mixed};
    let token = QueryCancellation::default();
    // One ascending serial per document, selected by the half-open range [0,end).
    for (label, rows, ids, end, storage) in [
        ("below", 64, 0..7, 32, Live),
        ("tie", 64, 0..8, 32, Live),
        ("above", 64, 0..9, 32, Live),
        ("round", 65, 0..8, 32, Live),
        ("smaller", 64, 0..7, 6, Live),
        ("equal", 64, 0..7, 7, Live),
        ("larger", 64, 0..7, 8, Live),
        ("miss", 64, 0..7, 0, Live),
        ("empty", 64, 0..0, 32, Live),
        ("live", 64, 29..36, 32, Live),
        ("archived", 64, 29..36, 32, Archived),
        ("mixed", 64, 29..36, 32, Mixed),
    ] {
        let (collection, indexes) = fixture(rows, storage);
        let source = ResidentSource {
            collection: &collection,
            indexes: &indexes,
        };
        let tree = &indexes.collections["orders"].structured;
        let survivors = tree
            .ids
            .iter()
            .skip(ids.start)
            .take(ids.len())
            .cloned()
            .collect();
        let upper = json!(end);
        let walk = Walk {
            tree,
            node: range("/serial", &upper),
            survivors: &survivors,
        };
        let mask = if rows > 8 * ids.len() {
            CUTOFF | ESTIMATE
        } else {
            CUTOFF
        };
        for (scope, component, bit) in [
            ("cutoff_walk", CountNarrowCutoff, CUTOFF),
            ("estimate_walk", CountNarrowEstimate, ESTIMATE),
            ("walk", Counts, mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || walk.check(label, &source, mask, end));
            }
            if timed {
                let execute = |walk: &Walk<'_>, rust| {
                    component.with_rust(rust, || walk.collect(&source, &token, true).unwrap())
                };
                compare(
                    &format!("narrow_{scope}_{label}"),
                    std::slice::from_ref(&walk),
                    16,
                    |w| execute(w, false),
                    |w| execute(w, true),
                );
            }
        }
    }
}

#[test]
fn narrow_ranges_preserve_ids_reads_and_cancellation() {
    run(false);
}

#[test]
fn narrow_guards_short_circuit_before_reading_records() {
    let (collection, indexes) = fixture(64, Storage::Live);
    let tree = &indexes.collections["orders"].structured;
    let subset: IdSet = tree.ids.iter().take(4).cloned().collect();
    let source = ResidentSource {
        collection: &collection,
        indexes: &indexes,
    };
    let trace = Trace {
        source: &source,
        reads: RefCell::default(),
    };
    let upper = json!(32);
    let unknown = range("/missing", &upper);
    let token = QueryCancellation::default();
    // A missing estimate belongs to an unindexed leaf. The earlier field
    // check must reject it or route it through the ordinary scan.
    assert_eq!(tree.estimate(&unknown, 64, 4, true).unwrap(), None);
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let _ = take_narrow();
            let all = Walk {
                tree,
                node: range("/serial", &upper),
                survivors: &tree.ids,
            };
            assert_eq!(all.collect(&trace, &token, true).unwrap().len(), 32);
            let eq = Walk {
                tree,
                node: Node::Leaf {
                    path: "/serial",
                    test: Test::Eq(&upper),
                },
                survivors: &subset,
            };
            assert!(eq.collect(&trace, &token, true).unwrap().is_empty());
            let missing = |scan| {
                tree.candidates(
                    &trace,
                    &unknown,
                    &subset,
                    true,
                    scan,
                    true,
                    4,
                    &token,
                    &mut QueryMemory::empty(FixtureWorkspace),
                )
                .map_err(ReadFailure::into_query_error)
            };
            assert_eq!(missing(false).unwrap_err().code, ErrorCode::IndexRequired);
            assert!(trace.reads.take().is_empty());
            assert!(missing(true).unwrap().is_empty());
            assert_eq!(trace.reads.take(), [0, 1, 2, 3]);
            assert_eq!(take_narrow(), 0);
        });
    }
}

#[test]
fn narrow_loan_checks_cancellation_before_source_corruption() {
    let (collection, indexes) = fixture(64, Storage::Live);
    let tree = &indexes.collections["orders"].structured;
    let survivors = tree.ids.iter().take(4).cloned().collect();
    let upper = json!(32);
    let walk = Walk {
        tree,
        node: range("/serial", &upper),
        survivors: &survivors,
    };
    for (wrong_id, message) in [
        (false, "index/document generation mismatch"),
        (true, "source document identity/version differs"),
    ] {
        let mut damaged = collection.clone();
        damaged.documents.remove("001");
        if wrong_id {
            damaged
                .documents
                .insert("001".into(), collection.documents["002"].clone());
        }
        let source = ResidentSource {
            collection: &damaged,
            indexes: &indexes,
        };
        let trace = Trace {
            source: &source,
            reads: RefCell::default(),
        };
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                // Entry + one good loan + two source checks precede the
                // second callback. Its own poll runs before validation.
                for (checks, text) in [(8, "query work cancelled"), (9, message)] {
                    let token = QueryCancellation::after_checks(checks);
                    let error = walk.collect(&trace, &token, true).unwrap_err();
                    assert_eq!(error.message, text);
                    if checks == 9 {
                        assert_eq!(error.code, ErrorCode::Corruption);
                    }
                    assert_eq!(trace.reads.take(), [0, 1]);
                    assert!(token.check().is_err());
                }
            });
        }
    }
}

#[test]
#[ignore = "paired release-mode prepared narrow candidate selection"]
fn bench_makoto_narrow_walks() {
    run(true);
}
