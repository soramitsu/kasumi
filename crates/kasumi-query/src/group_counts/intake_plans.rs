//! Direct IN planning, including the point where the planner starts reading
//! operands. Build the indexes and prepare the request before timing.
use super::{classify_in, makoto::query_bench::fixture_by_id};
use crate::{
    QueryCancellation, QueryIndexes, QueryMemory,
    paired_bench::{CountHistogram, CountIntake, CountTally, Counts},
    scalar::Scalar,
    source_test_utils::{FixtureQueries, FixtureWorkspace, pending_document_mut, query_memory},
    structured::{Posting, Structured},
    workspace,
};
use kasumi_types::{
    Aggregation, Filter, IndexDefinition, IndexField, QueryRequest, Result, ScalarType,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn fixture(values: usize) -> Structured {
    let mut rows = fixture_by_id(Some((values, 64)), |i| format!("{i:08}"));
    let orders = rows.get_mut("orders").unwrap();
    let definition = Arc::make_mut(&mut orders.definition);
    for (name, kind) in [
        ("tags", ScalarType::StringArray),
        ("codes", ScalarType::NumberArray),
    ] {
        definition.indexes.push(IndexDefinition {
            name: name.into(),
            fields: vec![IndexField {
                path: format!("/{name}"),
                kind,
            }],
            unique: false,
            text: None,
        });
    }
    // In the eight-value dictionary each segment has one row per group.
    // Both array filters have overlapping postings for the same 64 IDs.
    for i in 0..64 {
        let slot = orders.documents.get_mut(&format!("{i:08}")).unwrap();
        let body = &mut pending_document_mut(slot).body;
        body["segment"] = json!(format!("s{}", i / 8));
        body["tags"] = json!(["s0", "s1"]);
        body["codes"] = json!([0, 1]);
    }
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let tree = &indexes.collections["orders"].structured;
    assert_eq!(tree.ids.len(), 4096);
    assert_eq!(tree.fields["/region"].entries.len(), values);
    tree.clone()
}

struct Input<'a> {
    tree: &'a Structured,
    path: &'a str,
    args: Vec<Value>,
    request: QueryRequest,
}

#[derive(Clone, Copy)]
enum Outcome {
    Early,
    SinglePosting,
    Count(usize),
}

impl Input<'_> {
    fn classify(
        &self,
        cap: usize,
        cancel: &QueryCancellation,
        memory: &mut QueryMemory<FixtureWorkspace>,
    ) -> Result<Option<(usize, [usize; 8])>> {
        let answer = classify_in(
            self.tree,
            self.path,
            &self.args,
            &self.request,
            cap,
            cancel,
            memory,
        )?;
        Ok(answer.map(|known| (known.matched, known.bins[..8].try_into().unwrap())))
    }

    fn probe(
        &self,
        name: &str,
        cap: usize,
        cancel: &QueryCancellation,
    ) -> Result<Option<(usize, [usize; 8])>> {
        let mut memory = query_memory();
        let answer = self.classify(cap, cancel, &mut memory);
        assert_eq!(memory.live_bytes(), 0, "{name}");
        answer
    }

    fn check(&self, name: &str, expected: Outcome) {
        let probe = |cap, cancel: &QueryCancellation| self.probe(name, cap, cancel);
        let token = QueryCancellation::default();
        let cancelled = QueryCancellation::after_checks(0);
        // Early rejection must precede even the first operand check. A
        // duplicate-only posting must still inspect the raw operands.
        match expected {
            Outcome::Early => {
                assert_eq!(probe(0, &cancelled).unwrap(), None, "{name}");
                assert_eq!(probe(0, &token).unwrap(), None, "{name}");
            }
            Outcome::SinglePosting => {
                assert_eq!(
                    probe(0, &cancelled).unwrap_err().message,
                    "query work cancelled",
                    "{name}"
                );
                assert_eq!(probe(0, &token).unwrap(), None, "{name}");
            }
            Outcome::Count(n) => {
                assert_eq!(probe(n, &token).unwrap(), Some((n, [n / 8; 8])), "{name}");
                assert_eq!(
                    probe(n - 1, &token).unwrap_err().message,
                    "query candidate budget exceeded",
                    "{name}"
                );
                // Cancel after operand collection, inside the workspace scope.
                let cancel = QueryCancellation::after_checks(self.args.len());
                let mut memory = query_memory();
                let error = self.classify(n, &cancel, &mut memory).unwrap_err();
                assert_eq!(error.message, "query work cancelled", "{name}");
                assert!(memory.peak_bytes() > 0, "{name}");
                assert_eq!(memory.live_bytes(), 0, "{name}");
            }
        }
    }
}

