//! Compare the old and new inline expressions with the same Rust controls.
#[allow(dead_code)]
#[path = "../../crates/kasumi-query/makoto/sparse/inline.rs"]
mod inline;
#[path = "../../crates/kasumi-query/src/paired_bench.rs"]
mod paired_bench;
use paired_bench::compare;

// The two previous inline definitions with the generated locals kept intact.
#[inline(always)]
#[allow(unused_mut)]
fn old_minimum(v0: u64, v1: u64) -> u64 {
    let mut v2: bool;
    let mut v3: u64;
    v2 = v0 < v1;
    if v2 {
        v3 = v0;
    } else {
        v3 = v1;
    }
    return v3;
}

#[inline(always)]
#[allow(unused_mut)]
fn old_existence(v0: u8, v1: u8) -> u8 {
    let mut v2: bool;
    let mut v3: bool;
    let mut v4: u8;
    v2 = v0 != 0u8;
    if v2 {
        return 0u8;
    }
    v3 = v1 != 0u8;
    if v3 {
        v4 = 1u8;
    } else {
        v4 = 2u8;
    }
    return v4;
}

fn stream<T: Copy>(pool: [T; 8], index: usize) -> Vec<T> {
    (0usize..4096)
        .map(|i| {
            pool.get(index)
                .copied()
                .unwrap_or_else(|| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
        })
        .collect()
}

#[test]
fn scalar_choices() {
    let flags = [(true, true), (true, false), (false, true), (false, false)];
    for (i, label) in ["present", "stored", "missing", "absent"]
        .into_iter()
        .enumerate()
        .chain([(8, "mixed")])
    {
        let cases = stream(std::array::from_fn(|j| flags[j % 4]), i);
        let rust = |&(wanted, resident): &(bool, bool)| {
            if wanted {
                0u8
            } else if resident {
                1
            } else {
                2
            }
        };
        compare(
            &format!("previous_route_{label}"),
            &cases,
            32,
            |&(a, b)| old_existence(a.into(), b.into()),
            rust,
        );
        compare(
            &format!("current_route_{label}"),
            &cases,
            32,
            |&(a, b)| inline::makoto_6kasumi_6sparse_existence(a.into(), b.into()),
            rust,
        );
    }

    let max = u64::MAX;
    let pool = [
        (0, 0),
        (0, 1),
        (7, 8),
        (8, 8),
        (9, 8),
        (1 << 63, 1 << 62),
        (max - 1, max),
        (max, max),
    ];
    for (i, label) in [
        "zero", "empty", "below", "equal", "above", "high", "wide", "last",
    ]
    .into_iter()
    .enumerate()
    .chain([(8, "mixed")])
    {
        let cases = stream(pool, i);
        let rust = |&(n, u): &(u64, u64)| n.min(u);
        compare(
            &format!("previous_cap_{label}"),
            &cases,
            32,
            |&(n, u)| old_minimum(n, u),
            rust,
        );
        compare(
            &format!("current_cap_{label}"),
            &cases,
            32,
            |&(n, u)| inline::makoto_6kasumi_6sparse_minimum(n, u),
            rust,
        );
    }
}
