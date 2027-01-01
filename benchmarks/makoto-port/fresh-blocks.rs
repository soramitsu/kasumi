//! Keep the compiler schedules and their Rust reference in one executable.
//! See boolean.md for the standalone build and replay commands.
#[allow(dead_code)]
#[path = "../../crates/kasumi-query/makoto/posting/inline.rs"]
mod current;
#[path = "../../crates/kasumi-query/src/paired_bench.rs"]
mod paired_bench;
use current::slot_makoto_6kasumi_7posting_full::Slot;

// Previous generated Slot::check. Keep this control fixed across rebuilds.
#[inline(always)]
fn previous<const N: usize>(pairs: [(u64, u64); N]) -> [bool; N] {
    let mut results = [false; N];
    let mut i = 0;
    while i < N {
        let (index, end) = pairs[i];
        if N < 8 {
            results[i] = index < end && index + 1 == end;
        } else {
            results[i] = end.saturating_sub(index) == 1;
        }
        i += 1;
    }
    results
}

// Generated portable block order immediately before the NEON specialization.
#[inline(always)]
fn portable<const N: usize>(pairs: [(u64, u64); N]) -> [bool; N] {
    let mut results = [false; N];
    let width = if N == 4 || N == 8 {
        N / 2
    } else if N > 32 && N.is_multiple_of(16) {
        16
    } else {
        N
    };
    let mut stop = N;
    while stop > 0 {
        let start = stop.saturating_sub(width);
        let mut i = start;
        while i < stop {
            let (index, end) = pairs[i];
            if N < 4 {
                results[i] = index < end && index + 1 == end;
            } else {
                results[i] = end.saturating_sub(index) == 1;
            }
            i += 1;
        }
        stop = start;
    }
    results
}

// Freeze the first NEON version to measure the effect of packing the
// comparison masks before shifting. Other hosts use its portable fallback.
#[inline(always)]
fn low_bytes<const N: usize>(pairs: [(u64, u64); N]) -> [bool; N] {
    #[cfg(all(
        target_arch = "aarch64",
        target_endian = "little",
        target_feature = "neon"
    ))]
    if N == 2 || N == 4 {
        let mut results = [false; N];
        use ::core::arch::aarch64::*;
        // SAFETY: NEON is enabled for this target. Only register operations
        // are used. The indices below are checked by ordinary Rust indexing.
        unsafe {
            let lanes = |i: usize| {
                let a = vcombine_u64(vcreate_u64(pairs[i].0), vcreate_u64(pairs[i + 1].0));
                let b = vcombine_u64(vcreate_u64(pairs[i].1), vcreate_u64(pairs[i + 1].1));
                let one = vdupq_n_u64(1);
                let hit = vceqq_u64(vqsubq_u64(b, a), one);
                vreinterpretq_u8_u64(vandq_u64(hit, one))
            };
            let low = lanes(0);
            if N == 2 {
                let packed = vqtbl1_u8(low, vcreate_u8(0x0800));
                let bytes = vget_lane_u16::<0>(vreinterpret_u16_u8(packed)).to_le_bytes();
                results[0] = bytes[0] != 0;
                results[1] = bytes[1] != 0;
            } else {
                let both = uint8x16x2_t(low, lanes(2));
                let packed = vqtbl2_u8(both, vcreate_u8(0x1810_0800));
                let bytes = vget_lane_u32::<0>(vreinterpret_u32_u8(packed)).to_le_bytes();
                results[0] = bytes[0] != 0;
                results[1] = bytes[1] != 0;
                results[2] = bytes[2] != 0;
                results[3] = bytes[3] != 0;
            }
        }
        return results;
    }
    portable(pairs)
}

