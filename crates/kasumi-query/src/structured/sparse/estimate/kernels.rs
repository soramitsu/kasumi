//! Each emitter and the original Rust control share the same input stream.
use super::super::kernels::inputs;
use super::Policy;
use crate::paired_bench::compare;
use std::fmt::Debug;

// SAFETY: The generated C exports are total for all unsigned inputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_6sparse_limit(budget: u64) -> u64;
    safe fn makoto_6kasumi_7posting_rows(total: u64, length: u64) -> u64;
    safe fn makoto_6kasumi_6sparse_stop(total: u64, visited: u64, limit: u64) -> u8;
    safe fn makoto_6kasumi_6sparse_broad(universe: u64, total: u64) -> u64;
}

const RUST: Policy = Policy {
    rust_limit: true,
    rust_add: true,
    rust_stop: true,
    rust_broad: true,
};

#[test]
fn estimate_boundaries_match_wide_arithmetic() {
    let words = || {
        (0..=16).chain(4080..=4112).chain([
            1usize << 32,
            usize::MAX / 2,
            1 << 63,
            usize::MAX - 1,
            usize::MAX,
        ])
    };
    for a in words() {
        let x = a as u64;
        let limit = a.min(4096);
        assert_eq!(makoto_6kasumi_6sparse_limit(x), limit as u64);
        for p in [RUST, Policy::default()] {
            assert_eq!(p.limit(a), limit);
        }
        for b in words() {
            let y = b as u64;
            let sum = usize::try_from(a as u128 + b as u128).unwrap_or(usize::MAX);
            let broad = if b > a { b } else { a };
            assert_eq!(makoto_6kasumi_7posting_rows(x, y), sum as u64);
            assert_eq!(makoto_6kasumi_6sparse_broad(x, y), broad as u64);
            for p in [RUST, Policy::default()] {
                assert_eq!(p.add(a, b), sum);
                assert_eq!(p.broad(a, b), broad);
            }
            // Include zero-length postings and an ordinal at MAX. A one-based
            // count must be widened before comparing with the inclusive budget.
            for cap in words() {
                let stop = (a as u128).max(b as u128 + 1) > cap as u128;
                assert_eq!(RUST.stop(a, b, cap), stop);
                assert_eq!(Policy::default().stop(a, b, cap), stop);
                assert_eq!(
                    makoto_6kasumi_6sparse_stop(x, y, cap as u64),
                    u8::from(stop)
                );
            }
        }
    }
}

fn measure<T: Copy, U: Debug + PartialEq>(
    op: &str,
    labels: [&str; 8],
    pool: [T; 8],
    decide: impl Fn(Policy, T) -> U,
    export: impl Fn(T) -> U,
) {
    for (index, label) in labels.into_iter().enumerate().chain([(8, "mixed")]) {
        let cases = inputs(pool, index);
        let rust = |&args: &T| decide(RUST, args);
        compare(
            &format!("estimate_{op}_{label}"),
            &cases,
            32,
            |&args| decide(Policy::default(), args),
            rust,
        );
        compare(
            &format!("estimate_c_{op}_{label}"),
            &cases,
            32,
            |&args| export(args),
            rust,
        );
    }
}

#[test]
#[ignore = "paired release-mode scalar range estimate comparisons"]
fn bench_makoto_estimate_decisions() {
    let max = usize::MAX;
    measure(
        "limit",
        [
            "zero", "one", "below", "equal", "above", "wide", "high", "last",
        ],
        [0, 1, 4095, 4096, 4097, 1 << 32, 1 << 63, max],
        Policy::limit,
        |x| makoto_6kasumi_6sparse_limit(x as u64) as usize,
    );
    measure(
        "add",
        [
            "zero", "first", "below", "equal", "above", "last", "overflow", "wide",
        ],
        [
            (0, 0),
            (0, 7),
            (4092, 3),
            (4092, 4),
            (4092, 5),
            (max - 1, 1),
            (max - 1, 2),
            (max, max),
        ],
        |p, (a, b)| p.add(a, b),
        |(a, b)| makoto_6kasumi_7posting_rows(a as u64, b as u64) as usize,
    );
    measure(
        "stop",
        [
            "zero", "below", "equal", "above", "ordinal", "both", "high", "last",
        ],
        [
            (0, 0, 0),
            (4095, 2, 4096),
            (4096, 4095, 4096),
            (4097, 2, 4096),
            (3, 4096, 4096),
            (4097, 4096, 4096),
            (max, max - 1, max),
            (0, max, max),
        ],
        |p, (total, visited, cap)| p.stop(total, visited, cap),
        |(total, visited, cap)| {
            makoto_6kasumi_6sparse_stop(total as u64, visited as u64, cap as u64) == 1
        },
    );
    measure(
        "broad",
        [
            "zero", "first", "below", "equal", "above", "high", "wide", "last",
        ],
        [
            (0, 0),
            (0, 1),
            (4095, 4096),
            (4096, 4096),
            (4097, 4096),
            (1 << 63, 1 << 62),
            (max - 1, max),
            (max, max),
        ],
        |p, (universe, total)| p.broad(universe, total),
        |(universe, total)| makoto_6kasumi_6sparse_broad(universe as u64, total as u64) as usize,
    );
}
