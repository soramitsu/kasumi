//! Compare the batched count and complementary probes without dictionary traversal.
use super::{
    super::RowPolicy, compare, inline, inputs, makoto_6kasumi_7posting_over,
    makoto_6kasumi_7posting_rows, order_tag,
};
use std::{
    cmp::Ordering::{Equal, Greater, Less},
    fmt::Debug,
};

// SAFETY: The generated exports are total on their unsigned input domains.
unsafe extern "C" {
    safe fn makoto_6kasumi_7posting_batch(visited: u64) -> u8;
    safe fn makoto_6kasumi_7posting_route(upper: u8, lower: u8) -> u8;
    safe fn makoto_6kasumi_7posting_edge(visited: u64) -> u8;
    safe fn makoto_6kasumi_7posting_present(order: u8) -> u8;
    safe fn makoto_6kasumi_7posting_net(present: u64, nulls: u64, outside: u64) -> u64;
}

const RUST: RowPolicy = RowPolicy {
    rust_batch: true,
    rust_sum: true,
    rust_limit: true,
    rust_route: true,
    rust_edge: true,
    rust_present: true,
    rust_outside: true,
    rust_net: true,
};

#[test]
fn row_routes_and_presence_cover_every_byte_tag() {
    for tag in 0..=u8::MAX {
        let yes = u8::from(tag == 2);
        assert_eq!(inline::makoto_6kasumi_7posting_present(tag), yes);
        assert_eq!(makoto_6kasumi_7posting_present(tag), yes);
        for lower in 0..=u8::MAX {
            let expected = match (tag, lower) {
                (1, _) => 1,
                (_, 1) => 2,
                _ => 0,
            };
            assert_eq!(inline::makoto_6kasumi_7posting_route(tag, lower), expected);
            assert_eq!(makoto_6kasumi_7posting_route(tag, lower), expected);
            if tag <= 1 && lower <= 1 {
                for policy in [RUST, RowPolicy::default()] {
                    assert_eq!(policy.route(tag == 1, lower == 1), expected);
                }
            }
        }
    }
    for order in [Less, Equal, Greater] {
        for policy in [RUST, RowPolicy::default()] {
            assert_eq!(policy.present(order), order == Greater);
        }
    }
}

#[test]
fn row_counters_and_complement_match_widened_arithmetic() {
    let max = u64::MAX;
    let values = (0..=33).chain([1 << 32, max / 2, 1 << 63, max - 2, max - 1, max]);
    let policies = [RUST, RowPolicy::default()];
    for n in values.clone() {
        assert_eq!(inline::makoto_6kasumi_7posting_batch(n), u8::from(n < 32));
        assert_eq!(makoto_6kasumi_7posting_batch(n), u8::from(n < 32));
        assert_eq!(inline::makoto_6kasumi_7posting_edge(n), u8::from(n < 8));
        assert_eq!(makoto_6kasumi_7posting_edge(n), u8::from(n < 8));
        for policy in policies {
            assert_eq!(policy.batch(n as usize), n < 32);
            assert_eq!(policy.edge(n as usize), n < 8);
        }
        for m in values.clone() {
            let sum = u128::from(n) + u128::from(m);
            let clamped = sum.min(u128::from(max)) as u64;
            assert_eq!(inline::makoto_6kasumi_7posting_rows(n, m), clamped);
            assert_eq!(makoto_6kasumi_7posting_rows(n, m), clamped);
            assert_eq!(inline::makoto_6kasumi_7posting_over(n, m), u8::from(n > m));
            assert_eq!(makoto_6kasumi_7posting_over(n, m), u8::from(n > m));
            let (x, y) = (n as usize, m as usize);
            for policy in policies {
                assert_eq!(policy.limit(x, y), n > m);
                if sum <= u128::from(max) {
                    assert_eq!(policy.sum(x, y), sum as usize);
                    assert_eq!(policy.outside(x, y), sum as usize);
                }
            }
            // Only disjoint, present rows reach Rust's unchecked subtraction.
            // Check the total exports even when the exclusions overflow u64.
            for outside in values.clone() {
                let excluded = u128::from(m) + u128::from(outside);
                let expected = u128::from(n).saturating_sub(excluded) as u64;
                assert_eq!(inline::makoto_6kasumi_7posting_net(n, m, outside), expected);
                assert_eq!(makoto_6kasumi_7posting_net(n, m, outside), expected);
                if excluded <= u128::from(n) {
                    for policy in policies {
                        assert_eq!(policy.net(x, y, outside as usize), expected as usize);
                    }
                }
            }
        }
    }
}

