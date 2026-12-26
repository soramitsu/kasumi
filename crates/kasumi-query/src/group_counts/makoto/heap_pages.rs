//! Count-ranked pages from selective and whole postings. Verify each full-heap
//! decision before timing the complete requests with tracing disabled.
use super::super::{CountRank, FORCE, Force, Frontier, GroupOrder};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::Counts,
    source_test_utils::{FixtureQueries, pending},
};
use kasumi_types::{
    Aggregation, CollectionDefinition, CollectionRetentionClass, CollectionState,
    CollectionWriteMode, Document, ErrorCode, Filter, Limits, QueryRequest,
};
use serde_json::{Value, json};
use std::{cell::Cell, collections::BTreeMap};

thread_local! {
    pub(in crate::group_counts) static EXPECTED: Cell<Option<&'static [Frontier]>> = const { Cell::new(None) };
}

#[inline]
pub(in crate::group_counts) fn inspect_frontier(action: Frontier) {
    if let Some(path) = EXPECTED.get() {
        let (&next, rest) = path.split_first().expect("extra heap decision");
        assert_eq!(action, next);
        EXPECTED.set(Some(rest));
    }
}

fn fixture() -> BTreeMap<String, CollectionState> {
    let definition = CollectionDefinition {
        name: "orders".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type":"object"}),
        strict_read_audit: false,
        indexes: serde_json::from_value(json!([
            {"name":"segment","fields":[{"path":"/segment","kind":"string"}]},
            {"name":"region","fields":[{"path":"/region","kind":"string"}]},
            {"name":"uniform","fields":[{"path":"/uniform","kind":"number"}]},
            {"name":"skew","fields":[{"path":"/skew","kind":"number"}]}
        ]))
        .unwrap(),
    };
    let documents = (0..4096)
        .map(|i| {
            // First 512 rows match. The next 31 make g03's posting
            // exactly as large as the ascending-key tie cutoff.
            let group = match i {
                0..96 => i / 32,
                96 | 512..543 => 3,
                97..449 => 4,
                449..481 => 5,
                481..512 => 33 + (i - 481),
                _ => 5 + i % 28,
            };
            let segment = if i < 512 {
                "selected".to_owned()
            } else {
                format!("other-{}", i % 128)
            };
            let id = format!("{i:04}");
            // Two rows move from the far end to the first three keys.
            let uniform = i % 128;
            let skew = match i {
                125 => 0,
                126 => 2,
                _ => uniform,
            };
            let doc = pending(Document {
                id: id.clone(),
                version: 1,
                body: json!({
                    "region":format!("g{group:02}"), "segment":segment,
                    "uniform": uniform, "skew": skew
                }),
            });
            (id, doc)
        })
        .collect();
    BTreeMap::from([(
        "orders".into(),
        CollectionState {
            definition: definition.into(),
            documents,
            data_epoch: 1,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
        },
    )])
}

fn run(timed: bool) {
    use Frontier::{Count, Skip, Stop};
    let rows = fixture();
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let page = |name: &str,
                query: &QueryRequest,
                limits: &Limits,
                expected: &[Value],
                path: &'static [Frontier]| {
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(oracle.aggregates, expected);
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                EXPECTED.set(Some(path));
                let result = execute(query);
                assert_eq!(EXPECTED.take(), Some([].as_slice()));
                assert_eq!(result.unwrap(), oracle);
            });
        }
        if timed {
            Counts.compare(
                &format!("cost_query_heap_{name}"),
                std::slice::from_ref(query),
                4,
                |q| execute(q).unwrap(),
            );
        }
    };
    let request = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .limit(3);
    let high = request.clone().sort_desc("/values/rows");
    let low = request.sort_asc("/values/rows").sort_desc("/group/region");
    let largest = [("g04", 352), ("g00", 32), ("g01", 32)];
    let smallest = [("g63", 1), ("g62", 1), ("g61", 1)];
    let high_path: &'static [Frontier] = &[Skip, Count, Count, Stop];
    for (name, query, cap, winners, path) in [
        // Skip g03 on equality. Count g04 and g05. The 32 unaccounted
        // matches cannot displace a winner, even if all are in one group.
        ("high", &high, 64, largest, high_path),
        ("low", &low, 64, smallest, &[Stop]),
        // All 37 nonempty groups fit but the dictionary alone cannot
        // establish that, so every posting must be counted.
        ("scan", &high, 37, largest, &[]),
    ] {
        let limits = Limits {
            max_query_groups: cap,
            ..Limits::default()
        };
        let expected = winners.map(|(key, n)| json!({"group":{"region":key},"values":{"rows":n}}));
        page(name, query, &limits, &expected, path);
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let denied = Limits {
                    max_query_groups: 36,
                    ..Limits::default()
                };
                let error = indexes.execute_fixture(&rows, query, &denied).unwrap_err();
                assert_eq!(error.code, ErrorCode::ResourceExhausted);
            });
        }
    }

    let limits = Limits::default();
    let whole = |path: &str| {
        QueryRequest::new("orders")
            .group_by([path])
            .aggregate("rows", Aggregation::count())
            .limit(2)
    };
    let uniform = whole("/uniform")
        .sort_desc("/values/rows")
        .sort_desc("/group/uniform");
    let hit = whole("/skew").sort_desc("/values/rows");
    let miss = whole("/skew").sort_asc("/values/rows");
    // For 128 groups the probe budget is four. The largest counts
    // occur within three entries, the smallest require whole_lowest.
    let no_steps: &'static [Frontier] = &[];
    for (name, query, keys, count, prefix, checks, path) in [
        ("uniform", uniform, [127, 126], 32, Some(2), 0, no_steps),
        ("hit", hit, [0, 2], 33, Some(3), 3, &[Count]),
        ("miss", miss, [125, 126], 31, None, 4, no_steps),
    ] {
        let index = &indexes.collections["orders"].structured;
        let field = &index.fields[&query.group_by[0]];
        assert_eq!(field.entries.len(), 128);
        let order = GroupOrder::new(&query).unwrap();
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let rank = CountRank::from_order(&order, 128, 128, &limits).unwrap();
                let probe = |n| {
                    rank.whole_prefix(field, index.ids.len(), &QueryCancellation::after_checks(n))
                };
                assert_eq!(probe(checks).unwrap(), prefix);
                if checks > 0 {
                    assert_eq!(
                        probe(checks - 1).unwrap_err().message,
                        "query work cancelled"
                    );
                }
            });
        }
        let key = &query.group_by[0][1..];
        let expected = keys.map(|k| json!({"group":{(key):k},"values":{"rows":count}}));
        // `makoto-topk` selects whole partitions without these decisions.
        let traced = if cfg!(feature = "makoto-topk") {
            no_steps
        } else {
            path
        };
        page(name, &query, &limits, &expected, traced);
    }
}

#[test]
fn ranked_pages_preserve_ties_and_honor_the_group_budget() {
    run(false);
}

#[test]
#[ignore = "paired release-mode count-ranked posting queries"]
fn bench_makoto_heap_pages() {
    run(true);
}
