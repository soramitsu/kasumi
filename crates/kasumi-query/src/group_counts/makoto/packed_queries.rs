//! Exercise packed membership from the resident grouped-count executor.
//! Verify plan selection and results independently before timing.
use super::super::{FORCE, Filtered, Force, plan};
use crate::{
    QueryCancellation, QueryIndexes, QueryMemory, QueryWorkspace, ReadFailure, allocation,
    paired_bench::Counts,
    scalar::{Scalar, exhausted},
    source_test_utils::{FixtureQueries, ResidentSource, pending},
    structured::Posting,
    workspace,
};
use kasumi_types::{
    Aggregation, CollectionDefinition, CollectionState, Document, Filter, Limits, QueryRequest,
};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Dense,
    Aliases,
    MixedWidth,
    MixedHigh,
    Sparse,
}

fn fixture(shape: Shape) -> BTreeMap<String, CollectionState> {
    let definition: CollectionDefinition = serde_json::from_value(json!({
        "name":"orders", "schema":{"type":"object"}, "retention_class":"operational",
        "write_mode":"mutable", "strict_read_audit":false,
        "indexes":[
            {"name":"segment","fields":[{"path":"/segment","kind":"string"}]},
            {"name":"region","fields":[{"path":"/region","kind":"string"}]}
        ]
    }))
    .unwrap();
    let documents = (0..4096)
        .map(|i| {
            // The eight-byte suffix starts in the middle of é. The two
            // nonmembers mimic the low nibbles of 21 and the suffix of 22.
            let id = match (shape, i) {
                (Shape::Aliases, 3072) => "東京é000002A".into(),
                (Shape::Aliases, 3073) => "東京éé0000022".into(),
                (Shape::MixedWidth, 1537) => "東京é00015370".into(),
                (Shape::MixedHigh, 1537) => "東京é000153G".into(),
                (Shape::Sparse, 3071) => "東京é0103071".into(),
                _ => format!("東京é{i:07}"),
            };
            let segment = if i < 3072 {
                "selected".to_string()
            } else {
                format!("other-{}", i % 128)
            };
            let mut body = json!({"segment":segment});
            match i % 16 {
                0 => {}
                1 => body["region"] = json!(null),
                group => body["region"] = json!(format!("g{group:02}")),
            }
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body,
                }),
            )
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

// For these candidates the optional table is the first reservation
// after the query's fixed allowances. Deny only the exact growth for
// its bit vector and candidate iterator, leaving regular postings usable.
struct Workspace {
    peak: u64,
    admission: u64,
    deny: bool,
    attempted: bool,
}

impl QueryWorkspace for Workspace {
    fn ensure_peak(&mut self, bytes: u64) -> kasumi_types::Result<()> {
        if !self.attempted && bytes - self.peak == self.admission {
            self.attempted = true;
            if self.deny {
                return Err(exhausted("packed table refused"));
            }
        }
        self.peak = bytes;
        Ok(())
    }
}

fn run(timed: bool) {
    let request = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .sort_desc("/values/rows")
        .limit(3);
    let limits = Limits::default();
    // Packed endpoints differ by the hexadecimal value of the suffix digits.
    let bytes = allocation::vec_bytes::<u64>(0x3071 / 64 + 1).unwrap();
    let admission = bytes + workspace::imbl_iterator_bytes().unwrap();
    let memory = |deny| {
        QueryMemory::empty(Workspace {
            peak: 0,
            admission,
            deny,
            attempted: false,
        })
    };
    for (shape, label) in [
        (Shape::Dense, "dense"),
        (Shape::Aliases, "aliases"),
        (Shape::MixedWidth, "mixed_width"),
        (Shape::MixedHigh, "mixed_high"),
        (Shape::Sparse, "sparse"),
    ] {
        let rows = fixture(shape);
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        let Posting::Many(ids) =
            &tree.fields["/segment"].entries[&Scalar::String("selected".into())]
        else {
            panic!("expected a resident posting")
        };
        assert_eq!(ids.len(), 3072);
        let source = ResidentSource {
            collection: &rows["orders"],
            indexes: &indexes,
        };
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = indexes.execute_fixture(&rows, &request, &limits);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(
            oracle.aggregates,
            [
                json!({"group":{},"values":{"rows":192}}),
                json!({"group":{"region":null},"values":{"rows":192}}),
                json!({"group":{"region":"g02"},"values":{"rows":192}}),
            ]
        );
        for deny in [false, true] {
            if deny && shape != Shape::Dense {
                continue;
            }
            let name = if deny { "denied" } else { label };
            let execute = |q: &QueryRequest| {
                let mut mem = memory(deny);
                let result = indexes.execute(&source, q, &limits, &mut mem).unwrap();
                (mem.workspace().attempted, result)
            };
            let packed = !deny && matches!(shape, Shape::Dense | Shape::Aliases);
            // The sparse span fails before allocation. Interior mismatches
            // fail while filling the table and must return all its storage.
            let attempted = shape != Shape::Sparse;
            for rust in [false, true] {
                Counts.with_rust(rust, || {
                    let mut mem = memory(deny);
                    let counts = plan(
                        tree,
                        &request,
                        ids,
                        true,
                        &QueryCancellation::default(),
                        &mut mem,
                    )
                    .unwrap()
                    .expect("posting plan");
                    assert_eq!(mem.workspace().attempted, attempted, "{name}");
                    assert!(
                        matches!(
                            (&counts.filtered, packed),
                            (Filtered::Packed(_), true) | (Filtered::Ordered, false)
                        ),
                        "{name}"
                    );
                    assert_eq!(mem.live_bytes(), if packed { bytes } else { 0 });
                    counts.release(&mut mem).unwrap();
                    assert_eq!(mem.live_bytes(), 0);
                    let (seen, response) = execute(&request);
                    assert_eq!(seen, attempted, "{name}");
                    assert_eq!(response, oracle, "{name}");
                    if packed {
                        let mut mem = memory(false);
                        let err = indexes
                            .execute_with_cancellation(
                                &source,
                                &request,
                                &limits,
                                &QueryCancellation::after_checks(512),
                                &mut mem,
                            )
                            .map_err(ReadFailure::into_query_error)
                            .unwrap_err();
                        assert_eq!(err.message, "query work cancelled");
                        assert!(mem.workspace().attempted);
                        assert_eq!(mem.live_bytes(), 0);
                    }
                });
            }
            if timed {
                Counts.compare(
                    &format!("packed_query_{name}"),
                    std::slice::from_ref(&request),
                    4,
                    |q| execute(q),
                );
            }
        }
    }
}

#[test]
fn packed_queries_match_document_reads_and_release_fallback_storage() {
    run(false);
}

#[test]
#[ignore = "paired release-mode packed grouped-count queries"]
fn bench_makoto_packed_queries() {
    run(true);
}
