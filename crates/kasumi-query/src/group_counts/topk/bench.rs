//! Time the selection of whole partitions, the order of counted groups and
//! complete queries. Every case has several inputs from a fixed seed.
use super::super::{
    Accumulator, Aggregation, FieldIndex, GroupAdmission, GroupOrder, IdSet, Limits,
};
use super::tests::{Collections, collection, field, order};
use super::*;
use crate::groups::GroupSort;
use crate::paired_bench::{TopK, compare};
use crate::source_test_utils::{ResidentSource, query_memory};
use crate::topk::{rank, tests::Random};
use crate::{GroupEntry, QueryCancellation, cancellation::smallest, rank_groups};
use kasumi_types::{AggregateFunction, QueryRequest};
use serde_json::json;
use std::{hint::black_box, time::Instant};

/// Document counts of `n` groups, named after what a scan in key order meets:
/// no pattern, a few large groups, few different counts, or a trend that
/// makes every group better or worse than the ones before it.
fn counts(shape: &str, n: usize, random: &mut Random) -> Vec<usize> {
    (0..n)
        .map(|i| match shape {
            "random" => 1 + random.below(24),
            "skewed" => 1 + 200 / (1 + random.below(200)),
            "ties" => 2 + random.below(2),
            "rising" => 1 + 24 * i / n + random.below(2),
            "falling" => 1 + 24 * (n - i) / n + random.below(2),
            _ => unreachable!("unknown shape"),
        })
        .collect()
}

const HIGH: &[&str] = &["-/values/n"];
const LOW: &[&str] = &["/values/n"];

/// How often to repeat a pass over all inputs of a case, so that a batch
/// takes about two milliseconds. The fastest of five passes decides.
fn repeats(pass: impl Fn()) -> usize {
    let passes = (0..5).map(|_| {
        let start = Instant::now();
        pass();
        start.elapsed().as_nanos()
    });
    (2_000_000 / passes.min().unwrap().max(1)).max(1) as usize
}

fn pages(random: &mut Random) {
    let cancel = QueryCancellation::default();
    let limits = Limits::default();
    let count = Aggregation::count();
    for (n, inputs, pages) in [
        (100, 16, &[1, 10, 50][..]),
        (1_000, 8, &[1, 10, 100]),
        (10_000, 3, &[1, 10, 100, 1_000]),
    ] {
        for shape in ["random", "skewed", "ties", "rising", "falling"] {
            let fields: Vec<(FieldIndex, IdSet)> = (0..inputs)
                .map(|_| {
                    let counts = counts(shape, n, random);
                    let documents = counts.iter().sum::<usize>();
                    let ids = (0..documents).map(|id| format!("{id:06}")).collect();
                    (field(&counts, 0), ids)
                })
                .collect();
            for &limit in pages {
                for (label, sort) in [("high", HIGH), ("low", LOW)] {
                    let order = order(sort, limit);
                    let collect = |(field, ids): &(FieldIndex, IdSet)| {
                        let plan = PostingCounts {
                            field,
                            whole: true,
                            filtered: Filtered::Ordered,
                            forced: None,
                        };
                        let mut admission = GroupAdmission {
                            keep: None,
                            check_returned: false,
                            returned: 0,
                        };
                        let mut memory = query_memory();
                        plan.collect_groups(
                            &mut admission,
                            &order,
                            &[&count],
                            ids,
                            &limits,
                            &cancel,
                            &mut memory,
                        )
                        .unwrap()
                    };
                    let rows = |input| -> Vec<(Scalar, u64)> {
                        let rows = collect(input).into_iter().map(|(key, values)| {
                            let [Accumulator::Count(count)] = values[..] else {
                                panic!("one count")
                            };
                            (key[0].value.clone(), count)
                        });
                        rows.collect()
                    };
                    for input in &fields {
                        let [rust, makoto] =
                            [true, false].map(|rust| TopK.with_rust(rust, || rows(input)));
                        assert_eq!(makoto, rust);
                    }
                    // The number of rows is enough to keep the work.
                    let run = |input: &(FieldIndex, IdSet)| collect(input).len();
                    let pass = || {
                        fields.iter().for_each(|input| {
                            black_box(run(input));
                        })
                    };
                    TopK.compare(
                        &format!("topk_page_{label}_{shape}_{n}_{limit}"),
                        &fields,
                        TopK.with_rust(true, || repeats(pass)),
                        run,
                    );
                }
            }
        }
    }
}

type Input = (Vec<GroupEntry>, QueryRequest, GroupOrder);

/// The selection in `rank_groups` without the vectors around it.
fn reference(
    entries: &[GroupEntry],
    aggregates: &[&Aggregation],
    order: &GroupOrder,
) -> Vec<usize> {
    let cancel = QueryCancellation::default();
    let count = entries.len();
    let mut chosen: Vec<usize> = Vec::with_capacity(count);
    for position in 0..count {
        cancel.check().unwrap();
        chosen.push(position);
    }
    let returned = order.limit.unwrap_or(count).min(count);
    smallest(&mut chosen, returned, &cancel, |&left, &right| {
        for &(key, descending) in &order.keys {
            let ordering = match key {
                GroupSort::Group(position) => {
                    let slot = order.slot[position];
                    entries[left].0[slot]
                        .value
                        .cmp(&entries[right].0[slot].value)
                }
                GroupSort::Value(index) => {
                    let (a, b) = (&entries[left].1[index], &entries[right].1[index]);
                    match aggregates[index].function {
                        AggregateFunction::Count
                        | AggregateFunction::Sum
                        | AggregateFunction::Min
                        | AggregateFunction::Max => a.compare(b),
                        AggregateFunction::Avg => unreachable!("counts only"),
                    }
                }
            };
            let ordering = if descending {
                ordering.reverse()
            } else {
                ordering
            };
            if !ordering.is_eq() {
                return ordering;
            }
        }
        left.cmp(&right)
    })
    .unwrap();
    chosen.truncate(returned);
    chosen
}

