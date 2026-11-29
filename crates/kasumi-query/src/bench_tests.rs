//! Release-mode planner/executor measurements. Run explicitly:
//! `cargo test -p kasumi-query --release bench_ -- --ignored --nocapture`
use super::*;
use crate::source_test_utils::FixtureQueries;
use crate::source_test_utils::{pending, pending_document};
use serde_json::json;
use std::time::Instant;

const DOCUMENTS: usize = 50_000;

fn collections(filler: usize) -> BTreeMap<String, CollectionState> {
    let index = |name: &str, path: &str, kind| IndexDefinition {
        name: name.into(),
        fields: vec![IndexField {
            path: path.into(),
            kind,
        }],
        unique: false,
        text: None,
    };
    let definition = CollectionDefinition {
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        name: "invoices".into(),
        schema: json!({"type":"object"}),
        strict_read_audit: false,
        indexes: vec![
            index("status", "/status", ScalarType::String),
            index("region", "/region", ScalarType::String),
            index("amount", "/amount", ScalarType::Number),
            index("tags", "/tags", ScalarType::StringArray),
        ],
    };
    let statuses = ["open", "paid", "void", "draft", "late"];
    let documents = (0..DOCUMENTS)
        .map(|i| {
            let id = format!("inv-{i:06}");
            let body = json!({
                "status": statuses[i % statuses.len()],
                "region": format!("r{}", (i * 7) % 50),
                "amount": (i * 7919) % 10_000,
                "tags": [format!("t{}", i % 13)],
                "note": "x".repeat(filler),
            });
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body,
                }),
            )
        })
        .collect();
    BTreeMap::from([(
        "invoices".into(),
        CollectionState {
            archived_documents: Default::default(),
            archived_document_bytes: 0,
            data_epoch: 1,
            definition: definition.into(),
            documents,
        },
    )])
}

/// Median of 15 runs, in milliseconds, and the last outcome.
fn time<T>(mut run: impl FnMut() -> Result<T>, describe: impl Fn(&T) -> String) -> (f64, String) {
    let mut samples = Vec::new();
    let mut outcome = String::new();
    for _ in 0..15 {
        let started = Instant::now();
        let result = run();
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
        outcome = match result {
            Ok(value) => describe(&value),
            Err(error) => format!("{:?}: {}", error.code, error.message),
        };
    }
    samples.sort_by(f64::total_cmp);
    (samples[samples.len() / 2], outcome)
}

/// The engine's path (copy the first page, pin the rest by shared handle)
/// against materializing every row, as pagination used to.
fn measure(
    name: &str,
    indexes: &QueryIndexes,
    collections: &BTreeMap<String, CollectionState>,
    query: Value,
) {
    let request: QueryRequest = serde_json::from_value(query).unwrap();
    let limits = Limits::default();
    let collection = &collections[&request.collection];
    let source = crate::source_test_utils::ResidentSource {
        collection,
        indexes,
    };
    let bound = PageBound {
        rows: request.page_size(),
        bytes: limits.max_result_bytes,
    };
    let (page, outcome) = time(
        || {
            indexes
                .execute_page(
                    &source,
                    &request,
                    &limits,
                    bound,
                    &QueryCancellation::default(),
                    &mut crate::source_test_utils::query_memory(),
                    |remaining, _| {
                        let mut pins = Vec::with_capacity(remaining.len());
                        let mut bytes = 0;
                        for (id, score) in remaining {
                            let document = pending_document(collection.documents.get(id).unwrap());
                            bytes += document_clone_bytes(document)?;
                            pins.push((document.clone(), score));
                        }
                        Ok(((pins, bytes), 0))
                    },
                )
                .map_err(ReadFailure::into_query_error)
        },
        |(response, (pins, _))| {
            format!(
                "rows={} pinned={} aggregates={}",
                response.rows.len(),
                pins.len(),
                response.aggregates.len()
            )
        },
    );
    let (complete, _) = time(
        || indexes.execute_fixture(collections, &request, &limits),
        |response| response.rows.len().to_string(),
    );
    println!("BENCH {name:<34} page {page:>8.3} ms  all rows {complete:>8.3} ms  {outcome}");
}

