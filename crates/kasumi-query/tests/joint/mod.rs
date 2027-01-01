//! Collections whose queries count groups through a joint table, with a log of
//! what a query reads and reserves.
use kasumi_query::{
    CollectionRecords, DocumentChanges, DocumentDelta, DocumentSource, Header, IndexUpdate,
    QueryCancellation, QueryIndexes, QueryMemory, QueryWorkspace, ReadFailure, ReadResult, Record,
    RecordKind, SourceIdentity,
};
use kasumi_types::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::rc::Rc;

pub const ROW: &str = "/row";
pub const CLASS: &str = "/class";
pub const CANCELLED: &str = "query work cancelled";

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Read(String),
    Reserve(u64),
}

/// Where a query is cancelled or refused: at an event with this number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    Never,
    Cancel(usize),
    Refuse(usize),
}

#[derive(Clone)]
struct Log {
    events: Rc<RefCell<Vec<Event>>>,
    token: QueryCancellation,
    stop: Stop,
}

impl Log {
    fn note(&self, event: Event) -> bool {
        let at = self.events.borrow().len();
        self.events.borrow_mut().push(event);
        if self.stop == Stop::Cancel(at) {
            self.token.cancel();
        }
        self.stop == Stop::Refuse(at)
    }
}

impl QueryWorkspace for Log {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if self.note(Event::Reserve(bytes)) {
            return Err(Error::new(ErrorCode::ResourceExhausted, "refused"));
        }
        Ok(())
    }
}

/// Documents by ID, each a pair of a row and a class.
#[derive(Clone)]
pub struct Documents {
    definition: CollectionDefinition,
    documents: BTreeMap<String, Document>,
}

pub fn id(i: usize) -> String {
    format!("{i:03}")
}

impl Documents {
    pub fn new(pairs: impl IntoIterator<Item = (Value, Value)>) -> Self {
        let definition = serde_json::from_value(json!({
            "name": "docs", "schema": {"type": "object"}, "write_mode": "mutable",
            "retention_class": "operational", "strict_read_audit": false, "indexes": [
                {"name": "row", "fields": [{"path": ROW, "kind": "string"}]},
                {"name": "class", "fields": [{"path": CLASS, "kind": "number"}]},
            ],
        }))
        .unwrap();
        let mut documents = Self {
            definition,
            documents: BTreeMap::new(),
        };
        for (i, pair) in pairs.into_iter().enumerate() {
            documents.put(i, Some(pair));
        }
        documents
    }

    pub fn put(&mut self, i: usize, pair: Option<(Value, Value)>) {
        let id = id(i);
        let Some((row, class)) = pair else {
            self.documents.remove(&id);
            return;
        };
        let version = self.documents.get(&id).map_or(1, |old| old.version + 1);
        let body = json!({"row": row, "class": class});
        let document = Document {
            id: id.clone(),
            version,
            body,
        };
        self.documents.insert(id, document);
    }

    /// The count of each group among the documents that a test selects.
    pub fn groups(
        &self,
        group: &str,
        selects: impl Fn(&Value, &Value) -> bool,
    ) -> Vec<(String, u64)> {
        let mut groups = BTreeMap::new();
        for Document { body, .. } in self.documents.values() {
            if selects(&body["row"], &body["class"]) {
                *groups.entry(body[&group[1..]].to_string()).or_insert(0) += 1;
            }
        }
        groups.into_iter().collect()
    }

    pub fn build(&self) -> QueryIndexes {
        QueryIndexes::build([Borrowed(self)])
            .map_err(ReadFailure::into_query_error)
            .unwrap()
    }

