//! Complete count-ranked requests on whole scalar partitions. The collector
//! benchmarks use the same indexes, including their deletion history.
use super::{FORCE, Force};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::Counts,
    source_test_utils::{FixtureQueries, pending},
    structured::Posting,
};
use kasumi_types::{
    Aggregation, CollectionDefinition, CollectionRetentionClass, CollectionState,
    CollectionWriteMode, Document, Limits, QueryRequest,
};
use serde_json::json;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
};

thread_local! {
    // Number of visits and the last bounds. Disabled during timing.
    static TRACE: Cell<Option<(usize, usize, usize)>> = const { Cell::new(None) };
}

#[inline]
pub(super) fn observe(low: usize, high: usize) {
    if let Some((visits, _, _)) = TRACE.get() {
        TRACE.set(Some((visits + 1, low, high)));
    }
}

const GROUPS: usize = 128;

#[derive(Clone, Copy, Debug)]
pub(super) enum Shape {
    Uniform,
    Stale,
    Balanced,
    StaleBalanced,
    Almost,
    Skew,
}

impl Shape {
    fn count(self, key: usize) -> usize {
        match self {
            Self::Uniform | Self::Stale => 32,
            Self::Balanced | Self::StaleBalanced => 32 + usize::from(key < 4),
            // Moving one row away from uniform adds exactly one equal pair.
            Self::Almost => match key {
                0 => 33,
                127 => 31,
                _ => 32,
            },
            Self::Skew => match key {
                0 | 2 | 125 | 127 => 993,
                _ => 1,
            },
        }
    }
}

pub(super) fn fixture(shape: Shape) -> (BTreeMap<String, CollectionState>, QueryIndexes) {
    let definition = CollectionDefinition {
        name: "orders".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type":"object"}),
        strict_read_audit: false,
        indexes: serde_json::from_value(json!([
            {"name":"region","fields":[{"path":"/region","kind":"number"}]}
        ]))
        .unwrap(),
    };
    let stale = matches!(shape, Shape::Stale | Shape::StaleBalanced);
    let removed = if stale { 8 } else { 0 };
    let documents = (0..GROUPS)
        .flat_map(|key| std::iter::repeat_n(key, shape.count(key)))
        .chain(std::iter::repeat_n(0, removed))
        .enumerate()
        .map(|(i, key)| {
            let id = format!("{i:04}");
            let slot = pending(Document {
                id: id.clone(),
                version: 1,
                body: json!({"region":key}),
            });
            (id, slot)
        })
        .collect();
    let mut rows = BTreeMap::from([(
        "orders".into(),
        CollectionState {
            definition: definition.into(),
            documents,
            data_epoch: 1,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
        },
    )]);
    let mut indexes = QueryIndexes::build_fixture(&rows).unwrap();
    if stale {
        let previous = rows.clone();
        let state = rows.get_mut("orders").unwrap();
        state.data_epoch += 1;
        let end = state.documents.len();
        let mut changed = BTreeSet::new();
        for i in end - removed..end {
            let id = format!("{i:04}");
            assert!(state.documents.remove(&id).is_some());
            changed.insert(id);
        }
        indexes = indexes
            .update_fixture(
                &previous,
                &rows,
                &BTreeMap::from([("orders".into(), changed)]),
            )
            .unwrap();
    }
    let field = &indexes.collections["orders"].structured.fields["/region"];
    assert_eq!(field.max_posting_len, shape.count(0) + removed);
    assert!(
        field
            .entries
            .values()
            .map(Posting::len)
            .eq((0..GROUPS).map(|key| shape.count(key)))
    );
    (rows, indexes)
}

#[derive(Clone, Copy)]
pub(super) enum Order {
    High,
    Low,
    LowReverse,
}

impl Order {
    pub(super) fn request(self, limit: usize) -> QueryRequest {
        let request = QueryRequest::new("orders")
            .group_by(["/region"])
            .aggregate("rows", Aggregation::count())
            .limit(limit);
        match self {
            Order::High => request.sort_desc("/values/rows"),
            Order::Low => request.sort_asc("/values/rows"),
            Order::LowReverse => request.sort_asc("/values/rows").sort_desc("/group/region"),
        }
    }
}