fn orders(random: &mut Random) {
    for (n, inputs, pages) in [
        (10, 64, &[None, Some(3)][..]),
        (100, 16, &[None, Some(1), Some(10)]),
        (1_000, 8, &[None, Some(1), Some(10), Some(100)]),
        (10_000, 3, &[None, Some(10), Some(1_000)]),
    ] {
        for shape in ["random", "skewed", "ties", "rising", "falling"] {
            let maps: Vec<_> = (0..inputs)
                .map(|_| crate::topk::tests::groups(&counts(shape, n, random), 1))
                .collect();
            for &limit in pages {
                for (label, sort) in [("high", HIGH), ("low", LOW)] {
                    let inputs: Vec<Input> = maps
                        .iter()
                        .map(|map| {
                            let mut map = map.clone();
                            // The other count comes first in name order.
                            map.values_mut().for_each(|values| values.reverse());
                            let request = crate::topk::tests::request(1, sort, limit);
                            let order = GroupOrder::new(&request).unwrap();
                            (map.into_iter().collect(), request, order)
                        })
                        .collect();
                    let page = limit.map_or_else(|| "all".into(), |limit| limit.to_string());
                    let cancel = QueryCancellation::default();
                    let steps = repeats(|| {
                        for (entries, request, order) in &inputs {
                            let aggregates: Vec<_> = request.aggregate.values().collect();
                            black_box(reference(entries, &aggregates, order));
                        }
                    });
                    compare(
                        &format!("topk_order_{label}_{shape}_{n}_{page}"),
                        &inputs,
                        steps,
                        |(entries, request, order)| {
                            let aggregates: Vec<_> = request.aggregate.values().collect();
                            rank(entries, &aggregates, order, &cancel).unwrap().unwrap()
                        },
                        |(entries, request, order)| {
                            let aggregates: Vec<_> = request.aggregate.values().collect();
                            reference(entries, &aggregates, order)
                        },
                    );
                    if shape != "random" {
                        continue;
                    }
                    // With the vectors and the copy of the input map.
                    TopK.compare(
                        &format!("topk_groups_{label}_{shape}_{n}_{page}"),
                        &inputs,
                        steps.div_ceil(4),
                        |(entries, request, order)| {
                            let aggregates: Vec<_> = request.aggregate.values().collect();
                            let groups = entries.iter().cloned().collect();
                            let mut memory = query_memory();
                            rank_groups(groups, &aggregates, order, &cancel, &mut memory)
                                .unwrap()
                                .1
                        },
                    );
                }
            }
        }
    }
}

fn queries(random: &mut Random) {
    for (n, inputs) in [(40, 8), (1_000, 4), (5_000, 2)] {
        let shapes = ["random", "skewed", "ties", "rising", "falling"];
        let collections: Vec<_> = (0..inputs)
            .map(|i| collection(&counts(shapes[i % shapes.len()], n, random)))
            .collect();
        for (label, sort, filter, limit) in [
            ("high", HIGH, json!({}), Some(10)),
            ("low", LOW, json!({}), Some(10)),
            ("highest", HIGH, json!({}), Some(1)),
            ("lowest", LOW, json!({}), Some(1)),
            ("page", HIGH, json!({}), Some(100)),
            ("all", HIGH, json!({}), None),
            (
                "filtered_high",
                HIGH,
                json!({"/b": {"in": [1, 2, 8]}}),
                Some(10),
            ),
            ("filtered_all", HIGH, json!({"/b": {"in": [1, 2, 8]}}), None),
        ] {
            let mut request = json!({
                "collection": "docs", "filter": filter, "group_by": ["/a"],
                "aggregate": {"n": {"count": "*"}}, "sort": sort,
            });
            if let Some(limit) = limit {
                request["limit"] = json!(limit);
            }
            let request: QueryRequest = serde_json::from_value(request).unwrap();
            let limits = Limits::default();
            let cancel = QueryCancellation::default();
            let run = |(collections, indexes): &Collections| {
                let source = ResidentSource {
                    collection: &collections["docs"],
                    indexes,
                };
                let mut memory = query_memory();
                let response = indexes.execute_with_cancellation(
                    &source,
                    &request,
                    &limits,
                    &cancel,
                    &mut memory,
                );
                response.ok().unwrap().aggregates
            };
            let pass = || {
                collections.iter().for_each(|input| {
                    black_box(run(input));
                })
            };
            let steps = TopK.with_rust(true, || repeats(pass));
            TopK.compare(&format!("topk_query_{label}_{n}"), &collections, steps, run);
        }
    }
}

#[test]
#[ignore = "paired release-mode selection of the best counts"]
fn bench_makoto_topk_pages() {
    pages(&mut Random(5610));
}

#[test]
#[ignore = "paired release-mode order of counted groups"]
fn bench_makoto_topk_orders() {
    orders(&mut Random(5611));
}

#[test]
#[ignore = "paired release-mode queries ranked by counts"]
fn bench_makoto_topk_queries() {
    queries(&mut Random(5612));
}