fn run<const N: usize>(pairs: &[(u64, u64)]) {
    let blocks = pairs.as_chunks::<N>().0;
    let new = |p: &[_; N]| Slot::check(*p);
    let old = |p: &[_; N]| previous(*p);
    let rust = |p: &[(u64, u64); N], checked: bool| {
        let mut out = [false; N];
        let mut i = 0;
        while i < N {
            let (index, end) = p[i];
            out[i] = if checked {
                index.checked_add(1) == Some(end)
            } else {
                index + 1 == end
            };
            i += 1;
        }
        out
    };
    paired_bench::compare(&format!("previous_{N}"), blocks, 256, old, |p| {
        rust(p, false)
    });
    paired_bench::compare(
        &format!("portable_{N}"),
        blocks,
        256,
        |p| portable(*p),
        |p| rust(p, false),
    );
    if N == 2 || N == 4 {
        paired_bench::compare(
            &format!("low_{N}_mixed"),
            blocks,
            256,
            |p| low_bytes(*p),
            |p| rust(p, false),
        );
    }
    paired_bench::compare(&format!("current_{N}"), blocks, 256, new, |p| {
        rust(p, false)
    });
    paired_bench::compare(&format!("checked_{N}"), blocks, 256, new, |p| rust(p, true));
}

#[test]
fn fresh_blocks() {
    let m = u64::MAX;
    let pool = [
        (0, 128),
        (126, 128),
        (127, 128),
        (128, 128),
        (0, 1),
        (m - 1, m),
        (0, 0),
        (127, 129),
    ];
    let pairs: Vec<_> = (0usize..4096)
        .map(|i| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
        .collect();
    // All successors fit. Measure the original precondition and the cost
    // of the same total operation written directly in Rust.
    let validate = |&(i, end): &(u64, u64)| Slot::new(i).is_some_and(|slot| slot.precedes(end));
    paired_bench::compare("single_raw", &pairs, 256, validate, |&(i, end)| {
        i + 1 == end
    });
    paired_bench::compare("single_checked", &pairs, 256, validate, |&(i, end)| {
        i.checked_add(1) == Some(end)
    });
    run::<2>(&pairs);
    run::<4>(&pairs);
    run::<5>(&pairs);
    run::<7>(&pairs);
    run::<8>(&pairs);
    run::<16>(&pairs);
    run::<32>(&pairs);
    run::<33>(&pairs);
    run::<47>(&pairs);
    run::<63>(&pairs);
    run::<64>(&pairs);
    run::<65>(&pairs);
    run::<96>(&pairs);
    run::<128>(&pairs);

    // Include overflowing indices, both true and false lane orders,
    // and additional fixed distributions at each specialized width.
    for (label, pair) in ["first", "near", "last", "past", "one", "wide"]
        .into_iter()
        .zip(pool)
    {
        let fixed = vec![pair; 4096];
        short::<2>(label, &fixed);
        short::<4>(label, &fixed);
    }
    let mut invalid = pairs;
    for block in invalid.chunks_exact_mut(8) {
        block[0] = (m, 0);
        block[1] = (m, m);
        block[3] = (m - 1, m);
        block[6] = (m, 0);
    }
    short::<2>("overflow", &invalid);
    short::<4>("overflow", &invalid);
}

fn short<const N: usize>(label: &str, pairs: &[(u64, u64)]) {
    let blocks = pairs.as_chunks::<N>().0;
    let check = |p: &[(u64, u64); N]| Slot::check(*p);
    let name = format!("short_{N}_{label}");
    let prior = format!("low_{N}_{label}");
    if label == "overflow" {
        let rust = |p: &[(u64, u64); N]| {
            let mut results = [false; N];
            for i in 0..N {
                results[i] = p[i].0.checked_add(1) == Some(p[i].1);
            }
            results
        };
        paired_bench::compare(&prior, blocks, 256, |p| low_bytes(*p), rust);
        paired_bench::compare(&name, blocks, 256, check, rust);
    } else {
        let rust = |p: &[(u64, u64); N]| {
            let mut results = [false; N];
            for i in 0..N {
                results[i] = p[i].0 + 1 == p[i].1;
            }
            results
        };
        paired_bench::compare(&prior, blocks, 256, |p| low_bytes(*p), rust);
        paired_bench::compare(&name, blocks, 256, check, rust);
    }
}
