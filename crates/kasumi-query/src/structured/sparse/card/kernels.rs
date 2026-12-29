//! Compare each use site against its own Rust control, including shared exports.
use super::super::{inline, kernels::inputs};
use super::Policy;
use crate::paired_bench::compare;

// SAFETY: The generated unsigned exports have no preconditions.
unsafe extern "C" {
    safe fn makoto_6kasumi_6sparse_minimum(a: u64, b: u64) -> u64;
    safe fn makoto_6kasumi_6sparse_existence(wanted: u8, resident: u8) -> u8;
    safe fn makoto_6kasumi_7posting_rows(total: u64, length: u64) -> u64;
    safe fn makoto_6kasumi_7posting_minus(universe: u64, excluded: u64) -> u64;
}

const RUST: Policy = Policy { rust: u8::MAX };

#[test]
fn cardinality_bounds_match_widened_counts() {
    let words = || {
        (0..=255).chain([
            4095,
            4096,
            4097,
            1usize << 32,
            usize::MAX / 2,
            1 << 63,
            usize::MAX - 1,
            usize::MAX,
        ])
    };
    for a in words() {
        for b in words() {
            let smaller = if a < b { a } else { b };
            let sum = usize::try_from(a as u128 + b as u128).unwrap_or(usize::MAX);
            let difference = (a as i128 - b as i128).max(0) as usize;
            for policy in [RUST, Policy::default()] {
                assert_eq!(policy.minimum(a, b), smaller);
                assert_eq!(policy.sum(a, b), sum);
                assert_eq!(policy.cap(a, b), smaller);
                assert_eq!(policy.list(a, b), sum);
                assert_eq!(policy.missing(a, b), smaller);
                assert_eq!(policy.absent(a, b), difference);
            }
            let (x, y) = (a as u64, b as u64);
            assert_eq!(makoto_6kasumi_6sparse_minimum(x, y), smaller as u64);
            assert_eq!(makoto_6kasumi_7posting_rows(x, y), sum as u64);
            assert_eq!(makoto_6kasumi_7posting_minus(x, y), difference as u64);
        }
    }
}

#[test]
fn existence_sources_accept_all_byte_flags() {
    for wanted in 0..=u8::MAX {
        for resident in 0..=u8::MAX {
            let expected = match (wanted, resident) {
                (0, 0) => 2,
                (0, _) => 1,
                _ => 0,
            };
            for policy in [RUST, Policy::default()] {
                assert_eq!(policy.route(wanted != 0, resident != 0), expected);
            }
            assert_eq!(
                inline::makoto_6kasumi_6sparse_existence(wanted, resident),
                expected
            );
            assert_eq!(makoto_6kasumi_6sparse_existence(wanted, resident), expected);
        }
    }
}

fn counts(
    op: &str,
    labels: [&str; 8],
    pool: [(usize, usize); 8],
    decide: impl Fn(Policy, usize, usize) -> usize,
    export: impl Fn(u64, u64) -> u64,
) {
    for (index, label) in labels.into_iter().enumerate().chain([(8, "mixed")]) {
        let cases = inputs(pool, index);
        let rust = |&(a, b): &(usize, usize)| decide(RUST, a, b);
        compare(
            &format!("card_{op}_{label}"),
            &cases,
            32,
            |&(a, b)| decide(Policy::default(), a, b),
            rust,
        );
        compare(
            &format!("card_c_{op}_{label}"),
            &cases,
            32,
            |&(a, b)| export(a as u64, b as u64) as usize,
            rust,
        );
    }
}

#[test]
#[ignore = "paired release-mode non-range cardinality comparisons"]
fn bench_makoto_card_decisions() {
    let max = usize::MAX;
    let bounds = [
        "zero", "empty", "below", "equal", "above", "high", "wide", "last",
    ];
    let pairs = [
        (0, 0),
        (0, 1),
        (7, 8),
        (8, 8),
        (9, 8),
        (1 << 63, 1 << 62),
        (max - 1, max),
        (max, max),
    ];
    let add = [
        "zero", "first", "empty", "small", "wide", "last", "overflow", "both",
    ];
    let sums = [
        (0, 0),
        (0, 7),
        (7, 0),
        (7, 8),
        (1 << 63, 1 << 62),
        (max - 1, 1),
        (max - 1, 2),
        (max, max),
    ];
    counts("min", bounds, pairs, Policy::minimum, |a, b| {
        makoto_6kasumi_6sparse_minimum(a, b)
    });
    counts("sum", add, sums, Policy::sum, |a, b| {
        makoto_6kasumi_7posting_rows(a, b)
    });
    counts("cap", bounds, pairs, Policy::cap, |a, b| {
        makoto_6kasumi_6sparse_minimum(a, b)
    });
    counts("list", add, sums, Policy::list, |a, b| {
        makoto_6kasumi_7posting_rows(a, b)
    });
    counts("missing", bounds, pairs, Policy::missing, |a, b| {
        makoto_6kasumi_6sparse_minimum(a, b)
    });
    counts("absent", bounds, pairs, Policy::absent, |a, b| {
        makoto_6kasumi_7posting_minus(a, b)
    });

    let flags = [(true, true), (true, false), (false, true), (false, false)];
    for (index, label) in ["present", "stored", "missing", "absent"]
        .into_iter()
        .enumerate()
        .chain([(8, "mixed")])
    {
        let cases = inputs(std::array::from_fn(|i| flags[i % 4]), index);
        let rust = |&(wanted, resident): &(bool, bool)| RUST.route(wanted, resident);
        compare(
            &format!("card_route_{label}"),
            &cases,
            32,
            |&(w, r)| Policy::default().route(w, r),
            rust,
        );
        compare(
            &format!("card_c_route_{label}"),
            &cases,
            32,
            |&(w, r)| makoto_6kasumi_6sparse_existence(u8::from(w), u8::from(r)),
            rust,
        );
    }
}
