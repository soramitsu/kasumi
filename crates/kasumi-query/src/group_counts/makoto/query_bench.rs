//! Compare the planners during complete resident requests. Only test builds
//! use this dispatch. The scalar benchmarks still call the kernels directly.
use super::super::{
    Allowance, Alternative, Decision, Endpoint, FORCE, Filtered, Force, Frontier, Intersect,
    Lookup, Prefix, Route, classify, classify_in, plan,
};
use crate::{
    QueryCancellation, QueryIndexes, QueryMemory, QueryWorkspace,
    paired_bench::Counts,
    scalar::Scalar,
    source_test_utils::{FixtureQueries, ResidentSource, pending, query_memory},
    structured::{IdSet, Posting, Structured},
};
use kasumi_types::{
    Aggregation, CollectionDefinition, CollectionRetentionClass, CollectionState,
    CollectionWriteMode, Document, ErrorCode, Filter, Limits, QueryRequest, QueryResponse,
};
use serde_json::json;
use std::collections::BTreeMap;

macro_rules! select {
    ($vis:vis $name:ident, $rust:ident, ($($arg:ident: $ty:ty),+) -> $output:ty) => {
        #[inline]
        $vis fn $name($($arg: $ty),+) -> $output {
            if Counts.use_rust() {
                super::super::$rust($($arg),+)
            } else {
                super::$name($($arg),+)
            }
        }
    };
}

select!(pub(crate) intersect, rust_intersect, (p: usize, n: usize) -> (Intersect, usize));
select!(pub(crate) document_cost, rust_document_cost, (n: usize, universe: usize) -> usize);
select!(pub(crate) hash_steps, rust_hash_steps, (values: usize, n: usize, universe: usize) -> usize);
select!(pub(crate) packed_size, rust_packed_size, (values: usize, n: usize, universe: usize) -> bool);
select!(pub(crate) ordered_upper, rust_ordered_upper, (values: usize, n: usize, universe: usize) -> usize);
select!(pub(crate) ordered_lower, rust_ordered_lower, (values: usize, n: usize, universe: usize) -> usize);
select!(pub(in crate::group_counts) route, rust_route,
        (n: usize, universe: usize, whole: bool, ranked: bool, packable: bool) -> Route);
select!(pub(in crate::group_counts) alternative, rust_alternative,
        (values: usize, classify: usize, hash: usize, budget: usize, upper: usize) -> Alternative);
select!(pub(in crate::group_counts) decision, rust_decision,
        (lower: usize, upper: usize, cutoff: usize) -> Decision);
select!(pub(in crate::group_counts) classification, rust_classification,
        (values: usize, n: usize, universe: usize) -> Option<usize>);
select!(pub(in crate::group_counts) lookup, rust_lookup,
        (first: usize, lo: usize, hi: usize, total: usize) -> Lookup);
select!(pub(in crate::group_counts) endpoint, rust_endpoint,
        (width: usize, other: usize) -> Endpoint);
select!(pub(in crate::group_counts) short_key, rust_short_key, (width: usize) -> bool);
select!(pub(in crate::group_counts) allowance, rust_allowance,
        (values: usize, cost: usize, cutoff: usize) -> Allowance);
select!(pub(in crate::group_counts) bins, rust_bins,
        (distinct: usize, remaining: usize, strings: bool, ranked: bool) -> bool);
select!(pub(in crate::group_counts) bin_record, rust_bin_record,
        (i: usize, count: u64, ranked: bool) -> bool);
select!(pub(in crate::group_counts) bin_pending, rust_bin_pending,
        (i: usize, count: u64, ranked: bool) -> u64);
select!(pub(in crate::group_counts) count_key, rust_count_key,
        (count: usize, descending: bool) -> usize);
select!(pub(in crate::group_counts) priority, rust_priority,
        (count: u64, i: u8, descending: bool, reverse: bool) -> (u64, u8));
select!(pub(in crate::group_counts) frontier, rust_frontier,
        (remaining: usize, posting: usize, cutoff: usize, descending: bool) -> Frontier);
select!(pub(in crate::group_counts) rankable, rust_rankable,
        (bound: usize, budget: usize, possible: usize, limit: usize) -> bool);
select!(pub(in crate::group_counts) prefix, rust_prefix,
        (values: usize, limit: usize, low: usize, high: usize, descending: bool) -> Prefix);

const GROUPS: usize = 16;
const PER_GROUP: usize = 256;

#[derive(Clone, Copy)]
enum Shape {
    Short,
    Tiny,
    Suffix,
    Prefix,
    Mixed,
    Unshared,
}

