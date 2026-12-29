//! One timed operation executes a complete resident grouped query. Build the
//! collection, indexes and independent BigDecimal totals before measurement.
use super::{Exact, tests::Random};
use crate::{
    QueryIndexes, exact_average,
    paired_bench::Arithmetic,
    scalar::numeric_value,
    source_test_utils::{FixtureQueries, pending},
};
use bigdecimal::BigDecimal;
use kasumi_types::{
    Aggregation, CollectionDefinition, CollectionRetentionClass, CollectionState,
    CollectionWriteMode, Document, Limits, QueryRequest,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const GROUPS: usize = 32;
const ROWS: usize = 64;
const PLACES: i64 = 4;

#[derive(Clone, Copy)]
enum Workload {
    Fixed,
    Mixed,
    Fallback,
}

fn fixture(workload: Workload) -> (BTreeMap<String, CollectionState>, Vec<Value>) {
    let mut random = Random(0x65da_243c_b428_f391);
    let mut documents = Vec::with_capacity(GROUPS * ROWS);
    let mut expected = Vec::with_capacity(GROUPS);
    for g in 0..GROUPS {
        let group = format!("g{g:02}");
        let mut amounts = Vec::with_capacity(ROWS);
        for row in 0..ROWS {
            // Draw both numbers in every workload. Keep the low digit nonzero
            // so normalization preserves the chosen scale, including negatives.
            let mut coefficient = i64::try_from(random.below(2_000_000)).unwrap() - 1_000_000;
            if coefficient % 10 == 0 {
                coefficient += 1;
            }
            let mixed = i64::try_from(random.below(10)).unwrap() - 2;
            let scale = if matches!(workload, Workload::Fixed) {
                2
            } else {
                mixed
            };
            let wide = matches!(workload, Workload::Fallback) && row == 31;
            let number = if wide {
                BigDecimal::new((10_u128.pow(36) + g as u128 + 1).into(), 17)
            } else {
                BigDecimal::new(coefficient.into(), scale)
            };
            // Read exactly the JSON representation the query will see.
            let amount: Value = serde_json::from_str(&number.to_plain_string()).unwrap();
            match Exact::input(Some(&amount), None).unwrap().unwrap() {
                Exact::Small { scale: parsed, .. } => assert!(!wide && parsed == scale),
                Exact::Big(_) => assert!(wide),
            }
            amounts.push(number);
            let id = format!("invoice-{g:02}-{row:02}");
            let doc = pending(Document {
                id: id.clone(),
                version: 1,
                body: json!({"group": group, "amount": amount}),
            });
            documents.push((id, doc));
        }
        let sum: BigDecimal = amounts.iter().sum();
        let average = exact_average(&sum, ROWS as u64, PLACES);
        let encode = |n: &BigDecimal| numeric_value(n, None).unwrap();
        expected.push(json!({
            "group": {"group": group},
            "values": {
                "sum": encode(&sum),
                "min": encode(amounts.iter().min().unwrap()),
                "max": encode(amounts.iter().max().unwrap()),
                "avg": encode(&average),
            },
        }));
    }
    let definition = CollectionDefinition {
        name: "invoices".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type":"object"}),
        strict_read_audit: false,
        indexes: Vec::new(),
    };
    let collection = CollectionState {
        definition: definition.into(),
        documents: documents.into_iter().collect(),
        data_epoch: 1,
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    };
    (BTreeMap::from([("invoices".into(), collection)]), expected)
}

fn run(timed: bool) {
    let request = QueryRequest::new("invoices")
        .allow_scan()
        .group_by(["/group"])
        .aggregate("sum", Aggregation::sum("/amount"))
        .aggregate("min", Aggregation::min("/amount"))
        .aggregate("max", Aggregation::max("/amount"))
        .aggregate("avg", Aggregation::avg("/amount", PLACES));
    let limits = Limits::default();
    for (name, workload) in [
        ("exact_query_fixed", Workload::Fixed),
        ("exact_query_mixed", Workload::Mixed),
        ("exact_query_fallback", Workload::Fallback),
    ] {
        let (rows, expected) = fixture(workload);
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits).unwrap();
        let result = Arithmetic.with_rust(false, || execute(&request));
        assert_eq!(result.aggregates, expected, "{name}");
        assert_eq!(
            result,
            Arithmetic.with_rust(true, || execute(&request)),
            "{name}"
        );
        if !timed {
            continue;
        }
        Arithmetic.compare(name, std::slice::from_ref(&request), 1, |q| execute(q));
    }
}

#[test]
fn grouped_queries_match_arbitrary_precision_at_all_scales() {
    run(false);
}

#[test]
#[ignore = "paired release-mode grouped aggregate query benchmark"]
fn bench_makoto_query_exact() {
    run(true);
}
