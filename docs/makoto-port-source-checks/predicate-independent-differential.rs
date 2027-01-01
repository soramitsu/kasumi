//! Independent differential harness: the same seeded queries in a build with and
//! without `makoto-predicate`; prints one line for each run.
use kasumi_query::{
    CollectionRecords, DocumentSource, Header, QueryCancellation, QueryIndexes, QueryMemory,
    QueryWorkspace, ReadFailure, ReadResult, Record, RecordKind, SourceIdentity, cancellation::trace,
};
use kasumi_types::*;
use serde_json::{Value, json};
use std::{convert::Infallible, io::Write};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 11) % n as u64) as usize
    }
    fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }
}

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

const NUMBERS: [&str; 44] = [
    "0", "-0", "0.0", "-0.0", "0e5", "1", "1.0", "1.00", "1e0", "10e-1", "0.1e1", "-1", "-1.0", "2", "3", "7", "10", "100", "1e2",
    "0.5", "-0.5", "0.0000000000000001", "0.00000000000000001", "-0.0000000000000001", "1.0000000000000001",
    "99999999999999999", "-99999999999999999", "100000000000000000", "-100000000000000000", "9999999999999999.9", "99999999999999999.0",
    "9007199254740993", "9223372036854775807", "9223372036854775808", "-9223372036854775808", "18446744073709551615", "18446744073709551616",
    "123456789012345678901234567890", "1e400", "-1e400", "1e-400", "1e1000", "0.1234567890123456", "12.3456789012345678",
];
const BAD: [&str; 4] = ["1e1001", "1e-1001", "1e99999999999", "11111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111"];
const TEXTS: [&str; 30] = [
    "", "a", "aa", "ab", "abc", "b", "\u{0}", "\u{1}", "a\u{0}", "é", "e\u{301}", "\u{10ffff}", "\u{ffff}", "z", "Z", "1", "1.0", "01", "+1", "-1", "1e2",
    "true", "null", "abcdefghijklmnop", "abcdefghijklmnoq", "abcdefghijklmnopq", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxA", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxB", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx", "~",
];
fn number(r: &mut Rng) -> Value {
    if r.below(3) == 0 {
        let mut text = String::new();
        if r.below(2) == 0 {
            text.push('-');
        }
        let whole = 1 + r.below(19);
        for i in 0..whole {
            let low = usize::from(i == 0 && whole > 1);
            text.push((b'0' + (low + r.below(10 - low)) as u8) as char);
        }
        if r.below(2) == 0 {
            text.push('.');
            for _ in 0..1 + r.below(18) {
                text.push((b'0' + r.below(10) as u8) as char);
            }
        }
        return serde_json::from_str(&text).unwrap();
    }
    serde_json::from_str(r.pick(&NUMBERS)).unwrap()
}
fn text(r: &mut Rng) -> Value {
    json!(*r.pick(&TEXTS))
}
fn value(r: &mut Rng) -> Value {
    match r.below(10) {
        0 => Value::Null,
        1 => json!(r.below(2) == 0),
        2..=5 => number(r),
        6..=8 => text(r),
        _ => match r.below(3) {
            0 => json!([]),
            1 => json!({"x": 1}),
            _ => {
                let n = r.below(5);
                (0..n).map(|_| match r.below(3) { 0 => number(r), 1 => text(r), _ => json!([1]) }).collect()
            }
        },
    }
}
const PATHS: [&str; 9] = ["/a", "/b", "/c", "/n/x", "/n/y/0", "/t", "/none", "/w~1w", "/n"];
fn body(r: &mut Rng) -> Value {
    let mut body = json!({"n": {}});
    for (field, odds) in [("a", 8), ("b", 8), ("c", 5), ("t", 6), ("w/w", 4)] {
        if r.below(10) < odds {
            body[field] = value(r);
        }
    }
    if r.below(2) == 0 {
        body["n"]["x"] = value(r);
    }
    if r.below(2) == 0 {
        body["n"]["y"] = json!([value(r)]);
    }
    // Indexed fields keep their type or are absent.
    if r.below(5) > 0 { body["in"] = json!(r.below(6)); }
    if r.below(5) > 0 { body["is"] = text(r); }
    if r.below(5) > 0 { body["id"] = json!(*r.pick(&["0", "1.50", "1.5", "-2", "1e3", "123456789012345678901.5"])); }
    if r.below(5) > 0 { body["ib"] = json!(r.below(2) == 0); }
    if r.below(5) > 0 { body["it"] = json!(["u", "v"]); }
    if r.below(5) > 0 { body["im"] = json!([r.below(4), 9]); }
    body
}
fn constant(r: &mut Rng) -> Value {
    if r.below(60) == 0 {
        return serde_json::from_str(r.pick(&BAD)).unwrap();
    }
    match r.below(12) {
        0 => Value::Null,
        1 => json!(r.below(2) == 0),
        2..=6 => number(r),
        7..=10 => text(r),
        _ => value(r),
    }
}
fn condition(r: &mut Rng, most: usize) -> Value {
    match r.below(11) {
        0 => json!({"eq": constant(r)}),
        1 => json!({"ne": constant(r)}),
        2 => json!({"exists": r.below(2) == 0}),
        3 => json!({"contains": constant(r)}),
        4 | 5 => {
            let n = r.below(most + 1);
            let kind = r.below(4);
            let set: Vec<Value> = (0..n).map(|_| match kind { 0 => number(r), 1 => text(r), 2 => constant(r), _ => json!(r.below(300)) }).collect();
            json!({*r.pick(&["in", "nin"]): set})
        }
        6 => json!({*r.pick(&["gt", "gte", "lt", "lte"]): constant(r)}),
        7 => { let (a, b) = (number(r), number(r)); json!({*r.pick(&["gt", "gte"]): a, *r.pick(&["lt", "lte"]): b}) }
        8 => { let (a, b) = (text(r), text(r)); json!({*r.pick(&["gt", "gte"]): a, *r.pick(&["lt", "lte"]): b}) }
        9 => json!({*r.pick(&["gt", "gte"]): constant(r), "ne": constant(r), "exists": true}),
        _ => json!({*r.pick(&["lt", "lte"]): r.below(2) == 0}),
    }
}
fn indexed(r: &mut Rng) -> Value {
    match r.below(9) {
        0 => json!({"/in": {"eq": r.below(6)}}),
        1 | 2 => json!({"/in": {*r.pick(&["gt", "gte"]): r.below(6)}}),
        3 => json!({"/is": {*r.pick(&["lt", "gte"]): text(r)}}),
        4 => json!({"/id": {*r.pick(&["lt", "gte"]): "1.5"}}),
        5 => json!({"/ib": {*r.pick(&["lt", "gte"]): r.below(2) == 0}}),
        6 => json!({"/it": {"contains": "u"}}),
        7 => json!({"/im": {"contains": r.below(5)}}),
        _ => json!({"/is": {"in": [text(r), text(r)]}}),
    }
}
fn filter(r: &mut Rng, depth: usize, budget: &mut usize, most: usize, index: bool) -> Value {
    if *budget == 0 {
        return json!({});
    }
    *budget -= 1;
    let leaf = depth == 0 || r.below(5) < 2;
    if leaf {
        if r.below(20) == 0 { return json!({}); }
        if index && r.below(3) == 0 { return indexed(r); }
        return json!({*r.pick(&PATHS): condition(r, most)});
    }
    let n = 1 + r.below(4);
    match r.below(4) {
        0 => json!({"not": filter(r, depth - 1, budget, most, index)}),
        1 => json!({"or": (0..n).map(|_| filter(r, depth - 1, budget, most, index)).collect::<Vec<_>>()}),
        _ => json!({"and": (0..n).map(|_| filter(r, depth - 1, budget, most, index)).collect::<Vec<_>>()}),
    }
}
fn docs(bodies: Vec<Value>, indexes: bool) -> Docs {
    let field = |name: &str, kind: &str| json!({"name": name, "fields": [{"path": format!("/{name}"), "kind": kind}]});
    let list = json!([field("in", "number"), field("is", "string"), field("id", "decimal"), field("ib", "boolean"), field("it", "string_array"), field("im", "number_array")]);
    let definition = CollectionDefinition {
        name: "docs".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type": "object"}),
        strict_read_audit: false,
        indexes: if indexes { serde_json::from_value(list).unwrap() } else { Vec::new() },
    };
    let documents = bodies.into_iter().enumerate().map(|(i, body)| Document { id: format!("{i:05}"), version: 1, body }).collect();
    let mut docs = Docs { definition, documents, indexes: None };
    docs.indexes = match QueryIndexes::build([&docs].map(Ref)) {
        Ok(indexes) => Some(indexes),
        Err(error) => panic!("fixture index: {}", error.into_query_error().message),
    };
    docs
}

