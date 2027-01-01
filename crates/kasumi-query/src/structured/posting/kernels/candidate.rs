//! Compare candidate size and side decisions outside set traversal.
use super::{
    super::CandidatePolicy, compare, inline, inputs, makoto_6kasumi_7posting_over,
    makoto_6kasumi_7posting_replace, makoto_6kasumi_7posting_smaller,
};
use std::fmt::Debug;

// SAFETY: The generated export is total for all unsigned inputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_7posting_estimate(total: u64, posting: u64, universe: u64) -> u64;
}

const RUST: CandidatePolicy = CandidatePolicy {
    rust_estimate: true,
    rust_replace: true,
    rust_shorter: true,
    rust_limit: true,
};

#[test]
fn candidate_estimates_match_widened_sums_and_preserve_ties() {
    let max = u64::MAX;
    let sizes = (0..=33).chain([1 << 32, max / 2, 1 << 63, max - 2, max - 1, max]);
    let policies = [RUST, CandidatePolicy::default()];
    for a in sizes.clone() {
        for b in sizes.clone() {
            let (x, y) = (a as usize, b as usize);
            for policy in policies {
                assert_eq!(policy.replace(x, y), a < b);
                assert_eq!(policy.shorter(x, y), a <= b);
                assert_eq!(policy.limit(x, y), a > b);
            }
            let replace = u8::from(a < b);
            let shorter = u8::from(a <= b);
            let limit = u8::from(a > b);
            assert_eq!(inline::makoto_6kasumi_7posting_replace(a, b), replace);
            assert_eq!(makoto_6kasumi_7posting_replace(a, b), replace);
            assert_eq!(inline::makoto_6kasumi_7posting_smaller(a, b), shorter);
            assert_eq!(makoto_6kasumi_7posting_smaller(a, b), shorter);
            assert_eq!(inline::makoto_6kasumi_7posting_over(a, b), limit);
            assert_eq!(makoto_6kasumi_7posting_over(a, b), limit);

            // Widen before addition so an overflowing sum cannot wrap below the universe.
            let sum = u128::from(a) + u128::from(b);
            for n in sizes.clone() {
                let expected = sum.min(u128::from(n)) as u64;
                assert_eq!(inline::makoto_6kasumi_7posting_estimate(a, b, n), expected);
                assert_eq!(makoto_6kasumi_7posting_estimate(a, b, n), expected);
                for policy in policies {
                    assert_eq!(policy.estimate(x, y, n as usize), expected as usize);
                }
            }
        }
    }
}

fn measure<T: Copy, U: Debug + PartialEq>(
    op: &str,
    labels: [&'static str; 6],
    pool: [T; 8],
    check: impl Fn(CandidatePolicy, T) -> U,
    c: impl Fn(T) -> U,
) {
    for (label, cases) in inputs(labels, pool) {
        compare(
            &format!("candidate_{op}_{label}"),
            &cases,
            32,
            |&x| check(CandidatePolicy::default(), x),
            |&x| check(RUST, x),
        );
        compare(
            &format!("candidate_c_{op}_{label}"),
            &cases,
            32,
            |&x| c(x),
            |&x| check(RUST, x),
        );
    }
}

#[test]
#[ignore = "paired release-mode candidate size decisions"]
fn bench_makoto_candidate_decisions() {
    let max = usize::MAX;
    measure(
        "estimate",
        ["zero", "below", "equal", "above", "overflow", "wide"],
        [
            (0, 0, 0),
            (31, 32, 64),
            (32, 32, 64),
            (33, 32, 64),
            (max - 1, 2, max),
            (max - 2, 2, max),
            (max, max, 32),
            (0, 1 << 63, max),
        ],
        |p, (a, b, n)| p.estimate(a, b, n),
        |(a, b, n)| makoto_6kasumi_7posting_estimate(a as u64, b as u64, n as u64) as usize,
    );
    let labels = ["zero", "first", "below", "equal", "above", "wide"];
    let pairs = [
        (0, 0),
        (0, 1),
        (31, 32),
        (32, 32),
        (33, 32),
        (max, max),
        (max - 1, max),
        (max, 0),
    ];
    measure(
        "replace",
        labels,
        pairs,
        |p, (a, b)| p.replace(a, b),
        |(a, b)| makoto_6kasumi_7posting_replace(a as u64, b as u64) == 1,
    );
    measure(
        "shorter",
        labels,
        pairs,
        |p, (a, b)| p.shorter(a, b),
        |(a, b)| makoto_6kasumi_7posting_smaller(a as u64, b as u64) == 1,
    );
    measure(
        "limit",
        labels,
        pairs,
        |p, (a, b)| p.limit(a, b),
        |(a, b)| makoto_6kasumi_7posting_over(a as u64, b as u64) == 1,
    );
}
