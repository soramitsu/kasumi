//! Exercise the same u64 operations as the posting collector. The C histogram
//! export saturates, so only the inline checked entry can stand in for Rust's
//! checked_add on both sides of the overflow boundary.
use super::{Accumulator, MAX_STRINGS, StringBins, Value, add_count, histogram};
use crate::paired_bench::compare;
use kasumi_types::ErrorCode;
use serde_json::json;

const MAX: u64 = u64::MAX;

fn aliases<const N: usize>(words: [u64; N], amount: u64, rust: bool) -> ([u64; N], bool) {
    let mut values = words.map(Accumulator::Count);
    let failed = add_count(&mut values, amount, rust).is_err();
    let counts = values.map(|value| match value {
        Accumulator::Count(n) => n,
        _ => unreachable!(),
    });
    (counts, failed)
}

#[test]
fn checked_counts_commit_only_before_the_first_overflow() {
    for rust in [false, true] {
        assert_eq!(aliases([], MAX, rust), ([], false));
        for x in (0..=32).chain([1 << 32, 1 << 63, MAX - 1, MAX]) {
            if x < MAX {
                assert_eq!(histogram::bin_increment(x, rust), x + 1);
            }
            for y in [0, 1, 17, 1 << 32, 1 << 63, MAX - x, MAX] {
                let expected = u64::try_from(u128::from(x) + u128::from(y)).ok();
                assert_eq!(histogram::checked_add_u64(x, y, rust), expected);
                assert_eq!(
                    aliases([x], y, rust),
                    ([expected.unwrap_or(x)], expected.is_none())
                );
            }
        }
        for amount in [1, 17, 1 << 63, MAX] {
            for fail_at in 0..8 {
                let mut words = [MAX - amount; 8];
                words[fail_at] += 1;
                let mut values = words.map(Accumulator::Count);
                let error = add_count(&mut values, amount, rust).unwrap_err();
                assert_eq!(error.code, ErrorCode::ResourceExhausted);
                assert_eq!(error.message, "count overflow");
                for (i, value) in values.iter().enumerate() {
                    let Accumulator::Count(actual) = value else {
                        unreachable!()
                    };
                    assert_eq!(*actual, if i < fail_at { MAX } else { words[i] });
                }
            }
        }
    }
}

fn bins(rust: bool) -> StringBins<'static> {
    let mut names = [""; MAX_STRINGS];
    names[..4].copy_from_slice(&["", "apple", "pear", "東京"]);
    StringBins {
        names,
        len: 4,
        counts: [0; MAX_STRINGS + 2],
        rust_bin: rust,
    }
}

#[test]
fn record_updates_only_known_slots_before_deciding_admission() {
    for rust in [false, true] {
        for ranked in [false, true] {
            let mut bins = bins(rust);
            let mut expected = bins.counts;
            for (raw, slot) in [
                (Some(json!("")), 0),
                (Some(json!("東京")), 3),
                (None, MAX_STRINGS),
                (Some(Value::Null), MAX_STRINGS + 1),
            ] {
                for before in [0, 1, 1 << 32, MAX - 1] {
                    bins.counts[slot] = before;
                    expected[slot] = before + 1;
                    assert_eq!(
                        bins.record(raw.as_ref(), ranked),
                        before != 0 || (ranked && slot < MAX_STRINGS)
                    );
                    assert_eq!(bins.counts, expected);
                }
            }
            for raw in [
                json!("absent"),
                json!(0),
                json!(false),
                json!([]),
                json!({}),
            ] {
                assert!(!bins.record(Some(&raw), ranked));
                assert_eq!(bins.counts, expected);
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode u64 bin increments and checked contributions"]
fn bench_makoto_totals_words() {
    let cases = [
        (0, 0),
        (42, 17),
        (1 << 63, 1 << 32),
        (MAX - 17, 17),
        (MAX - 16, 17),
        (MAX - 1, 1),
        (0, MAX),
        (1, MAX),
    ];
    for (index, name) in ["zero", "ordinary", "wide", "limit", "overflow", "mixed"]
        .into_iter()
        .enumerate()
    {
        let inputs: Vec<_> = (0usize..4096)
            .map(|i| {
                cases[if name == "mixed" {
                    i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61
                } else {
                    index
                }]
            })
            .collect();
        compare(
            &format!("totals_checked_{name}"),
            &inputs,
            32,
            |&(x, y)| histogram::checked_add_u64(x, y, false),
            |&(x, y)| histogram::checked_add_u64(x, y, true),
        );
        if !matches!(name, "overflow" | "wide") {
            let words: Vec<_> = inputs
                .iter()
                .map(|&(n, _)| if name == "limit" { MAX - 1 } else { n })
                .collect();
            compare(
                &format!("totals_increment_{name}"),
                &words,
                32,
                |&n| histogram::bin_increment(n, false),
                |&n| histogram::bin_increment(n, true),
            );
        }
    }
}

#[test]
#[ignore = "paired release-mode alias updates and error propagation"]
fn bench_makoto_totals_aliases() {
    fn measure<const N: usize>(name: &str, words: [u64; N], amount: u64) {
        compare(
            &format!("totals_alias_{name}"),
            &[(words, amount)],
            4096,
            |&(w, n)| aliases(w, n, false),
            |&(w, n)| aliases(w, n, true),
        );
    }
    measure("single", [32], 1);
    measure("four", [1; 4], 7);
    measure("eight", [17; 8], 256);
    measure("zero", [MAX; 8], 0);
    measure("limit", [MAX - 256; 8], 256);
    for (name, pos) in [("first", 0), ("middle", 4), ("last", 7)] {
        let mut words = [17; 8];
        words[pos] = MAX;
        measure(name, words, 1);
    }
}

#[test]
#[ignore = "paired release-mode string bin updates and admission decisions"]
fn bench_makoto_totals_record() {
    let pool = [
        Some(json!("pear")),
        None,
        Some(Value::Null),
        Some(json!("absent")),
        Some(json!("apple")),
        Some(json!("東京")),
        Some(json!("")),
        Some(json!(false)),
    ];
    for (index, name) in ["string", "missing", "null", "unknown", "mixed"]
        .into_iter()
        .enumerate()
    {
        let inputs: [_; 64] =
            std::array::from_fn(|i| pool[if name == "mixed" { i % 8 } else { index }].as_ref());
        for (order, ranked) in [("plain", false), ("ranked", true)] {
            let run = |rows: &[Option<&Value>; 64], rust| {
                let mut bins = bins(rust);
                let mut deferred = 0u64;
                for raw in rows {
                    deferred = (deferred << 1) | u64::from(bins.record(*raw, ranked));
                }
                (bins.counts, deferred)
            };
            compare(
                &format!("totals_record_{order}_{name}"),
                &[inputs],
                256,
                |rows| run(rows, false),
                |rows| run(rows, true),
            );
        }
    }
}
