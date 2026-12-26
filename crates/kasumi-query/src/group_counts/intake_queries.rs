//! Complete grouped counts for the direct IN classifier's guards, tally and histogram.
use super::{
    FORCE, Filtered, Force, SelectedCounts, makoto::query_bench::fixture_by_id, plan,
    selected_counts,
};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::{CountHistogram, CountIntake, CountPrefix, CountRemaining, CountTally, Counts},
    scalar::Scalar,
    source_test_utils::{FixtureQueries, pending_document_mut, query_memory},
};
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest, ScalarType};
use serde_json::json;
use std::sync::Arc;

mod bins;
pub(super) mod eligibility;
mod matched;
mod offset;
mod residual;
pub(super) mod short;
pub(super) mod tiny;

const MATCHES: usize = 64;
const KEYS: [&str; 9] = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];

enum Postings<'a> {
    RoundRobin(usize),
    BySize(&'a [usize]),
    Histogram(&'a [usize], Option<&'a [usize]>),
    Bins(bins::Case),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    Direct,
    AfterUnion,
    Documents,
}

fn request(operands: &[&str]) -> QueryRequest {
    QueryRequest::new("orders")
        .filter(Filter::new().is_in("/segment", operands.iter().copied()))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
}

fn run(timed: bool) {
    use Path::*;
    // Keep the same matches in every fixture. The short IDs allow a probe
    // discount even with eight region keys and eight distinct input postings.
    let repeated = ["a", "b", "a", "b", "x", "a", "y", "b"];
    let single = ["a", "x", "a", "y", "x", "a", "z", "a"];
    for (label, operands, distinct, values, group_first, expected) in [
        ("one", &KEYS[..1], 1, 8, false, AfterUnion),
        ("two", &KEYS[..2], 2, 8, false, Direct),
        ("eight", &KEYS[..8], 8, 8, false, Direct),
        ("nine", &KEYS[..9], 9, 8, false, AfterUnion),
        ("duplicate_missing", &repeated[..], 2, 8, false, Direct),
        ("single_hit", &single[..], 1, 8, false, AfterUnion),
        ("dictionary_nine", &KEYS[..2], 2, 9, false, Documents),
        ("group_first", &KEYS[..2], 2, 8, true, Documents),
    ] {
        exercise(
            timed,
            label,
            operands,
            values,
            group_first,
            expected,
            Postings::RoundRobin(distinct),
        );
    }
}

fn tally(timed: bool) {
    use Path::*;
    // Reversing operand order keeps all documents in exactly the same postings.
    let pair = [7, 89];
    let full = [1, 2, 3, 4, 5, 6, 7, 45];
    let repeated = ["x", "b", "b", "a", "y", "c", "a", "c"];
    let backwards = ["h", "g", "f", "e", "d", "c", "b", "a"];
    for (label, operands, sizes, values, expected) in [
        ("pair_small_first", &KEYS[..2], &pair[..], 8, Direct),
        ("pair_large_first", &["b", "a"][..], &pair[..], 8, Direct),
        (
            "duplicate_missing",
            &repeated[..],
            &[1, 6, 57][..],
            7,
            Direct,
        ),
        ("eight_skewed", &KEYS[..8], &full[..], 7, Direct),
        ("eight_reverse", &backwards[..], &full[..], 7, Direct),
        // At eight groups the probe discount matters. A singleton rules it
        // out on the individual postings, but the union has short ID endpoints.
        (
            "singleton_deferred",
            &KEYS[..2],
            &[1, 63][..],
            8,
            AfterUnion,
        ),
    ] {
        exercise(
            timed,
            label,
            operands,
            values,
            false,
            expected,
            Postings::BySize(sizes),
        );
    }
}

fn histogram(timed: bool) {
    // More than two distinct postings always bypass the two-cursor shortcut.
    // The mixed case starts with singleton increments to missing and null.
    let mixed = [1, 1, 13, 1, 24, 1];
    let reverse = ["f", "e", "d", "c", "b", "a"];
    let skewed = [72, 19, 1, 1, 1, 1, 1, 1];
    for (label, operands, sizes, values, bins) in [
        ("three_many", &KEYS[..3], &[13, 23, 35][..], 8, None),
        ("eight_many", &KEYS[..8], &[8; 8][..], 8, None),
        ("mixed", &KEYS[..6], &mixed[..], 7, None),
        ("mixed_reverse", &reverse[..], &mixed[..], 7, None),
        ("singletons", &KEYS[..8], &[1; 8][..], 4, None),
        (
            "skewed",
            &KEYS[..4],
            &[2, 2, 2, 91][..],
            8,
            Some(&skewed[..]),
        ),
    ] {
        exercise(
            timed,
            label,
            operands,
            values,
            false,
            Path::Direct,
            Postings::Histogram(sizes, bins),
        );
    }
}

