//! Check the verified owner run separately from the value-based remainder.
use super::{
    Aggregation, Arc, FORCE, Filter, Filtered, FixtureQueries, Force, Limits, QueryCancellation,
    QueryIndexes, QueryRequest, Scalar, fixture_by_id, json, pending_document_mut, plan,
    query_memory,
};
use crate::{
    paired_bench::{CountShared, Counts},
    structured::Posting,
    workspace,
};

fn run(timed: bool) {
    let query = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .sort_desc("/values/rows");
    // Start every cursor at a shared owner. In the independent case, the
    // value at the midpoint still belongs to the group but the Arc differs.
    for (name, total, prefix, independent) in [
        ("threshold", 64usize, 16, false),
        ("first", 128, 1, false),
        ("partial", 128, 64, false),
        ("independent", 128, 64, true),
        ("last", 128, 127, false),
        ("full", 128, 128, false),
    ] {
        let id = |i: usize| format!("{i:08}");
        let mut rows = fixture_by_id(Some((4, total)), id);
        let docs = &mut rows.get_mut("orders").unwrap().documents;
        let mut bins = [0usize; 4];
        for i in 0..total {
            let group = if i < prefix || independent {
                0
            } else {
                1 + (i - prefix) % 3
            };
            bins[group] += 1;
            let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
            match group {
                0 => {
                    doc.body.as_object_mut().unwrap().remove("region");
                }
                1 => doc.body["region"] = json!(null),
                _ => doc.body["region"] = json!(format!("g{group:02}")),
            }
        }
        let mut indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let selected = Scalar::String("selected".into());
        if independent {
            let tree =
                &mut Arc::make_mut(indexes.collections.get_mut("orders").unwrap()).structured;
            let field = tree.fields.get_mut("/segment").unwrap();
            let Posting::Many(ids) = field.entries.get_mut(&selected).unwrap() else {
                panic!("expected multiple candidates")
            };
            *ids = ids
                .iter()
                .enumerate()
                .map(|(i, key)| {
                    if i == prefix {
                        Arc::<str>::from(key.as_ref())
                    } else {
                        Arc::clone(key)
                    }
                })
                .collect();
        }
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        let Posting::Many(ids) = &tree.fields["/segment"].entries[&selected] else {
            panic!("expected a candidate posting")
        };
        let Posting::Many(group) = &tree.fields["/region"].entries[&Scalar::Missing] else {
            panic!("expected a missing-region posting")
        };
        assert_eq!(ids.len(), total);
        assert!(group.len() <= 16 * total);
        // These candidates are consecutive. A mismatch in this zip is
        // either absent from the group or present with a different owner.
        let verified = ids
            .iter()
            .zip(group)
            .take_while(|(id, owner)| Arc::ptr_eq(id, owner))
            .count();
        assert_eq!(verified, prefix, "{name}");
        if let Some(next) = ids.iter().nth(prefix) {
            assert_eq!(group.contains(next), independent);
        }
        let limits = Limits {
            max_query_candidates: total,
            max_query_groups: 4,
            ..Limits::default()
        };
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        for (component, rust) in [(Counts, false), (Counts, true), (CountShared, true)] {
            component.with_rust(rust, || {
                let mut memory = query_memory();
                let counts = plan(
                    tree,
                    &query,
                    ids,
                    true,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap()
                .expect("posting plan");
                let Filtered::ByValue(actual) = &counts.filtered else {
                    panic!("expected classification for {name}")
                };
                assert_eq!(&actual[..4], &bins);
                counts.release(&mut memory).unwrap();
                assert_eq!(memory.live_bytes(), 0);
                // Both the candidate iterator and the extra group cursor ran.
                assert_eq!(
                    memory.peak_bytes(),
                    2 * workspace::imbl_iterator_bytes().unwrap()
                );
                assert_eq!(execute(&query).unwrap(), oracle, "{name}");
                let denied = Limits {
                    max_query_candidates: total - 1,
                    ..limits.clone()
                };
                let err = indexes.execute_fixture(&rows, &query, &denied).unwrap_err();
                assert_eq!(err.message, "query candidate budget exceeded");
                let err = indexes
                    .execute_with_cancellation_fixture(
                        &rows,
                        &query,
                        &limits,
                        &QueryCancellation::after_checks(32),
                    )
                    .unwrap_err();
                assert_eq!(err.message, "query work cancelled");
            });
        }
        if timed {
            for (component, scope) in [(Counts, "query"), (CountShared, "only_query")] {
                component.compare(
                    &format!("matched_shared_{scope}_{name}"),
                    std::slice::from_ref(&query),
                    4,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn matched_shared_counts_keep_the_first_unverified_candidate() {
    run(false);
}

#[test]
#[ignore = "paired release-mode matched owner counts in grouped queries"]
fn bench_makoto_matched_shared_queries() {
    run(true);
}
