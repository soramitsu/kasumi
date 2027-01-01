//! Complete ascending-count requests that exhaust or skip the prefix probe.
//! The heap benchmarks use the same postings in both tie directions.
use super::{CountRank, FORCE, Force, GroupOrder, bounds_queries::Order, plan};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::Counts,
    source_test_utils::{FixtureQueries, pending, query_memory},
    structured::Posting,
};
use kasumi_types::{
    CollectionDefinition, CollectionRetentionClass, CollectionState, CollectionWriteMode, Document,
    Limits, QueryRequest,
};
use serde_json::json;
use std::collections::BTreeMap;

pub(super) const GROUPS: usize = 128;

#[derive(Clone, Copy, Debug)]
pub(super) enum Shape {
    Ties,
    Replace,
    Early,
    Late,
}

pub(super) const SHAPES: [Shape; 4] = [Shape::Ties, Shape::Replace, Shape::Early, Shape::Late];

impl Shape {
    fn count(self, key: usize) -> usize {
        let edge = key.min(GROUPS - 1 - key);
        match self {
            // Later minima tie with every initial winner.
            Self::Ties => {
                if edge < 32 {
                    31
                } else {
                    33
                }
            }
            // Descending pairs from 48 to 16, skipping 32. The four
            // central postings are the only minima.
            Self::Replace => 47 - edge / 2 + usize::from(edge < 32),
            Self::Early => match edge {
                0..=4 => 1,
                5..=9 => 63,
                _ => 32,
            },
            Self::Late => match edge {
                2 | 3 => 1,
                4 | 5 => 63,
                _ => 32,
            },
        }
    }

    fn winners(self) -> &'static [usize] {
        match self {
            Self::Ties => &[0, 1, 2, 3],
            Self::Replace => &[62, 63, 64, 65],
            Self::Early => &[0, 1, 2, 3, 4],
            Self::Late => &[2, 3, 124, 125],
        }
    }
}

pub(super) fn cases(shape: Shape) -> &'static [(&'static str, bool, usize)] {
    match shape {
        Shape::Ties => &[("ties", false, 4), ("ties_reverse", true, 4)],
        Shape::Replace => &[("replace", false, 4), ("replace_reverse", true, 4)],
        Shape::Early => &[("early", false, 5), ("early_reverse", true, 5)],
        Shape::Late => &[("late", false, 4), ("late_reverse", true, 4)],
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
    let documents = (0..GROUPS)
        .flat_map(|key| std::iter::repeat_n(key, shape.count(key)))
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
    let rows = BTreeMap::from([(
        "orders".into(),
        CollectionState {
            definition: definition.into(),
            documents,
            data_epoch: 1,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
        },
    )]);
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let index = &indexes.collections["orders"].structured;
    assert_eq!(index.ids.len(), 4096);
    assert!(
        index.fields["/region"]
            .entries
            .values()
            .map(Posting::len)
            .eq((0..GROUPS).map(|key| shape.count(key)))
    );
    (rows, indexes)
}

fn requests(shape: Shape, timed: bool) {
    let (rows, indexes) = fixture(shape);
    let index = &indexes.collections["orders"].structured;
    let limits = Limits {
        max_query_groups: GROUPS,
        max_query_candidates: index.ids.len(),
        ..Limits::default()
    };
    let short_groups = Limits {
        max_query_groups: GROUPS - 1,
        ..limits.clone()
    };
    let short_rows = Limits {
        max_query_candidates: index.ids.len() - 1,
        ..limits.clone()
    };
    let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
    for &(name, reverse, limit) in cases(shape) {
        let direction = if reverse {
            Order::LowReverse
        } else {
            Order::Low
        };
        let query = direction.request(limit);
        let order = GroupOrder::new(&query).unwrap();
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        let expected: Vec<_> = shape
            .winners()
            .iter()
            .map(|&key| {
                let key = if reverse { GROUPS - 1 - key } else { key };
                json!({"group":{"region":key},"values":{"rows":shape.count(key)}})
            })
            .collect();
        assert_eq!(oracle.aggregates, expected, "{name}");

        for rust in [false, true] {
            Counts.with_rust(rust, || {
                // collect_groups reaches whole_lowest only for a whole
                // posting plan, ascending rank and no certified prefix.
                let planned = plan(
                    index,
                    &query,
                    &index.ids,
                    true,
                    &QueryCancellation::default(),
                    &mut query_memory(),
                )
                .unwrap()
                .unwrap();
                assert!(planned.whole, "{name}");
                let rank = CountRank::from_order(&order, GROUPS, GROUPS, &limits).unwrap();
                assert!(!rank.descending, "{name}");
                assert_eq!(rank.reverse_ties, reverse, "{name}");
                assert_eq!(rank.limit, limit, "{name}");
                let probe = if limit > GROUPS / 32 { 0 } else { GROUPS / 32 };
                let token = QueryCancellation::after_checks(probe);
                assert_eq!(
                    rank.whole_prefix(planned.field, index.ids.len(), &token)
                        .unwrap(),
                    None,
                    "{name}"
                );
                assert!(token.check().is_err(), "{name}");

                assert_eq!(execute(&query).unwrap(), oracle, "{name}");
                let err = indexes
                    .execute_fixture(&rows, &query, &short_groups)
                    .unwrap_err();
                assert_eq!(err.message, "query group budget exceeded", "{name}");
                let err = indexes
                    .execute_fixture(&rows, &query, &short_rows)
                    .unwrap_err();
                assert_eq!(err.message, "query candidate budget exceeded", "{name}");
            });
        }
        if timed {
            Counts.compare(
                &format!("lowest_query_{name}"),
                std::slice::from_ref(&query),
                4,
                |q| execute(q).unwrap(),
            );
        }
    }
}

fn run(timed: bool) {
    for shape in SHAPES {
        requests(shape, timed);
    }
}

#[test]
fn whole_lowest_queries_preserve_ties_and_budgets_after_a_prefix_miss() {
    run(false);
}

#[test]
#[ignore = "paired release-mode requests for the lowest whole-collection counts"]
fn bench_makoto_lowest_queries() {
    run(true);
}
