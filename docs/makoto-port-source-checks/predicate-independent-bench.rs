//! Benchmarks of the independent check, against the library as other crates
//! build it. Paired thread CPU time, alternating order, four warm-up pairs.
#![cfg(feature = "makoto-predicate")]
use kasumi_query::structured::predicate::m57;
use kasumi_query::*;
use kasumi_types::*;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::sync::atomic::Ordering::Relaxed;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) % n as u64) as usize
    }
}
fn raw(text: String) -> Value {
    serde_json::from_str(&text).unwrap()
}
fn body(r: &mut Rng) -> Value {
    let mut body = json!({
        "sku": format!("sku-{:08}", r.below(100_000_000)),
        "state": (["new", "paid", "sent", "done", "void"][r.below(5)]),
        "qty": r.below(100),
        "cost": raw(format!("{}.{:02}", r.below(2000), r.below(100))),
        "at": 1_760_000_000_000_u64 + r.below(1_000_000_000) as u64,
        "ok": r.below(2) == 0,
        "url": format!("https://example.test/orders/2026/12/{:010}/detail", r.below(1000)),
        "who": {"name": {"last": format!("surname{}", r.below(500))}, "age": r.below(90)},
        "tags": (0..8).map(|_| format!("tag{}", r.below(40))).collect::<Vec<_>>(),
        "ids": (0..8).map(|_| r.below(1000)).collect::<Vec<_>>(),
        "rate": raw(format!("0.{:016}", 1 + r.below(1_000_000_000))),
        "exp": raw(format!("{}e{}", 1 + r.below(9), r.below(20))),
        "mixed": if r.below(2) == 0 { json!(r.below(50)) } else { json!(format!("m{}", r.below(50))) },
    });
    if r.below(2) == 0 {
        body["memo"] = json!(format!("memo {}", r.below(100)));
    }
    body
}
fn cases() -> Vec<(&'static str, &'static str, Value)> {
    let many = |n: usize, f: &dyn Fn(usize) -> Value| -> Value { (0..n).map(f).collect() };
    let wide = |n: usize, hit: bool| {
        let tests = [
            json!({"/qty": {"gte": if hit { 0 } else { 100 }}}), json!({"/state": {"ne": "x"}}), json!({"/cost": {"lt": 5000}}),
            json!({"/at": {"gt": 1}}), json!({"/sku": {"gte": "sku"}}), json!({"/who/age": {"lte": 100}}),
        ];
        many(n, &|i| tests[i % 6].clone())
    };
    vec![
        ("number", "eq_int_hit", json!({"/qty": {"eq": 7}})),
        ("number", "eq_int_never", json!({"/qty": {"eq": 700}})),
        ("number", "ne_int", json!({"/qty": {"ne": 7}})),
        ("number", "range_int", json!({"/qty": {"gt": 20, "lt": 60}})),
        ("number", "range_decimal", json!({"/cost": {"gte": 99.95, "lt": 1000.05}})),
        ("number", "range_epoch", json!({"/at": {"gte": 1_760_000_400_000_u64}})),
        ("number", "deep_int", json!({"/who/age": {"lt": 18}})),
        ("number", "places_16", json!({"/rate": {"gt": raw("0.00000005".into())}})),
        ("fallback", "exponent", json!({"/exp": {"gt": 1000}})),
        ("fallback", "long_constant", json!({"/qty": {"lt": raw("12345678901234567890".into())}})),
        ("fallback", "exponent_in_16", json!({"/exp": {"in": many(16, &|i| json!(i))}})),
        ("text", "eq_short", json!({"/state": {"eq": "paid"}})),
        ("text", "eq_short_never", json!({"/state": {"eq": "gone"}})),
        ("text", "eq_long_shared_prefix", json!({"/url": {"eq": "https://example.test/orders/2026/12/0000000500/detail"}})),
        ("text", "range_long_shared_prefix", json!({"/url": {"gte": "https://example.test/orders/2026/12/0000000500/"}})),
        ("text", "range_sku", json!({"/sku": {"gte": "sku-3", "lt": "sku-6"}})),
        ("text", "deep_eq", json!({"/who/name/last": {"eq": "surname42"}})),
        ("list", "in_int_4", json!({"/qty": {"in": [1, 2, 3, 50]}})),
        ("list", "in_int_256", json!({"/qty": {"in": many(256, &|i| json!(i * 2))}})),
        ("list", "in_text_4", json!({"/state": {"in": ["new", "paid", "x", "y"]}})),
        ("list", "in_text_256_long", json!({"/url": {"in": many(256, &|i| json!(format!("https://example.test/orders/2026/12/{:010}/detail", i * 3)))}})),
        ("list", "in_mixed", json!({"/mixed": {"in": [null, true, 1, 2, "m1", "m2"]}})),
        ("cheap", "exists", json!({"/memo": {"exists": true}})),
        ("cheap", "flag", json!({"/ok": {"eq": true}})),
        ("cheap", "contains_text", json!({"/tags": {"contains": "tag1"}})),
        ("cheap", "contains_number", json!({"/ids": {"contains": 5}})),
        ("absent", "missing_number", json!({"/nope": {"gt": 1}})),
        ("absent", "missing_deep", json!({"/who/none/x": {"eq": "a"}})),
        ("absent", "mistyped_number", json!({"/state": {"gt": 5}})),
        ("absent", "mistyped_text", json!({"/qty": {"gt": "a"}})),
        ("absent", "mistyped_array", json!({"/tags": {"eq": "a"}})),
        ("absent", "eq_null", json!({"/memo": {"eq": null}})),
        ("program", "and_3_hit", json!({"and": wide(3, true)})),
        ("program", "and_3_early", json!({"and": wide(3, false)})),
        ("program", "and_30_hit", json!({"and": wide(30, true)})),
        ("program", "and_240_hit", json!({"and": wide(240, true)})),
        ("program", "and_240_early", json!({"and": wide(240, false)})),
        ("program", "or_3_early", json!({"or": wide(3, true)})),
        ("program", "or_6_late", json!({"or": [{"/qty": {"gt": 200}}, {"/state": {"eq": "x"}}, {"/cost": {"lt": 0}}, {"/sku": {"lt": "a"}}, {"/nope": {"eq": 1}}, {"/ok": {"exists": true}}]})),
        ("program", "or_flags_one_number", json!({"or": [{"/ok": {"eq": true}}, {"/ok": {"eq": false}}, {"/qty": {"eq": 5}}]})),
        ("program", "contains_and_number", json!({"and": [{"/tags": {"contains": "tag1"}}, {"/qty": {"lt": 50}}]})),
        ("program", "nested", json!({"and": [{"or": [{"/state": {"eq": "paid"}}, {"not": {"/qty": {"gte": 50}}}]}, {"or": [{"/cost": {"lt": 100}}, {"and": [{"/ok": {"eq": true}}, {"/at": {"gt": 5}}]}]}]})),
    ]
}
fn filter(json: &Value) -> Filter {
    serde_json::from_value(json.clone()).unwrap()
}
fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}
/// `kind group case pair-ratio ns-first ns-second`
fn report(kind: &str, group: &str, name: &str, (pairs, n): (Vec<(u64, u64)>, usize)) {
    let pairs = &pairs[4..];
    let ratio = median(pairs.iter().map(|&(a, b)| b as f64 / a as f64).collect());
    let [a, b] = [0, 1].map(|i| median(pairs.iter().map(|&(a, b)| [a, b][i] as f64 / n as f64).collect()));
    println!("RESULT {kind} {group} {name} {ratio:.4} {a:.1} {b:.1}");
}
const SIDES: [(&str, [u8; 2]); 4] = [("port", [0, 1]), ("control", [1, 1]), ("improved", [2, 1]), ("remaining", [0, 2])];
const PAIRS: usize = 34;

