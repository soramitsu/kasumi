//! Cancel queries and refuse their reservations through the library as other
//! crates build it, without `cfg(test)`. The expected reads and reservations
//! are those of the Rust evaluation, and hold with and without
//! `makoto-predicate`. With it, few documents stay in Rust and many use a
//! program, so each test runs with both.
use kasumi_query::{
    CollectionRecords, DocumentSource, Header, QueryCancellation, QueryIndexes, QueryMemory,
    QueryWorkspace, ReadFailure, ReadResult, Record, RecordKind, SourceIdentity,
};
use kasumi_types::*;
use serde_json::{Value, json};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::rc::Rc;

/// Cancels a query at a chosen allocation, which can lie inside a test.
struct Cancelling;
#[global_allocator]
static ALLOCATOR: Cancelling = Cancelling;

thread_local! {
    static AFTER: Cell<Option<usize>> = const { Cell::new(None) };
    static TOKEN: RefCell<Option<QueryCancellation>> = const { RefCell::new(None) };
}

unsafe impl GlobalAlloc for Cancelling {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = AFTER.try_with(|after| match after.get() {
            Some(1) => {
                after.set(None);
                TOKEN.with_borrow(|token| token.as_ref().expect("a query").cancel());
            }
            Some(n) => after.set(Some(n - 1)),
            None => {}
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) };
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Event {
    Read(String),
    Reserve(u64),
}
type Log = Rc<RefCell<Vec<Event>>>;

struct Documents {
    definition: CollectionDefinition,
    documents: Vec<Document>,
    indexes: Option<QueryIndexes>,
}

impl CollectionRecords for Documents {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self, "fixture", "incarnation", &self.definition.name)
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.definition
    }
    fn visit_records(
        &self,
        mut lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        for document in &self.documents {
            lend(&document.id, Record::Live(document))?;
        }
        Ok(())
    }
}

/// One query: what it does, and where it is cancelled or refused.
struct Run<'a> {
    from: &'a Documents,
    log: Log,
    token: QueryCancellation,
    stop: Stop,
    lending: Cell<bool>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    Never,
    /// Cancel at an event.
    Cancel(usize),
    /// Refuse the reservation that is this event.
    Refuse(usize),
    /// Cancel at an allocation while the first document is lent.
    Allocation(usize),
    /// Cancel between the check of the reader and the first one of the filter.
    Lent,
}

fn note(log: &Log, token: &QueryCancellation, stop: Stop, event: Event) -> bool {
    let at = log.borrow().len();
    log.borrow_mut().push(event);
    if stop == Stop::Cancel(at) {
        token.cancel();
    }
    stop == Stop::Refuse(at)
}

impl CollectionRecords for Run<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        if self.lending.get() && self.stop == Stop::Lent {
            self.token.cancel();
        }
        self.from.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.from.definition()
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.from.visit_records(lend)
    }
}

impl DocumentSource for Run<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.from.indexes.as_ref().unwrap()
    }
    fn with_record<T>(
        &self,
        id: &str,
        _version: Option<u64>,
        _cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        // Checks nothing itself, so that every stop is one of the library.
        note(&self.log, &self.token, self.stop, Event::Read(id.into()));
        let reads = |log: &Vec<Event>| log.iter().filter(|e| matches!(e, Event::Read(_))).count();
        let first = reads(&self.log.borrow()) == 1;
        let document = self.from.documents.iter().find(|each| each.id == id);
        if let Stop::Allocation(n) = self.stop
            && first
        {
            AFTER.set(Some(n));
        }
        self.lending.set(first);
        let result = lend(document.map(Record::Live));
        self.lending.set(false);
        AFTER.set(None);
        if first && matches!(self.stop, Stop::Allocation(_) | Stop::Lent) {
            // A later check would hide that the filter went on to its result.
            assert_eq!(
                result.is_err(),
                self.token.is_cancelled(),
                "{:?}",
                self.stop
            );
        }
        Ok(result?)
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        _cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        let mut ids = self.from.documents.iter();
        let next = ids.find(|each| after.is_none_or(|after| each.id.as_str() > after));
        Ok(lend(next.map(|document| Header {
            id: &document.id,
            version: document.version,
            kind: RecordKind::Live,
        }))?)
    }
}

struct Ledger {
    log: Log,
    token: QueryCancellation,
    stop: Stop,
}
impl QueryWorkspace for Ledger {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if note(&self.log, &self.token, self.stop, Event::Reserve(bytes)) {
            return Err(Error::new(ErrorCode::ResourceExhausted, "refused"));
        }
        Ok(())
    }
}

