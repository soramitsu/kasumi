//! Exercise both exports with wider arithmetic as the independent oracle.
use super::{NarrowPolicy, Policy, inline, take_narrow};
use crate::paired_bench::compare;

// SAFETY: These generated functions are total on unsigned 64-bit inputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_6sparse_cutoff(universe: u64) -> u64;
    safe fn makoto_6kasumi_6sparse_single(rows: u64, cutoff: u64) -> u8;
    safe fn makoto_6kasumi_6sparse_below(rows: u64, cutoff: u64) -> u8;
    safe fn makoto_6kasumi_6sparse_multiple(values: u64, rows: u64) -> u8;
    safe fn makoto_6kasumi_6sparse_narrow(remaining: u64, collection: u64) -> u8;
}

const RUST: Policy = Policy {
    rust_cutoff: true,
    rust_single: true,
    rust_below: true,
    rust_multiple: true,
};

const RUST_NARROW: NarrowPolicy = NarrowPolicy {
    rust_cutoff: true,
    rust_estimate: true,
};

#[test]
fn narrow_range_preserves_lazy_lookup_and_missing_estimates() {
    use crate::paired_bench::{CountNarrowCutoff, CountNarrowEstimate, Counts};
    for control in [CountNarrowCutoff, CountNarrowEstimate, Counts] {
        for rust in [false, true] {
            control.with_rust(rust, || {
                let p = NarrowPolicy::current();
                let _ = take_narrow();
                for (remaining, collection) in [(0, 0), (8, 64), (9, 64), (1 << 61, usize::MAX)] {
                    assert!(
                        !p.direct(remaining, collection, || panic!("unexpected lookup"))
                            .unwrap()
                    );
                    assert_eq!(take_narrow(), 1);
                }
                assert!(!p.direct(8, 65, || Ok(None)).unwrap());
                assert_eq!(take_narrow(), 1);
                let err = p
                    .direct(8, 65, || Err(crate::scalar::exhausted("range lookup")))
                    .unwrap_err();
                assert_eq!(err.message, "range lookup");
                assert_eq!(take_narrow(), 1);
                for size in [0, 7, 8, 9, usize::MAX] {
                    assert_eq!(p.direct(8, 65, || Ok(Some(size))).unwrap(), size > 8);
                    assert_eq!(take_narrow(), 3);
                }
            });
        }
    }
}

#[test]
fn sparse_decisions_match_wide_products_and_both_exports() {
    let makoto = Policy::default();
    for n in (0..=4097).chain(usize::MAX - 64..=usize::MAX) {
        let limit = makoto.cutoff(n);
        assert_eq!(limit, RUST.cutoff(n));
        assert_eq!(limit as u64, makoto_6kasumi_6sparse_cutoff(n as u64));
        for rows in [
            0,
            1,
            2,
            limit.saturating_sub(1),
            limit,
            limit + 1,
            usize::MAX,
        ] {
            let below = 8 * (rows as u128) < n as u128;
            assert_eq!(NarrowPolicy::default().cutoff(rows, n), below);
            assert_eq!(RUST_NARROW.cutoff(rows, n), below);
            assert_eq!(
                inline::makoto_6kasumi_6sparse_narrow(rows as u64, n as u64),
                u8::from(below)
            );
            assert_eq!(
                makoto_6kasumi_6sparse_narrow(rows as u64, n as u64),
                u8::from(below)
            );
            assert_eq!(makoto.below(rows, limit), below);
            assert_eq!(makoto.single(rows, limit), rows >= 2 && below);
        }
    }
    let words = || {
        (0..=129).chain([
            1usize << 32,
            usize::MAX / 2,
            1 << 63,
            usize::MAX - 1,
            usize::MAX,
        ])
    };
    for a in words() {
        for b in words() {
            let (x, y) = (a as u64, b as u64);
            let single = u8::from(RUST.single(a, b));
            let below = u8::from(RUST.below(a, b));
            assert_eq!(NarrowPolicy::default().estimate(a, b), b > a);
            assert_eq!(RUST_NARROW.estimate(a, b), b > a);
            let multiple = u8::from(a != 0 && 2 * a as u128 <= b as u128);
            assert_eq!(makoto.single(a, b), single == 1);
            assert_eq!(makoto.below(a, b), below == 1);
            assert_eq!(makoto.multiple(a, b), multiple == 1);
            assert_eq!(RUST.multiple(a, b), multiple == 1);
            assert_eq!(inline::makoto_6kasumi_6sparse_single(x, y), single);
            assert_eq!(inline::makoto_6kasumi_6sparse_below(x, y), below);
            assert_eq!(inline::makoto_6kasumi_6sparse_multiple(x, y), multiple);
            assert_eq!(makoto_6kasumi_6sparse_single(x, y), single);
            assert_eq!(makoto_6kasumi_6sparse_below(x, y), below);
            assert_eq!(makoto_6kasumi_6sparse_multiple(x, y), multiple);
        }
    }
}