impl Shape {
    fn id(self, i: usize) -> String {
        match self {
            Self::Short => format!("{i:08}"),
            Self::Tiny => format!("{i:04}"),
            Self::Suffix => format!("tenant/東京/{i:08}"),
            Self::Prefix => format!("tenant/東京/{i:04}/orders"),
            Self::Unshared => format!("{i:04}/tenant/東京/orders"),
            Self::Mixed => {
                // Both sets have ten-byte endpoints. Interior lookups must
                // still fall back when the width differs from that sample.
                let suffix = match i % 16 {
                    4..=7 => "",
                    8..=11 => "/tenant/東京/orders",
                    _ => "東京",
                };
                format!("{i:04}{suffix}")
            }
        }
    }
}

fn fixture(selective: Option<(usize, usize)>, shape: Shape) -> BTreeMap<String, CollectionState> {
    fixture_by_id(selective, |i| shape.id(i))
}

pub(in crate::group_counts) fn fixture_by_id(
    selective: Option<(usize, usize)>,
    make_id: impl Fn(usize) -> String,
) -> BTreeMap<String, CollectionState> {
    let definition = CollectionDefinition {
        name: "orders".into(),
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type":"object"}),
        strict_read_audit: false,
        indexes: serde_json::from_value(json!([
            {"name":"segment","fields":[{"path":"/segment","kind":"string"}]},
            {"name":"region","fields":[{"path":"/region","kind":"string"}]}
        ]))
        .unwrap(),
    };
    let documents = (0..GROUPS * PER_GROUP)
        .map(|i| {
            let body = if let Some((values, matches)) = selective {
                // Keep the filter too large for a joint table. The selected
                // groups tie in count, with absent and null first in ID order.
                let segment = if i < matches {
                    "selected".to_owned()
                } else {
                    format!("other-{:03}", i % 128)
                };
                match i % values {
                    0 => json!({"segment":segment}),
                    1 => json!({"region":null,"segment":segment}),
                    g => json!({"region":format!("g{g:02}"),"segment":segment}),
                }
            } else {
                let group = i % GROUPS;
                // An odd stride permutes all 256 rows of each interleaved group.
                let pos = (73 * (i / GROUPS) + 113 * group) % PER_GROUP;
                let sparse = 7 + 2 * (group % 4);
                let dense = 90 + 4 * (group % 4);
                let segment = if pos < sparse {
                    "sparse".to_owned()
                } else if pos < sparse + dense {
                    "dense".to_owned()
                } else {
                    format!("other-{:02}", pos % 16)
                };
                json!({"region":format!("g{group:02}"),"segment":segment})
            };
            let id = make_id(i);
            let doc = pending(Document {
                id: id.clone(),
                version: 1,
                body,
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
    let rows = fixture(None, Shape::Short);
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let structured = &indexes.collections["orders"].structured;
    assert!(structured.joint.is_none());
    let limits = Limits::default();
    let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
    for (segment, counts, total, packed) in [
        ("sparse", [7, 9, 11, 13], 160, false),
        ("dense", [90, 94, 98, 102], 1536, true),
    ] {
        let request = QueryRequest::new("orders")
            .filter(Filter::new().eq("/segment", segment))
            .group_by(["/region"])
            .aggregate("rows", Aggregation::count());
        let Posting::Many(ids) =
            &structured.fields["/segment"].entries[&Scalar::String(segment.into())]
        else {
            panic!("filter must have a resident posting");
        };
        assert_eq!(ids.len(), total);

        // Verify complete responses against a separate document walk, plus
        // independent per-region counts. No forcing during planning or timing.
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&request);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        let expected: Vec<_> = (0..GROUPS)
            .map(|g| json!({"group":{"region":format!("g{g:02}")},"values":{"rows":counts[g%4]}}))
            .collect();
        assert_eq!(oracle.aggregates, expected);
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let mut memory = query_memory();
                let selected = plan(
                    structured,
                    &request,
                    ids,
                    true,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap()
                .expect("selective posting plan");
                assert!(!selected.whole);
                assert!(matches!(
                    (&selected.filtered, packed),
                    (Filtered::Ordered, false) | (Filtered::Packed(_), true)
                ));
                selected.release(&mut memory).unwrap();
                assert_eq!(execute(&request).unwrap(), oracle);
            });
        }
        if timed {
            Counts.compare(
                &format!("cost_query_{segment}"),
                std::slice::from_ref(&request),
                4,
                |q| execute(q).unwrap(),
            );
        }
    }
}

fn classifier_components(shape: Shape, index: &Structured, ids: &IdSet, timed: bool) {
    let label = match shape {
        Shape::Short => "short",
        Shape::Tiny => "tiny",
        Shape::Suffix => "suffix",
        Shape::Prefix => "prefix",
        Shape::Mixed => "mixed_id",
        Shape::Unshared => "unshared",
    };
    let field = &index.fields["/region"];
    let missing = &field.entries[&Scalar::Missing];
    // Independent owners prevent an identity shortcut. Exactly one of
    // every four IDs belongs to the missing-value posting.
    let probes: Vec<_> = (0..1024).map(|i| shape.id(4051 * i % 4096)).collect();
    let cancel = QueryCancellation::default();
    let count = |set: &IdSet| {
        classify::counts(
            field,
            set,
            Some(index.ids.len()),
            &cancel,
            &mut query_memory(),
        )
        .unwrap()
    };
    let mut expected = [0; classify::MAX_VALUES];
    expected[..4].fill(ids.len() / 4);
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            assert_eq!(
                classify::likely_packed_ids(ids, &index.ids),
                !matches!(shape, Shape::Unshared | Shape::Prefix)
            );
            for (i, probe) in probes.iter().enumerate() {
                assert_eq!(classify::contains(missing, probe), i % 4 == 0);
            }
            assert_eq!(count(ids), expected);
            let mut memory = query_memory();
            let error = classify::counts(
                field,
                ids,
                Some(index.ids.len()),
                &QueryCancellation::after_checks(12),
                &mut memory,
            )
            .unwrap_err();
            assert_eq!(error.message, "query work cancelled");
            assert_eq!(memory.live_bytes(), 0);
        });
    }
    if timed {
        Counts.compare(&format!("cost_lookup_ids_{label}"), &probes, 2, |id| {
            classify::contains(missing, id)
        });
        Counts.compare(
            &format!("cost_classify_ids_{label}"),
            std::slice::from_ref(ids),
            4,
            |set| count(set),
        );
    }
}

