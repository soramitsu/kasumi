//! Isolate posting selection and page decisions from index traversal.
use super::{Policy, ScalarType, inline, kind_tag, order_tag};
use crate::paired_bench::compare;
use crate::structured::POSTINGS_PER_PAGE;
use std::cmp::Ordering::{Equal, Greater, Less};

mod boolean;
mod candidate;
mod fresh;
mod leaf;
mod primary;
mod row;
mod stored;

// SAFETY: These generated functions are total on their unsigned inputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_7posting_bounded(matches: u64, universe: u64) -> u8;
    safe fn makoto_6kasumi_7posting_repeated(entries: u64, universe: u64) -> u8;
    safe fn makoto_6kasumi_7posting_scalar(kind: u8) -> u8;
    safe fn makoto_6kasumi_7posting_covers(rows: u64, matches: u64) -> u8;
    safe fn makoto_6kasumi_7posting_too_many(count: u64, matches: u64) -> u8;
    safe fn makoto_6kasumi_7posting_full(slot: u64, capacity: u64) -> u8;
    safe fn makoto_6kasumi_7posting_resume(order: u8) -> u8;
    safe fn makoto_6kasumi_7posting_nonempty(matches: u64) -> u8;
    safe fn makoto_6kasumi_7posting_smaller(other: u64, matches: u64) -> u8;
    safe fn makoto_6kasumi_7posting_visit(visited: u64, cap: u64) -> u8;
    safe fn makoto_6kasumi_7posting_rows(total: u64, length: u64) -> u64;
    safe fn makoto_6kasumi_7posting_values(total: u64) -> u64;
    safe fn makoto_6kasumi_7posting_over(total: u64, cap: u64) -> u8;
    safe fn makoto_6kasumi_7posting_replace(total: u64, length: u64) -> u8;
    safe fn makoto_6kasumi_7posting_minus(universe: u64, excluded: u64) -> u64;
    safe fn makoto_6kasumi_7posting_half(excluded: u64, total: u64) -> u8;
    safe fn makoto_6kasumi_7posting_empty(next: u64) -> u8;
}

const RUST: Policy = Policy {
    rust_bounds: true,
    rust_repeated: true,
    rust_scalar: true,
    rust_equal: true,
    rust_cutoff: true,
    rust_coverage: true,
    rust_full: true,
    rust_resume: true,
    rust_nonempty: true,
    rust_size: true,
    rust_visit: true,
    rust_rows: true,
    rust_values: true,
    rust_limit: true,
};
const KINDS: [ScalarType; 6] = [
    ScalarType::String,
    ScalarType::Number,
    ScalarType::Boolean,
    ScalarType::Decimal,
    ScalarType::StringArray,
    ScalarType::NumberArray,
];

#[test]
fn posting_guards_preserve_full_width_bounds_and_all_field_kinds() {
    let makoto = Policy::default();
    for universe in (0..=1025).chain(usize::MAX - 64..=usize::MAX) {
        let half = universe / 2;
        for n in [
            0,
            1,
            2,
            half.saturating_sub(1),
            half,
            half + 1,
            universe.saturating_sub(1),
            universe,
            universe.saturating_add(1),
            usize::MAX,
        ] {
            let bounded = n >= 2 && 2 * n as u128 <= universe as u128;
            let repeated = n != universe;
            for policy in [RUST, makoto] {
                assert_eq!(policy.bounded(n, universe), bounded);
                assert_eq!(policy.repeated(n, universe), repeated);
            }
            let (x, y) = (n as u64, universe as u64);
            assert_eq!(inline::makoto_6kasumi_7posting_bounded(x, y), bounded as u8);
            assert_eq!(makoto_6kasumi_7posting_bounded(x, y), bounded as u8);
            assert_eq!(
                inline::makoto_6kasumi_7posting_repeated(x, y),
                repeated as u8
            );
            assert_eq!(makoto_6kasumi_7posting_repeated(x, y), repeated as u8);
        }
    }
    for (i, kind) in KINDS.into_iter().enumerate() {
        assert_eq!(kind_tag(kind), i as u8);
        assert_eq!(makoto.scalar(kind), RUST.scalar(kind));
    }
    for tag in 0..=u8::MAX {
        let expected = u8::from(tag <= 3);
        assert_eq!(inline::makoto_6kasumi_7posting_scalar(tag), expected);
        assert_eq!(
            inline::predicate_makoto_6kasumi_7posting_scalar(tag),
            expected == 1
        );
        assert_eq!(makoto_6kasumi_7posting_scalar(tag), expected);
    }
}

