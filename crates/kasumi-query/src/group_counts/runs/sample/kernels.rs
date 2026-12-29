use super::{Sample, advance, filled, start};
use crate::paired_bench::{CountSample, Counts, compare};

// SAFETY: The checked exports are total over their fixed-width inputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_6sample_start(matched: u64) -> u8;
    safe fn makoto_6kasumi_6sample_record(len: u64, run: u64) -> u64;
    safe fn makoto_6kasumi_6sample_full(len: u64) -> u8;
}

#[test]
fn sample_boundaries_and_every_first_hit_agree() {
    for n in (0..=16).chain([usize::MAX - 1, usize::MAX]) {
        for rust in [false, true] {
            assert_eq!(start(n, rust), n > 8);
            assert_eq!(filled(n, rust), n == 8);
            assert_eq!(makoto_6kasumi_6sample_start(n as u64), u8::from(n > 8));
            assert_eq!(makoto_6kasumi_6sample_full(n as u64), u8::from(n == 8));
            for run in [0, 1, 2, 3, u64::MAX] {
                let expected = if n < 8 && run <= 1 { n + 1 } else { 0 };
                assert_eq!(advance(n, run, rust), expected);
                assert_eq!(
                    makoto_6kasumi_6sample_record(n as u64, run),
                    expected as u64
                );
            }
        }
        for selector in [Counts, CountSample] {
            for rust in [false, true] {
                selector.with_rust(rust, || {
                    // Compare all prefixes against the original sampling loop.
                    for bits in 0u16..256 {
                        let mut sample = Sample::new(n);
                        let mut sampling = n > 8;
                        let mut saved = 0;
                        for i in 0..16 {
                            let run = if bits & (1 << i) == 0 { 1 } else { 2 };
                            let mut expected = None;
                            if sampling {
                                if run > 1 {
                                    sampling = false;
                                } else {
                                    expected = Some(saved);
                                    saved += 1;
                                }
                            }
                            assert_eq!(sample.record(run), expected);
                            assert_eq!(sample.full(), saved == 8);
                            if saved == 8 {
                                break;
                            }
                        }
                    }
                });
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode sample admission, singleton and fallback decisions"]
fn bench_makoto_sample_steps() {
    let pool = [
        (7usize, 0usize, 1u64),
        (8, 7, 1),
        (9, 7, 2),
        (256, 3, 1),
        (0, 0, 2),
        (1, 6, 1),
        (10, 5, u64::MAX),
        (usize::MAX, 1, 1),
    ];
    for (name, index) in [("seven", 0), ("eight", 1), ("nine", 2), ("mixed", 8)] {
        let rows: Vec<_> = (0usize..4096)
            .map(|i| {
                pool.get(index)
                    .copied()
                    .unwrap_or_else(|| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
            })
            .collect();
        let sizes: Vec<_> = rows.iter().map(|&(n, _, _)| n).collect();
        let runs: Vec<_> = rows.iter().map(|&(_, len, run)| (len, run)).collect();
        let begin = |&n: &usize| start(n, true);
        let record = |&(len, run): &(usize, u64)| advance(len, run, true);
        let full = |&n: &usize| filled(n, true);
        compare(
            &format!("sample_start_{name}"),
            &sizes,
            32,
            |&n| start(n, false),
            begin,
        );
        compare(
            &format!("sample_record_{name}"),
            &runs,
            32,
            |&(len, run)| advance(len, run, false),
            record,
        );
        compare(
            &format!("sample_full_{name}"),
            &sizes,
            32,
            |&n| filled(n, false),
            full,
        );
        compare(
            &format!("sample_c_start_{name}"),
            &sizes,
            32,
            |&n| makoto_6kasumi_6sample_start(n as u64) != 0,
            begin,
        );
        compare(
            &format!("sample_c_record_{name}"),
            &runs,
            32,
            |&(len, run)| makoto_6kasumi_6sample_record(len as u64, run) as usize,
            record,
        );
        compare(
            &format!("sample_c_full_{name}"),
            &sizes,
            32,
            |&n| makoto_6kasumi_6sample_full(n as u64) != 0,
            full,
        );
    }
}
