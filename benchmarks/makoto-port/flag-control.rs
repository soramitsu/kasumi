//! Time the byte and Boolean interfaces from one generated library against Rust.
#[allow(dead_code)]
#[path = "../../crates/kasumi-query/makoto/sparse/inline.rs"]
mod inline;
#[path = "../../crates/kasumi-query/src/paired_bench.rs"]
mod paired_bench;
use paired_bench::compare;
use std::fmt::Debug;

fn run<T: Copy, U: Debug + PartialEq>(
    name: &str,
    labels: &[&str],
    pool: [T; 8],
    byte: impl Fn(&T) -> U,
    flags: impl Fn(&T) -> U,
    rust: impl Fn(&T) -> U,
) {
    for (index, label) in labels.iter().copied().enumerate().chain([(8, "mixed")]) {
        let cases: Vec<_> = (0usize..4096)
            .map(|i| {
                pool.get(index)
                    .copied()
                    .unwrap_or_else(|| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
            })
            .collect();
        compare(&format!("byte_{name}_{label}"), &cases, 32, &byte, &rust);
        compare(&format!("flags_{name}_{label}"), &cases, 32, &flags, &rust);
    }
}

#[test]
fn flags() {
    let max = usize::MAX;
    let (labels, pool) = (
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
    );

    run(
        "compare",
        labels,
        pool,
        |&(a, b)| {
            inline::makoto_6kasumi_6sparse_priority(
                a.0.into(),
                a.1 as u64,
                a.2 as u64,
                b.0.into(),
                b.1 as u64,
                b.2 as u64,
            )
            .cmp(&1)
        },
        |&(a, b)| {
            inline::flag_order_makoto_6kasumi_6sparse_priority(
                a.0, a.1 as u64, a.2 as u64, b.0, b.1 as u64, b.2 as u64,
            )
        },
        |&(a, b)| a.cmp(&b),
    );
    let flags = [(true, true), (true, false), (false, true), (false, false)];
    run(
        "route",
        &["present", "stored", "missing", "absent"],
        std::array::from_fn(|i| flags[i % 4]),
        |&(a, b)| inline::makoto_6kasumi_6sparse_existence(a.into(), b.into()),
        |&(a, b)| inline::flags_makoto_6kasumi_6sparse_existence(a, b),
        |&(a, b)| {
            if a {
                0
            } else if b {
                1
            } else {
                2
            }
        },
    );
}
