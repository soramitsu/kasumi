//! Exercise the lowest-count heap directly, after the prefix probe has failed.
use super::{
    Aggregation, CountRank, FieldIndex, Fill, GroupAdmission, Groups, Limits, Posting,
    QueryCancellation, QueryMemory, Result, Scalar,
    bounds_pages::{Capacity, Page},
    lowest_queries::{GROUPS, SHAPES, cases, fixture},
};
use crate::{
    paired_bench::{Counts, compare},
    workspace,
};

fn run(timed: bool) {
    let count = Aggregation::count();
    let limits = Limits {
        max_query_groups: GROUPS,
        ..Limits::default()
    };
    // The whole-collection plan reserves the iterator allowance of Filtered::Ordered.
    let iterators = 3 * workspace::imbl_iterator_bytes().unwrap();
    for shape in SHAPES {
        let (_rows, indexes) = fixture(shape);
        let index = &indexes.collections["orders"].structured;
        let field = &index.fields["/region"];
        for &(name, reverse_ties, limit) in cases(shape) {
            let rank = CountRank {
                limit,
                descending: false,
                reverse_ties,
            };
            // A full stable sort in tie order gives the expected winners.
            // The cutoff first reaches one at the limit-th singleton.
            let mut expected: Vec<_> = field
                .entries
                .iter()
                .map(|(key, posting)| (key, posting.len() as u64))
                .collect();
            if reverse_ties {
                expected.reverse();
            }
            let visits = expected
                .iter()
                .enumerate()
                .filter_map(|(i, &(_, n))| (n == 1).then_some(i + 1))
                .nth(limit - 1)
                .unwrap_or(expected.len());
            expected.sort_by_key(|&(_, n)| n);
            expected.truncate(limit);
            expected.sort_unstable_by_key(|&(key, _)| key);

            let collect = |field: &FieldIndex,
                           cancellation: &QueryCancellation,
                           memory: &mut QueryMemory<Capacity>|
             -> Result<Page> {
                memory.reserve(iterators)?;
                let mut groups = Groups::new();
                let mut admission = GroupAdmission {
                    keep: None,
                    check_returned: false,
                    returned: 0,
                };
                Fill {
                    count: |_: usize, _: &Posting| -> Result<usize> {
                        unreachable!("whole postings need no intersection")
                    },
                    matched: index.ids.len(),
                    groups: &mut groups,
                    admission: &mut admission,
                    descending: false,
                    aggregates: &[&count],
                    limits: &limits,
                    cancellation,
                    memory,
                }
                .whole_lowest(
                    rank.tie_order(field.entries.iter()),
                    limit,
                    iterators,
                )?;
                Ok(Page(groups))
            };
            let cancel = QueryCancellation::default();
            for rust in [false, true] {
                Counts.with_rust(rust, || {
                    // Only visited postings and the final inserts consume checks.
                    let checks = visits + limit;
                    let exact = QueryCancellation::after_checks(checks);
                    let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                    let page = collect(field, &exact, &mut memory).unwrap();
                    assert!(exact.check().is_err(), "{name}");
                    assert_eq!(page.rows().collect::<Vec<_>>(), expected, "{name}");
                    let retained: u64 = page
                        .0
                        .keys()
                        .map(|key| crate::group_key_bytes(key, key.capacity()).unwrap().0)
                        .sum();
                    // The heap overlaps the iterator and then the admitted keys.
                    let heap =
                        crate::allocation::vec_bytes::<(usize, usize, &Scalar)>(limit).unwrap();
                    let peak = heap + iterators.max(retained);
                    assert_eq!(memory.peak_bytes(), peak, "{name}");
                    assert_eq!(memory.live_bytes(), retained, "{name}");
                    let mut fits = QueryMemory::empty(Capacity(peak));
                    assert_eq!(collect(field, &cancel, &mut fits).unwrap(), page, "{name}");

                    let refused = |cap, token: &QueryCancellation| {
                        let mut memory = QueryMemory::empty(Capacity(cap));
                        let error = memory
                            .scope(|m| collect(field, token, m).map(|p| (p, retained)))
                            .unwrap_err();
                        assert_eq!(memory.live_bytes(), 0, "{name}");
                        error.message
                    };
                    assert_eq!(
                        refused(peak - 1, &cancel),
                        "page workspace refused",
                        "{name}"
                    );
                    for budget in [0, visits - 1, visits, checks - 1] {
                        let token = QueryCancellation::after_checks(budget);
                        assert_eq!(refused(peak, &token), "query work cancelled", "{name}");
                    }
                });
            }
            if timed {
                let measure = |input: &&FieldIndex, rust| {
                    let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                    Counts.with_rust(rust, || collect(input, &cancel, &mut memory).unwrap())
                };
                compare(
                    &format!("lowest_page_{name}"),
                    &[field],
                    64,
                    |input| measure(input, false),
                    |input| measure(input, true),
                );
            }
        }
    }
}

#[test]
fn lowest_pages_match_full_sort_and_exact_budgets() {
    run(false);
}

#[test]
#[ignore = "paired release-mode lowest-count heap pages"]
fn bench_makoto_lowest_pages() {
    run(true);
}
