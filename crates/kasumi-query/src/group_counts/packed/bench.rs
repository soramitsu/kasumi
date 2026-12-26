//! Build the actual set, including workspace admission, and time probes
//! separately. Build inputs and independent bit-pattern oracles stay untimed.
use super::*;
use crate::{
    allocation,
    paired_bench::{Counts, compare},
};
use std::{hint::black_box, sync::Arc};

struct Limit(u64);

impl QueryWorkspace for Limit {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if bytes > self.0 {
            return Err(kasumi_types::Error::new(
                ErrorCode::ResourceExhausted,
                "packed set refused",
            ));
        }
        Ok(())
    }
}

// All sixteen characters are ordered ASCII with the same high nibble.
// This gives the fixture direct control over the compacted distance.
fn key(n: u32) -> String {
    (0..8)
        .rev()
        .map(|j| char::from(0x30 | ((n >> (4 * j)) & 15) as u8))
        .collect()
}

fn admission(words: usize) -> u64 {
    allocation::vec_bytes::<u64>(words).unwrap() + workspace::imbl_iterator_bytes().unwrap()
}

fn build_case(
    label: &str,
    candidates: &IdSet,
    universe: &IdSet,
    budget: u64,
    expected: Option<&[u64]>,
    repeats: usize,
    timed: bool,
) {
    let cancel = QueryCancellation::default();
    let build = |ids: &IdSet, rust| {
        let mut memory = QueryMemory::empty(Limit(budget));
        let built = Counts.with_rust(rust, || {
            PackedSet::build(ids, universe, &cancel, &mut memory).unwrap()
        });
        (built, memory)
    };
    for rust in [false, true] {
        let (built, mut memory) = build(candidates, rust);
        assert!(
            built.as_ref().map(|s| s.bits.as_slice()) == expected,
            "unexpected bit pattern or fallback in {label}"
        );
        if let Some(set) = built {
            assert_eq!(memory.peak_bytes(), admission(set.bits.len()));
            assert_eq!(memory.live_bytes(), set.bytes);
            Counts.with_rust(rust, || {
                for id in universe {
                    assert_eq!(set.contains(id), candidates.contains(id), "{label} {id:?}");
                }
            });
            let bytes = set.bytes;
            drop(set);
            memory.release(bytes).unwrap();
        }
        assert_eq!(memory.live_bytes(), 0);
    }
    if timed {
        let run = |ids: &IdSet, rust| {
            let (built, mut memory) = build(ids, rust);
            let bytes = built.map(|set| {
                let bytes = set.bytes;
                drop(black_box(set));
                memory.release(bytes).unwrap();
                bytes
            });
            (bytes, memory.peak_bytes())
        };
        compare(
            &format!("packed_build_{label}"),
            std::slice::from_ref(candidates),
            repeats,
            |ids| run(ids, false),
            |ids| run(ids, true),
        );
    }
}

fn small(timed: bool) {
    for (label, mixed) in [("dense", false), ("mixed", true)] {
        // In the mixed fixture the prefix ends inside the final UTF-8
        // character. Only its last byte and seven ASCII bytes form the word.
        let id = |i: u32| {
            let suffix = key(0x0100_0000 + i);
            if mixed {
                format!("東京\0é{}", &suffix[1..])
            } else {
                suffix
            }
        };
        let candidates: IdSet = (0..2048).step_by(2).map(|i| Arc::from(id(i))).collect();
        // Half hits, with independently owned probes in permuted order.
        // Mixed misses include an extended key and a high-nibble collision
        // with an actual candidate. Neither may alias the candidate's bit.
        let probes: Vec<_> = (0..2048)
            .map(|j| {
                let i = (j * 4051) % 2048;
                match (mixed, i % 8) {
                    (true, 3) => {
                        let mut key = id(i - 1);
                        let last = key.pop().unwrap();
                        key.push(char::from(last as u8 + 16));
                        key
                    }
                    (true, 7) => id(i - 1) + "x",
                    _ => id(i),
                }
            })
            .collect();
        let universe: IdSet = probes.iter().map(|s| Arc::from(s.as_str())).collect();
        let words = [0x5555_5555_5555_5555; 32];
        let budget = admission(words.len());
        assert_eq!(universe.len(), 2048);
        assert!(candidates.iter().all(|id| universe.contains(id)));
        build_case(
            label,
            &candidates,
            &universe,
            budget,
            Some(&words),
            8,
            timed,
        );
        if timed {
            let mut memory = QueryMemory::empty(Limit(budget));
            let set = PackedSet::build(
                &candidates,
                &universe,
                &QueryCancellation::default(),
                &mut memory,
            )
            .unwrap()
            .unwrap();
            // Select the implementation statically, just as in a release
            // build, to keep the test selector out of the timed loop.
            compare(
                &format!("packed_contains_{label}"),
                &probes,
                8,
                |key| set.contains_with::<makoto::Makoto>(key),
                |key| set.contains_with::<rust::Rust>(key),
            );
            let bytes = set.bytes;
            drop(set);
            memory.release(bytes).unwrap();
        }
        if mixed {
            // Both changed keys are interior. Endpoint checks alone would
            // accept these sets, so construction must unwind after admission.
            // The permutation sends probes 5 and 1 to IDs 1823 and 2003.
            for (reason, index) in [("width", 5), ("high", 1)] {
                let mut changed = candidates.clone();
                changed.insert(Arc::from(probes[index].as_str()));
                build_case(reason, &changed, &universe, budget, None, 8, timed);
            }
        } else {
            build_case(
                "denied",
                &candidates,
                &universe,
                budget - 1,
                None,
                1024,
                timed,
            );
            let mut sparse = candidates.clone();
            sparse.insert(Arc::from(id(1025 * 64)));
            build_case("sparse", &sparse, &sparse, u64::MAX, None, 1024, timed);
            for rust in [false, true] {
                let mut memory = QueryMemory::empty(Limit(budget));
                let error = Counts
                    .with_rust(rust, || {
                        PackedSet::build(
                            &candidates,
                            &universe,
                            &QueryCancellation::after_checks(512),
                            &mut memory,
                        )
                    })
                    .err()
                    .unwrap();
                assert_eq!(error.message, "query work cancelled");
                assert_eq!(memory.live_bytes(), 0);
            }
        }
    }
}

fn at_cap(timed: bool) {
    // One candidate at the first bit of each word plus the last bit.
    // Move that last ID by one so both sets still pass the density check.
    const WORDS: usize = 131_072;
    let end = (WORDS * 64) as u32;
    let base: IdSet = (0..end).step_by(64).map(|i| Arc::from(key(i))).collect();
    let mut exact = base.clone();
    exact.insert(Arc::from(key(end - 1)));
    let mut pattern = vec![1; WORDS];
    pattern[WORDS - 1] |= 1 << 63;
    build_case(
        "mib",
        &exact,
        &exact,
        admission(WORDS),
        Some(&pattern),
        1,
        timed,
    );
    let mut over = base;
    over.insert(Arc::from(key(end)));
    build_case("over_mib", &over, &over, u64::MAX, None, 1024, timed);
}

#[test]
fn packed_builds_preserve_bits_membership_and_workspace() {
    small(false);
    at_cap(false);
}

#[test]
#[ignore = "paired release-mode packed set construction and lookup"]
fn bench_makoto_packed_sets() {
    small(true);
    at_cap(true);
}
