//! Complete selective requests with a known sequence of full-heap decisions.
//! A document walk and a stable sort in tie order supply independent oracles.
use super::{
    FORCE, Filtered, Force, Frontier,
    makoto::{heap_pages::EXPECTED, query_bench::fixture_by_id},
    plan,
};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::Counts,
    scalar::Scalar,
    source_test_utils::{FixtureQueries, pending_document_mut, query_memory},
    structured::Posting,
};
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest};
use serde_json::json;

const GROUPS: usize = 64;
const MATCHES: usize = 1024;
const LIMIT: usize = 3;

fn page(
    shape: &str,
    counts: &[usize],
    descending: bool,
    reverse: bool,
    path: &'static [Frontier],
    timed: bool,
) {
    let direction = if descending { "high" } else { "low" };
    let suffix = if reverse { "_reverse" } else { "" };
    let name = format!("remaining_query_{shape}_{direction}{suffix}");
    let key = |position| {
        if reverse {
            GROUPS - 1 - position
        } else {
            position
        }
    };
    let region = |position| format!("g{:02}", key(position));
    let id = |n| format!("{n:08}");
    let mut rows = fixture_by_id(Some((GROUPS, MATCHES)), id);
    let docs = &mut rows.get_mut("orders").unwrap().documents;
    // Positions are in tie order. Keep the entire dictionary present with
    // 48 unselected rows per group even when the matching prefix is short.
    assert_eq!(counts.iter().sum::<usize>(), MATCHES);
    let selected = counts
        .iter()
        .enumerate()
        .flat_map(|(position, &count)| std::iter::repeat_n(position, count));
    for (i, position) in selected
        .chain((MATCHES..docs.len()).map(|i| i % GROUPS))
        .enumerate()
    {
        pending_document_mut(docs.get_mut(&id(i)).unwrap()).body["region"] =
            json!(region(position));
    }
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let tree = &indexes.collections["orders"].structured;
    assert!(tree.joint.is_none());
    let Posting::Many(ids) = &tree.fields["/segment"].entries[&Scalar::String("selected".into())]
    else {
        panic!("expected the selected posting");
    };
    assert_eq!(ids.len(), MATCHES);
    let dictionary = &tree.fields["/region"].entries;
    assert_eq!(dictionary.len(), GROUPS);
    for position in 0..GROUPS {
        assert_eq!(
            dictionary[&Scalar::String(region(position).into())].len(),
            counts.get(position).copied().unwrap_or(0) + 48
        );
    }

    let limits = Limits {
        max_query_groups: GROUPS,
        max_query_candidates: MATCHES,
        ..Limits::default()
    };
    let query = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .limit(LIMIT);
    let mut query = if descending {
        query.sort_desc("/values/rows")
    } else {
        query.sort_asc("/values/rows")
    };
    if reverse {
        query = query.sort_desc("/group/region");
    }
    let mut positions: Vec<_> = (0..counts.len()).filter(|&i| counts[i] != 0).collect();
    positions.sort_by_key(|&i| if descending { !counts[i] } else { counts[i] });
    let expected: Vec<_> = positions
        .iter()
        .take(LIMIT)
        .map(|&i| json!({"group":{"region":region(i)},"values":{"rows":counts[i]}}))
        .collect();
    let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
    let previous = FORCE.replace(Some(Force::Documents));
    let oracle = execute(&query);
    FORCE.set(previous);
    let oracle = oracle.unwrap();
    assert_eq!(oracle.aggregates, expected, "{name}");
    for rust in [false, true] {
        Counts.with_rust(rust, || {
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
            assert!(
                !selected.whole && matches!(&selected.filtered, Filtered::Packed(_)),
                "{name}"
            );
            selected.release(&mut memory).unwrap();
            assert_eq!(memory.live_bytes(), 0);

            // A nonempty trace proves the actual request reached top_counts.
            EXPECTED.set(Some(path));
            let response = execute(&query);
            assert_eq!(EXPECTED.take(), Some([].as_slice()), "{name}");
            assert_eq!(response.unwrap(), oracle, "{name}");
            let short = Limits {
                max_query_groups: positions.len() - 1,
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
    if timed {
        Counts.compare(&name, std::slice::from_ref(&query), 4, |q| {
            execute(q).unwrap()
        });
    }
}

fn run(timed: bool) {
    use Frontier::{Count, Skip, Stop};
    const DENSE_HIGH: [Frontier; GROUPS - LIMIT] = {
        let mut decisions = [Count; GROUPS - LIMIT];
        decisions[GROUPS - LIMIT - 1] = Stop;
        decisions
    };
    for reverse in [false, true] {
        // Count an empty posting and then all 840 outstanding matches.
        // No frontier check should run on the sixth dictionary entry.
        for descending in [false, true] {
            page(
                "early",
                &[24, 64, 96, 0, 840],
                descending,
                reverse,
                &[Count, Count],
                timed,
            );
        }
        // The fourth posting has length 49 but just one match. Charging
        // its length would reduce 272 to 223 and hide the winning 271.
        page(
            "skip",
            &[256, 256, 240, 1, 271],
            true,
            reverse,
            &[Skip, Count, Stop],
            timed,
        );
    }
    // For equal counts the last group can only tie. The high-count
    // frontier stops at equality while low counts need the last posting.
    page("dense", &[16; GROUPS], true, false, &DENSE_HIGH, timed);
    page(
        "dense",
        &[16; GROUPS],
        false,
        true,
        &[Count; GROUPS - LIMIT],
        timed,
    );
}

#[test]
fn selective_queries_stop_at_exhaustion_and_keep_skipped_matches() {
    run(false);
}

#[test]
#[ignore = "paired release-mode selective remaining-match queries"]
fn bench_makoto_remaining_queries() {
    run(true);
}
