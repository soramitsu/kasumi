//! Compare both lowerings with the same Rust expression in one process.
#[allow(dead_code)]
#[path = "../../crates/kasumi-query/makoto/sparse/inline.rs"]
mod inline;
#[path = "../../crates/kasumi-query/src/paired_bench.rs"]
mod paired_bench;

#[inline(always)]
fn previous(&(remaining, collection): &(u64, u64)) -> bool {
    // Before fusion narrow inlined these two unchanged helpers in this order.
    let limit = inline::makoto_6kasumi_6sparse_cutoff(collection);
    inline::makoto_6kasumi_6sparse_below(remaining, limit) == 1
}

#[inline(always)]
fn current(&(remaining, collection): &(u64, u64)) -> bool {
    inline::makoto_6kasumi_6sparse_narrow(remaining, collection) == 1
}

#[inline(always)]
fn rust(&(remaining, collection): &(u64, u64)) -> bool {
    remaining.saturating_mul(8) < collection
}

fn measure(label: &str, cases: &[(u64, u64)]) {
    for &(remaining, collection) in cases {
        let expected = 8 * u128::from(remaining) < u128::from(collection);
        assert_eq!(rust(&(remaining, collection)), expected);
    }
    paired_bench::compare(&format!("previous_{label}"), cases, 32, previous, rust);
    paired_bench::compare(&format!("current_{label}"), cases, 32, current, rust);
}

#[test]
fn strict_ceiling_bound() {
    let max = u64::MAX;
    let pool = [
        ("zero", (0, 0)),
        ("empty", (0, 1)),
        ("below", (7, 64)),
        ("equal", (8, 64)),
        ("above", (9, 64)),
        ("round", (8, 65)),
        ("wide", (max / 8, max)),
        ("overflow", (max / 8 + 1, max)),
    ];
    for (label, pair) in pool {
        measure(label, &vec![pair; 4096]);
    }
    let words = || (0u64..4096).map(|i| i.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let mixed: Vec<_> = words().map(|x| pool[(x >> 61) as usize].1).collect();
    measure("mixed", &mixed);
    // Vary both operands independently, straddle exact eighths and
    // sample only valid subsets of collections up to a million IDs.
    let mut state = 0x71f3_0a19_cfa8_0d31u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let varied: Vec<_> = (0..4096).map(|_| (next(), next())).collect();
    measure("varied", &varied);
    let ties: Vec<_> = varied
        .iter()
        .map(|&(x, y)| (x >> 3, (x & !7) | (y & 1)))
        .collect();
    measure("ties", &ties);
    let survivors: Vec<_> = varied
        .iter()
        .map(|&(x, y)| {
            let n = y % 1_000_001;
            (x % (n + 1), n)
        })
        .collect();
    measure("survivors", &survivors);
}
