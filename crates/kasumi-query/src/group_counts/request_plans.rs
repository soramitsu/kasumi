//! Time the whole posting-only decision once joint counts are available.
//! Keep dictionary construction, validation, and group collection outside it.
use super::{
    KnownCounts, makoto::query_bench::fixture_by_id, posting_only_counts, ranks_counts,
    rust_classification, rust_document_cost, rust_ordered_upper,
};
use crate::{
    QueryIndexes,
    paired_bench::{CountRequest, Counts},
    source_test_utils::FixtureQueries,
};
use kasumi_types::{Aggregation, QueryRequest};

// Preserve the original branches separately from both implementations of
// request::ready. The single joint input pays no extra dictionary passes.
fn reference(query: &QueryRequest, n: usize, values: usize, universe: usize) -> (bool, bool) {
    let ranked = query.limit.is_none()
        || query
            .sort
            .first()
            .is_some_and(|key| key.field.starts_with("/values/"));
    if n == 0 || n == universe {
        return (ranked, true);
    }
    let budget = rust_document_cost(n, universe);
    let upper = rust_ordered_upper(values, n, universe);
    if upper <= budget {
        return (ranked, true);
    }
    let classify = ranked
        && n <= universe / 2
        && rust_classification(values, n, universe)
            .is_some_and(|cost| cost <= budget.min(upper.saturating_sub(1)));
    (ranked, classify)
}

fn run(timed: bool) {
    // Real dictionaries, synthetic cardinalities. This also exercises saturated
    // estimates without requiring an allocation proportional to the universe.
    let dictionaries = [7, 8, 9].map(|values| {
        let rows = fixture_by_id(Some((values, 32)), |i| format!("{i:08}"));
        QueryIndexes::build_fixture(&rows).unwrap()
    });
    let base = QueryRequest::new("orders")
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count());
    let page = base.clone().limit(3);
    let count = page
        .clone()
        .sort_desc("/values/rows")
        .sort_asc("/group/region");
    let group = page
        .clone()
        .sort_asc("/group/region")
        .sort_desc("/values/rows");

    // At 111 matches, ordered work is exactly 4,995 steps for 4,099 IDs.
    // At 32 matches the classifier costs 1,287 or 1,448 against a 1,440 budget.
    for (name, request, values, matched, universe, expected) in [
        ("empty", &page, 7usize, 0, 4096, (false, true)),
        ("whole", &base, 8, 4096, 4096, (true, true)),
        ("ordered_equal", &page, 8, 111, 4099, (false, true)),
        ("ordered_over", &page, 8, 111, 4100, (false, false)),
        ("classify_ready", &base, 7, 32, 4096, (true, true)),
        ("classify_deferred", &base, 8, 32, 4096, (true, false)),
        ("count_first", &count, 7, 32, 4096, (true, true)),
        ("group_first", &group, 7, 32, 4096, (false, false)),
        ("unsupported", &count, 9, 32, 4096, (true, false)),
        (
            "saturated",
            &group,
            8,
            usize::MAX / 4,
            usize::MAX,
            (false, true),
        ),
    ] {
        let field = &dictionaries[values - 7].collections["orders"]
            .structured
            .fields["/region"];
        assert_eq!(field.entries.len(), values);
        let mut known = KnownCounts {
            field,
            matched,
            bins: [0; crate::joint_counts::MAX_ROWS],
        };
        for (g, bin) in known.bins[..values].iter_mut().enumerate() {
            *bin = matched.saturating_sub(g).div_ceil(values);
        }
        assert_eq!(known.bins.iter().sum::<usize>(), matched);
        assert_eq!(
            reference(request, matched, values, universe),
            expected,
            "{name}"
        );
        for (component, rust) in [(Counts, false), (Counts, true), (CountRequest, true)] {
            component.with_rust(rust, || {
                let actual = (
                    ranks_counts(request),
                    posting_only_counts(request, &known, universe),
                );
                assert_eq!(actual, expected, "{name}");
            });
        }
        if timed {
            let input = [(request, &known, universe)];
            for (component, prefix) in [(Counts, "request"), (CountRequest, "request_only")] {
                component.compare(
                    &format!("{prefix}_plan_{name}"),
                    &input,
                    65_536,
                    |&(query, counts, size)| posting_only_counts(query, counts, size),
                );
            }
        }
    }
}

#[test]
fn request_plans_preserve_joint_shortcuts_and_fallbacks() {
    run(false);
}

#[test]
#[ignore = "paired release-mode joint count eligibility decisions"]
fn bench_makoto_request_plans() {
    run(true);
}
