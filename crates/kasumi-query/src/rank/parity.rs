//! Check both emitted libraries against Rust, including the numeric ABI codes.
use super::*;

unsafe extern "C" {
    fn makoto_6kasumi_4rank_score(left: u32, right: u32) -> u8;
}

pub(super) fn c_score(left: Option<f32>, right: Option<f32>) -> Ordering {
    // SAFETY: Both arguments are unrestricted scalar bit patterns.
    unsafe {
        makoto_6kasumi_4rank_score(
            left.unwrap_or_default().to_bits(),
            right.unwrap_or_default().to_bits(),
        )
    }
    .cmp(&1)
}

pub(super) fn c_compare(
    left: Option<f32>,
    left_id: &str,
    right: Option<f32>,
    right_id: &str,
) -> Ordering {
    c_score(left, right).then_with(|| c_id(left_id, right_id).cmp(&1))
}

fn code(order: Ordering) -> u8 {
    match order {
        Ordering::Less => 0,
        Ordering::Equal => 1,
        Ordering::Greater => 2,
    }
}

fn check_score(a: u32, b: u32) {
    let (left, right) = (Some(f32::from_bits(a)), Some(f32::from_bits(b)));
    let expected = rust_score(left, right);
    assert_eq!(score(left, right), expected, "{a:08x} vs {b:08x}");
    assert_eq!(inline::makoto_6kasumi_4rank_score(a, b), code(expected));
    // SAFETY: Both arguments are unrestricted scalar bit patterns.
    assert_eq!(unsafe { makoto_6kasumi_4rank_score(a, b) }, code(expected));
}

#[test]
fn score_covers_both_signs_every_exponent_and_nan_payloads() {
    // Cover both sides of the boundaries between zero, subnormals, normals,
    // infinity and the signaling and quiet NaN ranges, for either sign.
    let mut bits = Vec::new();
    for sign in [0, 1 << 31] {
        for exponent in [0, 1, 127, 254, 255] {
            for fraction in [0, 1, 0x3f_ffff, 0x40_0000, 0x7f_ffff] {
                bits.push(sign | (exponent << 23) | fraction);
            }
        }
    }
    for &a in &bits {
        for &b in &bits {
            check_score(a, b);
        }
    }
    for high in 0u32..512 {
        let a = high << 23 | high.wrapping_mul(0x9e37_79b9) & 0x7f_ffff;
        check_score(a, a);
        check_score(a, a ^ 1);
        check_score(a, a ^ 0x8000_0000);
        check_score(a, a.rotate_left(13));
    }
}

#[test]
fn id_breaks_only_exact_score_ties_in_utf8_byte_order() {
    let long = "x".repeat(1024);
    let longer = format!("{long}z");
    let ids = [
        "", "\0", "a", "a\0", "a1", "a10", "a2", "e\u{301}", "é", "東京", &long, &longer,
    ];
    let nan = f32::from_bits(0x7fc0_0001);
    let scores = [
        None,
        Some(0.0),
        Some(-0.0),
        Some(nan),
        Some(f32::NAN),
        Some(1.0),
    ];
    for left in ids {
        for right in ids {
            let expected = code(left.cmp(right));
            let actual = inline::makoto_6kasumi_4rank_id(left.as_bytes(), right.as_bytes());
            assert_eq!(actual, expected);
            assert_eq!(c_id(left, right), expected);
            for a in scores {
                for b in scores {
                    assert_eq!(compare(a, left, b, right), rust_compare(a, left, b, right));
                    assert_eq!(
                        c_compare(a, left, b, right),
                        rust_compare(a, left, b, right)
                    );
                }
            }
        }
    }
}
