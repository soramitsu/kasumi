//! Exercise the remaining-match bound with known posting intersections.
//! Only the untimed checks record which postings reached the counter.
use super::{
    Aggregation, CountRank, ErrorCode, FieldIndex, Fill, GroupAdmission, Groups, Limits, Posting,
    QueryCancellation, QueryMemory, Result,
    bounds_pages::{Capacity, Page},
    bounds_queries::{Shape, fixture},
};
use crate::{
    paired_bench::{Counts, compare},
    workspace,
};
use std::cell::RefCell;

const GROUPS: usize = 128;

fn collect(
    field: &FieldIndex,
    rank: CountRank,
    matched: usize,
    count: impl Fn(usize) -> usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<Capacity>,
) -> Result<Page> {
    let iterator = workspace::imbl_iterator_bytes()?;
    memory.reserve(iterator)?;
    let mut groups = Groups::new();
    let mut admission = GroupAdmission {
        keep: None,
        check_returned: false,
        returned: 0,
    };
    Fill {
        count: |i: usize, _: &Posting| Ok(count(i)),
        matched,
        groups: &mut groups,
        admission: &mut admission,
        descending: false,
        aggregates: &[&Aggregation::count()],
        limits: &Limits {
            max_query_groups: GROUPS,
            ..Limits::default()
        },
        cancellation,
        memory,
    }
    .top_counts(
        rank.tie_order(field.entries.iter().enumerate()),
        rank.limit,
        rank.descending,
        iterator,
    )?;
    Ok(Page(groups))
}

