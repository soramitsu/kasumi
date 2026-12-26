//! Time one row by the shape of its filter, scans of 10,000 rows and
//! complete queries. The inputs come from a fixed seed.
use super::super::plan;
use super::tests::{Random, collection};
use super::*;
use crate::{
    Limits, QueryIndexes,
    paired_bench::{Predicate, compare_inputs},
    source_test_utils::{ResidentSource, query_memory},
};
use kasumi_types::{CollectionState, Filter as Json, QueryRequest};
use serde_json::json;
use std::{collections::BTreeMap, hint::black_box, time::Instant};

/// A document with the field types that filters read.
fn document(random: &mut Random) -> Value {
    let n = random.below(1000);
    json!({
        "id": format!("order-{:06}", random.below(1_000_000)),
        "status": (["active", "closed", "pending", "refunded"][random.below(4)]),
        "count": n,
        "price": serde_json::from_str::<Value>(&format!("{}.{:02}", random.below(500), random.below(100))).unwrap(),
        "created": 1_700_000_000_000_u64 + random.below(1_000_000_000) as u64,
        "flag": random.below(2) == 0,
        "note": if random.below(2) == 0 { json!(null) } else { json!(format!("note {n}")) },
        "tags": [format!("t{}", random.below(8)), format!("t{}", random.below(8)), format!("t{}", random.below(8))],
        "nested": {"region": format!("region-{}", random.below(16)), "level": random.below(10)},
        "serial": serde_json::from_str::<Value>(&format!("12345678901234567{:03}", random.below(1000))).unwrap(),
    })
}

/// Repeats so that a batch takes about a millisecond.
fn repeats(pass: impl Fn()) -> usize {
    let passes = (0..5).map(|_| {
        let start = Instant::now();
        pass();
        start.elapsed().as_nanos()
    });
    (1_000_000 / passes.min().unwrap().max(1)).max(1) as usize
}

fn shapes() -> Vec<(&'static str, Value)> {
    let strings = |n: usize, hit: bool| -> Value {
        (0..n)
            .map(|i| {
                if hit && i < 2 {
                    json!(["active", "closed"][i])
                } else {
                    json!(format!("state-{i:03}"))
                }
            })
            .collect()
    };
    let numbers = |n: usize, step: usize| -> Value { (0..n).map(|i| json!(i * step)).collect() };
    let many = |n: usize, hit: bool| -> Value {
        // Distinct fields of one document, tested in this order.
        let tests = [
            json!({"/count": {"gte": if hit { 0 } else { 5000 }}}),
            json!({"/status": {"ne": "none"}}),
            json!({"/price": {"lt": 1000}}),
            json!({"/created": {"gt": 5}}),
            json!({"/nested/level": {"lte": 10}}),
            json!({"/id": {"gte": "order"}}),
            json!({"/flag": {"exists": true}}),
            json!({"/nested/region": {"lt": "s"}}),
        ];
        (0..n).map(|i| tests[i % tests.len()].clone()).collect()
    };
    vec![
        ("eq_number_miss", json!({"/count": {"eq": 1000}})),
        ("eq_number_mixed", json!({"/nested/level": {"eq": 3}})),
        ("eq_decimal", json!({"/price": {"eq": 12.5}})),
        ("eq_text_mixed", json!({"/status": {"eq": "active"}})),
        ("eq_text_miss", json!({"/id": {"eq": "order-9999999"}})),
        ("eq_flag", json!({"/flag": {"eq": true}})),
        ("eq_null", json!({"/note": {"eq": null}})),
        ("ne_text", json!({"/status": {"ne": "active"}})),
        ("range_number", json!({"/count": {"gte": 250, "lt": 750}})),
        (
            "range_decimal",
            json!({"/price": {"gt": 99.99, "lte": 250.5}}),
        ),
        (
            "range_time",
            json!({"/created": {"gte": 1_700_000_500_000_u64}}),
        ),
        (
            "range_text",
            json!({"/id": {"gte": "order-25", "lt": "order-75"}}),
        ),
        ("exists", json!({"/note": {"exists": true}})),
        ("missing", json!({"/absent": {"eq": 1}})),
        ("mistyped", json!({"/status": {"gt": 1}})),
        (
            "in_numbers_3",
            json!({"/nested/level": {"in": numbers(3, 2)}}),
        ),
        ("in_numbers_16", json!({"/count": {"in": numbers(16, 50)}})),
        ("in_numbers_256", json!({"/count": {"in": numbers(256, 4)}})),
        ("in_texts_3", json!({"/status": {"in": strings(3, true)}})),
        ("in_texts_16", json!({"/status": {"in": strings(16, true)}})),
        (
            "in_texts_256",
            json!({"/status": {"in": strings(256, true)}}),
        ),
        ("contains", json!({"/tags": {"contains": "t3"}})),
        ("long_number", json!({"/serial": {"gt": 5}})),
        (
            "same_field",
            json!({"/count": {"gte": 100, "lt": 900, "ne": 500}}),
        ),
        ("and_2_hit", json!({"and": many(2, true)})),
        ("and_4_hit", json!({"and": many(4, true)})),
        ("and_8_hit", json!({"and": many(8, true)})),
        ("and_8_early", json!({"and": many(8, false)})),
        ("and_128_hit", json!({"and": many(128, true)})),
        ("or_4_early", json!({"or": many(4, true)})),
        (
            "or_4_late",
            json!({"or": [
                {"/count": {"gt": 5000}}, {"/status": {"eq": "none"}},
                {"/price": {"lt": 0}}, {"/created": {"gt": 5}},
            ]}),
        ),
        (
            "nested",
            json!({"or": [
                {"/status": {"eq": "active"}, "/count": {"lt": 500}},
                {"/status": {"eq": "closed"}, "not": {"/price": {"gt": 100}}},
                {"/flag": {"eq": true}, "or": [{"/count": {"gt": 900}}, {"/nested/level": {"in": [1, 2]}}]},
            ]}),
        ),
    ]
}

