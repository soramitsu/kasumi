//! Exercise each exported operation both inline and through its C ABI.
use super::super::rust::{self, Rust};
use super::{Layout, Makoto, Packing, inline};
use crate::paired_bench::compare;

// SAFETY: The scalar exports are total. Layout requires two disjoint outputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_6packed_compact(word: u64) -> u32;
    safe fn makoto_6kasumi_6packed_high(word: u64) -> u64;
    safe fn makoto_6kasumi_6packed_words(first: u32, last: u32, candidates: u64) -> u64;
    fn makoto_6kasumi_6packed_layout(
        lo: u64,
        hi: u64,
        candidates: u64,
        first: *mut u32,
        shape: *mut u64,
    ) -> u64;
    safe fn makoto_6kasumi_6packed_offset(word: u64, shape: u64, first: u32) -> u64;
    safe fn makoto_6kasumi_6packed_mask(position: u64) -> u64;
    safe fn makoto_6kasumi_6packed_mark(bits: u64, position: u64) -> u64;
    safe fn makoto_6kasumi_6packed_member(bits: u64, position: u64) -> u8;
}

struct C;

impl Packing for C {
    fn layout(lo: u64, hi: u64, candidates: usize) -> Option<Layout> {
        let (mut first, mut high) = (0, 0);
        // SAFETY: Both outputs are initialized, aligned, distinct and uniquely borrowed.
        let words = unsafe {
            makoto_6kasumi_6packed_layout(lo, hi, candidates as u64, &mut first, &mut high)
        } as usize;
        (words != 0).then_some(Layout { first, high, words })
    }

    fn offset(word: u64, shape: u64, first: u32) -> Option<usize> {
        let value = makoto_6kasumi_6packed_offset(word, shape, first);
        (value != u64::MAX).then_some(value as usize)
    }

    fn mark(bits: u64, position: usize) -> u64 {
        makoto_6kasumi_6packed_mark(bits, position as u64)
    }

    fn member(bits: u64, position: usize) -> bool {
        makoto_6kasumi_6packed_member(bits, position as u64) == 1
    }
}

fn suffix(digits: u32, shape: u64) -> u64 {
    // Deposit digits independently of the word-at-a-time algorithm.
    let mut bytes = shape.to_be_bytes();
    for (i, b) in bytes.iter_mut().rev().enumerate() {
        *b = (*b & 0xf0) | ((digits >> (4 * i)) as u8 & 15);
    }
    u64::from_be_bytes(bytes)
}

fn check_word(word: u64) {
    let bytes = word.to_be_bytes();
    let digits = bytes.iter().fold(0u32, |n, b| n * 16 + u32::from(b % 16));
    let shape = u64::from_be_bytes(bytes.map(|b| b - b % 16));
    assert_eq!(suffix(digits, shape), word);
    assert_eq!(rust::compact(word), digits);
    assert_eq!(inline::makoto_6kasumi_6packed_compact(word), digits);
    assert_eq!(makoto_6kasumi_6packed_compact(word), digits);
    assert_eq!(rust::high(word), shape);
    assert_eq!(inline::makoto_6kasumi_6packed_high(word), shape);
    assert_eq!(makoto_6kasumi_6packed_high(word), shape);
    for first in [0, digits, digits.wrapping_add(1), u32::MAX] {
        let expected = Some(digits.wrapping_sub(first) as usize);
        assert_eq!(Rust::offset(word, shape, first), expected);
        assert_eq!(Makoto::offset(word, shape, first), expected);
        assert_eq!(C::offset(word, shape, first), expected);
    }
    for byte in 0..8 {
        let alias = word ^ (0x10 << (byte * 8));
        assert_eq!(rust::compact(alias), digits);
        assert_eq!(Rust::offset(alias, shape, digits), None);
        assert_eq!(Makoto::offset(alias, shape, digits), None);
        assert_eq!(C::offset(alias, shape, digits), None);
    }
}

