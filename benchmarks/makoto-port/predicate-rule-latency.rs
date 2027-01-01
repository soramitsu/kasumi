//! Independent differential harness: the same seeded queries in a build with and
//! without `makoto-predicate`; prints one line for each run.
use kasumi_query::{
    CollectionRecords, DocumentSource, Header, QueryCancellation, QueryIndexes, QueryMemory,
    QueryWorkspace, ReadFailure, ReadResult, Record, RecordKind, SourceIdentity, cancellation::trace,
};
use kasumi_types::*;
use serde_json::{Value, json};
use std::{convert::Infallible, alloc::{GlobalAlloc, Layout, System}, sync::atomic::{AtomicUsize, Ordering::Relaxed}};

struct Docs {
    definition: CollectionDefinition,
    documents: Vec<Document>,
    indexes: Option<QueryIndexes>,
}
impl CollectionRecords for Docs {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        SourceIdentity::new(self, "fixture", "incarnation", &self.definition.name)
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.definition
    }
    fn visit_records(&self, mut lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>) -> ReadResult<(), Infallible> {
        for document in &self.documents {
            lend(&document.id, Record::Live(document))?;
        }
        Ok(())
    }
}
struct Ref<'a>(&'a Docs);
impl CollectionRecords for Ref<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.0.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.0.definition()
    }
    fn visit_records(&self, lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>) -> ReadResult<(), Infallible> {
        self.0.visit_records(lend)
    }
}
impl DocumentSource for Docs {
    fn indexes(&self) -> &QueryIndexes {
        self.indexes.as_ref().unwrap()
    }
    fn with_record<T>(&self, id: &str, _: Option<u64>, _: &QueryCancellation, lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>) -> ReadResult<T, Infallible> {
        trace::push(b'D', id.parse().unwrap());
        let document = self.documents.get(id.parse::<usize>().unwrap());
        let result = lend(document.map(Record::Live));
        trace::push(b'E', u64::from(result.is_ok()));
        Ok(result?)
    }
    fn header_after<T>(&self, after: Option<&str>, _: &QueryCancellation, lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>) -> ReadResult<T, Infallible> {
        trace::push(b'H', 0);
        let next = self.documents.iter().find(|each| after.is_none_or(|after| each.id.as_str() > after));
        Ok(lend(next.map(|document| Header { id: &document.id, version: document.version, kind: RecordKind::Live }))?)
    }
}

struct Space {
    refuse: usize,
    seen: usize,
}
impl QueryWorkspace for Space {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        trace::push(b'R', bytes);
        self.seen += 1;
        if self.seen - 1 == self.refuse {
            return Err(Error::new(ErrorCode::ResourceExhausted, "refused"));
        }
        Ok(())
    }
}


struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { PEAK.fetch_max(LIVE.fetch_add(l.size(), Relaxed) + l.size(), Relaxed); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { LIVE.fetch_sub(l.size(), Relaxed); unsafe { System.dealloc(p, l) } }
}
#[global_allocator]
static A: Counting = Counting;
#[test]
fn latency() {
    let field = |i: usize, set: Vec<Value>| (format!("/a{i:03}"), json!({"in": set}));
    let raw = |s: String| serde_json::from_str::<Value>(&s).unwrap();
    let cases: Vec<(&str, Value)> = vec![
        ("one_eq", json!({"/a": {"eq": 1}, "/b": {"eq": 2}})),
        ("one_in_256", json!({"/a": {"in": (0..256).collect::<Vec<_>>()}})),
        ("eq_x_255", Value::Object((0..255).map(|i| (format!("/a{i:03}"), json!({"eq": i}))).collect())),
        ("in_256_x_255_ints", Value::Object((0..255).map(|i| field(i, (0..256).map(|j| json!(i * 256 + j)).collect())).collect())),
        ("in_256_x_255_16_places", Value::Object((0..255).map(|i| field(i, (0..256).map(|j| raw(format!("0.{:016}", i * 256 + j + 1))).collect())).collect())),
        ("in_256_x_255_last_long", Value::Object((0..255).map(|i| field(i, (0..256).map(|j| if j == 255 { raw("1e300".into()) } else { json!(i * 256 + j) }).collect())).collect())),
        ("in_256_x_255_texts", Value::Object((0..255).map(|i| field(i, (0..256).map(|j| json!(format!("{:08}", i * 256 + j))).collect())).collect())),
    ];
    let lists = |n: usize, text: &dyn Fn(usize) -> Value| Value::Object((0..n).map(|i| field(i, (0..256).map(|j| text(i * 256 + j)).collect())).collect());
    let mut all: Vec<(&str, Value, usize)> = cases.into_iter().map(|(n, f)| (n, f, 1)).collect();
    // The largest filters that 100,000 documents, the default limit of a scan, repay.
    all.push(("in_256_x_9_ints", lists(9, &|i| json!(i)), 100_000));
    all.push(("in_256_x_9_16_places", lists(9, &|i| raw(format!("0.{:016}", i + 1))), 100_000));
    all.push(("in_256_x_10_ints_stays_in_rust", lists(10, &|i| json!(i)), 100_000));
    all.push(("in_256_x_120_short_texts", lists(120, &|i| json!(format!("{:02x}", i % 256))), 100_000));
    for (name, filter, count) in all {
        let documents = (0..count).map(|i| Document { id: format!("{i:05}"), version: 1, body: json!({"a000": 5, "a": 1, "b": 2}) }).collect();
        let definition = CollectionDefinition { name: "docs".into(), retention_class: CollectionRetentionClass::Operational, write_mode: CollectionWriteMode::Mutable, schema: json!({"type": "object"}), strict_read_audit: false, indexes: Vec::new() };
        let mut docs = Docs { definition, documents, indexes: None };
        docs.indexes = QueryIndexes::build([&docs].map(Ref)).ok();
        let request: QueryRequest = serde_json::from_value(json!({"collection": "docs", "filter": filter, "allow_scan": true, "limit": 1})).unwrap();
        let (mut gaps, mut peak, mut charged) = (Vec::new(), 0, 0);
        for _ in 0..15 {
            let token = QueryCancellation::default();
            let mut memory = QueryMemory::empty(Space { refuse: usize::MAX, seen: 0 });
            let live = LIVE.load(Relaxed);
            PEAK.store(live, Relaxed);
            trace::start(&token, usize::MAX, true);
            docs.indexes().execute_with_cancellation(&docs, &request, &Limits::default(), &token, &mut memory).ok().unwrap();
            gaps.push(trace::GAP.get());
            trace::stop();
            peak = PEAK.load(Relaxed) - live;
            charged = memory.peak_bytes();
        }
        gaps.sort();
        println!("LATENCY {name} over {count} longest time between two reads of the flag {:.1} us (median of 15, at read {}), peak heap {peak}, charged {charged}", gaps[7].0 as f64 / 1000.0, gaps[7].1);
    }
}
