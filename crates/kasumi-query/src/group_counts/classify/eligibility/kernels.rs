//! Compare the per-key checks before the classifier loads a word.
use super::{exact, fits, inline};
use crate::paired_bench::compare;

// SAFETY: Both generated functions are total on two unsigned words.
unsafe extern "C" {
    safe fn makoto_6kasumi_11eligibility_exact(width: u64, expected: u64) -> u8;
    safe fn makoto_6kasumi_11eligibility_fits(width: u64, offset: u64) -> u8;
}

#[test]
fn eligibility_exports_handle_full_width_and_wrapping_endpoints() {
    let values = || {
        (0usize..=33)
            .chain([1 << 32, (1 << 63) - 1, 1 << 63])
            .chain(usize::MAX - 16..=usize::MAX)
    };
    for width in values() {
        for other in values() {
            let (a, b) = (width as u64, other as u64);
            let equal = width == other;
            assert_eq!(exact::<true>(width, other), equal);
            assert_eq!(exact::<false>(width, other), equal);
            assert_eq!(
                inline::makoto_6kasumi_11eligibility_exact(a, b),
                u8::from(equal)
            );
            assert_eq!(makoto_6kasumi_11eligibility_exact(a, b), u8::from(equal));

            // Independent of the guarded subtraction in the Makoto source.
            let room = other.checked_add(8).is_some_and(|end| end <= width);
            assert_eq!(fits::<true>(width, other), room);
            assert_eq!(fits::<false>(width, other), room);
            assert_eq!(
                inline::makoto_6kasumi_11eligibility_fits(a, b),
                u8::from(room)
            );
            assert_eq!(makoto_6kasumi_11eligibility_fits(a, b), u8::from(room));
        }
    }
}

fn sweep(names: &[&str], pool: [(usize, usize); 8], mut run: impl FnMut(&str, &[(usize, usize)])) {
    for (i, name) in names.iter().enumerate() {
        run(name, &vec![pool[i]; 4096]);
    }
    let mixed: Vec<_> = (0usize..4096)
        .map(|i| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
        .collect();
    run("mixed", &mixed);
}

#[test]
#[ignore = "paired release-mode suffix and prefix word eligibility, including C controls"]
fn bench_makoto_eligibility_kernels() {
    sweep(
        &["below", "equal", "above"],
        [
            (15, 16),
            (16, 16),
            (17, 16),
            (8, 8),
            (0, 8),
            (64, 64),
            (256, 16),
            (usize::MAX, usize::MAX),
        ],
        |name, cases| {
            let rust = |&(width, expected): &(usize, usize)| exact::<true>(width, expected);
            compare(
                &format!("eligibility_exact_{name}"),
                cases,
                32,
                |&(width, expected)| exact::<false>(width, expected),
                rust,
            );
            compare(
                &format!("eligibility_c_exact_{name}"),
                cases,
                32,
                |&(width, expected)| {
                    makoto_6kasumi_11eligibility_exact(width as u64, expected as u64) == 1
                },
                rust,
            );
        },
    );
    sweep(
        &["past", "short", "exact", "long"],
        [
            (7, 8),
            (15, 8),
            (16, 8),
            (17, 8),
            (8, 0),
            (8, 8),
            (usize::MAX, usize::MAX - 7),
            (usize::MAX, usize::MAX - 8),
        ],
        |name, cases| {
            let rust = |&(width, offset): &(usize, usize)| fits::<true>(width, offset);
            compare(
                &format!("eligibility_fits_{name}"),
                cases,
                32,
                |&(width, offset)| fits::<false>(width, offset),
                rust,
            );
            compare(
                &format!("eligibility_c_fits_{name}"),
                cases,
                32,
                |&(width, offset)| {
                    makoto_6kasumi_11eligibility_fits(width as u64, offset as u64) == 1
                },
                rust,
            );
        },
    );
}
