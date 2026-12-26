//! Compare classified queries with a document walk before timing either backend.
use super::super::{FORCE, Filtered, Force, classify_in, makoto::query_bench::fixture_by_id, plan};
use crate::{
    QueryCancellation, QueryIndexes, QueryMemory, QueryWorkspace, ReadFailure,
    paired_bench::Counts,
    scalar::{Scalar, exhausted},
    source_test_utils::{FixtureQueries, ResidentSource, pending_document_mut},
    structured::Posting,
    workspace,
};
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Clustered,
    Interleaved,
    Independent,
    Pair,
}

impl Shape {
    fn id(self, i: usize) -> String {
        // Region is i % 4. Pair puts regions 0 and 1 first, then 2 and
        // 3, alternating left and right throughout both halves.
        let position = match self {
            Self::Clustered | Self::Independent => i % 4 * 1024 + i / 4,
            Self::Interleaved => i,
            Self::Pair => (i % 4 / 2) * 2048 + (i / 4) * 2 + i % 2,
        };
        format!("{position:08}")
    }
}

// The first iterator is required. Deny the second once, permitting both
// output growth and individual probes after a refused IN merge.
struct Workspace {
    peak: u64,
    cursor: u64,
    attempts: usize,
    deny: bool,
    refused: bool,
}

impl QueryWorkspace for Workspace {
    fn ensure_peak(&mut self, bytes: u64) -> kasumi_types::Result<()> {
        if bytes - self.peak == self.cursor {
            self.attempts += 1;
            if self.deny && self.attempts == 2 {
                self.refused = true;
                return Err(exhausted("optional classifier cursor refused"));
            }
        }
        self.peak = bytes;
        Ok(())
    }
}

fn run(timed: bool) {
    let cursor = workspace::imbl_iterator_bytes().unwrap();
    let limits = Limits::default();
    let operands = ["selected", "right", "selected"];
    // Expected peak iterators during classification, including the
    // mandatory candidate iterator. Pair reuses the third for both runs.
    for (name, shape, matched, deny, peak) in [
        ("clustered", Shape::Clustered, 128, false, 2),
        ("interleaved", Shape::Interleaved, 128, false, 2),
        ("short", Shape::Clustered, 63, false, 1),
        ("threshold", Shape::Clustered, 64, false, 2),
        ("independent", Shape::Independent, 128, false, 1),
        ("denied", Shape::Clustered, 128, true, 1),
        ("pair", Shape::Pair, 128, false, 3),
        ("pair_short", Shape::Pair, 126, false, 1),
        ("pair_denied", Shape::Pair, 128, true, 2),
    ] {
        let mut rows = fixture_by_id(Some((4, matched)), |i| shape.id(i));
        let filter = if shape == Shape::Pair {
            let docs = &mut rows.get_mut("orders").unwrap().documents;
            for i in (1..matched).step_by(2) {
                let doc = pending_document_mut(docs.get_mut(&shape.id(i)).unwrap());
                doc.body["segment"] = json!("right");
            }
            Filter::new().is_in("/segment", operands)
        } else {
            Filter::new().eq("/segment", "selected")
        };
        let request = QueryRequest::new("orders")
            .filter(filter)
            .group_by(["/region"])
            .aggregate("rows", Aggregation::count())
            .sort_desc("/values/rows");
        let mut indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let selected = Scalar::String("selected".into());
        if shape == Shape::Independent {
            // Keep every posting value and count, but remove pointer identity.
            let index = Arc::make_mut(indexes.collections.get_mut("orders").unwrap());
            let field = index.structured.fields.get_mut("/segment").unwrap();
            let Posting::Many(ids) = field.entries.get_mut(&selected).unwrap() else {
                panic!("expected multiple candidates")
            };
            *ids = ids.iter().map(|id| Arc::<str>::from(id.as_ref())).collect();
        }
        let source = ResidentSource {
            collection: &rows["orders"],
            indexes: &indexes,
        };
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = indexes.execute_fixture(&rows, &request, &limits);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        let bins = [0, 1, 2, 3].map(|i| (matched - i).div_ceil(4));
        assert_eq!(
            oracle.aggregates,
            [
                json!({"group":{}, "values":{"rows":bins[0]}}),
                json!({"group":{"region":null}, "values":{"rows":bins[1]}}),
                json!({"group":{"region":"g02"}, "values":{"rows":bins[2]}}),
                json!({"group":{"region":"g03"}, "values":{"rows":bins[3]}}),
            ]
        );
        let memory = || {
            QueryMemory::empty(Workspace {
                peak: 0,
                cursor,
                attempts: 0,
                deny,
                refused: false,
            })
        };
        let execute = |q: &QueryRequest| {
            let mut mem = memory();
            let response = indexes.execute(&source, q, &limits, &mut mem).unwrap();
            (mem.workspace().refused, response)
        };
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let mut mem = memory();
                let cancel = QueryCancellation::default();
                if shape == Shape::Pair {
                    let counts = classify_in(
                        tree,
                        "/segment",
                        &operands.map(Value::from),
                        &request,
                        matched,
                        &cancel,
                        &mut mem,
                    )
                    .unwrap()
                    .expect("IN classifier");
                    assert_eq!(counts.matched, matched);
                    assert_eq!(&counts.bins[..4], &bins);
                } else {
                    let Posting::Many(ids) = &tree.fields["/segment"].entries[&selected] else {
                        panic!("expected multiple candidates")
                    };
                    let counts = plan(tree, &request, ids, true, &cancel, &mut mem)
                        .unwrap()
                        .expect("posting plan");
                    let Filtered::ByValue(actual) = &counts.filtered else {
                        panic!("expected classification for {name}")
                    };
                    assert_eq!(&actual[..4], &bins);
                    counts.release(&mut mem).unwrap();
                }
                assert_eq!(mem.peak_bytes(), peak * cursor, "{name}");
                assert_eq!(mem.workspace().refused, deny, "{name}");
                assert_eq!(mem.live_bytes(), 0);
                let (refused, response) = execute(&request);
                assert_eq!(refused, deny, "{name}");
                assert_eq!(response, oracle, "{name}");
                let mut mem = memory();
                let err = indexes
                    .execute_with_cancellation(
                        &source,
                        &request,
                        &limits,
                        &QueryCancellation::after_checks(16),
                        &mut mem,
                    )
                    .map_err(ReadFailure::into_query_error)
                    .unwrap_err();
                assert_eq!(err.message, "query work cancelled");
                assert_eq!(mem.live_bytes(), 0);
            });
        }
        if timed {
            Counts.compare(
                &format!("cursor_query_{name}"),
                std::slice::from_ref(&request),
                4,
                |q| execute(q),
            );
        }
    }
}

#[test]
fn cursor_classification_preserves_results_and_workspace() {
    run(false);
}

#[test]
#[ignore = "paired release-mode classifier cursor queries"]
fn bench_makoto_cursor_queries() {
    run(true);
}