fn documents(bodies: Vec<Value>) -> Documents {
    let definition = CollectionDefinition {
        name: "docs".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type": "object"}),
        strict_read_audit: false,
        indexes: Vec::new(),
    };
    let documents = bodies.into_iter().enumerate().map(|(i, body)| Document {
        id: format!("{i:03}"),
        version: 1,
        body,
    });
    let mut documents = Documents {
        definition,
        documents: documents.collect(),
        indexes: None,
    };
    documents.indexes = QueryIndexes::build([&documents].map(Borrowed)).ok();
    documents
}

/// A builder takes its records by value.
struct Borrowed<'a>(&'a Documents);
impl CollectionRecords for Borrowed<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.0.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.0.definition()
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.0.visit_records(lend)
    }
}

type Outcome = std::result::Result<Vec<String>, String>;

fn run(from: &Documents, filter: &Value, stop: Stop) -> (Outcome, Vec<Event>, bool) {
    let request: QueryRequest = serde_json::from_value(json!({
        "collection": "docs", "filter": filter, "allow_scan": true,
    }))
    .unwrap();
    let (log, token) = (Log::default(), QueryCancellation::default());
    TOKEN.set(Some(token.clone()));
    let source = Run {
        from,
        log: log.clone(),
        token: token.clone(),
        stop,
        lending: Cell::new(false),
    };
    let mut memory = QueryMemory::empty(Ledger {
        log: log.clone(),
        token: token.clone(),
        stop,
    });
    let result = source
        .indexes()
        .execute_with_cancellation(&source, &request, &Limits::default(), &token, &mut memory)
        .map(|response| response.rows.into_iter().map(|row| row.id).collect())
        .map_err(ReadFailure::into_query_error)
        .map_err(|error| error.message);
    let log = log.borrow().clone();
    (result, log, token.is_cancelled())
}

const CANCELLED: &str = "query work cancelled";
/// Enough documents for a program of every filter here.
const MANY: usize = 300;

/// Numbers, texts and lists that a program tests, with a nested choice.
#[test]
fn a_stopped_query_does_nothing_more() {
    for size in [8, MANY] {
        let body = |i: usize| match i {
            0..8 => json!({"n": i, "s": format!("text {i}"), "t": [i, "x"], "big": 1e40}),
            // On both sides of every range, so that no build leaves a part out.
            _ => {
                let n = 100 + i as i64;
                json!({"n": if i.is_multiple_of(2) { n } else { -n }, "s": "text 0", "t": [], "big": 1})
            }
        };
        stops(&documents((0..size).map(body).collect()));
    }
}

/// Stop queries at each event. `*` stands for one read of every document.
fn stops(from: &Documents) {
    let size = from.documents.len();
    for (filter, expected, sequence) in [
        (
            json!({"/n": {"gte": 2, "lt": 5}}),
            &["002", "003", "004"][..],
            "+12800000 +12804608 * +12804928 +12807104 002 +12812254 003 +12817404 004 +12822554",
        ),
        (
            json!({"/n": {"in": [1, 3, 6]}, "or": [{"/s": {"gt": "text 2"}}, {"/t": {"contains": 1}}]}),
            &["001", "003", "006"],
            "+12800000 +12817288 * +12817608 +12819784 001 +12824934 003 +12830084 006 +12835234",
        ),
        (
            json!({"/big": {"gt": 1}, "not": {"/s": {"lte": "text 5"}}}),
            &["006", "007"],
            "+12800000 +12809032 * +12809352 +12811528 006 +12816678 007 +12821828",
        ),
    ] {
        let (result, events, _) = run(from, &filter, Stop::Never);
        assert_eq!(result.unwrap(), expected, "{filter}");
        // The filter reads every document once, in order.
        let reads: Vec<_> = events
            .iter()
            .filter(|e| matches!(e, Event::Read(_)))
            .collect();
        assert!(reads.len() > size, "{filter}, {size}: {events:?}");
        for (i, read) in reads[..size].iter().enumerate() {
            assert_eq!(**read, Event::Read(format!("{i:03}")));
        }
        let (mut refused, mut later) = (0, Vec::new());
        for at in 0..events.len() {
            let (result, seen, _) = run(from, &filter, Stop::Cancel(at));
            assert_eq!(result.unwrap_err(), CANCELLED, "{filter} at {at}");
            assert_eq!(seen, events[..seen.len()], "{filter} at {at}");
            // The library may reserve again before its next check.
            later.extend((at + 1..seen.len()).map(|next| (at, next)));
            if let Event::Reserve(_) = events[at] {
                let (result, seen, _) = run(from, &filter, Stop::Refuse(at));
                assert_eq!(result.unwrap_err(), "refused");
                assert_eq!(seen, events[..=at]);
                refused += 1;
            }
        }
        assert!(refused > 0);
        // As the Rust evaluation does it.
        assert_eq!(later, [(0, 1), (size + 2, size + 3)], "{filter}");
        let events: Vec<_> = events
            .iter()
            .map(|event| match event {
                Event::Read(id) => id.clone(),
                Event::Reserve(bytes) => format!("+{bytes}"),
            })
            .collect();
        let scan: Vec<_> = (0..size).map(|i| format!("{i:03}")).collect();
        assert_eq!(
            events.join(" ").replacen(&scan.join(" "), "*", 1),
            sequence,
            "{filter}"
        );
    }
}

