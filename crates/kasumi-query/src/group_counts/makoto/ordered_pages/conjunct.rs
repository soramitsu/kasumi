//! Check the first candidate charge and subsequent reads, then time resident counts.
use super::{
    Aggregation, ErrorCode, Filter, FixtureQueries, Limits, QueryIndexes, QueryRequest,
    ReadFailure, ResidentSource, candidate::fixture, json, query_memory, schedule::Trace,
};
use crate::{
    paired_bench::{CountConjunctBudget, CountConjunctCompare, CountConjunctPass, Counts},
    structured::sparse::{conjunct::take_conjunct, estimate::take_estimate},
};
use std::{ops::Range, sync::Arc};

const PASS: u8 = 1;
const BUDGET: u8 = 2;
const COMPARE: u8 = 4;

enum Plan {
    Unknowns,
    Postings,
    Exact,
    Exceeded,
}

// Keep the given positions, including repeated fields and negations.
fn conjuncts(and: Vec<Filter>) -> Filter {
    Filter {
        and,
        ..Filter::new()
    }
}

fn queries(timed: bool) {
    use Plan::{Exact, Exceeded, Postings, Unknowns};
    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // The oracle evaluates the filter over all 64 document bodies.
    let mut rows = data.rows.clone();
    Arc::make_mut(&mut rows.get_mut("orders").unwrap().definition)
        .indexes
        .clear();
    let build = || QueryIndexes::build_fixture(&rows).unwrap();
    #[cfg(feature = "learned-scan")]
    let scan = QueryIndexes::without_learning_for_test(build);
    #[cfg(not(feature = "learned-scan"))]
    let scan = build();
    let oracle = |q: QueryRequest| {
        scan.execute_fixture(&rows, &q.allow_scan(), &Limits::default())
            .unwrap()
    };

    let bucket = |i: usize| Filter::new().eq("/bucket", i);
    let tag = |name: &str| Filter::new().contains("/tags", name);
    let range = |ids: Range<usize>| {
        Filter::new()
            .gte("/serial", ids.start)
            .lt("/serial", ids.end)
    };
    let list = || Filter::new().is_in("/serial", [0, 1, 1, 2]);
    let many = (0..24)
        .map(|i| tag(if i % 2 == 0 { "left" } else { "right" }))
        .collect();
    for (label, children, cap, matches, plan, loans) in [
        (
            "ordered",
            vec![bucket(0), tag("left")],
            4,
            (0..4).collect::<Vec<usize>>(),
            Postings,
            0..0,
        ),
        (
            "reverse",
            vec![tag("left"), bucket(0)],
            4,
            (0..4).collect(),
            Postings,
            0..0,
        ),
        (
            "unknown",
            vec![!tag("even"), bucket(0)],
            4,
            vec![1, 3],
            Postings,
            0..0,
        ),
        // Both ranges appear before /bucket in the source. Its four-ID
        // posting sets the budget before the planner visits either range.
        (
            "short",
            vec![range(1..4), bucket(0)],
            3,
            (1..4).collect(),
            Exact,
            0..0,
        ),
        (
            "broad",
            vec![range(0..5), bucket(0)],
            4,
            (0..4).collect(),
            Exceeded,
            0..4,
        ),
        // Both estimate four. IN materializes only three distinct IDs.
        // Swapping the two changes both the initial charge and the loans.
        (
            "range_tie",
            vec![range(0..4), list()],
            4,
            (0..3).collect(),
            Exact,
            0..0,
        ),
        (
            "list_tie",
            vec![list(), range(0..4)],
            3,
            (0..3).collect(),
            Exact,
            0..3,
        ),
        (
            "ranges",
            vec![range(1..8), range(2..5)],
            3,
            (2..5).collect(),
            Exact,
            2..5,
        ),
        // The 12-ID bucket bounds the broad range. The four-ID range
        // runs first, the broad range borrows those four and NOT runs last.
        (
            "mixed",
            vec![
                range(5..22),
                !tag("even"),
                tag("left"),
                range(5..9),
                bucket(1),
            ],
            4,
            vec![5, 7],
            Exceeded,
            5..9,
        ),
        ("many", many, 24, (8..24).collect(), Postings, 0..0),
        // Two unknown estimates preserve position. Negating left first
        // keeps 40 candidates, while negating even first keeps 32.
        (
            "unknowns",
            vec![!tag("left"), !tag("even")],
            40,
            (25..64).step_by(2).collect(),
            Unknowns,
            0..0,
        ),
        (
            "swapped",
            vec![!tag("even"), !tag("left")],
            32,
            (25..64).step_by(2).collect(),
            Unknowns,
            0..0,
        ),
    ] {
        // A one-short cap fails after both planning passes and before
        // any later estimate used to choose direct document reads.
        let all = PASS | BUDGET | COMPARE;
        let (mask, planned) = match plan {
            Unknowns => (PASS | COMPARE, 0),
            Postings => (all, 0),
            Exact => (all, 7),
            Exceeded => (all, 15),
        };
        let reached = if loans.is_empty() { planned } else { 15 };
        let page = QueryRequest::new("orders").filter(conjuncts(children));
        let count = page.clone().aggregate("rows", Aggregation::count());
        let expected_page = oracle(page.clone());
        let expected_count = oracle(count.clone());
        assert_eq!(expected_page.rows.len(), matches.len(), "{label}");
        assert_eq!(
            expected_count.aggregates,
            [json!({"group": {}, "values": {"rows": matches.len()}})],
            "{label}"
        );
        let limits = Limits {
            max_query_candidates: cap,
            ..Limits::default()
        };
        let tight = Limits {
            max_query_candidates: cap - 1,
            ..limits.clone()
        };
        let count_reads: Vec<usize> = loans.collect();
        let page_reads: Vec<usize> = count_reads.iter().copied().chain(matches).collect();
        for (component, scope, bit) in [
            (CountConjunctPass, "pass_query", PASS),
            (CountConjunctBudget, "budget_query", BUDGET),
            (CountConjunctCompare, "compare_query", COMPARE),
            (Counts, "query", mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let run = |q: &QueryRequest, limits: &Limits, memory: &mut _| {
                        data.indexes
                            .execute(&source, q, limits, memory)
                            .map_err(ReadFailure::into_query_error)
                    };
                    let _ = take_conjunct();
                    let _ = take_estimate();
                    for (q, expected, reads) in [
                        (&page, &expected_page, &page_reads),
                        (&count, &expected_count, &count_reads),
                    ] {
                        let result = run(q, &limits, &mut query_memory()).unwrap();
                        assert_eq!(&result, expected, "{scope} {label}");
                        assert_eq!(take_conjunct(), mask, "{scope} {label}");
                        assert_eq!(take_estimate(), reached, "{scope} {label}");
                        assert_eq!(&source.reads.take(), reads, "{scope} {label}");

                        let mut memory = query_memory();
                        let error = run(q, &tight, &mut memory).unwrap_err();
                        assert_eq!(error.code, ErrorCode::ResourceExhausted);
                        assert_eq!(error.message, "query candidate budget exceeded");
                        assert_eq!(take_conjunct(), mask, "{scope} {label} short");
                        assert_eq!(take_estimate(), planned, "{scope} {label} short");
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed {
                let execute = |q: &QueryRequest| {
                    data.indexes
                        .execute_fixture(&data.rows, q, &limits)
                        .unwrap()
                };
                component.compare(
                    &format!("conjunct_{scope}_{label}"),
                    std::slice::from_ref(&count),
                    32,
                    |q| execute(q),
                );
            }
        }
    }
}

#[test]
fn conjunct_queries_preserve_order_budgets_and_reads() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode conjunction scheduling and ranking in resident counts"]
fn bench_makoto_conjunct_queries() {
    queries(true);
}