fn segments_by_size(sizes: &[usize]) -> Vec<&'static str> {
    sizes
        .iter()
        .enumerate()
        .flat_map(|(i, &n)| std::iter::repeat_n(KEYS[i], n))
        .collect()
}

fn exercise(
    timed: bool,
    label: &str,
    operands: &[&str],
    values: usize,
    group_first: bool,
    expected: Path,
    postings: Postings<'_>,
) {
    use Path::*;
    let (component_only, prefix, only_prefix, distinct, segments) = match postings {
        Postings::RoundRobin(distinct) => (
            CountIntake,
            "intake",
            "intake_only",
            distinct,
            KEYS[..distinct]
                .iter()
                .copied()
                .cycle()
                .take(MATCHES)
                .collect::<Vec<_>>(),
        ),
        Postings::BySize(sizes) => (
            CountTally,
            "tally",
            "tally_only",
            sizes.len(),
            segments_by_size(sizes),
        ),
        Postings::Histogram(sizes, _) => (
            CountHistogram,
            "histogram",
            "histogram_only",
            sizes.len(),
            segments_by_size(sizes),
        ),
        Postings::Bins(case) => (
            if case.prefix() {
                CountPrefix
            } else {
                CountRemaining
            },
            "bins",
            "bins_only",
            2,
            case.segments(),
        ),
    };
    let matched = segments.len();
    let id = |i| format!("{i:08}");
    let mut rows = fixture_by_id(Some((values, matched)), id);
    let docs = &mut rows.get_mut("orders").unwrap().documents;
    let mut bins: Vec<_> = (0..values)
        .map(|g| (matched - g).div_ceil(values))
        .collect();
    if matches!(postings, Postings::Bins(_)) {
        bins.fill(0);
    }
    if let Postings::Histogram(_, Some(counts)) = postings {
        assert_eq!(counts.iter().sum::<usize>(), matched);
        bins.copy_from_slice(counts);
        let regions = counts
            .iter()
            .enumerate()
            .flat_map(|(g, &n)| std::iter::repeat_n(g, n));
        for (i, g) in regions.enumerate() {
            let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
            match g {
                0 => {
                    doc.body.as_object_mut().unwrap().remove("region");
                }
                1 => doc.body["region"] = json!(null),
                _ => doc.body["region"] = json!(format!("g{g:02}")),
            }
        }
    }
    for (i, segment) in segments.into_iter().enumerate() {
        let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
        doc.body["segment"] = json!(segment);
        if let Postings::Bins(case) = postings {
            let group = case.region(i);
            bins[group] += 1;
            if group == 0 {
                doc.body.as_object_mut().unwrap().remove("region");
            } else {
                doc.body["region"] = json!(format!("g{group:02}"));
            }
        }
    }
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let tree = &indexes.collections["orders"].structured;
    assert!(tree.joint.is_none());
    assert_eq!(tree.fields["/region"].entries.len(), values);
    if let Postings::Histogram(sizes, _) = postings {
        assert!(sizes.len() > 2);
        let entries = &tree.fields["/segment"].entries;
        for (key, &len) in KEYS.iter().zip(sizes) {
            assert_eq!(
                entries[&Scalar::String((*key).into())].len(),
                len,
                "{label}"
            );
        }
    }
    let mut query = request(operands);
    if group_first {
        query = query.sort_desc("/group/region").limit(3);
    }
    let filter = crate::structured::plan(&query.filter).unwrap();
    let limits = Limits {
        max_query_candidates: matched,
        max_query_groups: values,
        ..Limits::default()
    };
    let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);

    // Disable both the resident-filter shortcut and ordinary posting counts.
    let previous = FORCE.replace(Some(Force::Documents));
    let oracle = execute(&query);
    FORCE.set(previous);
    let oracle = oracle.unwrap();
    let mut order: Vec<_> = (0..values).collect();
    order.retain(|&g| bins[g] != 0);
    if group_first {
        order.reverse();
    }
    let groups: Vec<_> = order
        .into_iter()
        .take(query.limit.unwrap_or(values))
        .map(|g| {
            let key = match g {
                0 => json!({}),
                1 => json!({"region":null}),
                _ => json!({"region":format!("g{g:02}")}),
            };
            json!({"group":key,"values":{"rows":bins[g]}})
        })
        .collect();
    assert_eq!(oracle.aggregates, groups, "{label}");

    for (component, rust) in [(Counts, false), (Counts, true), (component_only, true)] {
        component.with_rust(rust, || {
            let cancel = QueryCancellation::default();
            let mut memory = query_memory();
            // A rejected guard must not visit even the first operand.
            // A singleton or repeated posting can only be rejected after lookup.
            let probe = QueryCancellation::after_checks(0);
            let result = selected_counts(tree, &filter, &query, matched, &probe, &mut memory);
            let visits = (2..=8).contains(&operands.len()) && values <= 8 && !group_first;
            if visits {
                assert!(probe.is_cancelled(), "{label}");
                assert!(result.is_err());
            } else {
                assert!(result.unwrap().is_none(), "{label}");
            }
            if visits && distinct >= 2 {
                // The cap precedes the cost decision, even for a singleton
                // that ultimately sends classification to the ordinary planner.
                let Err(err) =
                    selected_counts(tree, &filter, &query, matched - 1, &cancel, &mut memory)
                else {
                    panic!("expected candidate budget rejection for {label}");
                };
                assert_eq!(err.message, "query candidate budget exceeded", "{label}");
            }
            let selected =
                selected_counts(tree, &filter, &query, matched, &cancel, &mut memory).unwrap();
            let actual = match selected {
                Some(SelectedCounts::Ready(known)) => {
                    assert_eq!(known.matched, matched);
                    assert_eq!(&known.bins[..values], bins.as_slice(), "{label}");
                    assert!(known.bins[values..].iter().all(|&n| n == 0), "{label}");
                    Direct
                }
                Some(SelectedCounts::AfterPostingPlan(_)) => panic!("unexpected joint table"),
                None => {
                    let ids = tree.ids.iter().take(matched).cloned().collect();
                    if let Some(postings) =
                        plan(tree, &query, &ids, true, &cancel, &mut memory).unwrap()
                    {
                        assert!(
                            matches!(&postings.filtered, Filtered::ByValue(_)),
                            "{label}"
                        );
                        postings.release(&mut memory).unwrap();
                        AfterUnion
                    } else {
                        Documents
                    }
                }
            };
            assert_eq!(actual, expected, "{label}");
            if let Postings::Bins(case) = postings {
                case.check_path(tree, memory.peak_bytes());
            }
            assert_eq!(memory.live_bytes(), 0);
            assert_eq!(execute(&query).unwrap(), oracle, "{label}");
            let denied = Limits {
                max_query_candidates: matched - 1,
                ..limits.clone()
            };
            let err = indexes.execute_fixture(&rows, &query, &denied).unwrap_err();
            assert_eq!(err.message, "query candidate budget exceeded", "{label}");
            let denied = Limits {
                max_query_groups: groups.len() - 1,
                ..limits.clone()
            };
            let err = indexes.execute_fixture(&rows, &query, &denied).unwrap_err();
            assert_eq!(err.message, "query group budget exceeded", "{label}");
            let err = indexes
                .execute_with_cancellation_fixture(
                    &rows,
                    &query,
                    &limits,
                    &QueryCancellation::after_checks(8),
                )
                .unwrap_err();
            assert_eq!(err.message, "query work cancelled", "{label}");
        });
    }
    if timed {
        for (component, prefix) in [(Counts, prefix), (component_only, only_prefix)] {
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
fn intake_preserves_direct_counts_and_fallbacks() {
    run(false);
}

#[test]
fn intake_declines_overlapping_array_postings_before_lookup() {
    let mut rows = fixture_by_id(Some((8, MATCHES)), |i| format!("{i:08}"));
    let state = rows.get_mut("orders").unwrap();
    Arc::make_mut(&mut state.definition).indexes[0].fields[0].kind = ScalarType::StringArray;
    for i in 0..state.documents.len() {
        let slot = state.documents.get_mut(&format!("{i:08}")).unwrap();
        pending_document_mut(slot).body["segment"] = json!(["a", "b"]);
    }
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let tree = &indexes.collections["orders"].structured;
    let query = request(&["a", "b"]);
    let filter = crate::structured::plan(&query.filter).unwrap();
    for (component, rust) in [(Counts, false), (Counts, true), (CountIntake, true)] {
        component.with_rust(rust, || {
            let mut memory = query_memory();
            assert!(
                selected_counts(
                    tree,
                    &filter,
                    &query,
                    MATCHES,
                    &QueryCancellation::after_checks(0),
                    &mut memory
                )
                .unwrap()
                .is_none()
            );
            assert_eq!(memory.live_bytes(), 0);
            // Public queries reject IN on an array before the count planner.
            let err = indexes
                .execute_fixture(&rows, &query, &Limits::default())
                .unwrap_err();
            assert!(err.message.contains("is an array field"));
        });
    }
}

#[test]
#[ignore = "paired release-mode direct IN eligibility in complete queries"]
fn bench_makoto_intake_queries() {
    run(true);
}

#[test]
fn tally_counts_each_distinct_posting_once_in_any_order() {
    tally(false);
}

#[test]
#[ignore = "paired release-mode posting tally in complete queries"]
fn bench_makoto_tally_queries() {
    tally(true);
}

#[test]
fn histogram_merges_partial_counts_and_singletons_in_any_order() {
    histogram(false);
}

#[test]
#[ignore = "paired release-mode direct IN histograms in complete queries"]
fn bench_makoto_histogram_queries() {
    histogram(true);
}