#[test]
#[ignore = "release-mode measurement"]
fn bench_query_planner_and_materialization() {
    let small = collections(120);
    let indexes = QueryIndexes::build_fixture(&small).unwrap();
    println!("BENCH corpus: {DOCUMENTS} documents, ~200-byte bodies");
    measure(
        "eq status (10k matches) limit 20",
        &indexes,
        &small,
        json!({"collection":"invoices","filter":{"/status":"open"},"limit":20}),
    );
    measure(
        "range+eq: amount>=5000 AND region",
        &indexes,
        &small,
        json!({"collection":"invoices","filter":{"/amount":{"gte":5000},"/region":"r7"},"limit":20}),
    );
    measure(
        "bounded range 1000<=amount<1010",
        &indexes,
        &small,
        json!({"collection":"invoices","filter":{"/amount":{"gte":1000,"lt":1010}},"limit":20}),
    );
    measure(
        "count where status=open",
        &indexes,
        &small,
        json!({"collection":"invoices","filter":{"/status":"open"},"aggregate":{"n":{"count":"*"}}}),
    );
    measure(
        "sum(amount) group by status",
        &indexes,
        &small,
        json!({"collection":"invoices","group_by":["/status"],"aggregate":{"total":{"sum":"/amount"}}}),
    );
    measure(
        "status=open sort -amount limit 20",
        &indexes,
        &small,
        json!({"collection":"invoices","filter":{"/status":"open"},"sort":["-/amount"],"limit":20}),
    );
    measure(
        "all sort -amount limit 20",
        &indexes,
        &small,
        json!({"collection":"invoices","sort":["-/amount"],"limit":20}),
    );
    measure(
        "status=open sort region limit 20",
        &indexes,
        &small,
        json!({"collection":"invoices","filter":{"/status":"open"},"sort":["/region"],"limit":20}),
    );
    measure(
        "status!=open (not eq) limit 20",
        &indexes,
        &small,
        json!({"collection":"invoices","filter":{"/status":{"ne":"open"}},"limit":20}),
    );
    let large = collections(1000);
    let indexes = QueryIndexes::build_fixture(&large).unwrap();
    println!("BENCH corpus: {DOCUMENTS} documents, ~1.1 KiB bodies");
    measure(
        "eq status (10k matches) limit 20",
        &indexes,
        &large,
        json!({"collection":"invoices","filter":{"/status":"open"},"limit":20}),
    );
    measure(
        "count where status=open",
        &indexes,
        &large,
        json!({"collection":"invoices","filter":{"/status":"open"},"aggregate":{"n":{"count":"*"}}}),
    );
}

#[test]
#[ignore = "release-mode measurement"]
fn bench_grouped_counts() {
    let small = collections(120);
    let indexes = QueryIndexes::build_fixture(&small).unwrap();
    println!("BENCH corpus: {DOCUMENTS} documents, ~200-byte bodies, grouped counts");
    let count = |filter: Value, field: &str, sort: &str, limit: Option<usize>| {
        let mut query = json!({
            "collection": "invoices",
            "filter": filter,
            "group_by": [field],
            "aggregate": {"n": {"count": "*"}},
            "sort": [sort],
        });
        if let Some(limit) = limit {
            query["limit"] = json!(limit);
        }
        query
    };
    let all = json!({});
    for (name, query) in [
        // 50 regions of 1,000 documents.
        (
            "top 5 regions by count",
            count(all.clone(), "/region", "-/values/n", Some(5)),
        ),
        (
            "count by region, all groups",
            count(all.clone(), "/region", "/group/region", None),
        ),
        (
            "last 5 regions by key",
            count(all.clone(), "/region", "-/group/region", Some(5)),
        ),
        // 10,000 distinct amounts of 5 documents.
        (
            "top 5 amounts by count",
            count(all.clone(), "/amount", "-/values/n", Some(5)),
        ),
        // 10,000 candidates, 40,000 candidates, 1,000 and about 50.
        (
            "status=open: top 5 regions",
            count(json!({"/status":"open"}), "/region", "-/values/n", Some(5)),
        ),
        (
            "status!=open: top 5 regions",
            count(
                json!({"/status":{"ne":"open"}}),
                "/region",
                "-/values/n",
                Some(5),
            ),
        ),
        (
            "region=r7: count by status",
            count(json!({"/region":"r7"}), "/status", "-/values/n", None),
        ),
        (
            "1000<=amount<1010: by region",
            count(
                json!({"/amount":{"gte":1000,"lt":1010}}),
                "/region",
                "-/values/n",
                Some(5),
            ),
        ),
    ] {
        measure(name, &indexes, &small, query);
    }
}

