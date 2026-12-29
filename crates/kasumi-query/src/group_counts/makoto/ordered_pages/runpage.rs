//! Exercise the prepaid posting page through the public resident executor.
//! Identical results alone would not distinguish it from a candidate union.
use super::{
    Aggregation, Cell, Document, ErrorCode, Filter, Fixture, FixtureQueries, Limits, PATH, Path,
    QueryCancellation, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json, pending,
    query_memory, schedule::Trace,
};
use crate::paired_bench::{CountPageSort, CountPrepaid, Counts};

thread_local! {
    static PAGE: Cell<Option<(usize, bool)>> = const { Cell::new(None) };
}

pub(in crate::group_counts) fn observed_page(len: usize, small: bool) {
    PAGE.set(Some((len, small)));
}

// The largest selection is below one eighth of the 16,384 rows. Even at
// 1,280 matches the hash estimate exceeds the cost of reading documents.
// The last case crosses the 128-posting boundary during page enumeration.
const CASES: [(&str, usize, usize); 6] = [
    ("nine", 9, 3),
    ("mixed", 256, 32),
    ("below", 1023, 32),
    ("edge", 1024, 32),
    ("above", 1025, 32),
    ("paged", 1280, 160),
];

fn fixture() -> Fixture {
    let mut data = Fixture::new(true);
    data.rows.get_mut("orders").unwrap().documents = (0usize..16_384)
        .map(|i| {
            // Each range has interleaved postings and no adjacent equal
            // keys in a posting. All eight sampled seeds are singletons.
            let block = i / 2048;
            let slot = i % 2048;
            let (bucket, tag) = match CASES.get(block) {
                Some(&(_, n, width)) if slot < n => (
                    block * 256 + slot % width,
                    (slot % width + slot / width) % 64,
                ),
                _ => (2048, i % 64),
            };
            let id = format!("{i:05}");
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body: json!({"bucket":bucket, "tag":format!("g{tag:02}")}),
                }),
            )
        })
        .collect();
    data.indexes = QueryIndexes::build_fixture(&data.rows).unwrap();
    data
}

fn queries(timed: bool) {
    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    for (block, (label, n, width)) in CASES.into_iter().enumerate() {
        let start = block * 256;
        let request = QueryRequest::new("orders")
            .filter(
                Filter::new()
                    .gte("/bucket", start)
                    .lt("/bucket", start + width),
            )
            .group_by(["/tag"])
            .aggregate("rows", Aggregation::count());
        let limits = Limits {
            max_query_candidates: n,
            max_query_groups: 64,
            ..Limits::default()
        };
        let route = if n == 9 {
            Path::Runs
        } else {
            Path::Bins { ranked: false }
        };
        let oracle = data.check(false, label, &request, &limits, route).unwrap();
        let seeds: Vec<_> = (0..width)
            .flat_map(|bucket| (bucket..n).step_by(width))
            .take(8)
            .collect();
        let expected: Vec<_> = seeds
            .iter()
            .copied()
            .chain((0..n).filter(|id| !seeds.contains(id)))
            .map(|id| block * 2048 + id)
            .collect();
        let tight = Limits {
            max_query_candidates: n - 1,
            ..limits.clone()
        };
        let execute =
            |q: &QueryRequest, cap: &Limits| data.indexes.execute_fixture(&data.rows, q, cap);

        for (component, scope) in [
            (CountPrepaid, "prepaid_query"),
            (CountPageSort, "sort_query"),
            (Counts, "query"),
        ] {
            for rust in [false, true] {
                component.with_rust(rust, || {
                    PATH.set(Path::Other);
                    PAGE.set(None);
                    let result = data
                        .indexes
                        .execute_with_cancellation(
                            &source,
                            &request,
                            &limits,
                            &QueryCancellation::default(),
                            &mut query_memory(),
                        )
                        .unwrap();
                    assert_eq!(result, oracle, "{label}");
                    assert_eq!(PATH.get(), route, "{label}");
                    assert_eq!(PAGE.get(), Some((n, n <= 1024)), "{label} {scope}");
                    assert_eq!(source.reads.take(), expected, "{label}");

                    PAGE.set(None);
                    let err = execute(&request, &tight).unwrap_err();
                    assert_eq!(err.code, ErrorCode::ResourceExhausted);
                    assert_eq!(err.message, "query candidate budget exceeded", "{label}");
                    assert_eq!(PAGE.get(), None);

                    if n > 1024 {
                        // Allow the page to fill but interrupt the large
                        // sort before the merge can read any further IDs.
                        let mut memory = query_memory();
                        let err = data
                            .indexes
                            .execute_with_cancellation(
                                &source,
                                &request,
                                &limits,
                                &QueryCancellation::after_checks(n + width + 256),
                                &mut memory,
                            )
                            .map_err(ReadFailure::into_query_error)
                            .unwrap_err();
                        assert_eq!(err.message, "query work cancelled");
                        assert_eq!(PAGE.get(), Some((n, false)), "{label}");
                        assert_eq!(source.reads.take(), expected[..8]);
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed {
                component.compare(
                    &format!("runpage_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    2,
                    |q| execute(q, &limits).unwrap(),
                );
            }
        }
    }
}

#[test]
fn prepaid_run_pages_sort_all_candidates_and_keep_seed_reads_unique() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode prepaid run pages in complete grouped queries"]
fn bench_makoto_runpage_queries() {
    queries(true);
}