/// Cancel inside the evaluation of one document. Rust copies the elements of
/// an array and long numbers in both builds. What follows them copies
/// nothing, so only the checks of the filter can notice the flag.
#[test]
fn a_filter_notices_a_cancellation_during_a_test() {
    let first = json!({"tags": ["a", "b", "c", "d"], "long": 1e40, "n": 5, "flag": true});
    let contains = json!({"/tags": {"contains": "none"}});
    let long = json!({"/long": {"lt": 0}});
    let last = json!({"/flag": {"eq": true}});
    for (filter, least) in [
        (json!({"or": [contains, {"/n": {"eq": 1}}, last]}), 4),
        (json!({"or": [long, last]}), 1),
        (json!({"or": [contains, long, {"not": last}, last]}), 5),
        // The last read is that of the empty filter, after the last test.
        (
            json!({"and": [{"/n": {"eq": 5}}, {"/tags": {"contains": "d"}}, {}]}),
            4,
        ),
        (
            json!({"and": [{"/long": {"gt": 0}}, {"not": {"not": {}}}]}),
            1,
        ),
    ] {
        for from in few_and_many(&first) {
            let all = run(&from, &filter, Stop::Never).0.unwrap();
            assert_eq!(all[0], "000");
            let mut n = 1;
            loop {
                let (result, _, cancelled) = run(&from, &filter, Stop::Allocation(n));
                if !cancelled {
                    assert_eq!(result.unwrap(), all);
                    break;
                }
                assert_eq!(result.unwrap_err(), CANCELLED, "{filter}, allocation {n}");
                n += 1;
            }
            assert!(n > least, "{filter} allocates only {n} times");
        }
    }
}

/// A document alone, and before enough others for a program.
fn few_and_many(first: &Value) -> [Documents; 2] {
    [1, MANY].map(|n| {
        let others = std::iter::repeat_n(json!({}), n - 1);
        documents(std::iter::once(first.clone()).chain(others).collect())
    })
}

/// Rust copies a text before it compares it, and a program does not. So the
/// library shows which of them tested a document.
#[test]
fn many_documents_are_tested_without_copies() {
    let ported = cfg!(feature = "makoto-predicate");
    let long = "a text that no short string holds inline, whatever its size may be";
    let [few, many] = few_and_many(&json!({"s": long, "n": 12.5}));
    for filter in [
        json!({"/s": {"eq": long}}),
        json!({"/s": {"gt": "a"}}),
        json!({"/s": {"in": ["b", long]}}),
        json!({"and": [{"/n": {"lte": 12.5}}, {"/s": {"ne": "b"}}]}),
    ] {
        // The empty filter makes one more check, which stops the query.
        let filter = json!({"and": [filter, {}]});
        let copies = |from| run(from, &filter, Stop::Allocation(1)).2;
        assert!(copies(&few), "{filter} for one document");
        assert_eq!(copies(&many), !ported, "{filter}");
    }
}

/// Cancel after the last check of the reader. A filter checks for each node
/// before it reads a field. The check of a test follows that read, which calls
/// nothing here, so only the unit tests, which count the checks, can tell the
/// two apart.
#[test]
fn a_filter_checks_before_its_first_test() {
    let first = json!({"n": 5, "s": "text", "long": 1e40, "t": [1]});
    for filter in [
        json!({"/n": {"eq": 5}}),
        json!({"/n": {"gte": 1, "lt": 9}}),
        json!({"/n": {"in": [1, 5, "text"]}}),
        json!({"/s": {"eq": "text"}}),
        json!({"/s": {"gt": "a"}}),
        json!({"/s": {"ne": "other"}}),
        json!({"/long": {"gt": 5}}),
        json!({"/t": {"contains": 1}}),
        json!({"/none": {"exists": false}}),
        json!({"and": [{"/n": {"eq": 5}}, {"/s": {"lte": "text"}}]}),
    ] {
        for from in few_and_many(&first) {
            assert_eq!(run(&from, &filter, Stop::Never).0.unwrap()[0], "000");
            let (result, events, _) = run(&from, &filter, Stop::Lent);
            assert_eq!(result.unwrap_err(), CANCELLED, "{filter}");
            let last = events.last().unwrap();
            assert_eq!(*last, Event::Read("000".into()), "{filter}");
        }
    }
}
