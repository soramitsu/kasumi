//! Compare the two page decisions independently of the posting walk and sort.
use super::{inline, prepaid, small_page};
use crate::{allocation, paired_bench::compare};
use kasumi_types::ErrorCode;
use std::sync::Arc;

// SAFETY: Both regenerated C exports are total on unsigned 64-bit inputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_7request_within(cost: u64, budget: u64) -> u8;
    safe fn makoto_6kasumi_7request_small_page(ids: u64) -> u8;
}

fn quote(n: usize, allowance: u64, rust: bool) -> Result<bool, ErrorCode> {
    let bytes = allocation::vec_bytes::<&Arc<str>>(n).map_err(|e| e.code)?;
    Ok(prepaid(bytes, allowance, rust))
}

#[test]
fn page_decisions_keep_full_width_and_both_equalities() {
    let words = || (0u64..=64).chain([8255, 8256, 8257, 1 << 32, 1 << 63, u64::MAX - 1, u64::MAX]);
    for bytes in words() {
        for allowance in words() {
            let tag = u8::from(bytes <= allowance);
            assert_eq!(
                inline::makoto_6kasumi_7request_within(bytes, allowance),
                tag
            );
            assert_eq!(makoto_6kasumi_7request_within(bytes, allowance), tag);
            assert_eq!(prepaid(bytes, allowance, false), tag == 1);
        }
    }
    for n in (0usize..=2049).chain([1 << 32, 1 << 63, usize::MAX]) {
        let tag = u8::from(n <= 1024);
        assert_eq!(inline::makoto_6kasumi_7request_small_page(n as u64), tag);
        assert_eq!(makoto_6kasumi_7request_small_page(n as u64), tag);
        assert_eq!(small_page(n, false), tag == 1);
    }
    // Independently compute the charge in a wider type. Large counts
    // exercise the quote only, without attempting any allocation.
    for shift in 0..usize::BITS {
        let base = 1usize << shift;
        for n in [base - 1, base, base + 1] {
            let bytes = if n == 0 {
                0
            } else {
                (8 * n as u128).next_power_of_two() + 64
            };
            let limit = u64::try_from(bytes).unwrap_or(u64::MAX);
            for allowance in [0, limit.saturating_sub(1), limit, u64::MAX] {
                let expected = u64::try_from(bytes)
                    .map(|required| required <= allowance)
                    .map_err(|_| ErrorCode::ResourceExhausted);
                assert_eq!(quote(n, allowance, false), expected);
                assert_eq!(quote(n, allowance, true), expected);
            }
        }
    }
}

fn cases<T: Copy>(pool: [T; 8], index: usize) -> Vec<T> {
    (0usize..4096)
        .map(|i| {
            pool.get(index)
                .copied()
                .unwrap_or_else(|| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
        })
        .collect()
}

#[test]
#[ignore = "paired release-mode prepaid bytes and ordered sort threshold"]
fn bench_makoto_runpage_steps() {
    let budgets = [
        (0, 0),
        (8256, 0),
        (8256, 8255),
        (8256, 8256),
        (u64::MAX, u64::MAX - 1),
        (1 << 63, u64::MAX),
        (72, 136),
        (72, 0),
    ];
    for (name, index) in [
        ("empty", 0),
        ("zero", 1),
        ("short", 2),
        ("exact", 3),
        ("wide", 4),
        ("mixed", 8),
    ] {
        let inputs = cases(budgets, index);
        compare(
            &format!("runpage_prepaid_{name}"),
            &inputs,
            32,
            |&(bytes, allowance)| prepaid(bytes, allowance, false),
            |&(bytes, allowance)| prepaid(bytes, allowance, true),
        );
        compare(
            &format!("runpage_c_prepaid_{name}"),
            &inputs,
            32,
            |&(bytes, allowance)| makoto_6kasumi_7request_within(bytes, allowance),
            |&(bytes, allowance)| u8::from(bytes <= allowance),
        );
    }
    let sizes = [0, 1023, 1024, 1025, usize::MAX, 1, 2048, 1 << 32];
    for (name, index) in [
        ("empty", 0),
        ("below", 1),
        ("equal", 2),
        ("above", 3),
        ("wide", 4),
        ("mixed", 8),
    ] {
        let inputs = cases(sizes, index);
        compare(
            &format!("runpage_sort_{name}"),
            &inputs,
            32,
            |&n| small_page(n, false),
            |&n| small_page(n, true),
        );
        compare(
            &format!("runpage_c_sort_{name}"),
            &inputs,
            32,
            |&n| makoto_6kasumi_7request_small_page(n as u64),
            |&n| u8::from(n <= 1024),
        );
    }
}

#[test]
#[ignore = "paired release-mode workspace quote through page admission"]
fn bench_makoto_runpage_quote() {
    let sizes = [
        (0, 0),
        (1024, 8255),
        (1024, 8256),
        (1025, 8256),
        (1 << 60, (1 << 63) + 64),
        ((1 << 60) + 1, u64::MAX),
        (usize::MAX, u64::MAX),
        (1025, 16448),
    ];
    for (name, index) in [
        ("empty", 0),
        ("short", 1),
        ("exact", 2),
        ("rounded", 3),
        ("last", 4),
        ("power", 5),
        ("multiply", 6),
        ("mixed", 8),
    ] {
        let inputs = cases(sizes, index);
        compare(
            &format!("runpage_quote_{name}"),
            &inputs,
            1,
            |&(n, allowance)| quote(n, allowance, false),
            |&(n, allowance)| quote(n, allowance, true),
        );
    }
}
