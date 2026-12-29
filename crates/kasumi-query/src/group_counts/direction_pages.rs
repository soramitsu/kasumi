//! Start with resolved sort keys and known intersections. Include the choice
//! of collector, stopping before the response's final sort and truncation.
use super::{
    Accumulator, Aggregation, CountRank, GroupAdmission, GroupOrder, Groups, Limits,
    QueryCancellation, QueryMemory, QueryRequest, Scalar,
    bounds_pages::Capacity,
    bounds_queries::{Shape, fixture},
    collect_known,
};
use crate::paired_bench::{CountDirection, Counts, compare};

const GROUPS: usize = 128;
const POSITIVE: usize = 96;
const LIMIT: usize = 5;

#[derive(Debug)]
struct Page(Groups);

impl Page {
    fn rows(&self) -> impl Iterator<Item = (&Scalar, u64)> {
        self.0.iter().map(|(keys, values)| {
            let ([key], [Accumulator::Count(rows), Accumulator::Count(alias)]) =
                (keys.as_slice(), values.as_slice())
            else {
                panic!("expected a single group key and two count aliases")
            };
            assert_eq!(rows, alias);
            (&key.value, *rows)
        })
    }
}

impl PartialEq for Page {
    fn eq(&self, other: &Self) -> bool {
        self.rows().eq(other.rows())
    }
}

fn run(timed: bool) {
    let (_rows, indexes) = fixture(Shape::Uniform);
    let field = &indexes.collections["orders"].structured.fields["/region"];
    assert_eq!(field.entries.len(), GROUPS);
    let counts = std::array::from_fn::<_, GROUPS, _>(|i| 4 * (i % 4));
    let matched = counts.iter().sum();
    let cancel = QueryCancellation::default();
    let base = QueryRequest::new("orders")
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .aggregate("alias", Aggregation::count())
        .limit(LIMIT);
    let high = base.clone().sort_desc("/values/rows");
    let low = base
        .clone()
        .sort_asc("/values/alias")
        .sort_desc("/values/rows");
    let group_first = base.sort_desc("/group/region");

    // Expected count direction and tie direction, or a scan. The two
    // aliases compare equal whenever the leading count is tied.
    for (name, request, budget, rank) in [
        ("high_default", high.clone(), GROUPS, Some((true, false))),
        ("low_alias", low.clone(), GROUPS, Some((false, false))),
        (
            "high_alias_reverse",
            high.clone()
                .sort_asc("/values/alias")
                .sort_desc("/group/region"),
            GROUPS,
            Some((true, true)),
        ),
        (
            "high_conflict",
            high.clone()
                .sort_asc("/group/region")
                .sort_desc("/group/region"),
            GROUPS,
            Some((true, false)),
        ),
        (
            "low_conflict_reverse",
            low.sort_desc("/group/region").sort_asc("/group/region"),
            GROUPS,
            Some((false, true)),
        ),
        (
            "group_first",
            group_first.clone().sort_desc("/values/rows"),
            GROUPS,
            None,
        ),
        ("group_only", group_first, GROUPS, None),
        ("budget", high, POSITIVE, None),
    ] {
        let order = GroupOrder::new(&request).unwrap();
        let aggregates: Vec<_> = request.aggregate.values().collect();
        let limits = Limits {
            max_query_groups: budget,
            ..Limits::default()
        };
        let mut expected: Vec<_> = field
            .entries
            .keys()
            .zip(counts)
            .filter_map(|(key, n)| (n > 0).then_some((key, n as u64)))
            .collect();
        assert_eq!(expected.len(), POSITIVE);
        if let Some((high, reverse)) = rank {
            // Sort every group stably in the prescribed tie order, retain
            // the page, then restore ascending map order for comparison.
            if reverse {
                expected.reverse();
            }
            expected.sort_by_key(|&(_, n)| if high { !n } else { n });
            expected.truncate(LIMIT);
            expected.sort_unstable_by_key(|&(key, _)| key);
        } else if name == "group_only" {
            // A pure group sort limits the map while scanning. Mixed and
            // budget fallbacks leave all groups for the response ranker.
            expected.reverse();
            expected.truncate(LIMIT);
        }

        let collect = |order: &GroupOrder, limits: &Limits, memory: &mut QueryMemory<Capacity>| {
            collect_known(
                || field.entries.iter(),
                |i, _| counts[i],
                matched,
                GROUPS,
                GroupAdmission {
                    keep: order.limit.filter(|_| order.by_key()),
                    check_returned: order.limit.is_none(),
                    returned: 0,
                },
                order,
                &aggregates,
                limits,
                &cancel,
                memory,
            )
            .map(Page)
        };
        for (component, rust) in [(Counts, false), (Counts, true), (CountDirection, true)] {
            component.with_rust(rust, || {
                let chosen = CountRank::from_order(&order, GROUPS, GROUPS, &limits);
                assert_eq!(
                    chosen.map(|r| (r.limit, r.descending, r.reverse_ties)),
                    rank.map(|(high, reverse)| (LIMIT, high, reverse)),
                    "{name}"
                );
                let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                let page = collect(&order, &limits, &mut memory).unwrap();
                assert_eq!(page.rows().collect::<Vec<_>>(), expected, "{name}");

                // A short count-ranked page cannot bypass the group budget.
                if name == "budget" {
                    let denied = Limits {
                        max_query_groups: POSITIVE - 1,
                        ..limits.clone()
                    };
                    let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                    let err = memory
                        .scope(|m| collect(&order, &denied, m).map(|page| (page, 0)))
                        .unwrap_err();
                    assert_eq!(err.message, "query group budget exceeded");
                    assert_eq!(memory.live_bytes(), 0);
                }
            });
        }
        if !timed {
            continue;
        }
        for (component, prefix) in [(Counts, "direction"), (CountDirection, "direction_only")] {
            let measure = |input: &GroupOrder, rust| {
                let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                component.with_rust(rust, || collect(input, &limits, &mut memory).unwrap())
            };
            compare(
                &format!("{prefix}_page_{name}"),
                std::slice::from_ref(&order),
                64,
                |input| measure(input, false),
                |input| measure(input, true),
            );
        }
    }
}

#[test]
fn direction_pages_preserve_alias_ties_and_scan_fallbacks() {
    run(false);
}

#[test]
#[ignore = "paired release-mode choice of count-ranked or scanned pages"]
fn bench_makoto_direction_pages() {
    run(true);
}
