//! Isolate the width decision while keeping admission and word order fixed.
use super::{Posting, ShortId, contains_with, eligibility::exact};
use crate::paired_bench::compare;
use equivalent::{Comparable, Equivalent};
use std::sync::Arc;

// SAFETY: The generated exact predicate accepts any pair of unsigned words.
unsafe extern "C" {
    safe fn makoto_6kasumi_11eligibility_exact(width: u64, expected: u64) -> u8;
}

#[test]
fn short_membership_distinguishes_zero_padded_prefixes() {
    // Every admitted all-zero ID has the same two words. Only checking
    // widths can distinguish them from one another in a tree lookup.
    let mut ids: Vec<Arc<str>> = (0..=17).map(|n| "\0".repeat(n).into()).collect();
    ids.extend(["éø🗾", "éø🗾\0", "éø🗾\0a", "éø🗾\0b"].map(Arc::from));
    let postings = [
        Posting::One(ids[8].clone()),
        Posting::Many(ids.iter().step_by(2).cloned().collect()),
        Posting::Many(ids.iter().skip(1).step_by(2).cloned().collect()),
    ];
    for id in &ids {
        let text = id.to_string();
        let key = ShortId::<false, false>::new(&text);
        assert_eq!(key.is_some(), (8..=16).contains(&text.len()));
        if let Some(key) = key {
            for owner in &ids {
                assert_eq!(key.compare(owner), text.as_str().cmp(owner));
                assert_eq!(key.equivalent(owner), text.as_str() == owner.as_ref());
            }
        }
        for posting in &postings {
            let expected = posting.contains(&text);
            assert_eq!(contains_with::<false, false>(posting, &text), expected);
            assert_eq!(contains_with::<false, true>(posting, &text), expected);
            assert_eq!(contains_with::<true, true>(posting, &text), expected);
        }
    }
}

fn run(timed: bool) {
    enum Owner {
        Same,
        Fixed(usize),
        Mixed,
    }
    for (name, min, max, owner) in [
        ("eight", 8, 8, Owner::Same),
        ("overlap", 9, 15, Owner::Same),
        ("sixteen", 16, 16, Owner::Same),
        ("short", 8, 16, Owner::Fixed(7)),
        ("long", 8, 16, Owner::Fixed(17)),
        ("mixed", 8, 16, Owner::Mixed),
    ] {
        let samples: Vec<_> = (0usize..1024)
            .map(|i| {
                let seed = i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let width = min + i % (max - min + 1);
                let n = match owner {
                    Owner::Same => width,
                    Owner::Fixed(n) => n,
                    Owner::Mixed => {
                        [width, 7, width, 17, width, width - 1, width, width + 1][seed >> 61]
                    }
                };
                let mut text = format!("{seed:016x}\0");
                let mut other = text[..n].to_owned();
                text.truncate(width);
                match i % 4 {
                    0 => {} // Equality or a proper prefix.
                    1 => other.replace_range(..1, "\0"),
                    // At equal widths above eight, only the last word differs.
                    2 => other.replace_range(n - 1.., "z"),
                    3 => other.replace_range(n - 1.., "\0"),
                    _ => unreachable!(),
                }
                (text, Arc::<str>::from(other))
            })
            .collect();
        let widths: Vec<_> = samples
            .iter()
            .map(|(text, owner)| (owner.len(), text.len()))
            .collect();
        let probes: Vec<_> = samples
            .iter()
            .map(|(text, owner)| {
                let m = ShortId::<false, false>::new(text).unwrap();
                let r = ShortId::<false, true>::new(text).unwrap();
                let expected = text.as_str().cmp(owner);
                assert_eq!(m.compare(owner), expected, "{name}");
                assert_eq!(r.compare(owner), expected, "{name}");
                (m, r, owner)
            })
            .collect();
        if timed {
            let rust = |&(width, expected): &(usize, usize)| exact::<true>(width, expected);
            compare(
                &format!("short_exact_{name}"),
                &widths,
                64,
                |&(width, expected)| exact::<false>(width, expected),
                rust,
            );
            compare(
                &format!("short_c_exact_{name}"),
                &widths,
                64,
                |&(width, expected)| {
                    makoto_6kasumi_11eligibility_exact(width as u64, expected as u64) == 1
                },
                rust,
            );
            compare(
                &format!("short_compare_{name}"),
                &probes,
                64,
                |(m, _, owner)| m.compare(owner),
                |(_, r, owner)| r.compare(owner),
            );
        }
    }
}

#[test]
fn short_width_gate_preserves_prepared_key_order() {
    run(false);
}

#[test]
#[ignore = "paired release-mode ShortId width checks, C controls and prepared comparisons"]
fn bench_makoto_short_kernels() {
    run(true);
}
