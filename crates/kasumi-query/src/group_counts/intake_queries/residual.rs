//! Classification with and without the right to infer the final posting.
use super::{
    FORCE, Filtered, Force, SelectedCounts, fixture_by_id, plan, request, selected_counts,
};
use crate::{
    CollectionRecords, DocumentSource, FieldPredicate, Header, QueryCancellation, QueryIndexes,
    ReadFailure, ReadResult, Record, SourceIdentity,
    paired_bench::{CountResidual, Counts},
    source_test_utils::{FixtureQueries, ResidentSource, pending_document_mut, query_memory},
    structured::Posting,
    workspace,
};
use kasumi_types::{CollectionDefinition, Limits, QueryRequest, Result};
use serde_json::json;
use std::{cell::Cell, convert::Infallible};

// A selected-generation posting can supply the same IDs as a resident filter.
// The planner must still probe every group, even with a complete dictionary.
struct Source<'a> {
    rows: ResidentSource<'a>,
    posting: Option<(usize, &'a [String])>,
    visited: Cell<bool>,
}

impl CollectionRecords for Source<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.rows.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.rows.definition()
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.rows.visit_records(lend)
    }
}

impl DocumentSource for Source<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.rows.indexes()
    }
    fn with_record<T>(
        &self,
        id: &str,
        version: Option<u64>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.rows.with_record(id, version, cancellation, lend)
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        self.rows.header_after(after, cancellation, lend)
    }
    fn visit_field_posting(
        &self,
        field: usize,
        predicate: FieldPredicate<'_>,
        cancellation: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        let Some((slot, ids)) = self.posting else {
            return Ok(false);
        };
        let FieldPredicate::In { values, .. } = predicate else {
            return Ok(false);
        };
        if field != slot || values.len() != 1 || values[0] != "selected" {
            return Ok(false);
        }
        self.visited.set(true);
        for id in ids {
            cancellation.check()?;
            lend(id)?;
        }
        Ok(true)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Explicit,
    Last,
    Swaps,
    OneGroup,
    Singleton,
    Pair,
    Stored,
}

impl Case {
    fn region(self, i: usize) -> usize {
        match self {
            Self::Explicit => 2 + i % 2,
            Self::Last => 5,
            Self::OneGroup => 0,
            Self::Singleton => {
                if i == 0 {
                    5
                } else {
                    2
                }
            }
            Self::Pair if i < 4 => 2,
            Self::Swaps | Self::Stored | Self::Pair => {
                if i.is_multiple_of(2) {
                    5
                } else {
                    0
                }
            }
        }
    }
}