fn run(timed: bool) {
    use Outcome::*;
    let tree = fixture(8);
    let large = fixture(9);
    // A seek projection can keep its field trees after releasing the ID root.
    let mut projected = tree.clone();
    projected.ids.clear();
    let segment = "/segment";
    let pair = || vec![json!("s0"), json!("s1")];
    let keys = |n| (0..n).map(|i| json!(format!("s{i}"))).collect::<Vec<_>>();
    let base = QueryRequest::new("orders")
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count());
    let group = base.clone().sort_asc("/group/region").limit(3);
    let count = base.clone().sort_desc("/values/rows").limit(3);
    for (name, index, path, args, request, expected) in [
        ("no_operands", &tree, segment, keys(0), &base, Early),
        ("one", &tree, segment, keys(1), &base, Early),
        ("pair", &tree, segment, pair(), &base, Count(16)),
        ("eight", &tree, segment, keys(8), &count, Count(64)),
        ("nine", &tree, segment, keys(9), &count, Early),
        (
            "repeated",
            &tree,
            segment,
            vec![json!("s0"), json!("absent"), json!("s0"), json!("s1")],
            &base,
            Count(16),
        ),
        (
            "single_posting",
            &tree,
            segment,
            vec![json!("s0"), json!("absent"), json!("s0")],
            &base,
            SinglePosting,
        ),
        ("group_first", &tree, segment, pair(), &group, Early),
        ("nine_values", &large, segment, pair(), &base, Early),
        ("string_array", &tree, "/tags", pair(), &base, Early),
        (
            "number_array",
            &tree,
            "/codes",
            vec![json!(0), json!(1)],
            &base,
            Early,
        ),
        ("no_ids", &projected, segment, pair(), &base, Early),
    ] {
        let input = Input {
            tree: index,
            path,
            request: request
                .clone()
                .filter(Filter::new().is_in(path, args.iter().cloned())),
            args,
        };
        for (component, rust) in [(Counts, false), (Counts, true), (CountIntake, true)] {
            component.with_rust(rust, || input.check(name, expected));
        }
        if timed {
            let token = QueryCancellation::default();
            let classify =
                |input: &Input<'_>| input.classify(64, &token, &mut query_memory()).unwrap();
            let repeats = match expected {
                Early => 4096,
                SinglePosting => 256,
                Count(_) => 16,
            };
            for (component, prefix) in [(Counts, "intake"), (CountIntake, "intake_only")] {
                component.compare(
                    &format!("{prefix}_plan_{name}"),
                    std::slice::from_ref(&input),
                    repeats,
                    |input| classify(input),
                );
            }
        }
    }
}

#[test]
fn intake_plans_preserve_rejection_order_and_counts() {
    run(false);
}

#[test]
#[ignore = "paired release-mode direct IN classifications"]
fn bench_makoto_intake_plans() {
    run(true);
}

