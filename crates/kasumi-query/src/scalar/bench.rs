//! Measure recognition separately from BigDecimal construction and fallback.
use super::*;
use crate::paired_bench::compare;

fn c_decimal(text: &str) -> Result<BigDecimal> {
    match makoto::c_short_parts(text) {
        Some((coefficient, scale)) => Ok(BigDecimal::new(BigInt::from(coefficient), scale)),
        None => parse_decimal(text),
    }
}

#[test]
#[ignore = "paired release-mode decimal benchmark"]
fn bench_makoto_decimal() {
    let mut short = Vec::new();
    let mut fallback = Vec::new();
    let mut reject = Vec::new();
    for i in 0..1000 {
        let n = (i * 31_337 + 101) % 1_000_000;
        short.push(match i % 8 {
            0 => n.to_string(),
            1 => format!("-{n}"),
            2 => format!("{}.{:02}", n / 100, n % 100),
            3 => format!("-{}.{:02}", n / 100, n % 100),
            4 => format!("0.{n:06}"),
            5 => format!("{n}.0000"),
            6 => format!("{n:06}000000"),
            _ => format!("-123456789012.{n:06}"),
        });
        fallback.push(match i % 4 {
            0 => format!("{n}e-7"),
            1 => format!("-{n}.73E+14"),
            2 => format!("123456789012345678{n:06}"),
            _ => format!("-0.{n:06}123456789012345678"),
        });
        let rejected = match i % 4 {
            0 => format!("{n}{}", "0".repeat(256)),
            1 => format!("{n}{}", "0".repeat(100)),
            2 => format!("{n}e+12x"),
            _ => format!("{n}e-1001"),
        };
        assert_eq!(rust_limits(&rejected), (i % 4 + 1) as u32);
        reject.push(rejected);
    }
    // Direct status comparisons include no error or BigDecimal allocations.
    for (name, inputs) in [
        ("limits_short", &short),
        ("limits_fallback", &fallback),
        ("limits_reject", &reject),
    ] {
        compare(name, inputs, 32, |s| limits(s), |s| rust_limits(s));
    }
    // Spread 100 general parses across 1,000 inputs, using all four forms.
    let mixed: Vec<_> = (0..1000)
        .map(|i| {
            if i * 37 % 1000 < 100 {
                fallback[i].clone()
            } else {
                short[i].clone()
            }
        })
        .collect();
    for (label, inputs, hits) in [
        ("short", short, 1000),
        ("mixed", mixed, 900),
        ("fallback", fallback, 0),
    ] {
        assert_eq!(
            inputs
                .iter()
                .filter(|s| rust_short_parts(s).is_some())
                .count(),
            hits
        );
        compare(
            &format!("parts_{label}"),
            &inputs,
            64,
            |s| short_parts(s),
            |s| rust_short_parts(s),
        );
        compare(
            &format!("parts_c_{label}"),
            &inputs,
            64,
            |s| makoto::c_short_parts(s),
            |s| rust_short_parts(s),
        );
        // BigDecimal equality alone can hide a different normalized scale.
        compare(
            &format!("decimal_{label}"),
            &inputs,
            8,
            |s| decimal(s).unwrap().into_bigint_and_scale(),
            |s| rust_decimal(s).unwrap().into_bigint_and_scale(),
        );
        compare(
            &format!("decimal_c_{label}"),
            &inputs,
            8,
            |s| c_decimal(s).unwrap().into_bigint_and_scale(),
            |s| rust_decimal(s).unwrap().into_bigint_and_scale(),
        );
    }
}
