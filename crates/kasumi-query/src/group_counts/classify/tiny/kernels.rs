//! Measure the three length checks separately from packing and comparing IDs.
use super::super::eligibility::exact;
use super::{admit, fixed, inline};
use crate::paired_bench::compare;

// SAFETY: All three generated functions are total on unsigned words.
unsafe extern "C" {
    safe fn makoto_6kasumi_4tiny_admit(width: u64) -> u8;
    safe fn makoto_6kasumi_11eligibility_exact(width: u64, expected: u64) -> u8;
    safe fn makoto_6kasumi_4tiny_fixed(width: u64, owner: u64, expected: u64) -> u8;
}

#[test]
fn tiny_exports_agree_at_every_short_width_and_unsigned_boundaries() {
    let widths = || {
        (0usize..=16).chain([
            255,
            1 << 32,
            (1 << 63) - 1,
            1 << 63,
            usize::MAX - 1,
            usize::MAX,
        ])
    };
    for width in widths() {
        let a = width as u64;
        let tiny = width < 8;
        assert_eq!(admit::<true>(width), tiny);
        assert_eq!(admit::<false>(width), tiny);
        assert_eq!(inline::makoto_6kasumi_4tiny_admit(a), u8::from(tiny));
        assert_eq!(makoto_6kasumi_4tiny_admit(a), u8::from(tiny));
        for owner in widths() {
            let b = owner as u64;
            let same = width == owner;
            assert_eq!(exact::<true>(width, owner), same);
            assert_eq!(exact::<false>(width, owner), same);
            assert_eq!(makoto_6kasumi_11eligibility_exact(a, b), u8::from(same));
            for expected in widths() {
                let c = expected as u64;
                let hit = same && width == expected;
                assert_eq!(fixed::<true>(width, owner, expected), hit);
                assert_eq!(fixed::<false>(width, owner, expected), hit);
                assert_eq!(inline::makoto_6kasumi_4tiny_fixed(a, b, c), u8::from(hit));
                assert_eq!(makoto_6kasumi_4tiny_fixed(a, b, c), u8::from(hit));
            }
        }
    }
}

fn sweep<T: Copy>(
    decision: &str,
    names: &[&str],
    pool: [T; 8],
    rust: impl Fn(&T) -> bool,
    inline: impl Fn(&T) -> bool,
    c: impl Fn(&T) -> bool,
) {
    let run = |name: &str, cases: &[T]| {
        compare(
            &format!("tiny_{decision}_{name}"),
            cases,
            32,
            &inline,
            &rust,
        );
        compare(&format!("tiny_c_{decision}_{name}"), cases, 32, &c, &rust);
    };
    // Keep the fixed and mixed inputs on the heap. A fixed-width batch
    // of three usize values per sample occupies 96 KiB.
    #[allow(clippy::useless_vec)]
    for (i, name) in names.iter().enumerate() {
        run(name, &vec![pool[i]; 4096]);
    }
    let mixed: Vec<_> = (0usize..4096)
        .map(|i| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
        .collect();
    run("mixed", &mixed);
}

#[test]
#[ignore = "paired release-mode tiny ID decisions, including C controls"]
fn bench_makoto_tiny_kernels() {
    sweep(
        "admit",
        &["empty", "seven", "eight"],
        [0, 7, 8, 1, 3, 4, 6, usize::MAX],
        |&width| admit::<true>(width),
        |&width| admit::<false>(width),
        |&width| makoto_6kasumi_4tiny_admit(width as u64) == 1,
    );
    sweep(
        "exact",
        &["empty", "equal", "short", "long"],
        [
            (0, 0),
            (7, 7),
            (7, 6),
            (7, 8),
            (1, 1),
            (3, 3),
            (4, 5),
            (0, usize::MAX),
        ],
        |&(width, owner)| exact::<true>(width, owner),
        |&(width, owner)| exact::<false>(width, owner),
        |&(width, owner)| makoto_6kasumi_11eligibility_exact(width as u64, owner as u64) == 1,
    );
    sweep(
        "fixed",
        &["hit", "candidate", "owner", "both"],
        [
            (7, 7, 7),
            (6, 7, 7),
            (7, 8, 7),
            (6, 6, 7),
            (4, 4, 4),
            (5, 5, 5),
            (6, 6, 6),
            (0, usize::MAX, 4),
        ],
        |&(width, owner, expected)| fixed::<true>(width, owner, expected),
        |&(width, owner, expected)| fixed::<false>(width, owner, expected),
        |&(width, owner, expected)| {
            makoto_6kasumi_4tiny_fixed(width as u64, owner as u64, expected as u64) == 1
        },
    );
}
