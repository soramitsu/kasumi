//! The Makoto C backend represents signed words by their unsigned bit patterns.
mod inline {
    include!("../../makoto/decimal/inline.rs");
}

#[repr(C)]
struct Bytes {
    data: *mut u8,
    len: u64,
}

impl Bytes {
    fn read(text: &str) -> Self {
        Self {
            data: text.as_ptr().cast_mut(),
            len: text.len() as u64,
        }
    }
}

unsafe extern "C" {
    fn makoto_6kasumi_7decimal_limits(text: *const Bytes) -> u32;
    #[cfg(test)]
    fn makoto_6kasumi_7decimal_short_parts(
        text: *const Bytes,
        coefficient: *mut u64,
        scale: *mut u64,
    ) -> u32;
}

pub(super) fn limits(text: &str) -> u32 {
    // SAFETY: Both the slice descriptor and its immutable bytes remain
    // live for the entire call. The generated function retains neither.
    unsafe { makoto_6kasumi_7decimal_limits(&Bytes::read(text)) }
}

#[cfg(test)]
fn write_parts(text: &str, coefficient: &mut u64, scale: &mut u64) -> u32 {
    // SAFETY: The generated parser reads the borrowed bytes synchronously.
    // Its two initialized writable words are disjoint from each other and
    // the input. No pointer escapes the call.
    unsafe { makoto_6kasumi_7decimal_short_parts(&Bytes::read(text), coefficient, scale) }
}

/// A normalized signed coefficient and scale for plain text of at most
/// 18 digits. Everything else goes through the regular decimal parser.
#[inline(always)]
pub(crate) fn short_parts(text: &str) -> Option<(i64, i64)> {
    let (mut coefficient, mut scale) = (0, 0);
    (inline::makoto_6kasumi_7decimal_short_parts(text.as_bytes(), &mut coefficient, &mut scale)
        == 1)
        .then_some((coefficient, scale))
}

#[cfg(test)]
pub(super) fn c_short_parts(text: &str) -> Option<(i64, i64)> {
    let (mut coefficient, mut scale) = (0, 0);
    (write_parts(text, &mut coefficient, &mut scale) == 1)
        .then_some((coefficient as i64, scale as i64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scalar::{rust_limits, rust_short_parts};

    fn check(text: &str) {
        assert_eq!(limits(text), rust_limits(text), "{text:?}");
        let (mut c, mut s) = (1 << 63, 42);
        let status = write_parts(text, &mut c, &mut s);
        let expected = match rust_short_parts(text) {
            Some((coefficient, scale)) => (1, coefficient as u64, scale as u64),
            None => (0, 1 << 63, 42),
        };
        assert_eq!((status, c, s), expected, "{text:?}");
        let (mut c, mut s) = (i64::MIN, 42);
        let status = inline::makoto_6kasumi_7decimal_short_parts(text.as_bytes(), &mut c, &mut s);
        assert_eq!((status, c as u64, s as u64), expected, "{text:?}");
    }

    #[test]
    fn exhaustive_short_text_and_generated_decimal_boundaries() {
        fn visit(text: &mut String, alphabet: &[u8], remaining: usize) {
            check(text);
            if remaining > 0 {
                for &byte in alphabet {
                    text.push(char::from(byte));
                    visit(text, alphabet, remaining - 1);
                    text.pop();
                }
            }
        }
        let mut text = String::with_capacity(24);
        visit(&mut text, &(0..=127).collect::<Vec<_>>(), 3);
        visit(&mut text, b"09.1+-e", 7);

        // Include too many digits, misplaced points and long runs of zeros.
        let mut state = 0x479380ac98df2022u64;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 32) as usize
        };
        for _ in 0..500_000 {
            text.clear();
            let count = 1 + next() % 21;
            if next().is_multiple_of(2) {
                text.push('-');
            }
            let point = next() % (count + 4);
            let tail = next() % (count + 4);
            for j in 0..count {
                if j == point {
                    text.push('.');
                }
                let digit = if j >= tail { 0 } else { (next() % 10) as u8 };
                text.push(char::from(b'0' + digit));
            }
            check(&text);
            let at = next() % text.len();
            text.remove(at);
            text.insert(at, char::from((next() % 128) as u8));
            check(&text);
        }
    }

    #[test]
    fn long_coefficients_that_wrap_to_short_words_still_fall_back() {
        for text in [
            "18446744073709551616",
            "18446744073709551617",
            "0000000000000000000",
        ] {
            check(text);
            assert_eq!(short_parts(text), None);
            assert_eq!(c_short_parts(text), None);
        }
    }

    #[test]
    fn signed_words_normalize_at_both_scale_limits() {
        for (text, expected) in [
            ("999999999999999999", (999_999_999_999_999_999, 0)),
            ("-999999999999999999", (-999_999_999_999_999_999, 0)),
            ("-100000000000000000", (-1, -17)),
            ("-0.00000000000000001", (-1, 17)),
            ("-0.00000000000000000", (0, 0)),
            ("-001200.000", (-12, -2)),
            ("0012.3400", (1234, 2)),
        ] {
            assert_eq!(short_parts(text), Some(expected), "{text}");
            assert_eq!(short_parts(text), rust_short_parts(text), "{text}");
        }
    }

    #[test]
    fn mutations_match_rust_and_leave_both_words_untouched_on_rejection() {
        for seed in [
            "",
            "1",
            "-0.01",
            "999999999999999999",
            "-0.00000000000000001",
        ] {
            for at in 0..=seed.len() {
                for byte in 0..=127u8 {
                    let mut text = seed.to_owned();
                    text.insert(at, char::from(byte));
                    check(&text);
                }
            }
        }
    }
}