fn run(timed: bool) {
    use Case::*;
    // Columns give the verified prefix size across both streams and the
    // number of hits in the omitted slot after moving each hit to the front.
    for (label, case, prefix, inferred) in [
        ("explicit", Explicit, 0, 0),
        ("last", Last, 0, 1),
        ("swaps", Swaps, 0, 48),
        ("one_group", OneGroup, 0, 48),
        ("singleton", Singleton, 0, 1),
        ("pair", Pair, 4, 124),
        ("stored", Stored, 0, 0),
    ] {
        let values = if case == OneGroup { 1 } else { 6 };
        let matched = if case == Pair { 128 } else { 48 };
        let id = |i| format!("{i:08}");
        let mut rows = fixture_by_id(Some((values, matched)), id);
        let docs = &mut rows.get_mut("orders").unwrap().documents;
        let mut expected = vec![0usize; values];
        for i in 0..matched {
            let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
            if case == Pair && i % 2 == 1 {
                doc.body["segment"] = json!("right");
            }
            let g = case.region(i);
            expected[g] += 1;
            if g == 0 {
                doc.body.as_object_mut().unwrap().remove("region");
            } else {
                doc.body["region"] = json!(format!("g{g:02}"));
            }
        }
        if case == Singleton {
            for i in (matched..docs.len()).filter(|i| i % values == 5) {
                pending_document_mut(docs.get_mut(&id(i)).unwrap()).body["region"] = json!("g04");
            }
        }
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        let groups: Vec<_> = tree.fields["/region"].entries.values().collect();
        assert!(tree.joint.is_none());
        assert_eq!(groups.len(), values);
        assert_eq!(
            groups.iter().map(|p| p.len()).sum::<usize>(),
            tree.ids.len()
        );
        if case == Singleton {
            assert!(matches!(groups[5], Posting::One(_)));
        }
        let ids: Vec<_> = (0..matched).map(id).collect();
        let mut order: Vec<_> = (0..values).collect();
        let mut hits = 0;
        for candidate in &ids[prefix..] {
            let slot = order
                .iter()
                .position(|&g| groups[g].contains(candidate))
                .unwrap();
            hits += usize::from(case != Stored && slot == values - 1);
            order.swap(0, slot);
        }
        assert_eq!(hits, inferred, "{label}");
        let slot = tree
            .fields
            .keys()
            .position(|name| name == "/segment")
            .unwrap();
        let source = Source {
            rows: ResidentSource {
                collection: &rows["orders"],
                indexes: &indexes,
            },
            posting: (case == Stored).then_some((slot, ids.as_slice())),
            visited: Cell::new(false),
        };
        let query = if case == Pair {
            request(&["selected", "right"])
        } else {
            request(&["selected"])
        };
        let filter = crate::structured::plan(&query.filter).unwrap();
        let limits = Limits {
            max_query_candidates: matched,
            max_query_groups: values,
            ..Limits::default()
        };
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = indexes.execute_fixture(&rows, &query, &limits);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        let execute = |q: &QueryRequest, cap: &Limits, token: &QueryCancellation| {
            indexes
                .execute_with_cancellation(&source, q, cap, token, &mut query_memory())
                .map_err(ReadFailure::into_query_error)
        };
        let cancel = QueryCancellation::default();
        let stored = tree
            .stored_posting(&source, &filter, matched, &cancel, &mut query_memory())
            .unwrap();
        assert_eq!(stored.is_some(), case == Stored);
        let candidates = stored.unwrap_or_else(|| tree.ids.iter().take(matched).cloned().collect());
        assert!(
            candidates
                .iter()
                .map(AsRef::as_ref)
                .eq(ids.iter().map(String::as_str))
        );
        for (component, rust) in [(Counts, false), (Counts, true), (CountResidual, true)] {
            component.with_rust(rust, || {
                let mut memory = query_memory();
                if case == Pair {
                    let Some(SelectedCounts::Ready(known)) =
                        selected_counts(tree, &filter, &query, matched, &cancel, &mut memory)
                            .unwrap()
                    else {
                        panic!("expected direct pair classification")
                    };
                    assert_eq!(
                        memory.peak_bytes(),
                        3 * workspace::imbl_iterator_bytes().unwrap()
                    );
                    assert_eq!(known.matched, matched);
                    assert_eq!(&known.bins[..values], expected.as_slice());
                } else {
                    let counts = plan(
                        tree,
                        &query,
                        &candidates,
                        case != Stored,
                        &cancel,
                        &mut memory,
                    )
                    .unwrap()
                    .expect("classification");
                    let Filtered::ByValue(actual) = &counts.filtered else {
                        panic!("expected classifier for {label}")
                    };
                    assert_eq!(&actual[..values], expected.as_slice(), "{label}");
                    counts.release(&mut memory).unwrap();
                }
                assert_eq!(memory.live_bytes(), 0);
                source.visited.set(false);
                assert_eq!(
                    execute(&query, &limits, &cancel).unwrap(),
                    oracle,
                    "{label}"
                );
                assert_eq!(source.visited.get(), case == Stored);
                let denied = Limits {
                    max_query_candidates: matched - 1,
                    ..limits.clone()
                };
                assert_eq!(
                    execute(&query, &denied, &cancel).unwrap_err().message,
                    "query candidate budget exceeded",
                    "{label}"
                );
                let denied = Limits {
                    max_query_groups: oracle.aggregates.len() - 1,
                    ..limits.clone()
                };
                assert_eq!(
                    execute(&query, &denied, &cancel).unwrap_err().message,
                    "query group budget exceeded",
                    "{label}"
                );
                assert_eq!(
                    execute(&query, &limits, &QueryCancellation::after_checks(8))
                        .unwrap_err()
                        .message,
                    "query work cancelled",
                    "{label}"
                );
            });
        }
        if timed {
            for (component, prefix) in [(Counts, "residual"), (CountResidual, "residual_only")] {
                component.compare(
                    &format!("{prefix}_query_{label}"),
                    std::slice::from_ref(&query),
                    4,
                    |q| execute(q, &limits, &cancel).unwrap(),
                );
            }
        }
    }
}

#[test]
fn residual_preserves_resident_and_source_posting_results() {
    run(false);
}

#[test]
#[ignore = "paired release-mode residual posting lookups in complete queries"]
fn bench_makoto_residual_queries() {
    run(true);
}
