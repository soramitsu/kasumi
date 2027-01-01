use super::super::{
    rust_allowance, rust_alternative, rust_bits, rust_classification, rust_decision,
    rust_document_cost, rust_endpoint, rust_hash_steps, rust_intersect, rust_lookup,
    rust_ordered_lower, rust_ordered_upper, rust_packed_size, rust_route, rust_short_key,
};
use super::*;
use crate::paired_bench::compare;

// SAFETY: The input words of these exports have no preconditions. Only
// intersection takes a pointer and its output loan lasts for one call.
unsafe extern "C" {
    safe fn makoto_6kasumi_4cost_width(n: u64) -> u64;
    fn makoto_6kasumi_4cost_intersection(p: u64, n: u64, cost: *mut u64) -> u32;
    safe fn makoto_6kasumi_4cost_documents(n: u64, universe: u64) -> u64;
    safe fn makoto_6kasumi_4cost_hash_steps(values: u64, n: u64, universe: u64) -> u64;
    safe fn makoto_6kasumi_4cost_packed(values: u64, n: u64, universe: u64) -> u32;
    safe fn makoto_6kasumi_4cost_ordered(values: u64, n: u64, universe: u64) -> u64;
    safe fn makoto_6kasumi_4cost_lower(values: u64, n: u64, universe: u64) -> u64;
    safe fn makoto_6kasumi_4cost_route(
        n: u64,
        universe: u64,
        whole: u8,
        ranked: u8,
        packable: u8,
    ) -> u8;
    safe fn makoto_6kasumi_4cost_alternative(
        values: u64,
        classify: u64,
        hash: u64,
        budget: u64,
        upper: u64,
    ) -> u8;
    safe fn makoto_6kasumi_4cost_decision(lower: u64, upper: u64, cutoff: u64) -> u8;
    safe fn makoto_6kasumi_4cost_classification(values: u64, n: u64, universe: u64) -> u64;
    safe fn makoto_6kasumi_4cost_allowance(values: u64, cost: u64, cutoff: u64) -> u8;
    safe fn makoto_6kasumi_4cost_endpoint(width: u64, other: u64) -> u8;
    safe fn makoto_6kasumi_4cost_lookup(first: u64, lo: u64, hi: u64, total: u64) -> u8;
    safe fn makoto_6kasumi_4cost_short_key(length: u64) -> u8;
}

fn c_intersect(p: usize, n: usize) -> (Intersect, usize) {
    let mut cost = 0;
    // SAFETY: The output is initialized, aligned and uniquely borrowed.
    let strategy = unsafe { makoto_6kasumi_4cost_intersection(p as u64, n as u64, &mut cost) };
    choice(strategy, cost)
}

fn c_route(n: usize, u: usize, whole: bool, ranked: bool, packed: bool) -> Route {
    decode_route(makoto_6kasumi_4cost_route(
        n as u64,
        u as u64,
        whole.into(),
        ranked.into(),
        packed.into(),
    ))
}

fn c_alternative(v: usize, c: usize, h: usize, b: usize, u: usize) -> Alternative {
    decode_alternative(makoto_6kasumi_4cost_alternative(
        v as u64, c as u64, h as u64, b as u64, u as u64,
    ))
}

fn c_decision(lower: usize, upper: usize, cutoff: usize) -> Decision {
    decode_decision(makoto_6kasumi_4cost_decision(
        lower as u64,
        upper as u64,
        cutoff as u64,
    ))
}

fn c_classification(v: usize, n: usize, u: usize) -> Option<usize> {
    let cost = makoto_6kasumi_4cost_classification(v as u64, n as u64, u as u64);
    (cost != 0).then_some(cost as usize)
}

fn c_allowance(v: usize, cost: usize, cutoff: usize) -> Allowance {
    decode_allowance(makoto_6kasumi_4cost_allowance(
        v as u64,
        cost as u64,
        cutoff as u64,
    ))
}

fn c_endpoint(width: usize, other: usize) -> Endpoint {
    decode_endpoint(makoto_6kasumi_4cost_endpoint(width as u64, other as u64))
}

fn c_lookup(first: usize, lo: usize, hi: usize, total: usize) -> Lookup {
    decode_lookup(makoto_6kasumi_4cost_lookup(
        first as u64,
        lo as u64,
        hi as u64,
        total as u64,
    ))
}

