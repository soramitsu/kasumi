//! Measure individual Boolean planner operations outside set traversal.
use super::{
    super::BooleanPolicy, compare, inline, inputs, makoto_6kasumi_7posting_empty,
    makoto_6kasumi_7posting_half, makoto_6kasumi_7posting_minus, makoto_6kasumi_7posting_nonempty,
    makoto_6kasumi_7posting_over, makoto_6kasumi_7posting_replace,
};
use std::fmt::Debug;

#[test]
fn boolean_decisions_keep_ties_empty_sets_and_unsigned_extremes() {
    let max = u64::MAX;
    let sizes = (0..=65).chain([1 << 32, max / 2, 1 << 63, max - 2, max - 1, max]);
    let policies = [BooleanPolicy::rust(), BooleanPolicy::default()];
    for a in sizes.clone() {
        let x = a as usize;
        for policy in policies {
            assert_eq!(policy.walk(x), a != 0);
            assert_eq!(policy.stop(x), a == 0);
        }
        assert_eq!(
            inline::makoto_6kasumi_7posting_nonempty(a),
            u8::from(a != 0)
        );
        assert_eq!(makoto_6kasumi_7posting_nonempty(a), u8::from(a != 0));
        assert_eq!(inline::makoto_6kasumi_7posting_empty(a), u8::from(a == 0));
        assert_eq!(makoto_6kasumi_7posting_empty(a), u8::from(a == 0));
        for b in sizes.clone() {
            let y = b as usize;
            // Widen before doubling, and subtract in a signed type before clamping.
            let half = 2 * u128::from(a) <= u128::from(b);
            let minus = (i128::from(a) - i128::from(b)).max(0) as u64;
            for policy in policies {
                assert_eq!(policy.swap(x, y), a < b);
                assert_eq!(policy.limit(x, y), a > b);
                assert_eq!(policy.half(x, y), half);
                assert_eq!(policy.minus(x, y), minus as usize);
            }
            assert_eq!(
                inline::makoto_6kasumi_7posting_replace(a, b),
                u8::from(a < b)
            );
            assert_eq!(makoto_6kasumi_7posting_replace(a, b), u8::from(a < b));
            assert_eq!(inline::makoto_6kasumi_7posting_over(a, b), u8::from(a > b));
            assert_eq!(makoto_6kasumi_7posting_over(a, b), u8::from(a > b));
            assert_eq!(inline::makoto_6kasumi_7posting_half(a, b), u8::from(half));
            assert_eq!(makoto_6kasumi_7posting_half(a, b), u8::from(half));
            assert_eq!(inline::makoto_6kasumi_7posting_minus(a, b), minus);
            assert_eq!(makoto_6kasumi_7posting_minus(a, b), minus);
        }
    }
}

fn measure<T: Copy, U: Debug + PartialEq>(
    op: &str,
    labels: [&'static str; 6],
    pool: [T; 8],
    check: impl Fn(BooleanPolicy, T) -> U,
    c: impl Fn(T) -> U,
) {
    for (label, cases) in inputs(labels, pool) {
        let rust = |&x: &T| check(BooleanPolicy::rust(), x);
        compare(
            &format!("boolean_{op}_{label}"),
            &cases,
            32,
            |&x| check(BooleanPolicy::default(), x),
            rust,
        );
        compare(
            &format!("boolean_c_{op}_{label}"),
            &cases,
            32,
            |&x| c(x),
            rust,
        );
    }
}

#[test]
#[ignore = "paired release-mode Boolean candidate decisions"]
fn bench_makoto_boolean_decisions() {
    let max = usize::MAX;
    let labels = ["zero", "one", "two", "many", "high", "wide"];
    let sizes = [0, 1, 2, 32, 1 << 63, max, 0, 0];
    measure("nonempty", labels, sizes, BooleanPolicy::walk, |n| {
        makoto_6kasumi_7posting_nonempty(n as u64) == 1
    });
    measure("stop", labels, sizes, BooleanPolicy::stop, |n| {
        makoto_6kasumi_7posting_empty(n as u64) == 1
    });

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
        "swap",
        labels,
        pairs,
        |p, (a, b)| p.swap(a, b),
        |(a, b)| makoto_6kasumi_7posting_replace(a as u64, b as u64) == 1,
    );
    measure(
        "limit",
        labels,
        pairs,
        |p, (a, b)| p.limit(a, b),
        |(a, b)| makoto_6kasumi_7posting_over(a as u64, b as u64) == 1,
    );
    measure(
        "minus",
        labels,
        pairs,
        |p, (a, b)| p.minus(a, b),
        |(a, b)| makoto_6kasumi_7posting_minus(a as u64, b as u64) as usize,
    );
    measure(
        "half",
        labels,
        [
            (0, 0),
            (0, 1),
            (31, 64),
            (32, 64),
            (33, 64),
            (max / 2, max),
            (max / 2 + 1, max),
            (33, 65),
        ],
        |p, (a, b)| p.half(a, b),
        |(a, b)| makoto_6kasumi_7posting_half(a as u64, b as u64) == 1,
    );
}
