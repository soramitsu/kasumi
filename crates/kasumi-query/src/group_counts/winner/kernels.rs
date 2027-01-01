//! Compare a single visited posting, independently of iteration and cancellation.
use super::{Counter, inline, rust_step};
use crate::paired_bench::compare;

// regenerate.py checks the generated ABI. The output reference is writable
// and unique for this call, and the export accepts all input words.
unsafe extern "C" {
    safe fn makoto_6kasumi_6winner_step(
        winners: u64,
        length: u64,
        best: u64,
        limit: u64,
        next: &mut u64,
    ) -> u8;
}

fn total_step(winners: usize, length: usize, best: usize, limit: usize) -> (usize, bool) {
    let mut next = 0;
    let stop = inline::makoto_6kasumi_6winner_step(
        winners as u64,
        length as u64,
        best as u64,
        limit as u64,
        &mut next,
    );
    (next as usize, stop == 1)
}

fn c_step(winners: usize, length: usize, best: usize, limit: usize) -> (usize, bool) {
    let mut next = u64::MAX;
    let stop = makoto_6kasumi_6winner_step(
        winners as u64,
        length as u64,
        best as u64,
        limit as u64,
        &mut next,
    );
    (next as usize, stop == 1)
}

#[test]
fn every_live_winner_count_and_limit_agree() {
    for limit in 1..=64 {
        for winners in 0..limit {
            for best in [1, 2, 31, 4096, usize::MAX] {
                for length in [best - 1, best, best.saturating_add(1)] {
                    let next = winners + usize::from(length == best);
                    let expected = (next, next == limit);
                    assert_eq!(rust_step(winners, length, best, limit), expected);
                    assert_eq!(total_step(winners, length, best, limit), expected);
                    let active = Counter::new(winners as u64, limit as u64).unwrap();
                    let (n, state) = active.step(length as u64, best as u64);
                    assert_eq!((n as usize, state.is_none()), expected);
                    assert_eq!(
                        state.map(Counter::bounds),
                        (!expected.1).then_some((n, limit as u64))
                    );
                    assert_eq!(c_step(winners, length, best, limit), expected);
                }
            }
        }
    }
}

#[test]
fn total_winner_entry_handles_completed_pages_and_word_extremes() {
    for limit in [0, 1, 64, 65, usize::MAX - 1, usize::MAX] {
        for winners in [
            0,
            limit.saturating_sub(1),
            limit,
            limit.saturating_add(1),
            usize::MAX,
        ] {
            for length in [0, 1, usize::MAX] {
                let hit = length == usize::MAX && winners < limit;
                let next = winners + usize::from(hit);
                let expected = (next, hit && next == limit);
                let state = Counter::new(winners as u64, limit as u64);
                assert_eq!(state.is_some(), winners < limit);
                if let Some(state) = state {
                    let (n, next) = state.step(length as u64, u64::MAX);
                    assert_eq!((n as usize, next.is_none()), expected);
                }
                assert_eq!(total_step(winners, length, usize::MAX, limit), expected);
                assert_eq!(c_step(winners, length, usize::MAX, limit), expected);
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode ranked posting winner decisions"]
fn bench_makoto_winner_kernels() {
    for name in ["miss", "hit", "stop", "mixed"] {
        let cases: Vec<_> = (0..4096usize)
            .map(|i| {
                let limit = 2 + i % 63;
                let best = 1 + (i / 63) % 64;
                let before = (i / 63) % (limit - 1);
                let shape = if name == "mixed" {
                    ["miss", "miss", "hit", "stop"][i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 62]
                } else {
                    name
                };
                match shape {
                    "miss" => ((i / 63) % limit, best + 1, best, limit),
                    "hit" => (before, best, best, limit),
                    "stop" => (limit - 1, best, best, limit),
                    _ => unreachable!(),
                }
            })
            .collect();
        let reference = |&(w, n, b, k): &_| rust_step(w, n, b, k);
        compare(
            &format!("winner_{name}"),
            &cases,
            32,
            |&(w, n, b, k)| total_step(w, n, b, k),
            reference,
        );
        compare(
            &format!("winner_c_{name}"),
            &cases,
            32,
            |&(w, n, b, k)| c_step(w, n, b, k),
            reference,
        );
        // Both implementations start with the same live count and limit.
        // The whole-prefix benchmark includes initial state construction.
        let active: Vec<_> = cases
            .iter()
            .map(|&(w, n, b, k)| (Counter::new(w as u64, k as u64).unwrap(), n, b))
            .collect();
        compare(
            &format!("winner_active_{name}"),
            &active,
            32,
            |&(state, n, b)| {
                let (next, state) = state.step(n as u64, b as u64);
                (next as usize, state.is_none())
            },
            |&(state, n, b)| {
                let (w, k) = state.bounds();
                rust_step(w as usize, n, b, k as usize)
            },
        );
    }
}
