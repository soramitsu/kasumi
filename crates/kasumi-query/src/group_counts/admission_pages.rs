//! Isolate the ranked heap from candidate intersection and response sorting.
//! Each precomputed count is a possible intersection with a 32-row posting.
use super::{
    Aggregation, CountRank, FieldIndex, Fill, GroupAdmission, Groups, Limits, Posting,
    QueryCancellation, QueryMemory, Result, Scalar,
    bounds_pages::{Capacity, Page},
    bounds_queries::{Shape, fixture},
};
use crate::{
    paired_bench::{Counts, compare},
    workspace,
};

const GROUPS: usize = 128;

fn heap(slots: usize) -> u64 {
    crate::allocation::vec_bytes::<(usize, usize, &Scalar)>(slots).unwrap()
}

fn run(timed: bool) {
    let (_rows, indexes) = fixture(Shape::Uniform);
    let field = &indexes.collections["orders"].structured.fields["/region"];
    let limits = Limits {
        max_query_groups: GROUPS,
        ..Limits::default()
    };
    let count = Aggregation::count();
    let iterator = workspace::imbl_iterator_bytes().unwrap();
    let sparse = std::array::from_fn(|i| if matches!(i, 0 | 63 | 127) { 16 } else { 0 });
    let replace = std::array::from_fn(|i| 2 + i / 5);
    let growth = std::array::from_fn(|i| match i {
        0 | 127 => 16,
        _ if i.is_multiple_of(4) => 8,
        _ => 0,
    });
    for (name, selected, limit, capacities) in [
        ("empty", [0; GROUPS], 5, [].as_slice()),
        ("sparse", sparse, 13, &[1, 2, 4]),
        ("ties", [8; GROUPS], 5, &[1, 2, 4, 5]),
        ("replace", replace, 5, &[1, 2, 4, 5]),
        ("growth", growth, 19, &[1, 2, 4, 8, 16, 19]),
    ] {
        let matched = selected.iter().sum();
        for (direction, descending) in [("high", true), ("low", false)] {
            let name = format!("admission_page_{direction}_{name}");
            let rank = CountRank {
                limit,
                descending,
                reverse_ties: !descending,
            };
            // Stable full sort of positive counts in tie order. Record each
            // positive posting's position before sorting to check growth.
            let mut all: Vec<_> = field.entries.keys().zip(selected).collect();
            if rank.reverse_ties {
                all.reverse();
            }
            let positive: Vec<_> = all
                .iter()
                .enumerate()
                .filter_map(|(i, &(_, n))| (n > 0).then_some(i + 1))
                .collect();
            let mut expected: Vec<_> = all
                .into_iter()
                .filter_map(|(key, n)| (n > 0).then_some((key, n as u64)))
                .collect();
            expected.sort_by(|a, b| {
                if descending {
                    b.1.cmp(&a.1)
                } else {
                    a.1.cmp(&b.1)
                }
            });
            expected.truncate(limit);
            expected.sort_unstable_by_key(|&(key, _)| key);

            let collect = |field: &FieldIndex,
                           cancellation: &QueryCancellation,
                           memory: &mut QueryMemory<Capacity>|
             -> Result<Page> {
                memory.reserve(iterator)?;
                let mut groups = Groups::new();
                let mut admission = GroupAdmission {
                    keep: None,
                    check_returned: false,
                    returned: 0,
                };
                Fill {
                    count: |i: usize, _: &Posting| Ok(selected[i]),
                    matched,
                    groups: &mut groups,
                    admission: &mut admission,
                    descending: false,
                    aggregates: &[&count],
                    limits: &limits,
                    cancellation,
                    memory,
                }
                .top_counts(
                    rank.tie_order(field.entries.iter().enumerate()),
                    limit,
                    descending,
                    iterator,
                )?;
                Ok(Page(groups))
            };

            let cancel = QueryCancellation::default();
            for rust in [false, true] {
                Counts.with_rust(rust, || {
                    // Both ends are positive except for the empty input,
                    // which exits on the first cancellation check.
                    let visits = if matched == 0 { 1 } else { GROUPS };
                    let checks = visits + expected.len();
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
                    assert_eq!(memory.live_bytes(), retained, "{name}");

                    let refused = |cap, token: &QueryCancellation| {
                        let mut memory = QueryMemory::empty(Capacity(cap));
                        let error = memory
                            .scope(|m| collect(field, token, m).map(|p| (p, retained)))
                            .unwrap_err();
                        assert_eq!(memory.live_bytes(), 0, "{name}");
                        error.message
                    };
                    let mut slots = 0;
                    let mut peak = iterator;
                    for &next in capacities {
                        // Growth must first admit the old and new allocation
                        // together on the next positive posting.
                        peak = iterator + heap(slots) + heap(next);
                        let token = QueryCancellation::after_checks(positive[slots]);
                        assert_eq!(
                            refused(peak - 1, &token),
                            "page workspace refused",
                            "{name} at {next} slots"
                        );
                        assert!(token.check().is_err(), "{name} at {next} slots");
                        slots = next;
                    }
                    let peak = peak.max(heap(slots) + retained);
                    assert_eq!(memory.peak_bytes(), peak, "{name}");
                    let mut fits = QueryMemory::empty(Capacity(peak));
                    assert_eq!(collect(field, &cancel, &mut fits).unwrap(), page, "{name}");
                    assert_eq!(
                        refused(peak - 1, &cancel),
                        "page workspace refused",
                        "{name}"
                    );
                    for budget in [0, visits - 1, checks - 1] {
                        let token = QueryCancellation::after_checks(budget);
                        assert_eq!(refused(peak, &token), "query work cancelled", "{name}");
                    }
                });
            }
            if timed && matched > 0 {
                let measure = |input: &&FieldIndex, rust| {
                    let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                    Counts.with_rust(rust, || collect(input, &cancel, &mut memory).unwrap())
                };
                compare(
                    &name,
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
fn admission_pages_preserve_winners_and_growth_budgets() {
    run(false);
}

#[test]
#[ignore = "paired release-mode heap admission and growth"]
fn bench_makoto_admission_pages() {
    run(true);
}