fn filter(json: Value) -> Json {
    serde_json::from_value(json).unwrap()
}

/// One evaluation of a prepared filter. The time of the program is left out.
fn rows(shapes: Vec<(&'static str, Value)>, documents: &[Value]) {
    let cancel = QueryCancellation::default();
    for (shape, json) in shapes {
        let json = filter(json);
        let node = plan(&json).unwrap();
        let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
        let [makoto, rust] =
            [false, true].map(|rust| Predicate.with_rust(rust, || Filter::new(&scan, usize::MAX)));
        let run =
            |filter: &Filter<'_>, document: &Value| filter.evaluate(document, &cancel).unwrap();
        let steps = repeats(|| {
            for document in documents {
                black_box(run(&rust, document));
            }
        });
        compare_inputs(
            &format!("predicate_row_{shape}"),
            documents,
            steps,
            [makoto, rust],
            run,
        );
    }
}

/// Shapes for whole scans and queries: a cheap test, single tests, a program
/// that ends early or late, several fields and a program of 128 tests.
const SCANS: [&str; 11] = [
    "exists",
    "eq_number_miss",
    "eq_text_mixed",
    "range_decimal",
    "range_text",
    "in_texts_16",
    "missing",
    "and_8_hit",
    "and_8_early",
    "or_4_late",
    "nested",
];

fn chosen(names: &[&str]) -> Vec<(&'static str, Value)> {
    shapes()
        .into_iter()
        .filter(|(shape, _)| names.contains(shape))
        .collect()
}

/// Shapes for scans of few documents, by the size of their programs.
const SHORT: [&str; 9] = [
    "exists",
    "eq_number_miss",
    "eq_text_mixed",
    "range_text",
    "range_decimal",
    "in_texts_16",
    "in_numbers_256",
    "and_8_hit",
    "nested",
];

/// Prepare a planned filter and evaluate it for each document, as a query
/// does. The Rust side builds no program, like a build without the feature.
fn scans(label: &str, sizes: &[usize], names: &[&str], documents: &[Value]) {
    let cancel = QueryCancellation::default();
    for &size in sizes {
        for (shape, json) in chosen(names) {
            let json = filter(json);
            let node = plan(&json).unwrap();
            let cases: Vec<_> = documents.chunks_exact(size).take(256).collect();
            let run = |rust: &bool, documents: &&[Value]| {
                let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
                let filter = Predicate.with_rust(*rust, || Filter::new(&scan, documents.len()));
                let matches = |document: &&Value| filter.evaluate(document, &cancel).unwrap();
                documents.iter().filter(matches).count()
            };
            let steps = repeats(|| {
                for case in &cases {
                    black_box(run(&true, case));
                }
            });
            compare_inputs(
                &format!("predicate_{label}_{shape}_{size}"),
                &cases,
                steps,
                [false, true],
                run,
            );
        }
    }
}

/// Complete queries over fields without an index, after an index has
/// narrowed the documents, and of a range tested on few documents.
fn queries(documents: &[Value]) {
    let (collections, indexes) = collection(
        documents.to_vec(),
        json!([
            {"name": "status", "fields": [{"path": "/status", "kind": "string"}]},
            {"name": "region", "fields": [{"path": "/nested/region", "kind": "string"}]},
            {"name": "created", "fields": [{"path": "/created", "kind": "number"}]},
        ]),
    )
    .unwrap();
    let mut cases: Vec<(String, Value)> = chosen(&[
        "eq_number_miss",
        "range_decimal",
        "missing",
        "exists",
        "same_field",
    ])
    .into_iter()
    .map(|(shape, filter)| (format!("scan_{shape}"), filter))
    .collect();
    let residual = json!({"/count": {"lt": 500}, "/price": {"gt": 100, "lte": 400}});
    let alternatives = json!({"or": [
        {"/count": {"gt": 990}}, {"/price": {"lt": 5}}, {"/note": {"eq": "note 7"}},
    ]});
    cases.extend([
        ("scan_and".into(), residual.clone()),
        ("scan_or".into(), alternatives.clone()),
        (
            "residual_and".into(),
            json!({"and": [{"/nested/region": {"eq": "region-3"}}, residual]}),
        ),
        (
            "residual_or".into(),
            json!({"and": [{"/nested/region": {"eq": "region-3"}}, alternatives]}),
        ),
        (
            "residual_leaf".into(),
            json!({"/nested/region": {"eq": "region-3"}, "/count": {"gte": 900}}),
        ),
        (
            "narrow_range".into(),
            json!({"and": [
                {"/nested/region": {"eq": "region-3"}, "/status": {"eq": "active"}},
                {"/created": {"gte": 1_700_000_100_000_u64}},
            ]}),
        ),
    ]);
    for (label, filter) in cases {
        let request: QueryRequest = serde_json::from_value(json!({
            "collection": "docs", "filter": filter, "allow_scan": true, "limit": 20,
        }))
        .unwrap();
        complete(&label, &collections, &indexes, &request);
    }
}

/// Complete queries whose index leaves few documents.
fn few(size: usize, documents: &[Value]) {
    let mut documents = documents.to_vec();
    for document in &mut documents {
        document["group"] = json!("in");
    }
    let group = json!([{"name": "group", "fields": [{"path": "/group", "kind": "string"}]}]);
    let (collections, indexes) = collection(documents, group).unwrap();
    for (shape, filter) in chosen(&SHORT) {
        let request: QueryRequest = serde_json::from_value(json!({
            "collection": "docs", "allow_scan": true, "limit": 20,
            "filter": {"and": [{"/group": {"eq": "in"}}, filter]},
        }))
        .unwrap();
        complete(
            &format!("few_{shape}_{size}"),
            &collections,
            &indexes,
            &request,
        );
    }
}

/// Time a complete query on both sides.
fn complete(
    label: &str,
    collections: &BTreeMap<String, CollectionState>,
    indexes: &QueryIndexes,
    request: &QueryRequest,
) {
    let limits = Limits {
        max_query_candidates: 10_000,
        ..Limits::default()
    };
    let cancel = QueryCancellation::default();
    let run = |rust: &bool, (): &()| {
        let source = ResidentSource {
            collection: &collections["docs"],
            indexes,
        };
        let mut memory = query_memory();
        let response = Predicate.with_rust(*rust, || {
            indexes.execute_with_cancellation(&source, request, &limits, &cancel, &mut memory)
        });
        serde_json::to_string(&response.ok().unwrap()).unwrap()
    };
    let steps = repeats(|| {
        black_box(run(&true, &()));
    });
    compare_inputs(
        &format!("predicate_query_{label}"),
        &[()],
        steps,
        [false, true],
        run,
    );
}

fn documents(seed: u64, n: usize) -> Vec<Value> {
    let mut random = Random(seed);
    (0..n).map(|_| document(&mut random)).collect()
}

#[test]
#[ignore = "paired release-mode evaluation of one row"]
fn bench_makoto_predicate_rows() {
    rows(shapes(), &documents(5700, 256));
}

#[test]
#[ignore = "paired release-mode scans of many documents"]
fn bench_makoto_predicate_scans() {
    let documents = documents(5701, 10_000);
    scans("scan", &[10_000], &SCANS, &documents);
}

#[test]
#[ignore = "paired release-mode scans of few documents"]
fn bench_makoto_predicate_short() {
    let documents = documents(5703, 10_000);
    scans("short", &[1, 4, 16, 32, 64, 256, 1024], &SHORT, &documents);
    for size in [1, 4, 32, 256] {
        few(size, &documents[..size]);
    }
}

#[test]
#[ignore = "paired release-mode complete queries"]
fn bench_makoto_predicate_queries() {
    queries(&documents(5702, 10_000));
}