// The IN planner applies the endpoint discount to each distinct posting.
// Repeating one operand must leave the candidate budget and counts intact.
fn disjoint_counts(
    shape: Shape,
    index: &Structured,
    request: &QueryRequest,
    execute: impl Fn(&QueryRequest) -> kasumi_types::Result<QueryResponse>,
    timed: bool,
) {
    let operands = ["selected", "other-000", "selected"];
    let request = QueryRequest {
        filter: Filter::new().is_in("/segment", operands),
        ..request.clone()
    };
    let previous = FORCE.replace(Some(Force::Documents));
    let oracle = execute(&request);
    FORCE.set(previous);
    let oracle = oracle.unwrap();
    // The initial 256 candidates split evenly. Another 30 rows, starting
    // at 256 and spaced 128 apart, all have no region field.
    assert_eq!(
        oracle.aggregates,
        [
            json!({"group":{}, "values":{"rows":94}}),
            json!({"group":{"region":null}, "values":{"rows":64}}),
            json!({"group":{"region":"g02"}, "values":{"rows":64}}),
        ]
    );
    let suffix = matches!(shape, Shape::Suffix);
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let mut memory = query_memory();
            let result = classify_in(
                index,
                "/segment",
                &operands.map(serde_json::Value::from),
                &request,
                286,
                &QueryCancellation::default(),
                &mut memory,
            )
            .unwrap();
            assert_eq!(result.is_some(), suffix);
            if let Some(known) = result {
                assert_eq!(known.matched, 286);
                assert_eq!(&known.bins[..4], &[94, 64, 64, 64]);
            }
            assert_eq!(memory.live_bytes(), 0);
            assert_eq!(execute(&request).unwrap(), oracle);
        });
    }
    if timed {
        Counts.compare(
            if suffix {
                "cost_query_in_suffix"
            } else {
                "cost_query_in_unshared"
            },
            std::slice::from_ref(&request),
            4,
            |q| execute(q).unwrap(),
        );
    }
}

