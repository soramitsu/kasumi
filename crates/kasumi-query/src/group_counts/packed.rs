//! Exact bitset membership for a broad subset of resident document IDs.
use crate::structured::IdSet;
use crate::{QueryCancellation, QueryMemory, QueryWorkspace, workspace};
use kasumi_types::{ErrorCode, Result};

#[cfg(feature = "makoto-counts")]
mod makoto;
#[cfg(feature = "makoto-counts")]
use makoto::Makoto as Selected;
#[cfg(not(feature = "makoto-counts"))]
use rust::Rust as Selected;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    first: u32,
    high: u64,
    words: usize,
}

// Static dispatch keeps the implementation choice outside the fill loop.
// Only the differential tests can switch implementations at runtime.
trait Packing {
    fn layout(lo: u64, hi: u64, candidates: usize) -> Option<Layout>;
    fn offset(word: u64, shape: u64, first: u32) -> Option<usize>;
    fn mark(bits: u64, position: usize) -> u64;
    fn member(bits: u64, position: usize) -> bool;
}

// Within a common byte prefix, eight further bytes are identified by their
// low nibbles when the high nibble of every position is fixed. Compacting
// these into 32 bits preserves order and can make a dense bitset inexpensive.
pub(super) struct PackedSet {
    bits: Vec<u64>,
    width: usize,
    high: u64,
    first: u32,
    pub(super) bytes: u64,
}

#[cfg(any(test, not(feature = "makoto-counts")))]
mod rust {
    use super::{Layout, Packing};
    pub(super) struct Rust;
    const HIGH: u64 = 0xf0f0_f0f0_f0f0_f0f0;

    #[inline]
    pub(super) fn compact(word: u64) -> u32 {
        let low = word & !HIGH;
        let pairs = (low | (low >> 4)) & 0x00ff_00ff_00ff_00ff;
        let halves = (pairs | (pairs >> 8)) & 0x0000_ffff_0000_ffff;
        (halves | (halves >> 16)) as u32
    }

    #[inline]
    pub(super) fn high(word: u64) -> u64 {
        word & HIGH
    }

    #[inline]
    pub(super) fn words(first: u32, last: u32, candidates: usize) -> Option<usize> {
        let span = last.checked_sub(first)?;
        let words = span as usize / 64 + 1;
        // At most one machine word per candidate and 1 MiB of temporary bits.
        (words <= candidates.min(128 * 1024)).then_some(words)
    }

    #[inline]
    pub(super) fn mask(position: usize) -> u64 {
        1 << (position % 64)
    }

    impl Packing for Rust {
        #[inline]
        fn layout(lo: u64, hi: u64, candidates: usize) -> Option<Layout> {
            if high(lo) != high(hi) {
                return None;
            }
            let first = compact(lo);
            let words = words(first, compact(hi), candidates)?;
            Some(Layout {
                first,
                high: high(lo),
                words,
            })
        }

        #[inline]
        fn offset(word: u64, shape: u64, first: u32) -> Option<usize> {
            (high(word) == shape).then(|| compact(word).wrapping_sub(first) as usize)
        }

        #[inline]
        fn mark(bits: u64, position: usize) -> u64 {
            bits | mask(position)
        }

        #[inline]
        fn member(bits: u64, position: usize) -> bool {
            bits & mask(position) != 0
        }
    }
}

impl PackedSet {
    #[inline]
    fn offset<P: Packing>(&self, id: &str) -> Option<usize> {
        if id.len() != self.width {
            return None;
        }
        let word = u64::from_be_bytes(*id.as_bytes().last_chunk()?);
        P::offset(word, self.high, self.first)
    }

    #[inline]
    pub(super) fn contains(&self, id: &str) -> bool {
        #[cfg(all(test, feature = "makoto-counts"))]
        if crate::paired_bench::Counts.use_rust() {
            return self.contains_with::<rust::Rust>(id);
        }
        self.contains_with::<Selected>(id)
    }

    #[inline]
    fn contains_with<P: Packing>(&self, id: &str) -> bool {
        self.offset::<P>(id).is_some_and(|position| {
            self.bits
                .get(position / 64)
                .is_some_and(|&word| P::member(word, position))
        })
    }

    #[inline]
    pub(super) fn build<W: QueryWorkspace>(
        candidates: &IdSet,
        universe: &IdSet,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> Result<Option<Self>> {
        #[cfg(all(test, feature = "makoto-counts"))]
        if crate::paired_bench::Counts.use_rust() {
            return Self::build_with::<rust::Rust, W>(candidates, universe, cancellation, memory);
        }
        Self::build_with::<Selected, W>(candidates, universe, cancellation, memory)
    }

    #[inline(never)]
    fn build_with<P: Packing, W: QueryWorkspace>(
        candidates: &IdSet,
        universe: &IdSet,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> Result<Option<Self>> {
        let Some(first) = candidates.get_min() else {
            return Ok(None);
        };
        let Some(last) = candidates.get_max() else {
            return Ok(None);
        };
        let width = first.len();
        if width < 8 || width != last.len() {
            return Ok(None);
        }
        let prefix = &first.as_bytes()[..width - 8];
        // Every scalar posting is part of the resident universe. Two endpoints
        // therefore certify this prefix for every eventual lookup, even when
        // it ends inside a UTF-8 character. Equal owners need not share an Arc.
        if ![universe.get_min(), universe.get_max()]
            .into_iter()
            .all(|end| end.is_some_and(|key| key.as_bytes().starts_with(prefix)))
        {
            return Ok(None);
        }
        let lo = u64::from_be_bytes(*first.as_bytes().last_chunk().unwrap());
        let hi = u64::from_be_bytes(*last.as_bytes().last_chunk().unwrap());
        let Some(Layout { first, high, words }) = P::layout(lo, hi, candidates.len()) else {
            return Ok(None);
        };
        let bytes = crate::allocation::vec_bytes::<u64>(words)?;
        memory.scope(|memory| {
            let admission = crate::allocation::add(bytes, workspace::imbl_iterator_bytes()?)?;
            if let Err(error) = memory.reserve(admission) {
                cancellation.check()?;
                return if error.code == ErrorCode::ResourceExhausted {
                    Ok((None, 0))
                } else {
                    Err(error)
                };
            }
            let mut set = Self {
                bits: vec![0; words],
                width,
                high,
                first,
                bytes,
            };
            for id in candidates {
                cancellation.check()?;
                let Some(position) = set.offset::<P>(id) else {
                    return Ok((None, 0));
                };
                let Some(word) = set.bits.get_mut(position / 64) else {
                    return Ok((None, 0));
                };
                *word = P::mark(*word, position);
            }
            Ok((Some(set), bytes))
        })
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
mod bench;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_preserves_the_low_nibble_in_every_byte_position() {
        for i in 0..=u8::MAX {
            let mut bytes = [i; 8];
            for (position, byte) in bytes.iter_mut().enumerate() {
                *byte = byte.rotate_left(position as u32);
            }
            let expected = bytes
                .iter()
                .fold(0_u32, |value, byte| (value << 4) | u32::from(*byte & 0xf));
            assert_eq!(rust::compact(u64::from_be_bytes(bytes)), expected);
        }
    }
}