#[test]
fn classification_costs_and_cutoffs_match_at_rounding_and_saturation_boundaries() {
    let mut inputs = vec![0, 6, 7, 8, 9, usize::MAX - 1, usize::MAX];
    for i in 0..usize::BITS {
        let p = 1usize << i;
        inputs.extend([p - 1, p, p + 1]);
    }
    for v in (0..=9).chain([usize::MAX]) {
        for &u in &inputs {
            for n in [0, 1, u / 2, u, u.saturating_add(1)] {
                let expected = rust_classification(v, n, u);
                assert_eq!(classification(v, n, u), expected);
                assert_eq!(c_classification(v, n, u), expected);
            }
            // Include malformed estimates and both neighbors of each cutoff.
            let cost = u;
            let discounted = v.saturating_add(cost.saturating_sub(v).div_ceil(2));
            for threshold in [cost, discounted] {
                for cutoff in [
                    threshold.saturating_sub(1),
                    threshold,
                    threshold.saturating_add(1),
                ] {
                    let expected = rust_allowance(v, cost, cutoff);
                    assert_eq!(allowance(v, cost, cutoff), expected);
                    assert_eq!(c_allowance(v, cost, cutoff), expected);
                }
            }
        }
    }
}

#[test]
fn probe_widths_and_endpoint_inspection_match_for_mixed_keys() {
    let widths = (0..=18).chain([63, 64, 65, usize::MAX]);
    for first in widths.clone() {
        let short = rust_short_key(first);
        assert_eq!(short_key(first), short);
        assert_eq!(
            makoto_6kasumi_4cost_short_key(first as u64),
            u8::from(short)
        );
        for lo in widths.clone() {
            let expected = rust_endpoint(first, lo);
            assert_eq!(endpoint(first, lo), expected);
            assert_eq!(c_endpoint(first, lo), expected);
            for hi in widths.clone() {
                for n in [0, 1, 63, 64, 65, usize::MAX] {
                    let expected = rust_lookup(first, lo, hi, n);
                    assert_eq!(lookup(first, lo, hi, n), expected);
                    assert_eq!(c_lookup(first, lo, hi, n), expected);
                }
            }
        }
    }
}

#[test]
fn zero_ties_powers_and_saturation_match_the_rust_planner() {
    let mut sizes = vec![
        0,
        3,
        7,
        8,
        9,
        255,
        256,
        257,
        1023,
        1024,
        1025,
        8191,
        8192,
        8193,
        usize::MAX,
    ];
    for i in 0..usize::BITS {
        let p = 1usize << i;
        sizes.extend([p - 1, p, p + 1]);
    }
    sizes.sort_unstable();
    sizes.dedup();
    for &n in &sizes {
        assert_eq!(bits(n), rust_bits(n));
        assert_eq!(makoto_6kasumi_4cost_width(n as u64) as usize, rust_bits(n));
        for &u in &sizes {
            assert_eq!(intersect(u, n), rust_intersect(u, n));
            assert_eq!(c_intersect(u, n), rust_intersect(u, n));
            assert_eq!(document_cost(n, u), rust_document_cost(n, u));
            assert_eq!(
                makoto_6kasumi_4cost_documents(n as u64, u as u64) as usize,
                rust_document_cost(n, u)
            );
            for v in [0, 1, 2, 3, 4, 255, 256, 257, n, u, usize::MAX] {
                let want = (
                    rust_hash_steps(v, n, u),
                    rust_packed_size(v, n, u),
                    rust_ordered_upper(v, n, u),
                    rust_ordered_lower(v, n, u),
                );
                assert_eq!(
                    (
                        hash_steps(v, n, u),
                        packed_size(v, n, u),
                        ordered_upper(v, n, u),
                        ordered_lower(v, n, u)
                    ),
                    want
                );
                let (v, n, u) = (v as u64, n as u64, u as u64);
                assert_eq!(
                    (
                        makoto_6kasumi_4cost_hash_steps(v, n, u) as usize,
                        makoto_6kasumi_4cost_packed(v, n, u) == 1,
                        makoto_6kasumi_4cost_ordered(v, n, u) as usize,
                        makoto_6kasumi_4cost_lower(v, n, u) as usize
                    ),
                    want
                );
            }
        }
    }
}

#[test]
fn planner_boundaries_and_discounts_preserve_tie_order() {
    let sizes = [
        0,
        1,
        2,
        3,
        4,
        5,
        6,
        7,
        8,
        9,
        10,
        127,
        128,
        usize::MAX / 2,
        usize::MAX - 1,
        usize::MAX,
    ];
    for n in sizes {
        for u in sizes {
            for flags in 0..8 {
                let (w, r, p) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
                let expected = rust_route(n, u, w, r, p);
                assert_eq!(route(n, u, w, r, p), expected);
                assert_eq!(c_route(n, u, w, r, p), expected);
            }
            for b in sizes {
                let expected = rust_decision(n, u, b);
                assert_eq!(decision(n, u, b), expected);
                assert_eq!(c_decision(n, u, b), expected);
                for h in [b.saturating_sub(1), b, b.saturating_add(1)] {
                    for v in sizes {
                        let expected = rust_alternative(v, n, h, b, u);
                        assert_eq!(alternative(v, n, h, b, u), expected);
                        assert_eq!(c_alternative(v, n, h, b, u), expected);
                    }
                }
            }
        }
    }
}