fn chosen(name: &str) -> bool {
    std::env::var("M57_BENCH").is_ok_and(|v| v.split(',').any(|x| x == name || x == "all"))
}
#[test]
fn rows() {
    if !chosen("rows") { return }
    let mut r = Rng(0x57_1001);
    let bodies: Vec<Value> = (0..256).map(|_| body(&mut r)).collect();
    let documents: Vec<&Value> = bodies.iter().collect();
    for (group, name, json) in cases() {
        for (kind, modes) in SIDES {
            report(&format!("row-{kind}"), group, name, m57::rows(&filter(&json), &documents, modes, PAIRS));
        }
    }
}
#[test]
fn scans() {
    if !chosen("scans") { return }
    let mut r = Rng(0x57_1002);
    let bodies: Vec<Value> = (0..10_000).map(|_| body(&mut r)).collect();
    let documents: Vec<&Value> = bodies.iter().collect();
    let names = ["eq_int_hit", "range_decimal", "eq_short", "range_long_shared_prefix", "in_int_256", "in_text_4", "missing_number", "exists", "and_30_hit", "and_3_early", "or_6_late", "nested", "exponent", "contains_and_number"];
    for (group, name, json) in cases().into_iter().filter(|c| names.contains(&c.1)) {
        for size in [10_000, 1, 2, 8] {
            for (kind, modes) in SIDES {
                if size != 10_000 && kind == "control" { continue }
                report(&format!("scan{size}-{kind}"), group, name, m57::scans(&filter(&json), &documents[..size], modes, PAIRS));
            }
        }
    }
    // Little work for each constant that a program copies.
    let large = json!({"/qty": {"in": (0..256).collect::<Vec<_>>()}, "/sku": {"in": (0..256).map(|i| format!("sku-{i:08}")).collect::<Vec<_>>()}});
    for size in [1, 2, 8, 64] {
        report(&format!("scan{size}-port"), "list", "in_256_twice", m57::scans(&filter(&large), &documents[..size], [0, 1], PAIRS));
    }
}
#[test]
fn preparation() {
    if !chosen("preparation") { return }
    let numbers = |n: usize, m: usize| json!({"and": (0..n).map(|i| json!({"/a": {"in": (0..m).map(|j| raw(format!("{}.{}", i * 1000 + j, j % 97 + 1))).collect::<Vec<_>>()}})).collect::<Vec<_>>()});
    let texts = |n: usize, m: usize, len: usize| json!({"and": (0..n).map(|i| json!({"/a": {"in": (0..m).map(|j| format!("{:0len$}", i * 1000 + j)).collect::<Vec<_>>()}})).collect::<Vec<_>>()});
    let long = |n: usize| json!({"and": (0..n).map(|i| json!({"/a": {"eq": raw(format!("{}e-999", "9".repeat(99 - i % 3)))}})).collect::<Vec<_>>()});
    for (name, json) in [
        ("one_eq", json!({"/a": {"eq": 1}})),
        ("in_256", numbers(1, 256)),
        ("in_256_x_127_numbers", numbers(127, 256)),
        ("in_256_x_127_texts_8", texts(127, 256, 8)),
        ("in_16_x_127_texts_4096", texts(127, 16, 4096)),
        ("eq_x_127_long_exponents", long(127)),
    ] {
        let [build, constants, plan] = m57::preparation(&filter(&json), 3);
        println!("PREPARE {name} program {build} ns, Rust constants {constants} ns, plan {plan} ns, added {:.2}", build as f64 / constants as f64);
    }
}