type Log = Vec<(u8, u64)>;
fn run(docs: &Docs, request: &QueryRequest, checks: usize, refuse: usize) -> (String, Log, usize, usize, u64) {
    let token = QueryCancellation::default();
    let mut memory = QueryMemory::empty(Space { refuse, seen: 0 });
    trace::start(&token, checks, false);
    let result = docs
        .indexes()
        .execute_with_cancellation(docs, request, &Limits::default(), &token, &mut memory)
        .map_err(ReadFailure::into_query_error)
        .map(|response| serde_json::to_string(&response).unwrap())
        .map_err(|e| format!("{:?} {}", e.code, e.message));
    let other = trace::OTHER.get();
    trace::stop();
    let log = trace::LOG.with_borrow(Clone::clone);
    let made = log.iter().filter(|e| e.0 == b'C').count();
    let refusals = log.iter().filter(|e| e.0 == b'R').count();
    (format!("{result:?} live {} peak {}", memory.live_bytes(), memory.peak_bytes()), log, made, refusals, other)
}
fn hash(log: &Log) -> u64 {
    log.iter().fold(0xcbf2_9ce4_8422_2325, |h: u64, (k, v)| (h ^ u64::from(*k) ^ v.rotate_left(17)).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn m57_diff() {
    let Ok(path) = std::env::var("M57_OUT") else { return };
    let rounds: usize = std::env::var("M57_ROUNDS").unwrap().parse().unwrap();
    let seed: u64 = std::env::var("M57_SEED").unwrap().parse().unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut r = Rng(seed);
    let (mut runs, mut queries, mut ok, mut checks, mut refusals, mut nonempty, mut others) = (0u64, 0, 0, 0u64, 0u64, 0, 0u64);
    for round in 0..rounds {
        let index = r.below(3) == 0;
        let many = if index { 40 + r.below(40) } else { 1 + r.below(10) };
        let from = docs((0..many).map(|_| body(&mut r)).collect(), index);
        for q in 0..10 {
            let (depth, mut budget, most) = match r.below(12) {
                0 => (15, 120, 6),
                1 => (3, 30, 256),
                2..=6 => (0, 1, 8),
                _ => (4, 10, 8),
            };
            let mut json = filter(&mut r, depth, &mut budget, most, index);
            if index && r.below(2) == 0 {
                json = json!({"and": [{"/is": {"eq": text(&mut r)}}, {"/in": {"eq": r.below(6)}}, indexed(&mut r), json]});
            }
            let request = json!({"collection": "docs", "filter": json, "allow_scan": true, "limit": 100});
            let Ok(request) = serde_json::from_value::<QueryRequest>(request) else {
                writeln!(out, "{round}.{q} unparsed").unwrap();
                continue;
            };
            let plain = run(&from, &request, usize::MAX, usize::MAX);
            queries += 1;
            others += plain.4;
            ok += usize::from(plain.0.starts_with("Ok"));
            nonempty += usize::from(plain.0.starts_with("Ok") && !plain.0.contains("\\\"rows\\\":[]"));
            writeln!(out, "{round}.{q} plain {} events {} hash {:016x} {}", plain.2, plain.1.len(), hash(&plain.1), plain.0).unwrap();
            if std::env::var("M57_SHOW").is_ok_and(|show| show == format!("{round}.{q}")) {
                println!("{json}\n{:?}", plain.1);
            }
            runs += 1;
            // Every check, but at most 400 of a long run, evenly spaced.
            let step = plain.2.div_ceil(400).max(1);
            for at in (0..plain.2).step_by(step) {
                let seen = run(&from, &request, at, usize::MAX);
                writeln!(out, "{round}.{q} cancel {at} {} {:016x} {}", seen.1.len(), hash(&seen.1), seen.0).unwrap();
                runs += 1;
                checks += 1;
            }
            for at in 0..plain.3 {
                let seen = run(&from, &request, usize::MAX, at);
                writeln!(out, "{round}.{q} refuse {at} {} {:016x} {}", seen.1.len(), hash(&seen.1), seen.0).unwrap();
                runs += 1;
                refusals += 1;
            }
        }
    }
    println!("seed {seed}: {queries} queries, {ok} succeed, {nonempty} with rows, {runs} runs, {checks} cancellations, {refusals} refusals, reads of another flag {others}");
}