    /// The indexes after one document changed.
    pub fn update(&self, indexes: &QueryIndexes, before: &Self, i: usize) -> QueryIndexes {
        let changes = Changes {
            before,
            after: self,
            id: id(i),
            indexes,
        };
        indexes
            .update([IndexUpdate::<Borrowed<'_>, _>::Delta(changes)])
            .map_err(ReadFailure::into_query_error)
            .unwrap()
    }
}

struct Borrowed<'a>(&'a Documents);
impl CollectionRecords for Borrowed<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.0, "fixture", "incarnation", "docs")
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.0.definition
    }
    fn visit_records(
        &self,
        mut lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        for (id, document) in &self.0.documents {
            lend(id, Record::Live(document))?;
        }
        Ok(())
    }
}

struct Changes<'a> {
    before: &'a Documents,
    after: &'a Documents,
    id: String,
    indexes: &'a QueryIndexes,
}
impl DocumentChanges for Changes<'_> {
    type Failure = Infallible;
    fn old_identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.before, "fixture", "incarnation", "docs")
    }
    fn new_identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.after, "fixture", "incarnation", "docs")
    }
    fn old_definition(&self) -> &CollectionDefinition {
        &self.before.definition
    }
    fn new_definition(&self) -> &CollectionDefinition {
        &self.after.definition
    }
    fn indexes(&self) -> &QueryIndexes {
        self.indexes
    }
    fn visit_changes(
        &self,
        mut lend: impl for<'a> FnMut(DocumentDelta<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        fn record<'a>(from: &'a Documents, id: &str) -> Option<Record<'a>> {
            from.documents.get(id).map(Record::Live)
        }
        lend(DocumentDelta {
            id: &self.id,
            old: record(self.before, &self.id),
            new: record(self.after, &self.id),
        })?;
        Ok(())
    }
}

struct Source<'a> {
    from: &'a Documents,
    indexes: &'a QueryIndexes,
    log: Log,
}
impl CollectionRecords for Source<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self.from, "fixture", "incarnation", "docs")
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.from.definition
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        Borrowed(self.from).visit_records(lend)
    }
}
impl DocumentSource for Source<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.indexes
    }
    fn with_record<T>(
        &self,
        id: &str,
        _version: Option<u64>,
        _cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.log.note(Event::Read(id.into()));
        Ok(lend(self.from.documents.get(id).map(Record::Live))?)
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        _cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        let mut documents = self.from.documents.values();
        let next = documents.find(|each| after.is_none_or(|after| each.id.as_str() > after));
        Ok(lend(next.map(|document| Header {
            id: &document.id,
            version: document.version,
            kind: RecordKind::Live,
        }))?)
    }
}

/// A result, or the message of an error, and the events up to it.
pub struct Outcome {
    pub groups: std::result::Result<Vec<(String, u64)>, String>,
    pub events: Vec<Event>,
}

/// Count the documents of each group that a filter selects.
pub fn count(
    from: &Documents,
    indexes: &QueryIndexes,
    filter: &Value,
    group: &str,
    stop: Stop,
    token: &QueryCancellation,
) -> Outcome {
    let request = QueryRequest::new("docs")
        .filter(serde_json::from_value::<Filter>(filter.clone()).unwrap())
        .group_by([group])
        .aggregate("n", Aggregation::count());
    let log = Log {
        events: Rc::default(),
        token: token.clone(),
        stop,
    };
    let source = Source {
        from,
        indexes,
        log: log.clone(),
    };
    let mut memory = QueryMemory::empty(log.clone());
    let result = indexes
        .execute_with_cancellation(&source, &request, &Limits::default(), token, &mut memory)
        .map_err(ReadFailure::into_query_error);
    let groups = result.map_err(|error| error.message).map(|response| {
        let mut groups: Vec<_> = response
            .aggregates
            .iter()
            .map(|group| {
                // One key for the one field of the group.
                let key = group["group"].as_object().unwrap().values().next();
                (
                    key.unwrap().to_string(),
                    group["values"]["n"].as_u64().unwrap(),
                )
            })
            .collect();
        groups.sort();
        groups
    });
    let events = log.events.borrow().clone();
    Outcome { groups, events }
}