struct Docs {
    definition: CollectionDefinition,
    documents: std::collections::BTreeMap<String, Document>,
    indexes: Option<QueryIndexes>,
}
impl CollectionRecords for Docs {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> { SourceIdentity::new(self, "fixture", "incarnation", &self.definition.name) }
    fn definition(&self) -> &CollectionDefinition { &self.definition }
    fn visit_records(&self, mut lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>) -> ReadResult<(), Infallible> {
        for document in self.documents.values() { lend(&document.id, Record::Live(document))?; }
        Ok(())
    }
}
struct Ref<'a>(&'a Docs);
impl CollectionRecords for Ref<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> { self.0.identity() }
    fn definition(&self) -> &CollectionDefinition { self.0.definition() }
    fn visit_records(&self, lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>) -> ReadResult<(), Infallible> { self.0.visit_records(lend) }
}
impl DocumentSource for Docs {
    fn indexes(&self) -> &QueryIndexes { self.indexes.as_ref().unwrap() }
    fn with_record<T>(&self, id: &str, _: Option<u64>, _: &QueryCancellation, lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>) -> ReadResult<T, Infallible> {
        Ok(lend(self.documents.get(id).map(Record::Live))?)
    }
    fn header_after<T>(&self, after: Option<&str>, _: &QueryCancellation, lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>) -> ReadResult<T, Infallible> {
        let next = self.documents.values().find(|d| after.is_none_or(|after| d.id.as_str() > after));
        Ok(lend(next.map(|d| Header { id: &d.id, version: d.version, kind: RecordKind::Live }))?)
    }
}
struct Free;
impl QueryWorkspace for Free { fn ensure_peak(&mut self, _: u64) -> Result<()> { Ok(()) } }

