//! The host checks byte widths, prefix coverage and word indices. Makoto
//! computes the layout and the operations on individual suffixes and words.
use super::{Layout, Packing};

// The standalone compact, high, words and mask exports are used directly
// only by tests. Production uses them inside layout, offset, mark and member.
#[cfg_attr(not(test), allow(dead_code))]
mod inline {
    include!("../../../makoto/packed/inline.rs");
}

pub(super) struct Makoto;

impl Packing for Makoto {
    #[inline]
    fn layout(lo: u64, hi: u64, candidates: usize) -> Option<Layout> {
        let (mut first, mut high) = (0, 0);
        let words =
            inline::makoto_6kasumi_6packed_layout(lo, hi, candidates as u64, &mut first, &mut high)
                as usize;
        (words != 0).then_some(Layout { first, high, words })
    }

    #[inline]
    fn offset(word: u64, shape: u64, first: u32) -> Option<usize> {
        let offset = inline::makoto_6kasumi_6packed_offset(word, shape, first);
        // Valid offsets use all 32 bits. Only the 64-bit sentinel rejects.
        (offset != u64::MAX).then_some(offset as usize)
    }

    #[inline]
    fn mark(bits: u64, position: usize) -> u64 {
        inline::makoto_6kasumi_6packed_mark(bits, position as u64)
    }

    #[inline]
    fn member(bits: u64, position: usize) -> bool {
        inline::makoto_6kasumi_6packed_member(bits, position as u64) == 1
    }
}

#[cfg(test)]
mod kernels;
