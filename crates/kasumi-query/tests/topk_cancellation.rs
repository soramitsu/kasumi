//! Cancel queries for the best groups through the library as other crates build
//! it, without `cfg(test)`. The unit tests count checks with a token that only
//! exists there. The reservations here are those of the Rust code and hold
//! with and without `makoto-topk`.
use kasumi_query::{
    CollectionRecords, DocumentSource, Header, QueryCancellation, QueryIndexes, QueryMemory,
    QueryWorkspace, ReadFailure, ReadResult, Record, RecordKind, SourceIdentity,
};
use kasumi_types::*;
use serde_json::json;
use std::cell::RefCell;
use std::convert::Infallible;
use std::rc::Rc;

struct Documents {
    definition: CollectionDefinition,
    documents: Vec<Document>,
    indexes: Option<QueryIndexes>,
}

/// A builder takes its records by value.
struct Borrowed<'a>(&'a Documents);
impl CollectionRecords for Borrowed<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.0, "fixture", "incarnation", &self.0.definition.name)
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.0.definition
    }
    fn visit_records(
        &self,
        mut lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        for document in &self.0.documents {
            lend(&document.id, Record::Live(document))?;
        }
        Ok(())
    }
}
impl DocumentSource for Borrowed<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.0.indexes.as_ref().unwrap()
    }
    fn with_record<T>(
        &self,
        _id: &str,
        _version: Option<u64>,
        _cancellation: &QueryCancellation,
        _lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        panic!("the counts of an index need no document")
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        _cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        let mut ids = self.0.documents.iter();
        let next = ids.find(|each| after.is_none_or(|after| each.id.as_str() > after));
        Ok(lend(next.map(|document| Header {
            id: &document.id,
            version: document.version,
            kind: RecordKind::Live,
        }))?)
    }
}

/// Records every request for more memory, and cancels the query at one of them.
struct Ledger {
    calls: Rc<RefCell<Vec<u64>>>,
    token: QueryCancellation,
    at: Option<usize>,
}
impl QueryWorkspace for Ledger {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        let mut calls = self.calls.borrow_mut();
        if self.at == Some(calls.len()) {
            self.token.cancel();
        }
        calls.push(bytes);
        Ok(())
    }
}

/// A collection whose field `/a` has groups of the given sizes.
fn documents(counts: impl Iterator<Item = usize>) -> Documents {
    let keys = counts
        .enumerate()
        .flat_map(|(key, count)| std::iter::repeat_n(key, count));
    let documents = keys.enumerate().map(|(i, key)| Document {
        id: format!("{i:05}"),
        version: 1,
        body: json!({"a": format!("key-{key:04}")}),
    });
    let mut documents = Documents {
        definition: CollectionDefinition {
            name: "docs".into(),
            retention_class: CollectionRetentionClass::Operational,
            write_mode: CollectionWriteMode::Mutable,
            schema: json!({"type": "object"}),
            strict_read_audit: false,
            indexes: serde_json::from_value(
                json!([{"name": "a", "fields": [{"path": "/a", "kind": "string"}]}]),
            )
            .unwrap(),
        },
        documents: documents.collect(),
        indexes: None,
    };
    documents.indexes = QueryIndexes::build([&documents].map(Borrowed)).ok();
    documents
}

fn run(
    from: &Documents,
    sort: &str,
    limit: usize,
    at: Option<usize>,
) -> (std::result::Result<(), String>, Vec<u64>) {
    let request: QueryRequest = serde_json::from_value(json!({
        "collection": "docs", "group_by": ["/a"], "aggregate": {"n": {"count": "*"}},
        "sort": [sort], "limit": limit,
    }))
    .unwrap();
    let (calls, token) = (Rc::default(), QueryCancellation::default());
    let mut memory = QueryMemory::empty(Ledger {
        calls: Rc::clone(&calls),
        token: token.clone(),
        at,
    });
    let source = Borrowed(from);
    let result = source
        .indexes()
        .execute_with_cancellation(&source, &request, &Limits::default(), &token, &mut memory)
        .map(drop)
        .map_err(ReadFailure::into_query_error)
        .map_err(|error| error.message);
    let calls = calls.borrow().clone();
    (result, calls)
}

/// The page of the greatest counts doubles its room while it scans the groups.
/// Each time the scan has to notice the flag before it asks for more.
#[test]
fn a_cancelled_page_reserves_nothing_more() {
    let from = documents((0..300).map(|i| 1 + i % 7));
    for (sort, limit, requests, late) in [
        ("-/values/n", 100, 69, &[0, 67][..]),
        ("/values/n", 100, 73, &[0, 2, 71]),
        ("-/values/n", 300, 304, &[0, 302]),
    ] {
        let (result, calls) = run(&from, sort, limit, None);
        result.unwrap();
        assert_eq!(calls.len(), requests, "{sort} {limit}");
        let mut later = Vec::new();
        for at in 0..requests {
            let (result, seen) = run(&from, sort, limit, Some(at));
            assert_eq!(result.unwrap_err(), "query work cancelled", "{at}");
            assert_eq!(seen, calls[..seen.len()], "{at}");
            assert!(seen.len() <= at + 2, "{sort} {limit}: {at}");
            if seen.len() > at + 1 {
                later.push(at);
            }
        }
        // As the Rust code does it: outside the scan it may ask once more.
        assert_eq!(later, late, "{sort} {limit}");
    }
}