// The fixture lists counts and call offsets in scan order. Reversing ties
// mirrors the same workload across the dictionary.
fn page(
    field: &FieldIndex,
    name: &str,
    rank: CountRank,
    mut counts: [usize; GROUPS],
    calls: &[usize],
    visits: usize,
    timed: bool,
) {
    let name = format!("remaining_page_{name}");
    let matched = counts.iter().sum();
    if rank.reverse_ties {
        counts.reverse();
    }
    assert_eq!(field.entries.len(), GROUPS);
    assert!(
        field
            .entries
            .values()
            .zip(counts)
            .all(|(p, n)| n <= p.len())
    );

    // Sort the full selection, including any matches hidden behind skips.
    let mut expected: Vec<_> = field
        .entries
        .keys()
        .zip(counts)
        .filter_map(|(key, n)| (n > 0).then_some((key, n as u64)))
        .collect();
    if rank.reverse_ties {
        expected.reverse();
    }
    expected.sort_by(|a, b| {
        if rank.descending {
            b.1.cmp(&a.1)
        } else {
            a.1.cmp(&b.1)
        }
    });
    expected.truncate(rank.limit);
    expected.sort_unstable_by_key(|&(key, _)| key);

    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let seen = RefCell::new(Vec::new());
            let trace = |i: usize| {
                seen.borrow_mut()
                    .push(if rank.reverse_ties { GROUPS - 1 - i } else { i });
                counts[i]
            };
            let checks = visits + expected.len();
            let exact = QueryCancellation::after_checks(checks);
            let mut memory = QueryMemory::empty(Capacity(u64::MAX));
            let result = collect(field, rank, matched, trace, &exact, &mut memory).unwrap();
            assert!(exact.check().is_err(), "{name}");
            assert_eq!(seen.borrow().as_slice(), calls, "{name}");
            assert_eq!(result.rows().collect::<Vec<_>>(), expected, "{name}");

            // Even when no matches remain, cancellation is checked on the
            // next entry before breaking. Cancelled entries are never counted.
            for budget in [0, visits - 1, checks - 1] {
                seen.borrow_mut().clear();
                let token = QueryCancellation::after_checks(budget);
                let mut mem = QueryMemory::empty(Capacity(u64::MAX));
                let err = mem
                    .scope(|m| collect(field, rank, matched, trace, &token, m).map(|p| (p, 0)))
                    .unwrap_err();
                assert_eq!(err.message, "query work cancelled", "{name}");
                assert_eq!(mem.live_bytes(), 0);
                assert_eq!(
                    seen.borrow().as_slice(),
                    &calls[..calls.partition_point(|&i| i < budget)],
                    "{name}"
                );
            }
        });
    }
    if timed {
        let token = QueryCancellation::default();
        let measure = |input: &&FieldIndex, rust| {
            let mut memory = QueryMemory::empty(Capacity(u64::MAX));
            Counts.with_rust(rust, || {
                collect(input, rank, matched, |i| counts[i], &token, &mut memory).unwrap()
            })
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

fn run(timed: bool) {
    let (_rows, uniform) = fixture(Shape::Uniform);
    let field = &uniform.collections["orders"].structured.fields["/region"];
    let all = std::array::from_fn::<_, GROUPS, _>(|i| i);
    for (direction, descending) in [("high", true), ("low", false)] {
        let rank = CountRank {
            limit: 5,
            descending,
            reverse_ties: !descending,
        };
        page(field, "empty", rank, [0; GROUPS], &[], 1, false);

        // The final posting both uses the last matches and enters the heap.
        let mut dense = [8; GROUPS];
        dense[127] = if descending { 16 } else { 2 };
        page(
            field,
            &format!("{direction}_dense"),
            rank,
            dense,
            &all,
            GROUPS,
            timed,
        );

        let mut sparse = [0; GROUPS];
        sparse[1] = 4;
        sparse[7] = 9;
        sparse[31] = 16;
        page(
            field,
            &format!("{direction}_sparse"),
            rank,
            sparse,
            &all[..32],
            33,
            timed,
        );

        // The heap is full. Either the remaining eight matches could only
        // tie the cutoff, or the page already contains five singletons.
        let mut stop = [0; GROUPS];
        stop[..6].copy_from_slice(if descending {
            &[8, 9, 10, 11, 12, 8]
        } else {
            &[1, 1, 1, 1, 1, 8]
        });
        page(
            field,
            &format!("{direction}_stop"),
            rank,
            stop,
            &all[..5],
            6,
            timed,
        );
    }

    // Skip 122 singleton postings, one with a match. Charging their lengths
    // would incorrectly stop the walk before the 33-match winner.
    let (_rows, skew) = fixture(Shape::Skew);
    let field = &skew.collections["orders"].structured.fields["/region"];
    let mut counts = [0; GROUPS];
    counts[0] = 32;
    counts[2] = 32;
    counts[3] = 1;
    counts[125] = 33;
    for (name, reverse_ties) in [("high_skip", false), ("high_skip_reverse", true)] {
        let rank = CountRank {
            limit: 2,
            descending: true,
            reverse_ties,
        };
        page(field, name, rank, counts, &[0, 1, 2, 125], 127, timed);
    }
}

#[test]
fn remaining_pages_check_exhaustion_after_cancellation_and_keep_skipped_matches() {
    run(false);
}

#[test]
fn remaining_pages_reject_counts_exceeding_the_bound() {
    let (_rows, indexes) = fixture(Shape::Uniform);
    let field = &indexes.collections["orders"].structured.fields["/region"];
    for descending in [true, false] {
        let rank = CountRank {
            limit: 5,
            descending,
            reverse_ties: !descending,
        };
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                // Two individually plausible counts exceed the seven matches.
                // A cancellation on the second visit must take priority.
                for budget in [1, 2] {
                    let token = QueryCancellation::after_checks(budget);
                    let mut mem = QueryMemory::empty(Capacity(u64::MAX));
                    let err = mem
                        .scope(|m| collect(field, rank, 7, |_| 4, &token, m).map(|p| (p, 0)))
                        .unwrap_err();
                    if budget == 1 {
                        assert_eq!(err.message, "query work cancelled");
                    } else {
                        assert_eq!(err.code, ErrorCode::Corruption);
                        assert_eq!(err.message, "posting count exceeds remaining matches");
                    }
                    assert_eq!(mem.live_bytes(), 0);
                }
            });
        }
    }
}

#[test]
#[ignore = "paired release-mode remaining-match accounting in ranked pages"]
fn bench_makoto_remaining_pages() {
    run(true);
}