fn run_tally(timed: bool) {
    // Six groups keep even the singleton + two-row case within the
    // undiscounted classification budget. Each row belongs to one segment.
    let segments: Vec<_> = [1, 2, 3, 4, 5, 7, 13, 29]
        .into_iter()
        .enumerate()
        .flat_map(|(i, n)| std::iter::repeat_n(json!(format!("s{i}")), n))
        .collect();
    let mut rows = fixture_by_id(Some((6, segments.len())), |i| format!("{i:08}"));
    let docs = &mut rows.get_mut("orders").unwrap().documents;
    for (i, segment) in segments.iter().enumerate() {
        let slot = docs.get_mut(&format!("{i:08}")).unwrap();
        pending_document_mut(slot).body["segment"] = segment.clone();
    }
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let tree = &indexes.collections["orders"].structured;
    assert_eq!(tree.fields["/region"].entries.len(), 6);
    let path = "/segment";
    let token = QueryCancellation::default();
    for (name, operands, count) in [
        ("missing", json!(["x", "y"]), None),
        ("repeated", json!(["s7", "s7", "x", "s7"]), None),
        ("uneven", json!(["s1", "s7"]), Some(31)),
        ("singleton", json!(["s0", "s1"]), Some(3)),
        (
            "interleaved",
            json!(["s2", "x", "s1", "s2", "s4", "s1", "y", "s4"]),
            Some(10),
        ),
        (
            "capacity",
            json!(["s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7"]),
            Some(64),
        ),
        (
            "late_new",
            json!(["s7", "x", "s7", "s7", "y", "s7", "s7", "s5"]),
            Some(36),
        ),
        (
            "late_error",
            json!(["s0", "s1", "s2", "s3", "s4", "s5", "s6", 7]),
            None,
        ),
    ] {
        let Value::Array(args) = operands else {
            unreachable!()
        };
        let request = QueryRequest::new("orders")
            .filter(Filter::new().is_in(path, args.iter().cloned()))
            .group_by(["/region"])
            .aggregate("rows", Aggregation::count());
        let input = Input {
            tree,
            path,
            args,
            request,
        };
        // Compute bins by walking source rows once. Repeated operands never
        // multiply the contribution of the same row.
        let mut bins = [0; 8];
        for (id, segment) in segments.iter().enumerate() {
            if input.args.contains(segment) {
                bins[id % 6] += 1;
            }
        }
        let cap = count.unwrap_or(0);
        for (component, rust) in [(Counts, false), (Counts, true), (CountTally, true)] {
            component.with_rust(rust, || {
                // Every operand still gets a cancellation check, including
                // repetitions, misses and a malformed final operand.
                for i in 0..input.args.len() {
                    let cancel = QueryCancellation::after_checks(i);
                    assert_eq!(
                        input.probe(name, 0, &cancel).unwrap_err().message,
                        "query work cancelled",
                        "{name} operand {i}"
                    );
                }
                let result = input.probe(name, cap, &token);
                if let Some(n) = count {
                    assert_eq!(result.unwrap(), Some((n, bins)), "{name}");
                    assert_eq!(
                        input.probe(name, n - 1, &token).unwrap_err().message,
                        "query candidate budget exceeded",
                        "{name}"
                    );
                } else if input.args.iter().any(Value::is_number) {
                    // Validation of the last operand precedes the zero cap.
                    assert_eq!(
                        result.unwrap_err().message,
                        "value does not match the declared scalar type",
                        "{name}"
                    );
                } else {
                    assert_eq!(result.unwrap(), None, "{name}");
                }
            });
        }
        if timed {
            let classify = |input: &Input<'_>| {
                input
                    .classify(cap, &token, &mut query_memory())
                    .map_err(|e| (e.code, e.message))
            };
            for (component, prefix) in [(Counts, "tally"), (CountTally, "tally_only")] {
                component.compare(
                    &format!("{prefix}_plan_{name}"),
                    std::slice::from_ref(&input),
                    if count.is_some() { 16 } else { 256 },
                    |input| classify(input),
                );
            }
        }
    }
}

#[test]
fn tally_plans_count_each_posting_once_and_keep_late_errors() {
    run_tally(false);
}

#[test]
#[ignore = "paired release-mode distinct IN posting accounting"]
fn bench_makoto_tally_plans() {
    run_tally(true);
}

