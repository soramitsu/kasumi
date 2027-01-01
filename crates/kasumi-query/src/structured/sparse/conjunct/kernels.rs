//! Compare each decision at both exported interfaces, before planner overhead.
use super::super::{inline, kernels::inputs};
use super::{Policy, Rank};
use crate::paired_bench::compare;
use std::{cmp::Ordering, fmt::Debug};

// SAFETY: All three exports accept every value of their unsigned argument types.
unsafe extern "C" {
    safe fn makoto_6kasumi_6sparse_scheduled(range: u8, pass: u8) -> u8;
    safe fn makoto_6kasumi_6sparse_minimum(a: u64, b: u64) -> u64;
    safe fn makoto_6kasumi_6sparse_priority(
        au: u8,
        an: u64,
        ap: u64,
        bu: u8,
        bn: u64,
        bp: u64,
    ) -> u8;
}

const RUST: Policy = Policy { rust: u8::MAX };

fn foreign(a: Rank, b: Rank) -> Ordering {
    makoto_6kasumi_6sparse_priority(
        a.0.into(),
        a.1 as u64,
        a.2 as u64,
        b.0.into(),
        b.1 as u64,
        b.2 as u64,
    )
    .cmp(&1)
}

#[test]
fn pass_and_priority_accept_all_byte_pairs() {
    for a in 0..=255u8 {
        for b in 0..=255u8 {
            let same = u8::from(a == b);
            assert_eq!(inline::makoto_6kasumi_6sparse_scheduled(a, b), same);
            assert_eq!(makoto_6kasumi_6sparse_scheduled(a, b), same);
            let tag = u8::from(a >= b) + u8::from(a > b);
            assert_eq!(
                inline::makoto_6kasumi_6sparse_priority(a, 1, 2, b, 1, 2),
                tag
            );
            assert_eq!(makoto_6kasumi_6sparse_priority(a, 1, 2, b, 1, 2), tag);
        }
    }
    for a in [false, true] {
        for b in [false, true] {
            assert_eq!(Policy::default().pass(a, b), RUST.pass(a, b));
        }
    }
}

#[test]
fn budget_and_rank_include_largest_known_size_and_position() {
    let edges = [
        0,
        1,
        4095,
        4096,
        4097,
        1 << 32,
        1 << 63,
        usize::MAX - 1,
        usize::MAX,
    ];
    let mut ranks = Vec::new();
    for n in edges {
        for p in edges {
            let minimum = RUST.budget(n, p);
            assert_eq!(Policy::default().budget(n, p), minimum);
            assert_eq!(
                makoto_6kasumi_6sparse_minimum(n as u64, p as u64),
                minimum as u64
            );
            ranks.extend([(false, n, p), (true, n, p)]);
        }
    }
    for &a in &ranks {
        for &b in &ranks {
            let expected = RUST.compare(a, b);
            assert_eq!(Policy::default().compare(a, b), expected);
            assert_eq!(foreign(a, b), expected);
        }
    }
}

fn cases<T: Copy, U: Debug + PartialEq>(
    name: &str,
    labels: &[&str],
    pool: [T; 8],
    decide: impl Fn(Policy, T) -> U,
    export: impl Fn(T) -> U,
) {
    for (index, label) in labels.iter().copied().enumerate().chain([(8, "mixed")]) {
        let stream = inputs(pool, index);
        let rust = |&x: &T| decide(RUST, x);
        compare(
            &format!("conjunct_{name}_{label}"),
            &stream,
            32,
            |&x| decide(Policy::default(), x),
            rust,
        );
        compare(
            &format!("conjunct_c_{name}_{label}"),
            &stream,
            32,
            |&x| export(x),
            rust,
        );
    }
}

#[test]
#[ignore = "paired release-mode conjunct scheduling, budget and ordering"]
fn bench_makoto_conjunct_decisions() {
    let max = usize::MAX;
    cases(
        "pass",
        &["exact", "defer", "skip", "range"],
        std::array::from_fn(|i| (i & 1 != 0, i & 2 != 0)),
        |p, (r, s)| p.pass(r, s),
        |(r, s)| makoto_6kasumi_6sparse_scheduled(r.into(), s.into()) == 1,
    );
    cases(
        "budget",
        &[
            "zero", "empty", "lower", "equal", "higher", "limit", "wide", "last",
        ],
        [
            (0, 0),
            (max, 0),
            (10, 3),
            (10, 10),
            (3, 10),
            (4097, 4096),
            (max, 1 << 63),
            (max, max),
        ],
        |p, (b, n)| p.budget(b, n),
        |(b, n)| makoto_6kasumi_6sparse_minimum(b as u64, n as u64) as usize,
    );
    cases(
        "compare",
        &[
            "known", "unknown", "less", "more", "first", "later", "equal", "both",
        ],
        [
            ((false, max, max), (true, max, 0)),
            ((true, max, 0), (false, max, max)),
            ((false, 1, max), (false, 2, 0)),
            ((false, 1 << 63, 0), (false, 1, max)),
            ((false, 1, 0), (false, 1, max)),
            ((false, 1, max), (false, 1, 0)),
            ((true, max, max), (true, max, max)),
            ((true, max, 1), (true, max, 0)),
        ],
        |p, (a, b)| p.compare(a, b),
        |(a, b)| foreign(a, b),
    );
}
