//! Observe complete posting iteration from both resident entry points.
//! Ordered seeds distinguish a resumed dictionary walk from an ID scan.
use super::{
    Aggregation, Document, ErrorCode, FORCE, Filter, Fixture, FixtureQueries, Force, Limits, PATH,
    Path, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json, pending, query_memory,
    schedule::Trace,
};
use crate::{
    paired_bench::{CountPageFull, CountPageResume, Counts},
    structured::{
        posting::{Coverage, take_coverage, take_refills},
        sparse::take_decision,
    },
};

fn fixture(universe: usize, pairs: usize) -> Fixture {
    let mut data = Fixture::new(true);
    let docs = &mut data.rows.get_mut("orders").unwrap().documents;
    docs.clear();
    // Two passes in reverse bucket order. A successful probe on each
    // second ID leaves exactly one document read per dictionary key.
    for i in 0..universe {
        let id = format!("{i:04}");
        let (bucket, tag) = if i < 2 * pairs {
            let bucket = pairs - 1 - i % pairs;
            (bucket, bucket)
        } else {
            (pairs, i)
        };
        docs.insert(
            id.clone(),
            pending(Document {
                id,
                version: 1,
                body: json!({"bucket":bucket, "tag":format!("g{tag:04}")}),
            }),
        );
    }
    data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
    data
}

fn queries(timed: bool) {
    for (route, universe, widths) in [
        ("sparse", 8191, &[129, 255, 256, 257, 384, 385][..]),
        ("grouped", 2047, &[129]),
        ("grouped", 4095, &[257]),
    ] {
        let pairs = *widths.last().unwrap();
        let data = fixture(universe, pairs);
        let source = Trace {
            resident: ResidentSource {
                collection: &data.rows["orders"],
                indexes: &data.indexes,
            },
            reads: Default::default(),
        };
        for &width in widths {
            let label = format!("{route}_{width}");
            let mut request = QueryRequest::new("orders")
                .filter(Filter::new().gte("/bucket", 0).lt("/bucket", width))
                .group_by(["/tag"])
                .aggregate("rows", Aggregation::count());
            // A leading group key with a limit avoids hashing. The count
            // tie-break requires retaining the groups until ranking.
            if route == "grouped" {
                request = request
                    .sort_asc("/group/tag")
                    .sort_desc("/values/rows")
                    .limit(width);
            }
            let limits = Limits {
                max_query_candidates: 2 * width,
                max_query_groups: width,
                ..Limits::default()
            };
            let tight = Limits {
                max_query_groups: width - 1,
                ..limits.clone()
            };
            let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
            let previous = FORCE.replace(Some(Force::Documents));
            let expected = execute(&request);
            FORCE.set(previous);
            let expected = expected.unwrap();
            assert_eq!(expected.aggregates.len(), width);
            assert!(expected.aggregates.iter().all(|g| g["values"]["rows"] == 2));

            // The first 128 postings are already on the borrowed page.
            // A full last page compares its final key but saves no tail.
            let slots = width - 128;
            let refills = (slots, slots / 128, (slots - 1) / 128);
            let seeds: Vec<_> = (pairs - width..pairs).rev().collect();
            for (component, scope, reached) in [
                (CountPageFull, "full_query", true),
                (CountPageResume, "resume_query", width >= 256),
                (Counts, "query", true),
            ] {
                if !reached {
                    continue;
                }
                for rust in [false, true] {
                    component.with_rust(rust, || {
                        let _ = (take_coverage(), take_decision(), take_refills());
                        PATH.set(Path::Other);
                        let result = data
                            .indexes
                            .execute(&source, &request, &limits, &mut query_memory())
                            .unwrap();
                        assert_eq!(result, expected, "{scope} {label}");
                        assert_eq!(PATH.get(), Path::Runs, "{label}");
                        if route == "sparse" {
                            assert_eq!(take_decision(), Some((2 * width, width, true)));
                            assert_eq!(take_coverage(), None);
                        } else {
                            assert_eq!(
                                take_coverage(),
                                Some(Coverage::Final(width, 2 * width, true))
                            );
                        }
                        assert_eq!(take_refills(), refills, "{scope} {label}");
                        assert_eq!(source.reads.take(), seeds, "{scope} {label}");

                        // A one-group deficit reaches exactly the last seed,
                        // even when that seed begins the third or fourth page.
                        let mut memory = query_memory();
                        let error = data
                            .indexes
                            .execute(&source, &request, &tight, &mut memory)
                            .map_err(ReadFailure::into_query_error)
                            .unwrap_err();
                        assert_eq!(error.code, ErrorCode::ResourceExhausted);
                        assert_eq!(error.message, "query group budget exceeded");
                        assert_eq!(take_refills(), refills, "{scope} {label}");
                        assert_eq!(source.reads.take(), seeds, "{scope} {label}");
                        assert_eq!(memory.live_bytes(), 0);
                    });
                }
                if timed {
                    component.compare(
                        &format!("refill_{scope}_{label}"),
                        std::slice::from_ref(&request),
                        2,
                        |q| execute(q).unwrap(),
                    );
                }
            }
        }
    }
}

#[test]
fn refill_queries_preserve_seed_order_and_stop_at_the_group_budget() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode posting page refills in grouped queries"]
fn bench_makoto_refill_queries() {
    queries(true);
}