#[test]
fn selective_plans_match_original_lazy_shape_check() {
    use super::super::{classify, classify_within, selective_plan};
    use crate::paired_bench::Counts;
    let mut saw_probe = false;
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            for u in [1, 8, 511, 4096, usize::MAX] {
                for n in [1, u / 8, u / 2, u] {
                    for v in 0..=classify::MAX_VALUES + 1 {
                        let cost = classify::cost(v, n, u);
                        assert_eq!(cost, rust_classification(v, n, u));
                        let hash = rust_hash_steps(v, n, u);
                        let full = cost.unwrap_or(0);
                        for budget in [rust_document_cost(n, u), full.saturating_sub(1), full] {
                            for upper in [rust_ordered_upper(v, n, u), full, full.saturating_add(1)]
                            {
                                let cutoff = budget.min(upper.saturating_sub(1));
                                for packed in [false, true] {
                                    let mut old_probe = false;
                                    let eligible = classify_within(v, n, u, cutoff, || {
                                        old_probe = true;
                                        packed
                                    });
                                    let check = rust_allowance(v, full, cutoff);
                                    assert_eq!(old_probe, check == Allowance::CheckShape);
                                    assert_eq!(
                                        eligible,
                                        check == Allowance::Accept || (old_probe && packed)
                                    );
                                    let expected = if eligible {
                                        Alternative::Classify
                                    } else if hash <= budget {
                                        Alternative::Hash
                                    } else {
                                        Alternative::Documents
                                    };
                                    let mut probe = false;
                                    let actual =
                                        selective_plan(v, cost, hash, budget, upper, || {
                                            probe = true;
                                            packed
                                        });
                                    assert_eq!((actual, probe), (expected, old_probe));
                                    saw_probe |= probe;
                                }
                            }
                        }
                    }
                }
            }
        });
    }
    assert!(saw_probe);
}

