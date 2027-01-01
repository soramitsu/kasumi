//! Test both generated forms at the decision boundaries and time scalar calls.
use super::{makoto, rust};
use crate::paired_bench::compare;

// SAFETY: The scalar inputs have no preconditions. The exclusive output
// reference supplies one aligned, writable word for the duration of step.
unsafe extern "C" {
    safe fn makoto_6kasumi_6cutoff_eligible(distinct: u64, matched: u64, universe: u64) -> u8;
    safe fn makoto_6kasumi_6cutoff_budget(
        documents: u64,
        upper: u64,
        distinct: u64,
        values: u64,
    ) -> u64;
    safe fn makoto_6kasumi_6cutoff_step(cost: u64, next: u64, cutoff: u64, total: &mut u64) -> u8;
}

fn c_eligible(distinct: usize, matched: usize, universe: usize) -> bool {
    makoto_6kasumi_6cutoff_eligible(distinct as u64, matched as u64, universe as u64) == 1
}

fn c_budget(documents: usize, upper: usize, distinct: usize, values: usize) -> usize {
    makoto_6kasumi_6cutoff_budget(
        documents as u64,
        upper as u64,
        distinct as u64,
        values as u64,
    ) as usize
}

fn c_step(cost: usize, next: usize, cutoff: usize) -> (usize, bool) {
    let mut total = 0;
    let stop = makoto_6kasumi_6cutoff_step(cost as u64, next as u64, cutoff as u64, &mut total);
    (total as usize, stop == 1)
}

fn neighbors(value: usize) -> [usize; 3] {
    [value.saturating_sub(1), value, value.saturating_add(1)]
}

#[test]
fn cutoff_eligibility_and_budget_boundaries() {
    for universe in (0..=128).chain(neighbors(usize::MAX)) {
        for matched in neighbors(universe / 2).into_iter().chain([usize::MAX]) {
            for distinct in 0..=8 {
                let expect = distinct >= 2 && 2 * matched as u128 <= universe as u128;
                assert_eq!(rust::eligible(distinct, matched, universe), expect);
                assert_eq!(makoto::eligible(distinct, matched, universe), expect);
                assert_eq!(c_eligible(distinct, matched, universe), expect);
            }
        }
    }
    for distinct in 1usize..=8 {
        for values in 1..=8 {
            let setup = (distinct - 1) * values;
            for documents in (0..=64).chain(neighbors(usize::MAX)) {
                for upper in neighbors(setup + 1)
                    .into_iter()
                    .chain(neighbors(documents))
                    .chain([0, usize::MAX])
                {
                    // Subtract each charge first, then pick the cheaper plan.
                    let expect = documents
                        .saturating_sub(setup)
                        .min(upper.saturating_sub(setup + 1));
                    assert_eq!(rust::budget(documents, upper, distinct, values), expect);
                    assert_eq!(makoto::budget(documents, upper, distinct, values), expect);
                    assert_eq!(c_budget(documents, upper, distinct, values), expect);
                }
            }
        }
    }
    // The public Makoto entry also handles inputs outside the host domain.
    for bad in [0, 9, usize::MAX] {
        for (d, v) in [(bad, 1), (1, bad)] {
            assert_eq!(makoto::budget(100, 100, d, v), 0);
            assert_eq!(c_budget(100, 100, d, v), 0);
        }
    }
}

#[test]
fn cutoff_walk_stops_only_above_the_saturated_limit() {
    for cost in (0..=128).chain(neighbors(usize::MAX)) {
        for next in neighbors(usize::MAX - cost).into_iter().chain([0, 1, 64]) {
            let total = (cost as u128 + next as u128).min(usize::MAX as u128) as usize;
            for cutoff in neighbors(total).into_iter().chain([0, usize::MAX]) {
                let expect = (total, total > cutoff);
                assert_eq!(rust::step(cost, next, cutoff), expect);
                assert_eq!(makoto::step(cost, next, cutoff), expect);
                assert_eq!(c_step(cost, next, cutoff), expect);
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode grouped-count cutoffs and C controls"]
fn bench_makoto_cutoff_kernels() {
    let mut candidates = Vec::new();
    let mut budgets = Vec::new();
    let mut steps = Vec::new();
    for i in 0..4096usize {
        let universe = 64 + i * 73;
        candidates.push((i % 9, neighbors(universe / 2)[(i / 9) % 3], universe));
        let distinct = 1 + i % 8;
        let values = 1 + (i / 8) % 8;
        let setup = (distinct - 1) * values;
        let documents = match (i / 64) % 4 {
            0 => setup,
            1 => setup + 1,
            2 => universe,
            _ => usize::MAX,
        };
        budgets.push((
            documents,
            neighbors(documents)[(i / 256) % 3],
            distinct,
            values,
        ));
        let cost = i * 97;
        let next = match i % 4 {
            0 => usize::MAX - cost,
            1 => usize::MAX,
            _ => i * 31,
        };
        steps.push((
            cost,
            next,
            neighbors(cost.saturating_add(next))[(i / 4) % 3],
        ));
    }

    macro_rules! measure {
        ($name:ident, $c:ident, $inputs:expr, ($($arg:ident),+)) => {{
            let rust = |&($($arg),+): &_| rust::$name($($arg),+);
            compare(
                concat!("cutoff_", stringify!($name)),
                $inputs,
                32,
                |&($($arg),+)| makoto::$name($($arg),+),
                rust,
            );
            compare(
                concat!("cutoff_c_", stringify!($name)),
                $inputs,
                32,
                |&($($arg),+)| $c($($arg),+),
                rust,
            );
        }};
    }
    measure!(eligible, c_eligible, &candidates, (d, n, u));
    measure!(budget, c_budget, &budgets, (documents, upper, d, v));
    measure!(step, c_step, &steps, (cost, next, cutoff));
}
