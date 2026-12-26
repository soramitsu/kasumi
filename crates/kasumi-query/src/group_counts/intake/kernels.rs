//! Raw operand bounds and dictionary eligibility before posting lookup.
use super::{ScalarType, accepts, inline, raw};
use crate::paired_bench::compare;
use ScalarType::*;

// SAFETY: Regeneration checks the C signatures. All arguments are by value.
unsafe extern "C" {
    safe fn makoto_6kasumi_6intake_operands(n: u64) -> u8;
    safe fn makoto_6kasumi_6intake_dictionary(values: u64, array: u8, rows: u64) -> u8;
}

#[test]
fn operand_and_dictionary_limits_cover_the_fixed_arrays() {
    let words = || (0..=16usize).chain([1 << 32, 1 << 63, usize::MAX]);
    for n in words() {
        let tag = u8::from(raw::<true>(n));
        assert_eq!(raw::<false>(n) as u8, tag);
        assert_eq!(inline::makoto_6kasumi_6intake_operands(n as u64), tag);
        assert_eq!(makoto_6kasumi_6intake_operands(n as u64), tag);
        for rows in words() {
            for kind in [String, Number, Boolean, Decimal, StringArray, NumberArray] {
                assert_eq!(
                    accepts::<false>(n, kind, rows),
                    accepts::<true>(n, kind, rows)
                );
            }
            for flag in 0..=u8::MAX {
                let tag = u8::from((1..=8).contains(&n) && flag == 0 && rows > 0);
                assert_eq!(
                    inline::makoto_6kasumi_6intake_dictionary(n as u64, flag, rows as u64),
                    tag
                );
                assert_eq!(
                    makoto_6kasumi_6intake_dictionary(n as u64, flag, rows as u64),
                    tag
                );
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode IN eligibility checks"]
fn bench_makoto_intake_kernels() {
    let mix = |i: usize| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61;
    for (name, n) in [
        ("one", 1),
        ("two", 2),
        ("eight", 8),
        ("nine", 9),
        ("mixed", 0),
    ] {
        let inputs: Vec<_> = (0..4096)
            .map(|i| {
                if n == 0 {
                    [0, 1, 2, 3, 6, 8, 9, usize::MAX][mix(i)]
                } else {
                    n
                }
            })
            .collect();
        let rust = |&n: &usize| raw::<true>(n);
        compare(
            &format!("intake_operands_{name}"),
            &inputs,
            32,
            |&n| raw::<false>(n),
            rust,
        );
        compare(
            &format!("intake_c_operands_{name}"),
            &inputs,
            32,
            |&n| makoto_6kasumi_6intake_operands(n as u64) == 1,
            rust,
        );
    }
    let cases = [
        ("zero", 0, String, 4096),
        ("one", 1, Number, 4096),
        ("eight", 8, String, 4096),
        ("nine", 9, Decimal, 4096),
        ("string_array", 8, StringArray, 4096),
        ("number_array", 2, NumberArray, 4096),
        ("no_ids", 8, Boolean, 0),
        ("mixed", 4, Boolean, 1),
    ];
    for (name, values, kind, rows) in cases {
        let inputs: Vec<_> = (0..4096)
            .map(|i| {
                if name == "mixed" {
                    let (_, v, k, r) = cases[mix(i)];
                    (v, k, r)
                } else {
                    (values, kind, rows)
                }
            })
            .collect();
        let rust = |&(v, k, r): &_| accepts::<true>(v, k, r);
        compare(
            &format!("intake_dictionary_{name}"),
            &inputs,
            32,
            |&(v, k, r)| accepts::<false>(v, k, r),
            rust,
        );
        compare(
            &format!("intake_c_dictionary_{name}"),
            &inputs,
            32,
            |&(v, k, r)| {
                let array = matches!(k, StringArray | NumberArray);
                makoto_6kasumi_6intake_dictionary(v as u64, array as u8, r as u64) == 1
            },
            rust,
        );
    }
}