#[test]
fn coverage_keeps_equality_and_half_boundaries_at_full_width() {
    for matches in (0..=1025).chain(usize::MAX - 64..=usize::MAX) {
        let half = matches / 2;
        for n in [
            0,
            1,
            128,
            129,
            half.saturating_sub(1),
            half,
            half + 1,
            matches.saturating_sub(1),
            matches,
            matches.saturating_add(1),
            usize::MAX,
        ] {
            let exceeds = 2 * n as u128 > matches as u128;
            let complete = n == matches;
            for policy in [RUST, Policy::default()] {
                assert_eq!(policy.equal(n, matches), complete);
                assert_eq!(policy.covered(n, matches), complete);
                assert_eq!(policy.too_many(n, matches), exceeds);
            }
            let (x, y) = (n as u64, matches as u64);
            assert_eq!(
                inline::makoto_6kasumi_7posting_covers(x, y),
                u8::from(complete)
            );
            assert_eq!(makoto_6kasumi_7posting_covers(x, y), u8::from(complete));
            assert_eq!(
                inline::makoto_6kasumi_7posting_too_many(x, y),
                u8::from(exceeds)
            );
            assert_eq!(makoto_6kasumi_7posting_too_many(x, y), u8::from(exceeds));
        }
    }
}

#[test]
fn refill_checks_only_the_last_slot_and_resumes_only_before_the_end() {
    for capacity in (0..=512).chain(usize::MAX - 8..=usize::MAX) {
        for slot in (0..=256).chain([
            capacity.saturating_sub(2),
            capacity.saturating_sub(1),
            capacity,
            usize::MAX,
        ]) {
            let full = slot as u128 + 1 == capacity as u128;
            // Only valid slots reach the Rust iterator. The Makoto
            // exports additionally promise a result for every input.
            if slot < capacity {
                assert_eq!(RUST.full(slot, capacity), full);
            }
            assert_eq!(Policy::default().full(slot, capacity), full);
            let (i, n) = (slot as u64, capacity as u64);
            let checked = inline::slot_makoto_6kasumi_7posting_full::Slot::new(i);
            assert_eq!(checked.is_some(), i != u64::MAX);
            assert_eq!(checked.is_some_and(|s| s.precedes(n)), full);
            assert_eq!(inline::makoto_6kasumi_7posting_full(i, n), u8::from(full));
            assert_eq!(makoto_6kasumi_7posting_full(i, n), u8::from(full));
        }
    }
    for (tag, order) in [Less, Equal, Greater].into_iter().enumerate() {
        assert_eq!(order_tag(order), tag as u8);
        for policy in [RUST, Policy::default()] {
            assert_eq!(policy.resume(order), order == Less);
        }
    }
    for tag in u8::MIN..=u8::MAX {
        let expected = u8::from(tag == 0);
        assert_eq!(inline::makoto_6kasumi_7posting_resume(tag), expected);
        assert_eq!(makoto_6kasumi_7posting_resume(tag), expected);
    }
}