fn pages(shape: Shape, timed: bool) {
    let (rows, indexes) = fixture(shape);
    let (low, high) = match shape {
        Shape::Uniform | Shape::Stale => (32, 32),
        Shape::Balanced | Shape::StaleBalanced => (32, 33),
        Shape::Almost => (1, 33),
        Shape::Skew => (1, 993),
    };
    let limits = Limits {
        max_query_groups: GROUPS,
        max_query_candidates: rows["orders"].documents.len(),
        ..Limits::default()
    };
    let denied = Limits {
        max_query_groups: GROUPS - 1,
        ..limits.clone()
    };
    let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
    for &(name, order, winners) in cases(shape) {
        let query = order.request(winners.len());
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        let expected: Vec<_> = winners
            .iter()
            .map(|&key| json!({"group":{"region":key},"values":{"rows":shape.count(key)}}))
            .collect();
        assert_eq!(oracle.aggregates, expected, "{name}");
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                TRACE.set(Some((0, 0, 0)));
                let response = execute(&query);
                assert_eq!(TRACE.take(), Some((1, low, high)), "{name}");
                assert_eq!(response.unwrap(), oracle, "{name}");

                // A short page cannot hide that the complete group set
                // exceeds the cap. Pruning must stay disabled in this case.
                TRACE.set(Some((0, 0, 0)));
                let error = indexes.execute_fixture(&rows, &query, &denied).unwrap_err();
                assert_eq!(TRACE.take(), Some((0, 0, 0)), "{name}");
                assert_eq!(error.message, "query group budget exceeded", "{name}");
                let error = indexes
                    .execute_with_cancellation_fixture(
                        &rows,
                        &query,
                        &limits,
                        &QueryCancellation::after_checks(8),
                    )
                    .unwrap_err();
                assert_eq!(error.message, "query work cancelled", "{name}");
            });
        }
        if timed {
            Counts.compare(
                &format!("bounds_query_{name}"),
                std::slice::from_ref(&query),
                4,
                |q| execute(q).unwrap(),
            );
        }
    }
}

pub(super) const SHAPES: [Shape; 6] = [
    Shape::Uniform,
    Shape::Stale,
    Shape::Balanced,
    Shape::StaleBalanced,
    Shape::Almost,
    Shape::Skew,
];

pub(super) fn cases(shape: Shape) -> &'static [(&'static str, Order, &'static [usize])] {
    use Order::{High, Low, LowReverse};
    match shape {
        Shape::Uniform => &[
            ("uniform_high", High, &[0, 1, 2, 3]),
            ("uniform_low", LowReverse, &[127, 126, 125, 124]),
        ],
        Shape::Stale => &[("stale_uniform", High, &[0, 1, 2, 3])],
        // The probe can inspect four keys. A fifth winner requires a full
        // ranking pass, as do the first four minima in ascending tie order.
        Shape::Balanced => &[
            ("balanced_high", High, &[0, 1, 2, 3]),
            ("balanced_low", LowReverse, &[127, 126, 125, 124]),
            ("balanced_miss", Low, &[4, 5, 6, 7]),
            ("balanced_scan", High, &[0, 1, 2, 3, 4]),
        ],
        Shape::StaleBalanced => &[
            ("stale_high", High, &[0, 1, 2, 3]),
            ("stale_low", LowReverse, &[127, 126, 125, 124]),
        ],
        Shape::Almost => &[
            ("almost_high", High, &[0, 1]),
            ("almost_low", LowReverse, &[127, 126]),
        ],
        Shape::Skew => &[
            ("skew_high", High, &[0, 2]),
            ("skew_low", Low, &[1, 3]),
            ("skew_miss", High, &[0, 2, 125]),
        ],
    }
}

fn run(timed: bool) {
    for shape in SHAPES {
        pages(shape, timed);
    }
}

#[test]
fn ranked_whole_queries_check_bounds_ties_and_group_limits() {
    run(false);
}

#[test]
#[ignore = "paired release-mode whole-collection ranked queries"]
fn bench_makoto_bounds_queries() {
    run(true);
}