fn measure<T: Copy, U: Debug + PartialEq, const N: usize>(
    op: &str,
    labels: [&'static str; N],
    pool: [T; 8],
    check: impl Fn(RowPolicy, T) -> U,
    c: impl Fn(T) -> U,
) {
    for (label, cases) in inputs(labels, pool) {
        compare(
            &format!("row_{op}_{label}"),
            &cases,
            32,
            |&x| check(RowPolicy::default(), x),
            |&x| check(RUST, x),
        );
        compare(
            &format!("row_c_{op}_{label}"),
            &cases,
            32,
            |&x| c(x),
            |&x| check(RUST, x),
        );
    }
}

#[test]
#[ignore = "paired release-mode row count and complementary tail decisions"]
fn bench_makoto_row_decisions() {
    let max = usize::MAX;
    let labels = ["zero", "first", "last", "full", "past", "wide"];
    measure(
        "batch",
        labels,
        [0, 1, 31, 32, 33, max, 16, 32],
        RowPolicy::batch,
        |n| makoto_6kasumi_7posting_batch(n as u64) == 1,
    );
    measure(
        "edge",
        labels,
        [0, 1, 7, 8, 9, max, 4, 8],
        RowPolicy::edge,
        |n| makoto_6kasumi_7posting_edge(n as u64) == 1,
    );
    let labels = ["first", "single", "dense", "mixed_width", "high", "wide"];
    let additions = [
        (0, 1),
        (8, 1),
        (16, 64),
        (37, 13),
        (1 << 63, 1),
        (max - 1, 1),
        (0, max),
        (max - 127, 127),
    ];
    let add = |(n, m): (usize, usize)| makoto_6kasumi_7posting_rows(n as u64, m as u64) as usize;
    measure("sum", labels, additions, |p, (n, m)| p.sum(n, m), add);
    measure(
        "outside",
        labels,
        additions,
        |p, (n, m)| p.outside(n, m),
        add,
    );
    measure(
        "limit",
        ["zero", "first", "below", "equal", "above", "wide"],
        [
            (0, 0),
            (0, 1),
            (79, 80),
            (80, 80),
            (81, 80),
            (max, max),
            (max, max - 1),
            (1, 0),
        ],
        |p, (n, cap)| p.limit(n, cap),
        |(n, cap)| makoto_6kasumi_7posting_over(n as u64, cap as u64) == 1,
    );
    measure(
        "route",
        ["bounded", "forward", "reverse", "both"],
        [
            (false, false),
            (true, false),
            (false, true),
            (true, true),
            (false, true),
            (true, false),
            (true, true),
            (false, false),
        ],
        |p, (upper, lower)| p.route(upper, lower),
        |(upper, lower)| makoto_6kasumi_7posting_route(u8::from(upper), u8::from(lower)),
    );
    measure(
        "present",
        ["missing", "null", "value"],
        [Less, Equal, Greater, Greater, Equal, Greater, Less, Greater],
        RowPolicy::present,
        |order| makoto_6kasumi_7posting_present(order_tag(order)) == 1,
    );
    measure(
        "net",
        ["zero", "all", "nulls", "tail", "high", "wide"],
        [
            (0, 0, 0),
            (240, 0, 0),
            (243, 3, 0),
            (243, 3, 19),
            (1 << 63, 1, 7),
            (max, 1, 1),
            (max, 0, max),
            (max, max - 1, 1),
        ],
        |p, (n, nulls, out)| p.net(n, nulls, out),
        |(n, nulls, out)| makoto_6kasumi_7posting_net(n as u64, nulls as u64, out as u64) as usize,
    );
}