#[test]
#[ignore = "paired release-mode grouped-count planner benchmark"]
fn bench_makoto_cost() {
    let cases: Vec<_> = (0..2048usize)
        .map(|i| {
            let universe = 1024 + (7919 * i % 1_000_000);
            let values = 1 + (i * 37 % 512);
            let n = match i % 4 {
                0 => universe,
                1 => universe.div_ceil(8),
                2 => i % 64,
                _ => i * 31337 % universe,
            };
            let p = if i % 5 == 0 {
                universe / 2
            } else {
                universe / values
            };
            (values, n, universe, p)
        })
        .collect();
    macro_rules! measure {
        ($name:literal, $makoto:expr, $c:expr, $rust:expr) => {
            compare(concat!("cost_", $name), &cases, 64, $makoto, $rust);
            compare(concat!("cost_c_", $name), &cases, 64, $c, $rust);
        };
    }
    measure!(
        "width",
        |&(_, n, _, _)| bits(n),
        |&(_, n, _, _)| makoto_6kasumi_4cost_width(n as u64) as usize,
        |&(_, n, _, _)| rust_bits(n)
    );
    measure!(
        "intersection",
        |&(_, n, _, p)| intersect(p, n),
        |&(_, n, _, p)| c_intersect(p, n),
        |&(_, n, _, p)| rust_intersect(p, n)
    );
    measure!(
        "documents",
        |&(_, n, u, _)| document_cost(n, u),
        |&(_, n, u, _)| makoto_6kasumi_4cost_documents(n as u64, u as u64) as usize,
        |&(_, n, u, _)| rust_document_cost(n, u)
    );
    measure!(
        "hash",
        |&(v, n, u, _)| hash_steps(v, n, u),
        |&(v, n, u, _)| makoto_6kasumi_4cost_hash_steps(v as u64, n as u64, u as u64) as usize,
        |&(v, n, u, _)| rust_hash_steps(v, n, u)
    );
    measure!(
        "packed",
        |&(v, n, u, _)| packed_size(v, n, u),
        |&(v, n, u, _)| makoto_6kasumi_4cost_packed(v as u64, n as u64, u as u64) == 1,
        |&(v, n, u, _)| rust_packed_size(v, n, u)
    );
    measure!(
        "ordered",
        |&(v, n, u, _)| ordered_upper(v, n, u),
        |&(v, n, u, _)| makoto_6kasumi_4cost_ordered(v as u64, n as u64, u as u64) as usize,
        |&(v, n, u, _)| rust_ordered_upper(v, n, u)
    );
    measure!(
        "lower",
        |&(v, n, u, _)| ordered_lower(v, n, u),
        |&(v, n, u, _)| makoto_6kasumi_4cost_lower(v as u64, n as u64, u as u64) as usize,
        |&(v, n, u, _)| rust_ordered_lower(v, n, u)
    );

    // Construct the estimates before timing. Exercise packed, selective,
    // empty, whole and ordinary plans, including close costs and ties.
    let routes: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(i, &(v, n, u, _))| {
            let n = if i % 31 == 0 { 0 } else { n };
            (
                n,
                u,
                n == u && i % 8 == 0,
                i % 7 != 0,
                rust_packed_size(v, n, u),
            )
        })
        .collect();
    let alternatives: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(i, &(v, n, u, _))| {
            let budget = rust_document_cost(n, u);
            let upper = rust_ordered_upper(v, n, u);
            let classify = match i % 5 {
                0 => budget.min(upper),
                1 => budget.min(upper) * 3 / 2,
                2 => budget.min(upper) / 2,
                _ => 0,
            };
            (v, classify, rust_hash_steps(v, n, u), budget, upper)
        })
        .collect();
    let decisions: Vec<_> = cases
        .iter()
        .map(|&(v, n, u, _)| {
            (
                rust_ordered_lower(v, n, u),
                rust_ordered_upper(v, n, u),
                rust_document_cost(n, u),
            )
        })
        .collect();
    macro_rules! choose {
        ($name:literal, $cases:ident, ($($arg:ident),+), $makoto:ident, $c:ident, $rust:ident) => {
            compare(concat!("cost_", $name), &$cases, 64,
                    |&($($arg),+)| $makoto($($arg),+), |&($($arg),+)| $rust($($arg),+));
            compare(concat!("cost_c_", $name), &$cases, 64,
                    |&($($arg),+)| $c($($arg),+), |&($($arg),+)| $rust($($arg),+));
        };
    }
    choose!("route", routes, (n, u, w, r, p), route, c_route, rust_route);
    choose!(
        "alternative",
        alternatives,
        (v, c, h, b, u),
        alternative,
        c_alternative,
        rust_alternative
    );
    choose!(
        "decision",
        decisions,
        (l, u, b),
        decision,
        c_decision,
        rust_decision
    );

    // Exercise every eligible dictionary size and both neighboring refusals.
    let estimates: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(i, &(_, n, u, _))| (i % 10, n, u))
        .collect();
    let allowances: Vec<_> = estimates
        .iter()
        .enumerate()
        .map(|(i, &(v, n, u))| {
            let cost = rust_classification(v, n, u).unwrap_or(0);
            let half = v + cost.saturating_sub(v).div_ceil(2);
            let cutoff = match i % 3 {
                0 => cost,
                1 => half,
                _ => half.saturating_sub(1),
            };
            (v, cost, cutoff)
        })
        .collect();
    let shapes: Vec<_> = (0..2048usize)
        .map(|i| {
            let w = i * 7 % 25;
            let lo = if i % 3 == 0 { w + 1 } else { w };
            let hi = if i % 7 == 0 { w + 2 } else { w };
            (w, lo, hi, i * 37 % 128)
        })
        .collect();
    let endpoints: Vec<_> = shapes.iter().map(|&(w, lo, _, _)| (w, lo)).collect();
    choose!(
        "classification",
        estimates,
        (v, n, u),
        classification,
        c_classification,
        rust_classification
    );
    choose!(
        "allowance",
        allowances,
        (v, c, b),
        allowance,
        c_allowance,
        rust_allowance
    );
    choose!(
        "lookup",
        shapes,
        (w, l, h, n),
        lookup,
        c_lookup,
        rust_lookup
    );
    choose!(
        "endpoint",
        endpoints,
        (w, l),
        endpoint,
        c_endpoint,
        rust_endpoint
    );
    compare(
        "cost_short_key",
        &shapes,
        64,
        |&(w, _, _, _)| short_key(w),
        |&(w, _, _, _)| rust_short_key(w),
    );
    compare(
        "cost_c_short_key",
        &shapes,
        64,
        |&(w, _, _, _)| makoto_6kasumi_4cost_short_key(w as u64) == 1,
        |&(w, _, _, _)| rust_short_key(w),
    );
}