/// A grouped report as the query returns it, or, where the query cannot sort
/// or limit groups (before 2026-11-28), every group sorted and cut by the
/// caller the way an application would: numbers as `f64`, then strings.
fn measure_report(
    name: &str,
    indexes: &QueryIndexes,
    collections: &BTreeMap<String, CollectionState>,
    query: Value,
) {
    let request: QueryRequest = serde_json::from_value(query).unwrap();
    let limits = Limits::default();
    let ranked_by_query = !matches!(
        indexes.execute_fixture(collections, &request, &limits),
        Err(error) if error.code == ErrorCode::InvalidArgument
    );
    let mut unsorted = request.clone();
    unsorted.sort.clear();
    unsorted.limit = None;
    let order = |groups: &mut Vec<Value>| {
        let key = |group: &Value, path: &str| group.pointer(path).cloned().unwrap_or(Value::Null);
        groups.sort_by(|left, right| {
            for sort in &request.sort {
                let (a, b) = (key(left, &sort.field), key(right, &sort.field));
                let ordering = match (a.as_f64(), b.as_f64()) {
                    (Some(a), Some(b)) => a.total_cmp(&b),
                    _ => a.to_string().cmp(&b.to_string()),
                };
                let ordering = if sort.direction == Direction::Desc {
                    ordering.reverse()
                } else {
                    ordering
                };
                if !ordering.is_eq() {
                    return ordering;
                }
            }
            std::cmp::Ordering::Equal
        });
        groups.truncate(request.limit.unwrap_or(usize::MAX));
    };
    let (ms, outcome) = time(
        || {
            if ranked_by_query {
                indexes
                    .execute_fixture(collections, &request, &limits)
                    .map(|response| response.aggregates)
            } else {
                indexes
                    .execute_fixture(collections, &unsorted, &limits)
                    .map(|response| {
                        let mut groups = response.aggregates;
                        order(&mut groups);
                        groups
                    })
            }
        },
        |groups| {
            format!(
                "groups={} first={} last={}",
                groups.len(),
                groups.first().map(Value::to_string).unwrap_or_default(),
                groups.last().map(Value::to_string).unwrap_or_default()
            )
        },
    );
    let by = if ranked_by_query { "query" } else { "caller" };
    println!("BENCH {name:<40} {ms:>9.3} ms  ranked by {by:<6} {outcome}");
}

#[test]
#[ignore = "release-mode measurement"]
fn bench_grouped_reports() {
    let small = collections(120);
    let indexes = QueryIndexes::build_fixture(&small).unwrap();
    println!("BENCH corpus: {DOCUMENTS} documents, ~200-byte bodies, 50 regions, grouped reports");
    let report = |filter: Value, aggregate: Value, sort: Value, limit: Option<usize>| {
        let mut query = json!({
            "collection": "invoices",
            "filter": filter,
            "group_by": ["/region"],
            "aggregate": aggregate,
            "sort": sort,
        });
        if let Some(limit) = limit {
            query["limit"] = json!(limit);
        }
        query
    };
    let revenue = json!({"invoices": {"count": "*"}, "revenue": {"sum": "/amount"}});
    let top = json!(["-/values/revenue", "/group/region"]);
    for (name, query) in [
        (
            "paid (10k): top 5 regions by revenue",
            report(
                json!({"/status": "paid"}),
                revenue.clone(),
                top.clone(),
                Some(5),
            ),
        ),
        (
            "all (50k): top 5 regions by revenue",
            report(json!({}), revenue.clone(), top.clone(), Some(5)),
        ),
        (
            "all (50k): revenue by region, all groups",
            report(json!({}), revenue.clone(), json!([]), None),
        ),
        (
            "all (50k): top 5 regions by mean",
            report(
                json!({}),
                json!({"mean": {"avg": "/amount", "scale": 2}}),
                json!(["-/values/mean", "/group/region"]),
                Some(5),
            ),
        ),
    ] {
        measure_report(name, &indexes, &small, query);
    }
}

#[test]
#[ignore = "release-mode measurement"]
fn bench_per_row_costs() {
    let small = collections(120);
    let documents = &small["invoices"].documents;
    let rows: Vec<_> = documents.values().take(10_000).cloned().collect();
    let time = |name: &str, f: &mut dyn FnMut()| {
        let mut samples = Vec::new();
        for _ in 0..15 {
            let started = Instant::now();
            f();
            samples.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "BENCH {name:<40} median {:>8.3} ms per 10k rows",
            samples[7]
        );
    };
    time("map lookup + Arc clone", &mut || {
        let pinned: Vec<_> = rows
            .iter()
            .map(|row| documents.get(row.id().unwrap()).unwrap().clone())
            .collect();
        std::hint::black_box(pinned);
    });
    time("json_clone_bytes walk", &mut || {
        let total: u64 = rows
            .iter()
            .map(|row| allocation::json_clone_bytes(&pending_document(row).body).unwrap())
            .sum();
        std::hint::black_box(total);
    });
    time("encoded length (counting writer)", &mut || {
        let mut budget = ResultBudget::new(usize::MAX);
        for row in &rows {
            budget.account(&pending_document(row).body).unwrap();
        }
        std::hint::black_box(budget.bytes);
    });
    let numbers: Vec<String> = (0..10_000)
        .map(|i| match i % 4 {
            0 => ((i * 7919) % 10_000).to_string(),
            1 => format!("{}.{:02}", i, i % 100),
            2 => format!("-{}", i * 1000),
            _ => (1_700_000_000_000u64 + i as u64).to_string(),
        })
        .collect();
    time("decimal parse", &mut || {
        let parsed: Vec<_> = numbers
            .iter()
            .map(|text| crate::scalar::decimal(text).unwrap())
            .collect();
        std::hint::black_box(parsed);
    });
    time("deep clone of body", &mut || {
        let cloned: Vec<_> = rows
            .iter()
            .map(|row| pending_document(row).body.clone())
            .collect();
        std::hint::black_box(cloned);
    });
}
