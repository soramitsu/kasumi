//! Complete selective count pages with equal counts across the page boundary.
//! Check the chosen rank and the actual heap trace before timing each request.
use super::{
    CountRank, FORCE, Filtered, Force, Frontier, GroupOrder,
    makoto::{heap_pages::EXPECTED, query_bench::fixture_by_id},
    plan,
};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::{CountDirection, Counts},
    scalar::Scalar,
    source_test_utils::{FixtureQueries, query_memory},
    structured::Posting,
};
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest};
use serde_json::json;

const GROUPS: usize = 16;
const MATCHES: usize = 1536;
const LIMIT: usize = 3;

fn run(timed: bool) {
    // Each count occurs four times. The last posting in either direction can
    // only tie or lose to the third highest count. Low counts need every visit.
    const HIGH: [Frontier; GROUPS - LIMIT] = {
        let mut path = [Frontier::Count; GROUPS - LIMIT];
        path[GROUPS - LIMIT - 1] = Frontier::Stop;
        path
    };
    const LOW: [Frontier; GROUPS - LIMIT] = [Frontier::Count; GROUPS - LIMIT];
    let rows = fixture_by_id(None, |i| format!("{i:08}"));
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let tree = &indexes.collections["orders"].structured;
    assert!(tree.joint.is_none());
    let Posting::Many(ids) = &tree.fields["/segment"].entries[&Scalar::String("dense".into())]
    else {
        panic!("expected a dense segment");
    };
    assert_eq!(ids.len(), MATCHES);
    assert_eq!(tree.fields["/region"].entries.len(), GROUPS);
    let limits = Limits {
        max_query_groups: GROUPS,
        max_query_candidates: MATCHES,
        ..Limits::default()
    };
    let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
    let base = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "dense"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .aggregate("also", Aggregation::count())
        .limit(LIMIT);
    let high = base.clone().sort_desc("/values/rows");
    let low = base.clone().sort_asc("/values/also");
    let aliases_high = high.clone().sort_asc("/values/also");
    let aliases_low = low.clone().sort_desc("/values/rows");
    let group = "/group/region";
    // Expected keys are explicit. Count aliases cannot change the primary
    // order, and the first group key resolves every tie between distinct keys.
    for (label, query, rank, keys) in [
        (
            "default_high",
            high.clone(),
            Some((true, false)),
            &[3, 7, 11][..],
        ),
        ("default_low", low, Some((false, false)), &[0, 4, 8]),
        (
            "aliases_high",
            aliases_high.clone().sort_desc(group),
            Some((true, true)),
            &[15, 11, 7],
        ),
        (
            "aliases_low",
            aliases_low.clone().sort_desc(group),
            Some((false, true)),
            &[12, 8, 4],
        ),
        (
            "conflict_high",
            aliases_high.sort_asc(group).sort_desc(group),
            Some((true, false)),
            &[3, 7, 11],
        ),
        (
            "conflict_low",
            aliases_low.sort_desc(group).sort_asc(group),
            Some((false, true)),
            &[12, 8, 4],
        ),
        (
            "group_first",
            base.sort_desc(group).sort_asc("/values/rows"),
            None,
            &[15, 14, 13],
        ),
        (
            "full_limit",
            high.limit(GROUPS),
            None,
            &[3, 7, 11, 15, 2, 6, 10, 14, 1, 5, 9, 13, 0, 4, 8, 12],
        ),
    ] {
        let name = format!("direction_query_{label}");
        let order = GroupOrder::new(&query).unwrap();
        let expected: Vec<_> = keys.iter().map(|&key| {
            let count = 90 + 4 * (key % 4);
            json!({"group":{"region":format!("g{key:02}")},"values":{"rows":count,"also":count}})
        }).collect();
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(oracle.aggregates, expected, "{name}");

        for (component, rust) in [(Counts, false), (Counts, true), (CountDirection, true)] {
            component.with_rust(rust, || {
                let mut memory = query_memory();
                let selected = plan(
                    tree,
                    &query,
                    ids,
                    true,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap()
                .expect("selective posting plan");
                assert!(!selected.whole);
                if label == "group_first" {
                    assert!(matches!(&selected.filtered, Filtered::Ordered));
                } else {
                    assert!(matches!(&selected.filtered, Filtered::Packed(_)));
                }
                selected.release(&mut memory).unwrap();
                assert_eq!(memory.live_bytes(), 0);
                let actual = CountRank::from_order(&order, GROUPS, GROUPS, &limits);
                assert_eq!(
                    actual.map(|r| (r.limit, r.descending, r.reverse_ties)),
                    rank.map(|(high, reverse)| (LIMIT, high, reverse)),
                    "{name}"
                );
                let path: &'static [Frontier] = match rank {
                    Some((true, _)) => &HIGH,
                    Some((false, _)) => &LOW,
                    None => &[],
                };
                EXPECTED.set(Some(path));
                let response = execute(&query);
                assert_eq!(EXPECTED.take(), Some([].as_slice()), "{name}");
                assert_eq!(response.unwrap(), oracle, "{name}");

                let short = Limits {
                    max_query_groups: GROUPS - 1,
                    ..limits.clone()
                };
                let error = indexes.execute_fixture(&rows, &query, &short).unwrap_err();
                assert_eq!(error.message, "query group budget exceeded", "{name}");
                let short = Limits {
                    max_query_candidates: MATCHES - 1,
                    ..limits.clone()
                };
                let error = indexes.execute_fixture(&rows, &query, &short).unwrap_err();
                assert_eq!(error.message, "query candidate budget exceeded", "{name}");
            });
        }
        if !timed {
            continue;
        }
        for (component, prefix) in [(Counts, "direction"), (CountDirection, "direction_only")] {
            component.compare(
                &format!("{prefix}_query_{label}"),
                std::slice::from_ref(&query),
                4,
                |q| execute(q).unwrap(),
            );
        }
    }
}

#[test]
fn count_sort_aliases_and_first_group_direction_preserve_queries() {
    run(false);
}

#[test]
#[ignore = "paired release-mode count sort decisions in complete requests"]
fn bench_makoto_direction_queries() {
    run(true);
}