#[test]
fn queries() {
    if !chosen("queries") { return }
    let mut r = Rng(0x57_1003);
    let list = json!([{"name": "state", "fields": [{"path": "/state", "kind": "string"}]}, {"name": "age", "fields": [{"path": "/who/age", "kind": "number"}]}, {"name": "at", "fields": [{"path": "/at", "kind": "number"}]}]);
    let documents = (0..10_000).map(|i| { let id = format!("{i:05}"); (id.clone(), Document { id, version: 1, body: body(&mut r) }) }).collect();
    let mut docs = Docs { definition: CollectionDefinition { name: "docs".into(), retention_class: CollectionRetentionClass::Operational, write_mode: CollectionWriteMode::Mutable, schema: json!({"type": "object"}), strict_read_audit: false, indexes: serde_json::from_value(list).unwrap() }, documents, indexes: None };
    docs.indexes = QueryIndexes::build([&docs].map(Ref)).ok();
    let limits = Limits { max_query_candidates: 10_000, ..Limits::default() };
    let some = |name: &str| cases().into_iter().find(|c| c.1 == name).unwrap().2;
    for (group, name, json) in [
        ("scan", "eq_int_never", some("eq_int_never")), ("scan", "range_decimal", some("range_decimal")), ("scan", "eq_short_text", json!({"/mixed": {"eq": "m7"}})),
        ("scan", "in_int_256", some("in_int_256")), ("scan", "and_30_hit", some("and_30_hit")), ("scan", "nested", some("nested")),
        ("scan", "or_6_late", some("or_6_late")), ("scan", "exists", some("exists")), ("scan", "missing_number", some("missing_number")),
        ("residual", "leaf", json!({"/who/age": {"eq": 5}, "/qty": {"lt": 10}})),
        ("residual", "tree", json!({"and": [{"/who/age": {"eq": 5}}, {"or": [{"/qty": {"lt": 10}}, {"/cost": {"gt": 1900}}]}]})),
        ("residual", "few_rows", json!({"and": [{"/who/age": {"eq": 5}, "/state": {"eq": "paid"}}, {"or": [{"/qty": {"lt": 10}}, {"/cost": {"gt": 1900}}]}]})),
        ("narrow", "epoch", json!({"and": [{"/who/age": {"eq": 5}, "/state": {"eq": "paid"}}, {"/at": {"gte": 1_760_000_100_000_u64}}]})),
        ("empty", "no_rows", json!({"and": [{"/who/age": {"eq": 500}}, {"or": [{"/qty": {"lt": 10}}, {"/cost": {"gt": 1900}}]}]})),
    ] {
        let request: QueryRequest = serde_json::from_value(json!({"collection": "docs", "filter": json, "allow_scan": true, "limit": 10})).unwrap();
        let token = QueryCancellation::default();
        let run = |rust: bool, reps: usize| {
            m57::RUST.store(rust, Relaxed);
            let start = m57::cpu_now();
            let mut size = 0;
            for _ in 0..reps {
                let mut memory = QueryMemory::empty(Free);
                size += docs.indexes().execute_with_cancellation(&docs, &request, &limits, &token, &mut memory).ok().unwrap().rows.len();
            }
            (m57::cpu_now() - start, size)
        };
        let once = (0..3).map(|_| run(true, 1).0).min().unwrap().max(1);
        let reps = (2_000_000 / once).max(1) as usize;
        for (kind, sides) in [("query-port", [false, true]), ("query-control", [true, true])] {
            let mut out = Vec::new();
            for pair in 0..PAIRS {
                let (x, y) = if pair % 2 == 0 { let x = run(sides[0], reps); (x, run(sides[1], reps)) } else { let y = run(sides[1], reps); (run(sides[0], reps), y) };
                assert_eq!(x.1, y.1);
                out.push((x.0, y.0));
            }
            report(kind, group, name, (out, reps));
        }
    }
}