fn run_histogram(timed: bool) {
    // Eight singletons, three disjoint postings, a pair large enough for
    // pair_counts, then three postings concentrated in the last group.
    let lengths = [1usize, 1, 1, 1, 1, 1, 1, 1, 5, 11, 17, 64, 64, 2, 9, 17];
    let mut rows = fixture_by_id(Some((5, lengths.iter().sum())), |i| format!("{i:08}"));
    let docs = &mut rows.get_mut("orders").unwrap().documents;
    let mut selected = Vec::new();
    for (segment, length) in lengths.into_iter().enumerate() {
        for _ in 0..length {
            let id = selected.len();
            let slot = docs.get_mut(&format!("{id:08}")).unwrap();
            let body = &mut pending_document_mut(slot).body;
            body["segment"] = json!(format!("s{segment}"));
            if segment >= 13 {
                body["region"] = json!("g04");
            }
            selected.push((segment, if segment >= 13 { 4 } else { id % 5 }));
        }
    }
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let tree = &indexes.collections["orders"].structured;
    let full = fixture(8);
    // Synthetic partial coverage. The singleton still contributes to the
    // candidate count but no group owns its ID, even the missing-value group.
    let mut partial = tree.clone();
    let groups = partial.fields.get_mut("/region").unwrap();
    let Some(Posting::Many(ids)) = groups.entries.get_mut(&Scalar::Missing) else {
        panic!("expected multiple rows with absent region");
    };
    ids.remove("00000000").unwrap();

    let token = QueryCancellation::default();
    let scratch = workspace::imbl_iterator_bytes().unwrap();
    for (name, index, keys, matched) in [
        ("many", tree, &[8, 9, 10][..], 33),
        ("singles", tree, &[0, 1, 2, 3, 4, 5, 6, 7], 8),
        ("mixed", tree, &[0, 8, 1, 9, 2, 10], 36),
        ("missing", &partial, &[0, 1, 2, 3], 4),
        ("full", &full, &[0, 1, 2, 3, 4, 5, 6, 7], 64),
        ("skewed", tree, &[13, 14, 15], 28),
        ("repeated", tree, &[0, 8, 1, 9, 2, 10, 8, 99], 36),
        ("pair", tree, &[11, 12], 128),
    ] {
        let path = "/segment";
        let args: Vec<_> = keys.iter().map(|k| json!(format!("s{k}"))).collect();
        let request = QueryRequest::new("orders")
            .filter(Filter::new().is_in(path, args.iter().cloned()))
            .group_by(["/region"])
            .aggregate("rows", Aggregation::count());
        let input = Input {
            tree: index,
            path,
            args,
            request,
        };
        // Count rows once, independently of posting traversal and bin merges.
        let mut bins = [0; 8];
        if name == "full" {
            // Each of the original fixture's eight segments covers every group.
            bins.fill(8);
        } else {
            for (id, &(key, group)) in selected.iter().enumerate() {
                if keys.contains(&key) && !(name == "missing" && id == 0) {
                    bins[group] += 1;
                }
            }
        }
        for (component, rust) in [(Counts, false), (Counts, true), (CountHistogram, true)] {
            component.with_rust(rust, || {
                let mut memory = query_memory();
                let answer = input.classify(matched, &token, &mut memory).unwrap();
                assert_eq!(answer, Some((matched, bins)), "{name}");
                assert_eq!(memory.live_bytes(), 0, "{name}");
                // Only the pair control allocates a second iterator.
                assert_eq!(memory.peak_bytes() >= 2 * scratch, name == "pair", "{name}");
                assert_eq!(
                    input.probe(name, matched - 1, &token).unwrap_err().message,
                    "query candidate budget exceeded",
                    "{name}"
                );
                // With singletons first, cancel after the first increment.
                // For larger postings cancel inside classification.
                let cancel = QueryCancellation::after_checks(keys.len() + 1);
                let err = input.probe(name, matched, &cancel).unwrap_err();
                assert_eq!(err.message, "query work cancelled", "{name}");
            });
        }
        if timed {
            let classify = |input: &Input<'_>| {
                input
                    .classify(matched, &token, &mut query_memory())
                    .unwrap()
            };
            for (component, prefix) in [(Counts, "histogram"), (CountHistogram, "histogram_only")] {
                component.compare(
                    &format!("{prefix}_plan_{name}"),
                    std::slice::from_ref(&input),
                    16,
                    |input| classify(input),
                );
            }
        }
    }
}

#[test]
fn histogram_plans_merge_rows_and_only_increment_owned_singletons() {
    run_histogram(false);
}

#[test]
#[ignore = "paired release-mode IN histogram accumulation"]
fn bench_makoto_histogram_plans() {
    run_histogram(true);
}
