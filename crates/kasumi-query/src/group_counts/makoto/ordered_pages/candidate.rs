//! Check the selected IDs against a scan. Time the corresponding COUNT
//! without including the cost of copying those documents.
use super::{
    Aggregation, BTreeMap, CollectionState, Document, ErrorCode, Filter, Fixture, FixtureQueries,
    Limits, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json, pending, query_memory,
    schedule::Trace,
};
use crate::{
    paired_bench::{
        CountCandidateEstimate, CountCandidateLimit, CountCandidateReplace, CountCandidateShorter,
        Counts,
    },
    structured::posting::take_candidate,
};
use std::sync::Arc;

pub(super) fn fixture() -> Fixture {
    let definition = serde_json::from_value::<kasumi_types::CollectionDefinition>(json!({
        "name":"orders", "schema":{"type":"object"}, "retention_class":"operational",
        "write_mode":"mutable", "strict_read_audit":false,
        "indexes":[
            {"name":"serial","fields":[{"path":"/serial","kind":"number"}]},
            {"name":"bucket","fields":[{"path":"/bucket","kind":"number"}]},
            {"name":"tags","fields":[{"path":"/tags","kind":"string_array"}]}
        ]
    }))
    .unwrap();
    let documents = (0..64)
        .map(|i| {
            // Five disjoint postings of lengths 4, 12, 16, 16 and 16.
            let bucket = match i {
                0..4 => 0,
                4..16 => 1,
                _ => 1 + i / 16,
            };
            let mut tags = Vec::new();
            if i < 24 {
                tags.push("left");
            }
            if (8..32).contains(&i) {
                tags.push("right");
            }
            if i % 2 == 0 {
                tags.push("even");
            }
            let id = format!("{i:03}");
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body: json!({"serial":i, "bucket":bucket, "tags":tags}),
                }),
            )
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
    Fixture { rows, indexes }
}

fn queries(timed: bool) {
    const ESTIMATE: u8 = 1;
    const REPLACE: u8 = 2;
    const SHORTER: u8 = 4;
    const LIMIT: u8 = 8;
    const WHOLE: u8 = ESTIMATE | REPLACE | LIMIT;
    const SUBSET: u8 = WHOLE | SHORTER;

    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // Remove every posting and disable learned bounds for the oracle.
    let mut rows = data.rows.clone();
    Arc::make_mut(&mut rows.get_mut("orders").unwrap().definition)
        .indexes
        .clear();
    let build = || QueryIndexes::build_fixture(&rows).unwrap();
    #[cfg(feature = "learned-scan")]
    let scan = QueryIndexes::without_learning_for_test(build);
    #[cfg(not(feature = "learned-scan"))]
    let scan = build();
    let left = || Filter::new().contains("/tags", "left");
    for (label, filter, charged, count, mask) in [
        ("single", Filter::new().eq("/serial", 7), 1, 1, LIMIT),
        // Adding 12 to 4 replaces the existing root. The duplicate key
        // must not count against the budget a second time.
        (
            "grow",
            Filter::new().is_in("/bucket", [0, 1, 1]),
            16,
            16,
            WHOLE,
        ),
        (
            "equal",
            Filter::new().is_in("/bucket", [2, 3]),
            32,
            32,
            WHOLE,
        ),
        (
            "keep",
            Filter::new().is_in("/bucket", [1, 2, 3]),
            44,
            44,
            WHOLE,
        ),
        ("all", Filter::new().is_in("/bucket", 0..5), 64, 64, WHOLE),
        // The first leaf charges 24 IDs. The second leaf's postings
        // are shorter than, equal to, or longer than those survivors.
        (
            "posting",
            left().is_in("/bucket", [0, 1, 2, 3]),
            24,
            24,
            SUBSET,
        ),
        ("tie", left().contains("/tags", "right"), 24, 16, SUBSET),
        ("overlap", left().contains("/tags", "even"), 24, 12, SUBSET),
    ] {
        let page = QueryRequest::new("orders").filter(filter);
        let request = page.clone().aggregate("rows", Aggregation::count());
        let oracle = |q: QueryRequest| {
            scan.execute_fixture(&rows, &q.allow_scan(), &Limits::default())
                .unwrap()
        };
        let expected_page = oracle(page.clone());
        let expected = oracle(request.clone());
        assert_eq!(expected_page.rows.len(), count, "{label}");
        assert_eq!(
            expected.aggregates,
            [json!({"group": {}, "values": {"rows": count}})],
            "{label}"
        );
        let limits = Limits {
            max_query_candidates: charged,
            ..Limits::default()
        };
        let tight = Limits {
            max_query_candidates: charged - 1,
            ..limits.clone()
        };
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        for (component, scope, bit) in [
            (CountCandidateEstimate, "estimate_query", ESTIMATE),
            (CountCandidateReplace, "replace_query", REPLACE),
            (CountCandidateShorter, "shorter_query", SHORTER),
            (CountCandidateLimit, "limit_query", LIMIT),
            (Counts, "query", mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    assert_eq!(execute(&page).unwrap(), expected_page, "{scope} {label}");
                    let _ = take_candidate();
                    let actual = data
                        .indexes
                        .execute(&source, &request, &limits, &mut query_memory())
                        .map_err(ReadFailure::into_query_error)
                        .unwrap();
                    assert_eq!(actual, expected, "{scope} {label}");
                    assert_eq!(take_candidate(), mask, "{scope} {label}");
                    assert!(source.reads.take().is_empty(), "{scope} {label}");
                    let mut memory = query_memory();
                    let error = data
                        .indexes
                        .execute(&source, &request, &tight, &mut memory)
                        .map_err(ReadFailure::into_query_error)
                        .unwrap_err();
                    assert_eq!(error.code, ErrorCode::ResourceExhausted);
                    assert_eq!(error.message, "query candidate budget exceeded");
                    let failed = take_candidate();
                    assert_ne!(failed & LIMIT, 0, "{scope} {label}");
                    // On a short budget the initial posting must fail
                    // before the planner tries the intersection.
                    assert_eq!(failed & SHORTER, 0, "{scope} {label}");
                    assert!(source.reads.take().is_empty());
                    assert_eq!(memory.live_bytes(), 0);
                });
            }
            if timed {
                component.compare(
                    &format!("candidate_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    32,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn candidate_queries_preserve_posting_unions_intersections_and_caps() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode candidate decisions in resident queries"]
fn bench_makoto_candidate_queries() {
    queries(true);
}
