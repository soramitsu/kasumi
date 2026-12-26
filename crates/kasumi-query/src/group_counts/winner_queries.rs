//! Whole-collection pages whose decisive posting falls just inside or
//! just outside the prefix probe. The two ends have mirrored extrema.
use super::{CountRank, FORCE, Force, GroupOrder, plan};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::Counts,
    source_test_utils::{FixtureQueries, pending, query_memory},
};
use kasumi_types::{
    Aggregation, CollectionDefinition, CollectionRetentionClass, CollectionState,
    CollectionWriteMode, Document, Limits, QueryRequest,
};
use serde_json::json;
use std::collections::BTreeMap;

const GROUPS: usize = 256;
const PROBE: usize = 8;

fn fixture() -> BTreeMap<String, CollectionState> {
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
        .flat_map(|key| {
            let high = [0, 1, 4, 7, 8, 64, 65, 127];
            let count = if high.contains(&key) {
                31
            } else if high.contains(&(GROUPS - 1 - key)) {
                1
            } else {
                16
            };
            std::iter::repeat_n(key, count)
        })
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
    let rows = fixture();
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let index = &indexes.collections["orders"].structured;
    let field = &index.fields["/region"];
    assert_eq!(index.ids.len(), 4096);
    assert_eq!(field.entries.len(), GROUPS);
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
    let base = QueryRequest::new("orders")
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count());
    let high = base.clone().sort_desc("/values/rows");
    let low = base.sort_asc("/values/rows");
    let high_reverse = high.clone().sort_desc("/group/region");
    let low_reverse = low.clone().sort_desc("/group/region");

    // There are four winners in the first eight keys, with a fifth at
    // position nine. Reversing the tie order instead finds none in eight.
    for (name, order, count, keys, prefix) in [
        ("high_early", &high, 31, [0, 1].as_slice(), Some(2)),
        ("high_last", &high, 31, &[0, 1, 4, 7], Some(8)),
        ("high_beyond", &high, 31, &[0, 1, 4, 7, 8], None),
        ("high_none", &high_reverse, 31, &[127, 65], None),
        ("low_early", &low_reverse, 1, &[255, 254], Some(2)),
        ("low_last", &low_reverse, 1, &[255, 254, 251, 248], Some(8)),
        (
            "low_beyond",
            &low_reverse,
            1,
            &[255, 254, 251, 248, 247],
            None,
        ),
        ("low_none", &low, 1, &[128, 190], None),
    ] {
        let query = order.clone().limit(keys.len());
        let order = GroupOrder::new(&query).unwrap();
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        let expected: Vec<_> = keys
            .iter()
            .map(|key| json!({"group":{"region":key},"values":{"rows":count}}))
            .collect();
        assert_eq!(oracle.aggregates, expected, "{name}");

        for rust in [false, true] {
            Counts.with_rust(rust, || {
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
                let visits = prefix.unwrap_or(PROBE);
                let token = QueryCancellation::after_checks(visits);
                assert_eq!(
                    rank.whole_prefix(field, index.ids.len(), &token).unwrap(),
                    prefix,
                    "{name}"
                );
                assert!(token.check().is_err(), "{name}");
                let short = QueryCancellation::after_checks(visits - 1);
                let err = rank
                    .whole_prefix(field, index.ids.len(), &short)
                    .unwrap_err();
                assert_eq!(err.message, "query work cancelled", "{name}");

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
                &format!("winner_query_{name}"),
                std::slice::from_ref(&query),
                4,
                |q| execute(q).unwrap(),
            );
        }
    }
}

#[test]
fn winner_queries_preserve_ties_at_the_probe_boundary() {
    run(false);
}

#[test]
#[ignore = "paired release-mode requests at the last allowed posting"]
fn bench_makoto_winner_queries() {
    run(true);
}