pub(super) fn inputs<T: Copy>(pool: [T; 8], index: usize) -> Vec<T> {
    (0usize..4096)
        .map(|i| {
            pool.get(index)
                .copied()
                .unwrap_or_else(|| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
        })
        .collect()
}

fn decisions(
    op: &str,
    labels: [&str; 5],
    pool: [(usize, usize); 8],
    check: impl Fn(Policy, usize, usize) -> bool,
    c: impl Fn(u64, u64) -> u8,
) {
    for (index, label) in labels.into_iter().enumerate().chain([(8, "mixed")]) {
        let cases = inputs(pool, index);
        compare(
            &format!("sparse_{op}_{label}"),
            &cases,
            32,
            |&(a, b)| check(Policy::default(), a, b),
            |&(a, b)| check(RUST, a, b),
        );
        compare(
            &format!("sparse_c_{op}_{label}"),
            &cases,
            32,
            |&(a, b)| c(a as u64, b as u64),
            |&(a, b)| u8::from(check(RUST, a, b)),
        );
    }
}

#[test]
#[ignore = "paired release-mode narrow subset comparisons"]
fn bench_makoto_narrow_decisions() {
    fn measure(
        op: &str,
        labels: [&str; 8],
        pool: [(usize, usize); 8],
        check: impl Fn(NarrowPolicy, usize, usize) -> bool,
        export: extern "C" fn(u64, u64) -> u8,
    ) {
        for (index, label) in labels.into_iter().chain(["mixed"]).enumerate() {
            let cases = inputs(pool, index);
            let rust = |&(a, b): &(usize, usize)| check(RUST_NARROW, a, b);
            compare(
                &format!("narrow_{op}_{label}"),
                &cases,
                32,
                |&(a, b)| check(NarrowPolicy::default(), a, b),
                rust,
            );
            compare(
                &format!("narrow_c_{op}_{label}"),
                &cases,
                32,
                |&(a, b)| export(a as u64, b as u64) == 1,
                rust,
            );
        }
    }
    let max = usize::MAX;
    measure(
        "cutoff",
        [
            "zero", "empty", "below", "equal", "above", "round", "wide", "overflow",
        ],
        [
            (0, 0),
            (0, 1),
            (7, 64),
            (8, 64),
            (9, 64),
            (8, 65),
            (max / 8, max),
            (max / 8 + 1, max),
        ],
        NarrowPolicy::cutoff,
        makoto_6kasumi_6sparse_narrow,
    );
    measure(
        "estimate",
        [
            "zero", "first", "below", "equal", "above", "high", "wide", "last",
        ],
        [
            (0, 0),
            (0, 1),
            (7, 6),
            (7, 7),
            (7, 8),
            (1 << 63, 1 << 62),
            (max - 1, max),
            (max, max),
        ],
        NarrowPolicy::estimate,
        makoto_6kasumi_6sparse_below,
    );
}

#[test]
#[ignore = "paired release-mode sparse range decisions"]
fn bench_makoto_sparse_decisions() {
    let max = usize::MAX;
    for (label, index) in [
        ("zero", 0),
        ("below", 1),
        ("exact", 2),
        ("above", 3),
        ("wide", 4),
        ("mixed", 8),
    ] {
        let cases = inputs([0, 63, 64, 65, max, max - 7, 1, 9], index);
        compare(
            &format!("sparse_cutoff_{label}"),
            &cases,
            32,
            |&n| Policy::default().cutoff(n),
            |&n| RUST.cutoff(n),
        );
        compare(
            &format!("sparse_c_cutoff_{label}"),
            &cases,
            32,
            |&n| makoto_6kasumi_6sparse_cutoff(n as u64),
            |&n| RUST.cutoff(n) as u64,
        );
    }
    decisions(
        "single",
        ["one", "two", "below", "equal", "wide"],
        [
            (1, 8),
            (2, 8),
            (7, 8),
            (8, 8),
            (max - 1, max),
            (9, 8),
            (0, 0),
            (8, 9),
        ],
        Policy::single,
        |a, b| makoto_6kasumi_6sparse_single(a, b),
    );
    decisions(
        "below",
        ["zero", "less", "equal", "above", "wide"],
        [
            (0, 0),
            (7, 8),
            (8, 8),
            (9, 8),
            (max, max),
            (1, 2),
            (8, 9),
            (max - 1, max),
        ],
        Policy::below,
        |a, b| makoto_6kasumi_6sparse_below(a, b),
    );
    decisions(
        "multiple",
        ["empty", "thin", "even", "odd", "wide"],
        [
            (0, 4),
            (3, 5),
            (3, 6),
            (3, 7),
            (1 << 63, max),
            (max / 2, max),
            (2, 3),
            (129, 258),
        ],
        Policy::multiple,
        |a, b| makoto_6kasumi_6sparse_multiple(a, b),
    );
}
