//! Exact bitset membership for a broad subset of resident document IDs.
use crate::structured::IdSet;
use crate::{QueryCancellation, QueryMemory, QueryWorkspace, workspace};
use kasumi_types::{ErrorCode, Result};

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

impl PackedSet {
    const HIGH: u64 = 0xf0f0_f0f0_f0f0_f0f0;

    #[inline]
    fn compact(word: u64) -> u32 {
        let low = word & !Self::HIGH;
        let pairs = (low | (low >> 4)) & 0x00ff_00ff_00ff_00ff;
        let halves = (pairs | (pairs >> 8)) & 0x0000_ffff_0000_ffff;
        (halves | (halves >> 16)) as u32
    }

    #[inline]
    fn offset(&self, id: &str) -> Option<usize> {
        if id.len() != self.width {
            return None;
        }
        let word = u64::from_be_bytes(*id.as_bytes().last_chunk()?);
        (word & Self::HIGH == self.high)
            .then(|| Self::compact(word).wrapping_sub(self.first) as usize)
    }

    #[inline]
    pub(super) fn contains(&self, id: &str) -> bool {
        self.offset(id).is_some_and(|position| {
            self.bits
                .get(position / 64)
                .is_some_and(|word| word & (1 << (position % 64)) != 0)
        })
    }

    #[inline(never)]
    pub(super) fn build<W: QueryWorkspace>(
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
        if lo & Self::HIGH != hi & Self::HIGH {
            return Ok(None);
        }
        let first = Self::compact(lo);
        let Some(span) = Self::compact(hi).checked_sub(first) else {
            return Ok(None);
        };
        let words = span as usize / 64 + 1;
        // At most one machine word per candidate and 1 MiB of temporary bits.
        if words > candidates.len().min(128 * 1024) {
            return Ok(None);
        }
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
                high: lo & Self::HIGH,
                first,
                bytes,
            };
            for id in candidates {
                cancellation.check()?;
                let Some(position) = set.offset(id) else {
                    return Ok((None, 0));
                };
                let Some(word) = set.bits.get_mut(position / 64) else {
                    return Ok((None, 0));
                };
                *word |= 1 << (position % 64);
            }
            Ok((Some(set), bytes))
        })
    }
}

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
            assert_eq!(PackedSet::compact(u64::from_be_bytes(bytes)), expected);
        }
    }
}