#[test]
fn compaction_preserves_each_digit_and_rejects_shape_aliases() {
    for byte in 0..8 {
        for b in 0..=255u64 {
            check_word(b << (8 * byte));
        }
    }
    for n in 0..=u16::MAX {
        check_word(u64::from(n).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    }
    check_word(u64::MAX);
}

#[test]
fn exact_inclusive_span_and_both_allocation_caps() {
    for first in [0u32, 1, 63, u32::MAX - 8_388_608, u32::MAX - 63, u32::MAX] {
        for delta in [0, 1, 63, 64, 65, 8_388_607, 8_388_608, u32::MAX] {
            let last = first.wrapping_add(delta);
            let n = (delta as usize + 1).div_ceil(64);
            for candidates in [0, n - 1, n, n + 1, usize::MAX] {
                let fits = last >= first && n <= candidates && n * 8 <= 1 << 20;
                let expected = fits.then_some(n);
                assert_eq!(rust::words(first, last, candidates), expected);
                let args = candidates as u64;
                let size = expected.unwrap_or(0) as u64;
                assert_eq!(
                    inline::makoto_6kasumi_6packed_words(first, last, args),
                    size
                );
                assert_eq!(makoto_6kasumi_6packed_words(first, last, args), size);
                let high = 0xb030_f080_00a0_e0f0;
                let lo = suffix(first, high);
                let hi = suffix(last, high);
                let layout = expected.map(|words| Layout { first, high, words });
                assert_eq!(Rust::layout(lo, hi, candidates), layout);
                assert_eq!(Makoto::layout(lo, hi, candidates), layout);
                assert_eq!(C::layout(lo, hi, candidates), layout);
                for end in [hi, hi ^ 0x10] {
                    let (mut start, mut shape) = (47, 81);
                    let count = inline::makoto_6kasumi_6packed_layout(
                        lo, end, args, &mut start, &mut shape,
                    );
                    let (mut a, mut b) = (47, 81);
                    // SAFETY: The two output loans have separate initialized storage.
                    let c = unsafe { makoto_6kasumi_6packed_layout(lo, end, args, &mut a, &mut b) };
                    let want = if fits && end == hi {
                        (size, first, high)
                    } else {
                        (0, 47, 81)
                    };
                    assert_eq!((count, start, shape), want);
                    assert_eq!((c, a, b), want);
                }
            }
        }
    }
}

#[test]
fn every_bit_can_be_set_twice_without_changing_its_neighbors() {
    for base in [0, 64, 8_388_544, usize::MAX - 63] {
        for i in 0..64 {
            let position = base + i;
            let mask = 1u64 << i;
            assert_eq!(rust::mask(position), mask);
            assert_eq!(inline::makoto_6kasumi_6packed_mask(position as u64), mask);
            assert_eq!(makoto_6kasumi_6packed_mask(position as u64), mask);
            for bits in [0, u64::MAX, 0x1234_5678_abcd_ef01] {
                let marked = Rust::mark(bits, position);
                assert_eq!(Makoto::mark(bits, position), marked);
                assert_eq!(C::mark(bits, position), marked);
                assert_eq!(Makoto::mark(marked, position), marked);
                assert_eq!(C::mark(marked, position), marked);
                for j in 0..64 {
                    let set = i == j || Rust::member(bits, base + j);
                    assert_eq!(Makoto::member(marked, base + j), set);
                    assert_eq!(C::member(marked, base + j), set);
                }
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode packed arithmetic and C controls"]
fn bench_makoto_packed_kernels() {
    macro_rules! measure {
        ($name:literal, $cases:expr, $inline:expr, $c:expr, $rust:expr) => {{
            let cases = $cases;
            compare(concat!("packed_", $name), cases, 32, $inline, $rust);
            compare(concat!("packed_c_", $name), cases, 32, $c, $rust);
        }};
    }
    let words: Vec<_> = (0..4096u64)
        .map(|n| n.wrapping_mul(0x9e37_79b9_7f4a_7c15))
        .collect();
    measure!(
        "compact",
        &words,
        |&word| inline::makoto_6kasumi_6packed_compact(word),
        |&word| makoto_6kasumi_6packed_compact(word),
        |&word| rust::compact(word)
    );
    measure!(
        "high",
        &words,
        |&word| inline::makoto_6kasumi_6packed_high(word),
        |&word| makoto_6kasumi_6packed_high(word),
        |&word| rust::high(word)
    );

    // Vary both endpoints before timing. Include reversed spans, density
    // rejections, the 1 MiB boundary and high-bit mismatches.
    let spans: Vec<_> = words
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let first = (w as u32 >> 1) + 1;
            match i % 8 {
                0 => (first, first - 1, 32),
                1 => (first, first + 64, 1),
                2 => (first, first + 8_388_607, 131_072),
                3 => (first, first + 8_388_608, 131_073),
                _ => (first, first + (w as u32 & 65_535), 1024),
            }
        })
        .collect();
    measure!(
        "words",
        &spans,
        |&(a, b, n)| inline::makoto_6kasumi_6packed_words(a, b, n as u64),
        |&(a, b, n)| makoto_6kasumi_6packed_words(a, b, n as u64),
        |&(a, b, n)| rust::words(a, b, n).unwrap_or(0) as u64
    );
    let layouts: Vec<_> = spans
        .iter()
        .enumerate()
        .map(|(i, &(a, b, n))| {
            let shape = rust::high(words[i]);
            let other = if i % 7 == 0 { shape ^ 0x10 } else { shape };
            (suffix(a, shape), suffix(b, other), n)
        })
        .collect();
    measure!(
        "layout",
        &layouts,
        |&(a, b, n)| Makoto::layout(a, b, n),
        |&(a, b, n)| C::layout(a, b, n),
        |&(a, b, n)| Rust::layout(a, b, n)
    );

    let offsets: Vec<_> = words
        .iter()
        .enumerate()
        .map(|(i, &word)| {
            let shape = rust::high(word);
            let first = rust::compact(word).wrapping_sub((i * 17) as u32);
            (word, if i % 5 == 0 { shape ^ 0x10 } else { shape }, first)
        })
        .collect();
    measure!(
        "offset",
        &offsets,
        |&(w, h, f)| Makoto::offset(w, h, f),
        |&(w, h, f)| C::offset(w, h, f),
        |&(w, h, f)| Rust::offset(w, h, f)
    );
    let positions: Vec<_> = (0..words.len()).map(|i| i * 1973 % (1 << 23)).collect();
    measure!(
        "mask",
        &positions,
        |&p| inline::makoto_6kasumi_6packed_mask(p as u64),
        |&p| makoto_6kasumi_6packed_mask(p as u64),
        |&p| rust::mask(p)
    );
    let bits: Vec<_> = words.into_iter().zip(positions).collect();
    measure!(
        "mark",
        &bits,
        |&(w, p)| Makoto::mark(w, p),
        |&(w, p)| C::mark(w, p),
        |&(w, p)| Rust::mark(w, p)
    );
    measure!(
        "member",
        &bits,
        |&(w, p)| Makoto::member(w, p),
        |&(w, p)| C::member(w, p),
        |&(w, p)| Rust::member(w, p)
    );
}
