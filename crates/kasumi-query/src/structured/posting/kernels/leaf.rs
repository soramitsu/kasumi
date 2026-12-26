//! Compare the actual leaf inputs, including the projected predicate and UTF-8 IDs.
use super::{
    super::leaf::{Policy, kind},
    compare, inline, inputs, makoto_6kasumi_7posting_resume, makoto_6kasumi_7posting_visit,
};
use crate::FieldPredicate;
use kasumi_types::ScalarType;
use std::ops::Bound::Unbounded;

// SAFETY: The generated posting entry points accept every input byte.
unsafe extern "C" {
    safe fn makoto_6kasumi_7posting_by_value(kind: u8) -> u8;
    safe fn makoto_6kasumi_7posting_incomplete(available: u8, visited: u8) -> u8;
}

const RUST: Policy = Policy { rust: u8::MAX };

fn predicates(value: &serde_json::Value) -> [FieldPredicate<'_>; 4] {
    let kind = ScalarType::String;
    [
        FieldPredicate::Exists(true),
        FieldPredicate::Equals { value, kind },
        FieldPredicate::Range {
            lower: Unbounded,
            upper: Unbounded,
            kind,
        },
        FieldPredicate::In {
            values: std::slice::from_ref(value),
            kind,
        },
    ]
}

fn c_before(a: &str, b: &str) -> u8 {
    makoto_6kasumi_7posting_resume(crate::rank::c_id(a, b))
}

#[test]
fn leaf_routes_and_completion_preserve_the_entire_byte_domain() {
    for (i, p) in predicates(&serde_json::json!("x")).into_iter().enumerate() {
        assert_eq!(kind(p), i as u8);
        assert_eq!(Policy::default().by_value(p), RUST.by_value(p));
    }
    for x in 0..=u8::MAX {
        let by_value = u8::from(x > 1);
        assert_eq!(makoto_6kasumi_7posting_by_value(x), by_value);
        assert_eq!(inline::makoto_6kasumi_7posting_by_value(x), by_value);
        assert_eq!(inline::predicate_makoto_6kasumi_7posting_by_value(x), x > 1);
        for y in 0..=u8::MAX {
            let partial = x == 0 && y != 0;
            assert_eq!(makoto_6kasumi_7posting_incomplete(x, y), u8::from(partial));
            assert_eq!(
                inline::makoto_6kasumi_7posting_incomplete(x, y),
                u8::from(partial)
            );
            for policy in [Policy::default(), RUST] {
                assert_eq!(policy.incomplete(x != 0, y != 0), partial);
            }
        }
    }
}

#[test]
fn leaf_order_is_strict_and_capacity_includes_the_last_slot() {
    let prefix = "x".repeat(1024);
    let longer = format!("{prefix}z");
    let ids = [
        "", "\0", "a", "a\0", "a1", "a10", "a2", "e\u{301}", "é", "東京", &prefix, &longer,
    ];
    for a in ids {
        for b in ids {
            let earlier = a.as_bytes() < b.as_bytes();
            assert_eq!(Policy::default().before(a, b), earlier);
            assert_eq!(RUST.before(a, b), earlier);
            assert_eq!(c_before(a, b), u8::from(earlier));
        }
    }
    let sizes = (0..=65).chain([1 << 32, 1 << 63, usize::MAX - 1, usize::MAX]);
    for size in sizes.clone() {
        for cap in sizes.clone() {
            let required = size as u128 + 1;
            let fits = required <= cap as u128;
            assert_eq!(Policy::default().fits(size, cap), fits);
            assert_eq!(RUST.fits(size, cap), fits);
            assert_eq!(
                makoto_6kasumi_7posting_visit(size as u64, cap as u64),
                u8::from(fits)
            );
        }
    }
}

fn measure<T: Copy, const N: usize>(
    name: &str,
    labels: [&'static str; N],
    pool: [T; 8],
    call: impl Fn(Policy, T) -> bool,
    export: impl Fn(T) -> u8,
) {
    for (label, cases) in inputs(labels, pool) {
        let rust = |&x: &T| call(RUST, x);
        compare(
            &format!("leaf_{name}_{label}"),
            &cases,
            32,
            |&x| call(Policy::default(), x),
            rust,
        );
        compare(
            &format!("leaf_c_{name}_{label}"),
            &cases,
            32,
            |&x| export(x) == 1,
            rust,
        );
    }
}

#[test]
#[ignore = "paired release-mode stored leaf decisions"]
fn bench_makoto_leaf_decisions() {
    let max = usize::MAX;
    measure(
        "limit",
        [
            "zero", "first", "last", "full", "above", "wide", "end", "max",
        ],
        [
            (0, 0),
            (0, 1),
            (7, 8),
            (8, 8),
            (9, 8),
            (1 << 63, max),
            (max - 1, max),
            (max, max),
        ],
        |p, (n, cap)| p.fits(n, cap),
        |(n, cap)| makoto_6kasumi_7posting_visit(n as u64, cap as u64),
    );
    let value = serde_json::json!("x");
    let [exists, equal, range, list] = predicates(&value);
    measure(
        "mode",
        ["exists", "equal", "range", "list"],
        [
            exists,
            equal,
            range,
            list,
            list,
            equal,
            range,
            FieldPredicate::Exists(false),
        ],
        Policy::by_value,
        |p| makoto_6kasumi_7posting_by_value(kind(p)),
    );
    let prefix = "z".repeat(1024);
    let left = format!("{prefix}a");
    let right = format!("{prefix}b");
    measure(
        "order",
        [
            "ascending",
            "equal",
            "reverse",
            "prefix",
            "shorter",
            "utf8",
            "late",
            "long_equal",
        ],
        [
            ("doc-1", "doc-2"),
            ("id", "id"),
            ("b", "a"),
            ("a", "ab"),
            ("abc", "ab"),
            ("z", "猫"),
            (&left, &right),
            (&left, &left),
        ],
        |p, (a, b)| p.before(a, b),
        |(a, b)| c_before(a, b),
    );
    let [a, b, c, d] = [(false, false), (false, true), (true, false), (true, true)];
    measure(
        "partial",
        ["fallback", "rejected", "empty", "complete"],
        [a, b, c, d, d, a, c, b],
        |p, (ok, seen)| p.incomplete(ok, seen),
        |(ok, seen)| makoto_6kasumi_7posting_incomplete(ok.into(), seen.into()),
    );
}
