//! Time the ranked collector between index construction and response sorting.
//! Both implementations consume the same whole-collection postings.
use super::{
    Accumulator, Aggregation, CountRank, ErrorCode, FieldIndex, Filtered, GroupAdmission,
    GroupOrder, Groups, Limits, PostingCounts, QueryCancellation, QueryMemory, QueryWorkspace,
    Result, Scalar,
    bounds_queries::{Order, SHAPES, Shape, cases, fixture},
};
use crate::{
    paired_bench::{Counts, compare},
    scalar::exhausted,
};

pub(super) struct Capacity(pub(super) u64);

impl QueryWorkspace for Capacity {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if bytes > self.0 {
            return Err(exhausted("page workspace refused"));
        }
        Ok(())
    }
}

// Compare complete winner maps without copying or sorting keys during timing.
#[derive(Debug)]
pub(super) struct Page(pub(super) Groups);

impl Page {
    pub(super) fn rows(&self) -> impl Iterator<Item = (&Scalar, u64)> {
        self.0.iter().map(|(key, values)| {
            let ([key], [Accumulator::Count(n)]) = (key.as_slice(), values.as_slice()) else {
                panic!("expected a single group key and row count")
            };
            (&key.value, *n)
        })
    }
}

impl PartialEq for Page {
    fn eq(&self, other: &Self) -> bool {
        self.rows().eq(other.rows())
    }
}

// With 128 groups, the probe can inspect four keys in tie order. Uniform
// bounds need no probes, even with a stale maximum. A five-row page goes
// straight to a full scan on the nonuniform fixtures.
fn expected_probe(shape: Shape, order: Order, limit: usize) -> (Option<usize>, usize) {
    use Order::{High, Low, LowReverse};
    use Shape::{Almost, Balanced, Skew, Stale, StaleBalanced, Uniform};
    match (shape, order, limit) {
        (Uniform | Stale, _, _) => (Some(limit), 0),
        (_, _, 5..) => (None, 0),
        (Balanced | StaleBalanced, High | LowReverse, 4) | (Skew, Low, 2) => (Some(4), 4),
        (Skew, High, 2) => (Some(3), 3),
        // Almost has just one maximum and no singleton. No probe can
        // establish the first two highest or lowest counts.
        (Balanced, Low, 4) | (Almost, _, 2) | (Skew, High, 3) => (None, 4),
        _ => panic!("unexpected page fixture"),
    }
}

fn run(timed: bool) {
    let count = Aggregation::count();
    let cancel = QueryCancellation::default();
    let limits = Limits {
        max_query_groups: 128,
        ..Limits::default()
    };
    for shape in SHAPES {
        let (_rows, indexes) = fixture(shape);
        let index = &indexes.collections["orders"].structured;
        let field = &index.fields["/region"];
        let values = field.entries.len();
        assert_eq!(values, limits.max_query_groups);
        for &(name, direction, winners) in cases(shape) {
            let limit = winners.len();
            let (prefix, visits) = expected_probe(shape, direction, limit);
            let order = GroupOrder::new(&direction.request(limit)).unwrap();

            // Stable sort all posting lengths in tie order, then restore the
            // collector's map order for comparison before final result ranking.
            let mut expected: Vec<_> = field
                .entries
                .iter()
                .map(|(key, posting)| (key, posting.len() as u64))
                .collect();
            if matches!(direction, Order::LowReverse) {
                expected.reverse();
            }
            expected.sort_by(|a, b| {
                if matches!(direction, Order::High) {
                    b.1.cmp(&a.1)
                } else {
                    a.1.cmp(&b.1)
                }
            });
            expected.truncate(limit);
            expected.sort_unstable_by_key(|&(key, _)| key);

            let collect =
                |field: &FieldIndex, limits: &Limits, memory: &mut QueryMemory<Capacity>| {
                    let plan = PostingCounts {
                        field,
                        whole: true,
                        filtered: Filtered::Ordered,
                        forced: None,
                    };
                    let admission = GroupAdmission {
                        keep: None,
                        check_returned: false,
                        returned: 0,
                    };
                    plan.collect(
                        admission,
                        &order,
                        &[&count],
                        &index.ids,
                        limits,
                        &cancel,
                        memory,
                    )
                    .map(Page)
                };
            for rust in [false, true] {
                Counts.with_rust(rust, || {
                    let rank = CountRank::from_order(&order, values, values, &limits).unwrap();
                    let token = QueryCancellation::after_checks(visits);
                    assert_eq!(
                        rank.whole_prefix(field, index.ids.len(), &token).unwrap(),
                        prefix,
                        "{name}"
                    );
                    assert!(token.check().is_err(), "{name}");
                    if visits > 0 {
                        let cancelled = QueryCancellation::after_checks(visits - 1);
                        let error = rank
                            .whole_prefix(field, index.ids.len(), &cancelled)
                            .unwrap_err();
                        assert_eq!(error.message, "query work cancelled", "{name}");
                    }

                    let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                    let result = collect(field, &limits, &mut memory).unwrap();
                    assert_eq!(result.rows().collect::<Vec<_>>(), expected, "{name}");
                    let retained: u64 = result
                        .0
                        .keys()
                        .map(|key| crate::group_key_bytes(key, key.capacity()).unwrap().0)
                        .sum();
                    assert_eq!(memory.live_bytes(), retained);
                    let mut short = QueryMemory::empty(Capacity(memory.peak_bytes() - 1));
                    let error = short
                        .scope(|m| collect(field, &limits, m).map(|p| (p, retained)))
                        .unwrap_err();
                    assert_eq!(error.message, "page workspace refused");
                    assert_eq!(short.live_bytes(), 0);

                    // A short result page cannot evade the unpruned group cap.
                    let denied = Limits {
                        max_query_groups: values - 1,
                        ..Limits::default()
                    };
                    assert!(CountRank::from_order(&order, values, values, &denied).is_none());
                    let mut mem = QueryMemory::empty(Capacity(u64::MAX));
                    let error = collect(field, &denied, &mut mem).unwrap_err();
                    assert_eq!(error.code, ErrorCode::ResourceExhausted);
                    assert_eq!(error.message, "query group budget exceeded");
                });
            }
            if timed {
                let measure = |input: &&FieldIndex, rust| {
                    let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                    Counts.with_rust(rust, || collect(input, &limits, &mut memory).unwrap())
                };
                compare(
                    &format!("bounds_page_{name}"),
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
fn whole_count_pages_match_full_sort_and_honor_admission() {
    run(false);
}

#[test]
#[ignore = "paired release-mode whole-collection ranked pages"]
fn bench_makoto_bounds_pages() {
    run(true);
}
