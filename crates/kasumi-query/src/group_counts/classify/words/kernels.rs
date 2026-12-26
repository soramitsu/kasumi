//! Test native and C comparisons independently of key loads and tree walks.
use super::{join, order, pair, word};
use crate::paired_bench::compare;

// SAFETY: These total scalar exports have no memory or alignment requirements.
unsafe extern "C" {
    safe fn makoto_6kasumi_5words_join(first: u32, last: u32) -> u64;
    safe fn makoto_6kasumi_5words_word(left: u64, right: u64) -> u8;
    safe fn makoto_6kasumi_5words_pair(left: u64, tail: u64, right: u64, end: u64) -> u8;
}

#[test]
fn unsigned_order_and_overlapping_words_match_bytes() {
    let limits = [
        0,
        1,
        u32::MAX as u64,
        1 << 32,
        i64::MAX as u64,
        1 << 63,
        u64::MAX - 1,
        u64::MAX,
    ];
    for a in limits {
        for b in limits {
            let (x, y) = (a as u32, b as u32);
            let mut bytes = [0; 8];
            bytes[..4].copy_from_slice(&x.to_be_bytes());
            bytes[4..].copy_from_slice(&y.to_be_bytes());
            let joined = u64::from_be_bytes(bytes);
            assert_eq!(join::<false>(x, y), joined);
            assert_eq!(join::<true>(x, y), joined);
            assert_eq!(makoto_6kasumi_5words_join(x, y), joined);

            let expected = a.to_be_bytes().cmp(&b.to_be_bytes());
            assert_eq!(word::<false>(a, b), expected);
            assert_eq!(word::<true>(a, b), expected);
            assert_eq!(
                order(super::inline::makoto_6kasumi_5words_word(a, b)),
                expected
            );
            assert_eq!(order(makoto_6kasumi_5words_word(a, b)), expected);
            for c in limits {
                for d in limits {
                    let left = [a.to_be_bytes(), c.to_be_bytes()];
                    let right = [b.to_be_bytes(), d.to_be_bytes()];
                    let expected = left.cmp(&right);
                    assert_eq!(pair::<false>(a, c, b, || d), expected);
                    assert_eq!(pair::<true>(a, c, b, || d), expected);
                    assert_eq!(order(makoto_6kasumi_5words_pair(a, c, b, d)), expected);
                }
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode word operations and C controls"]
fn bench_makoto_word_kernels() {
    let values: Vec<_> = (0..4096u64)
        .map(|i| {
            let a = i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let b = if i % 4 == 0 { a } else { !a };
            (a, b)
        })
        .collect();
    let halves: Vec<_> = values.iter().map(|&(x, y)| (x as u32, y as u32)).collect();
    let rust_join = |&(x, y): &(u32, u32)| join::<true>(x, y);
    compare(
        "word_join",
        &halves,
        32,
        |&(x, y)| join::<false>(x, y),
        rust_join,
    );
    compare(
        "word_c_join",
        &halves,
        32,
        |&(x, y)| makoto_6kasumi_5words_join(x, y),
        rust_join,
    );
    let rust_word = |&(a, b): &(u64, u64)| word::<true>(a, b);
    compare(
        "word_single",
        &values,
        32,
        |&(a, b)| word::<false>(a, b),
        rust_word,
    );
    compare(
        "word_c_single",
        &values,
        32,
        |&(a, b)| order(makoto_6kasumi_5words_word(a, b)),
        rust_word,
    );

    // Vary the period of the tie pattern while keeping comparisons per
    // batch fixed. A predictor may learn a short repeated shuffle.
    for (label, tie, size) in [
        ("pair", Some(false), 4096),
        ("pair_tied", Some(true), 4096),
        ("pair_mixed", None, 4096),
        ("pair_mixed32k", None, 32768),
    ] {
        let mut mixed = vec![false; size];
        mixed[..size / 2].fill(true);
        let mut state = 17_u64;
        for i in (1..size).rev() {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            mixed.swap(i, (state >> 32) as usize % (i + 1));
        }
        let cases: Vec<_> = values
            .iter()
            .cycle()
            .zip(mixed)
            .map(|(&(a, b), shuffled)| {
                let first = a.rotate_left(25);
                (
                    first,
                    a,
                    if tie.unwrap_or(shuffled) {
                        first
                    } else {
                        !first
                    },
                    b,
                )
            })
            .collect();
        let rust = |&(a, b, c, d): &(u64, u64, u64, u64)| pair::<true>(a, b, c, || d);
        compare(
            &format!("word_{label}"),
            &cases,
            131072 / size,
            |&(a, b, c, d)| pair::<false>(a, b, c, || d),
            rust,
        );
        compare(
            &format!("word_c_{label}"),
            &cases,
            131072 / size,
            |&(a, b, c, d)| order(makoto_6kasumi_5words_pair(a, b, c, d)),
            rust,
        );
    }
}