#[test]
fn probe_checks_nonempty_ranges_and_defers_ties_at_full_width() {
    for matches in (0..=512).chain(usize::MAX - 8..=usize::MAX) {
        let n = matches as u64;
        for policy in [RUST, Policy::default()] {
            assert_eq!(policy.nonempty(matches), matches > 0);
        }
        let yes = u8::from(n > 0);
        assert_eq!(inline::makoto_6kasumi_7posting_nonempty(n), yes);
        assert_eq!(makoto_6kasumi_7posting_nonempty(n), yes);
        for other in (0..=256).chain([
            matches.saturating_sub(1),
            matches,
            matches.saturating_add(1),
            usize::MAX,
        ]) {
            let defer = other <= matches;
            for policy in [RUST, Policy::default()] {
                assert_eq!(policy.smaller(other, matches), defer);
            }
            let m = other as u64;
            assert_eq!(
                inline::makoto_6kasumi_7posting_smaller(m, n),
                u8::from(defer)
            );
            assert_eq!(makoto_6kasumi_7posting_smaller(m, n), u8::from(defer));
        }
    }
}

fn inputs<T: Copy, const N: usize>(
    labels: [&'static str; N],
    pool: [T; 8],
) -> impl Iterator<Item = (&'static str, Vec<T>)> {
    labels
        .into_iter()
        .enumerate()
        .chain([(8, "mixed")])
        .map(move |(index, label)| {
            let cases = (0usize..4096)
                .map(|i| {
                    pool.get(index)
                        .copied()
                        .unwrap_or_else(|| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
                })
                .collect();
            (label, cases)
        })
}

fn measure<T: Copy, const N: usize>(
    family: &str,
    op: &str,
    labels: [&'static str; N],
    pool: [T; 8],
    check: impl Fn(Policy, T) -> bool,
    c: impl Fn(T) -> u8,
) {
    for (label, cases) in inputs(labels, pool) {
        compare(
            &format!("{family}_{op}_{label}"),
            &cases,
            32,
            |&x| check(Policy::default(), x),
            |&x| check(RUST, x),
        );
        compare(
            &format!("{family}_c_{op}_{label}"),
            &cases,
            32,
            |&x| c(x),
            |&x| u8::from(check(RUST, x)),
        );
    }
}

#[test]
#[ignore = "paired release-mode grouped posting guards"]
fn bench_makoto_posting_decisions() {
    let max = usize::MAX;
    measure(
        "posting",
        "bounds",
        ["one", "two", "half", "odd", "over", "wide"],
        [
            (1, 64),
            (2, 64),
            (32, 64),
            (32, 65),
            (33, 65),
            (max / 2, max),
            (1 << 63, max),
            (0, 0),
        ],
        |policy, (n, rows)| policy.bounded(n, rows),
        |(n, rows)| makoto_6kasumi_7posting_bounded(n as u64, rows as u64),
    );
    measure(
        "posting",
        "repeated",
        ["empty", "zero", "below", "equal", "above", "wide"],
        [
            (0, 0),
            (0, 64),
            (63, 64),
            (64, 64),
            (65, 64),
            (max, max),
            (max - 1, max),
            (1, 1),
        ],
        |policy, (n, rows)| policy.repeated(n, rows),
        |(n, rows)| makoto_6kasumi_7posting_repeated(n as u64, rows as u64),
    );
    let [string, number, boolean, decimal, strings, numbers] = KINDS;
    measure(
        "posting",
        "scalar",
        [
            "string",
            "number",
            "boolean",
            "decimal",
            "string_array",
            "number_array",
        ],
        [
            string, number, boolean, decimal, strings, numbers, numbers, strings,
        ],
        Policy::scalar,
        |kind| makoto_6kasumi_7posting_scalar(kind_tag(kind)),
    );
}

#[test]
#[ignore = "paired release-mode equality, posting count and final coverage"]
fn bench_makoto_coverage_decisions() {
    let max = usize::MAX;
    let covers =
        |(n, matches): (usize, usize)| makoto_6kasumi_7posting_covers(n as u64, matches as u64);
    measure(
        "coverage",
        "equal",
        ["empty", "two", "short", "exact", "long", "wide"],
        [
            (0, 0),
            (2, 2),
            (7, 8),
            (8, 8),
            (9, 8),
            (max, max),
            (max - 1, max),
            (1, 2),
        ],
        |policy, (n, matches)| policy.equal(n, matches),
        covers,
    );
    measure(
        "coverage",
        "cutoff",
        ["even", "odd", "excess", "limit", "refill", "wide"],
        [
            (4, 8),
            (4, 9),
            (5, 9),
            (129, 257),
            (129, 258),
            (1 << 63, max),
            (max / 2, max),
            (1, 1),
        ],
        |policy, (n, matches)| policy.too_many(n, matches),
        |(n, matches)| makoto_6kasumi_7posting_too_many(n as u64, matches as u64),
    );
    measure(
        "coverage",
        "final",
        ["empty", "full", "short", "exact", "long", "wide"],
        [
            (0, 8),
            (256, 256),
            (257, 258),
            (258, 258),
            (259, 258),
            (max - 1, max),
            (max, max),
            (9, 9),
        ],
        |policy, (n, matches)| policy.covered(n, matches),
        covers,
    );
}

#[test]
#[ignore = "paired release-mode posting page capacity and strict resume"]
fn bench_makoto_refill_decisions() {
    let max = usize::MAX;
    let labels = ["first", "near", "last", "past", "one", "wide"];
    let pool = [
        (0, 128),
        (126, 128),
        (127, 128),
        (128, 128),
        (0, 1),
        (max - 1, max),
        (0, 0),
        (127, 129),
    ];
    measure(
        "refill",
        "full",
        labels,
        pool,
        |policy, (slot, n)| policy.full(slot, n),
        |(slot, n)| makoto_6kasumi_7posting_full(slot as u64, n as u64),
    );
    // Separate reuse of a checked index from the raw pairs above. Both
    // paths see the original slot and a runtime capacity on every call.
    for (label, pairs) in inputs(labels, pool) {
        use inline::slot_makoto_6kasumi_7posting_full::Slot;
        let slots: Vec<_> = pairs
            .into_iter()
            .map(|(i, n)| (Slot::new(i as u64).unwrap(), n))
            .collect();
        compare(
            &format!("refill_slot_{label}"),
            &slots,
            32,
            |&(slot, n)| slot.precedes(n as u64),
            |&(slot, n)| RUST.full(slot.index() as usize, n),
        );
    }
    // In the iterator the compiler sees a constant capacity and each
    // page reaches the last slot just once.
    let slots: Vec<_> = (0..POSTINGS_PER_PAGE).collect();
    compare(
        "refill_full_cycle",
        &slots,
        1024,
        |&slot| Policy::default().full(slot, POSTINGS_PER_PAGE),
        |&slot| RUST.full(slot, POSTINGS_PER_PAGE),
    );
    compare(
        "refill_c_full_cycle",
        &slots,
        1024,
        |&slot| makoto_6kasumi_7posting_full(slot as u64, POSTINGS_PER_PAGE as u64),
        |&slot| u8::from(RUST.full(slot, POSTINGS_PER_PAGE)),
    );
    measure(
        "refill",
        "resume",
        ["before", "at", "after"],
        [Less, Equal, Greater, Less, Equal, Less, Equal, Less],
        Policy::resume,
        |order| makoto_6kasumi_7posting_resume(order_tag(order)),
    );
}

#[test]
#[ignore = "paired release-mode range cardinality and second posting size"]
fn bench_makoto_probe_decisions() {
    let max = usize::MAX;
    measure(
        "probe",
        "nonempty",
        ["empty", "one", "pair", "eight", "sixteen", "wide"],
        [0, 1, 2, 8, 16, max, 0, 0],
        Policy::nonempty,
        |n| makoto_6kasumi_7posting_nonempty(n as u64),
    );
    measure(
        "probe",
        "size",
        ["shorter", "tie", "larger", "merge", "boundary", "wide"],
        [
            (7, 8),
            (8, 8),
            (9, 8),
            (39, 8),
            (40, 8),
            (max, max),
            (max, max - 1),
            (0, 0),
        ],
        |policy, (other, n)| policy.smaller(other, n),
        |(other, n)| makoto_6kasumi_7posting_smaller(other as u64, n as u64),
    );
}

// Out-of-domain inputs exercise the total C and Rust exports. The live
// counters add only distinct postings, so the host never takes a carry.
#[test]
fn range_limits_and_counters_match_widened_arithmetic() {
    let policy = Policy::default();
    for n in (0..=64).chain([1 << 63, u64::MAX - 1, u64::MAX]) {
        let step = n.saturating_add(1);
        assert_eq!(makoto_6kasumi_7posting_values(n), step);
        assert_eq!(inline::makoto_6kasumi_7posting_values(n), step);
        assert_eq!(
            inline::overflowing_makoto_6kasumi_7posting_values(n),
            n.overflowing_add(1)
        );
        if n < u64::MAX {
            assert_eq!(policy.values(n as usize), step as usize);
        }
        let next_visit = u128::from(n) + 1;
        for m in (0..=64).chain([1 << 63, u64::MAX - 1, u64::MAX]) {
            let visit = next_visit <= u128::from(m);
            let over = n > m;
            assert_eq!(makoto_6kasumi_7posting_visit(n, m), u8::from(visit));
            assert_eq!(makoto_6kasumi_7posting_over(n, m), u8::from(over));
            assert_eq!(inline::makoto_6kasumi_7posting_visit(n, m), u8::from(visit));
            assert_eq!(inline::makoto_6kasumi_7posting_over(n, m), u8::from(over));
            assert_eq!(policy.visit(n as usize, m as usize), visit);
            assert_eq!(policy.over(n as usize, m as usize), over);
            let sum = n.saturating_add(m);
            assert_eq!(makoto_6kasumi_7posting_rows(n, m), sum);
            assert_eq!(inline::makoto_6kasumi_7posting_rows(n, m), sum);
            assert_eq!(
                inline::overflowing_makoto_6kasumi_7posting_rows(n, m),
                n.overflowing_add(m)
            );
            if let Some(expected) = n.checked_add(m) {
                assert_eq!(policy.rows(n as usize, m as usize), expected as usize);
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode scalar range decisions"]
fn bench_makoto_range_decisions() {
    let max = usize::MAX;
    let labels = ["zero", "first", "below", "equal", "above", "wide"];
    let limits = [
        (0, 0),
        (0, 1),
        (7, 8),
        (8, 8),
        (9, 8),
        (max - 1, max),
        (1, 0),
        (max - 1, 0),
    ];
    measure(
        "range",
        "visit",
        labels,
        limits,
        |p, (n, cap)| p.visit(n, cap),
        |(n, cap)| makoto_6kasumi_7posting_visit(n as u64, cap as u64),
    );
    measure(
        "range",
        "limit",
        labels,
        limits,
        |p, (n, cap)| p.over(n, cap),
        |(n, cap)| makoto_6kasumi_7posting_over(n as u64, cap as u64),
    );
    for (label, cases) in inputs(
        ["first", "single", "dense", "mixed_width", "high", "wide"],
        [
            (0, 1),
            (8, 1),
            (16, 64),
            (37, 13),
            (1 << 63, 1),
            (max - 1, 1),
            (0, max),
            (max - 127, 127),
        ],
    ) {
        compare(
            &format!("range_rows_{label}"),
            &cases,
            32,
            |&(n, len)| Policy::default().rows(n, len),
            |&(n, len)| RUST.rows(n, len),
        );
        compare(
            &format!("range_c_rows_{label}"),
            &cases,
            32,
            |&(n, len)| makoto_6kasumi_7posting_rows(n as u64, len as u64),
            |&(n, len)| RUST.rows(n, len) as u64,
        );
    }
    for (label, cases) in inputs(
        ["first", "second", "small", "page", "high", "wide"],
        [0, 1, 7, 127, 1 << 63, max - 1, 31, 1023],
    ) {
        compare(
            &format!("range_values_{label}"),
            &cases,
            32,
            |&n| Policy::default().values(n),
            |&n| RUST.values(n),
        );
        compare(
            &format!("range_c_values_{label}"),
            &cases,
            32,
            |&n| makoto_6kasumi_7posting_values(n as u64),
            |&n| RUST.values(n) as u64,
        );
    }
}
