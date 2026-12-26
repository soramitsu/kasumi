//! Time the three stored posting decisions independently of recursion and I/O.
use super::{
    super::stored::Policy, compare, inputs, makoto_6kasumi_7posting_empty,
    makoto_6kasumi_7posting_visit,
};

const RUST: Policy = Policy { rust: u8::MAX };

#[test]
fn stored_slots_include_the_last_id_and_never_wrap() {
    let sizes = (0..=65).chain([1 << 32, 1 << 63, usize::MAX - 1, usize::MAX]);
    for size in sizes.clone() {
        let empty = size == 0;
        assert_eq!(makoto_6kasumi_7posting_empty(size as u64), u8::from(empty));
        for policy in [Policy::default(), RUST] {
            assert_eq!(policy.adopt(size), empty);
            assert_eq!(policy.stop(size), empty);
        }
        for cap in sizes.clone() {
            // Widen the original post-insertion size check to include MAX.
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
    check: impl Fn(Policy, T) -> bool,
    export: impl Fn(T) -> u8,
) {
    for (label, cases) in inputs(labels, pool) {
        let rust = |&x: &T| check(RUST, x);
        compare(
            &format!("stored_{name}_{label}"),
            &cases,
            32,
            |&x| check(Policy::default(), x),
            rust,
        );
        compare(
            &format!("stored_c_{name}_{label}"),
            &cases,
            32,
            |&x| export(x) == 1,
            rust,
        );
    }
}

#[test]
#[ignore = "paired release-mode stored posting decisions"]
fn bench_makoto_stored_decisions() {
    let max = usize::MAX;
    let labels = ["empty", "one", "many", "max"];
    let sizes = [0, 1, 64, max, 0, 0, 1 << 32, 0];
    let empty = |n: usize| makoto_6kasumi_7posting_empty(n as u64);
    measure("stop", labels, sizes, Policy::stop, empty);
    measure("adopt", labels, sizes, Policy::adopt, empty);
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
        |policy, (size, cap)| policy.fits(size, cap),
        |(size, cap)| makoto_6kasumi_7posting_visit(size as u64, cap as u64),
    );
}
