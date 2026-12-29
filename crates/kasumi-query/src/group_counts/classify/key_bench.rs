//! Compare one prepared probe with an independently owned posting key.
use super::*;
use crate::paired_bench::compare;
use equivalent::Comparable;

type Sample = (String, Arc<str>);

fn check<'a, M: Comparable<Arc<str>>, R: Comparable<Arc<str>>>(
    label: &str,
    samples: &'a [Sample],
    timed: bool,
    makoto: impl Fn(&'a str) -> Option<M>,
    rust: impl Fn(&'a str) -> Option<R>,
) {
    let probes: Vec<_> = samples
        .iter()
        .map(|(text, owner)| {
            let m = makoto(text).unwrap();
            let r = rust(text).unwrap();
            let expected = text.as_str().cmp(owner.as_ref());
            assert_eq!(m.compare(owner), expected, "{label}: {text:?} vs {owner:?}");
            assert_eq!(r.compare(owner), expected, "{label}: {text:?} vs {owner:?}");
            assert_eq!(m.equivalent(owner), expected.is_eq());
            assert_eq!(r.equivalent(owner), expected.is_eq());
            (m, r, owner)
        })
        .collect();
    if timed {
        compare(
            &format!("word_key_{label}"),
            &probes,
            64,
            |(m, _, owner)| m.compare(owner),
            |(_, r, owner)| r.compare(owner),
        );
    }
}

fn keys(low: usize, high: usize, mismatch: bool) -> Vec<Sample> {
    let widths = high - low + 1;
    (0..1024)
        .map(|j| {
            let i = (j * 4051) % 1024;
            let n = low + (i / 8) % widths;
            let mut text = format!("{:016x}", (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            text.truncate(n);
            let mut other = text.clone();
            match i % 8 {
                0 if n >= 2 => {
                    text.replace_range(..2, "è");
                    other.replace_range(..2, "é");
                }
                1 if n >= 2 => {
                    // The first byte must win even when the last disagrees.
                    other.replace_range(..1, "z");
                    other.replace_range(n - 1.., "\0");
                }
                2 if n > 0 => other.replace_range(..1, "\0"),
                3 if n > 0 => other.replace_range(n - 1.., "z"),
                4 if n > 0 => other.replace_range(n - 1.., "\0"),
                5 if n > 0 => {
                    // Move the sole difference across every byte of this width.
                    let byte = (i / 8 / widths) % n;
                    other.replace_range(byte..=byte, "z");
                }
                _ => {}
            }
            if mismatch {
                other.push('\0');
            }
            (text, other.into())
        })
        .collect()
}

fn fixed<const N: usize>(timed: bool) {
    check(
        &format!("fixed{N}"),
        &keys(N, N, false),
        timed,
        FixedTiny::<N, false>::new,
        FixedTiny::<N, true>::new,
    );
}

const STEM: &str = "tenant/東京/";

fn interval(tail: &str) -> Vec<Sample> {
    // Every key shares the first byte of è, é and ê. Start the word
    // inside that character, then include exactly seven ASCII digits.
    (0..1024)
        .map(|i| {
            let text = format!("{STEM}é{i:07}{tail}");
            let owner = match i % 8 {
                0 => format!("{STEM}è{i:07}{tail}"),
                1 => format!("{STEM}ê{i:07}{tail}"),
                2 => format!("{STEM}é"),
                3 => format!("{text}\0"),
                4 => format!("{STEM}é{i:07}/other"),
                5 => format!("{STEM}é{:07}{tail}", i + 1),
                _ => text.clone(),
            };
            (text, owner.into())
        })
        .collect()
}

fn run(timed: bool) {
    check(
        "tiny",
        &keys(0, 7, false),
        timed,
        TinyId::<false>::new,
        TinyId::<true>::new,
    );
    fixed::<4>(timed);
    fixed::<5>(timed);
    fixed::<6>(timed);
    fixed::<7>(timed);
    for (label, low, high, mismatch) in [
        ("short8", 8, 8, false),
        ("overlap", 9, 15, false),
        ("short16", 16, 16, false),
        ("mismatch", 8, 16, true),
    ] {
        check(
            label,
            &keys(low, high, mismatch),
            timed,
            ShortId::<false>::new,
            ShortId::<true>::new,
        );
    }
    let offset = STEM.len() + 1;
    check(
        "suffix",
        &interval(""),
        timed,
        |s| SuffixId::<false>::new(s, offset + 8),
        |s| SuffixId::<true>::new(s, offset + 8),
    );
    check(
        "prefix",
        &interval("/orders"),
        timed,
        |s| PrefixId::<false>::new(s, offset),
        |s| PrefixId::<true>::new(s, offset),
    );
}

#[test]
fn prepared_keys_match_string_order() {
    run(false);
}

#[test]
#[ignore = "paired release-mode classifier key comparisons"]
fn bench_makoto_word_keys() {
    run(true);
}