fn selective_queries(timed: bool) {
    let limits = Limits::default();
    let request = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .sort_desc("/values/rows")
        .limit(3);
    // With four values, classification is cheapest at 160 candidates.
    // At 256 only the endpoint discount can beat ordered intersections.
    for (name, groups, matched, shape) in [
        ("cost_query_documents", 64, 16, Shape::Short),
        ("cost_query_classify", 4, 160, Shape::Short),
        ("cost_query_hash", 64, 512, Shape::Short),
        ("cost_query_tiny", 4, 256, Shape::Tiny),
        ("cost_query_suffix", 4, 256, Shape::Suffix),
        ("cost_query_prefix", 4, 160, Shape::Prefix),
        ("cost_query_mixed_id", 4, 256, Shape::Mixed),
        ("cost_query_unshared", 4, 256, Shape::Unshared),
    ] {
        let rows = fixture(Some((groups, matched)), shape);
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let structured = &indexes.collections["orders"].structured;
        assert!(structured.joint.is_none());
        let Posting::Many(ids) =
            &structured.fields["/segment"].entries[&Scalar::String("selected".into())]
        else {
            panic!("filter must have a resident posting");
        };
        assert_eq!(ids.len(), matched);
        if groups == 4 {
            classifier_components(shape, structured, ids, timed);
        }
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
        if matches!(shape, Shape::Suffix | Shape::Unshared) {
            disjoint_counts(shape, structured, &request, execute, timed);
        }
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&request);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        let count = matched.div_ceil(groups);
        assert_eq!(
            oracle.aggregates,
            [
                json!({"group":{}, "values":{"rows":count}}),
                json!({"group":{"region":null}, "values":{"rows":count}}),
                json!({"group":{"region":"g02"}, "values":{"rows":count}}),
            ]
        );
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let mut memory = query_memory();
                let selected = plan(
                    structured,
                    &request,
                    ids,
                    true,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap();
                let filtered = selected.as_ref().map(|s| &s.filtered);
                match (matched, shape) {
                    (16, _) => assert!(filtered.is_none()),
                    (512, _) => assert!(matches!(filtered, Some(Filtered::Hashed { .. }))),
                    (_, Shape::Unshared) => assert!(matches!(filtered, Some(Filtered::Ordered))),
                    _ => assert!(matches!(filtered, Some(Filtered::ByValue(_)))),
                }
                if let Some(selected) = selected {
                    selected.release(&mut memory).unwrap();
                }
                assert_eq!(memory.live_bytes(), 0);
                assert_eq!(execute(&request).unwrap(), oracle);
                let cancelled = indexes
                    .execute_with_cancellation_fixture(
                        &rows,
                        &request,
                        &limits,
                        &QueryCancellation::after_checks(8),
                    )
                    .unwrap_err();
                assert_eq!(cancelled.code, ErrorCode::ResourceExhausted);
                assert_eq!(cancelled.message, "query work cancelled");
            });
        }
        if timed {
            Counts.compare(name, std::slice::from_ref(&request), 4, |q| {
                execute(q).unwrap()
            });
        }
        if matched == 512 {
            let buckets = super::super::hash_bytes(matched).unwrap().unwrap();
            let required = buckets + crate::workspace::imbl_iterator_bytes().unwrap();
            // One byte short must fall through to a document walk.
            for rust in [false, true] {
                Counts.with_rust(rust, || {
                    for cap in [required - 1, required] {
                        let mut memory = QueryMemory::empty(Cap(cap));
                        let selected = plan(
                            structured,
                            &request,
                            ids,
                            true,
                            &QueryCancellation::default(),
                            &mut memory,
                        )
                        .unwrap();
                        assert_eq!(selected.is_some(), cap == required);
                        if let Some(selected) = selected {
                            assert!(matches!(&selected.filtered, Filtered::Hashed { .. }));
                            selected.release(&mut memory).unwrap();
                        }
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            let source = ResidentSource {
                collection: &rows["orders"],
                indexes: &indexes,
            };
            let denied = |q: &QueryRequest| {
                let mut memory = QueryMemory::empty(DenyHash {
                    peak: 0,
                    buckets,
                    refused: false,
                });
                let result = indexes.execute(&source, q, &limits, &mut memory).unwrap();
                (memory.workspace().refused, result)
            };
            for rust in [false, true] {
                let (refused, response) = Counts.with_rust(rust, || denied(&request));
                assert!(refused);
                assert_eq!(response, oracle);
            }
            if timed {
                Counts.compare(
                    "cost_query_denied",
                    std::slice::from_ref(&request),
                    4,
                    |q| denied(q),
                );
            }
        }
    }
}

struct Cap(u64);
impl QueryWorkspace for Cap {
    fn ensure_peak(&mut self, bytes: u64) -> kasumi_types::Result<()> {
        if bytes > self.0 {
            return Err(crate::scalar::exhausted("workspace cap"));
        }
        Ok(())
    }
}

// The planner prices ordered intersections using one iterator before
// requesting the same iterator plus hash buckets. Deny only this request.
struct DenyHash {
    peak: u64,
    buckets: u64,
    refused: bool,
}
impl QueryWorkspace for DenyHash {
    fn ensure_peak(&mut self, bytes: u64) -> kasumi_types::Result<()> {
        if !self.refused && bytes - self.peak == self.buckets {
            self.refused = true;
            return Err(crate::scalar::exhausted("hash buckets refused"));
        }
        self.peak = bytes;
        Ok(())
    }
}

#[test]
fn selective_counts_preserve_ties_cancellation_and_hash_fallback() {
    selective_queries(false);
}

#[test]
fn indexed_counts_match_document_walk_for_ordered_and_packed_plans() {
    run(false);
}

#[test]
#[ignore = "paired release-mode indexed grouped-count requests"]
fn bench_makoto_query_counts() {
    run(true);
    selective_queries(true);
}
