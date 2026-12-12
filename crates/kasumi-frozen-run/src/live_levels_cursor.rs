//! Pull one bounded row from a frozen run for a multi-run merge.
use super::*;
use std::ops::Range;

/// Keep the position for later value retrieval and borrow the key directly
/// from the same block lookup that found its offset.
type PositionedKey<'a> = ((usize, u16), &'a [u8]);

pub(crate) struct RunCursor {
    blocks: Range<usize>,
    rows: Range<usize>,
    block: usize,
    reverse: bool,
}

fn below(key: &[u8], lower: Bound<&[u8]>) -> bool {
    match lower {
        Bound::Included(k) => key < k,
        Bound::Excluded(k) => key <= k,
        Bound::Unbounded => false,
    }
}

fn above(key: &[u8], upper: Bound<&[u8]>) -> bool {
    match upper {
        Bound::Included(k) => key > k,
        Bound::Excluded(k) => key >= k,
        Bound::Unbounded => false,
    }
}

impl RunCursor {
    pub(crate) fn new(
        run: &FrozenRun,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        reverse: bool,
    ) -> Self {
        let directory = run.index.directory.as_slice();
        let start = run
            .index
            .blocks
            .partition_point(|b| below(b.last(directory), lower));
        let stop = run
            .index
            .blocks
            .partition_point(|b| !above(b.first(directory), upper));
        Self {
            blocks: start..stop,
            rows: 0..0,
            block: 0,
            reverse,
        }
    }

    pub(crate) fn next<'a>(
        &mut self,
        run: &'a mut FrozenRun,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
    ) -> io::Result<Option<PositionedKey<'a>>> {
        loop {
            let row = if self.reverse {
                self.rows.next_back()
            } else {
                self.rows.next()
            };
            if let Some(row) = row {
                let decoded = run.block(self.block)?;
                let offset = decoded.offsets[row];
                return Ok(Some(((self.block, offset), decoded.key(offset))));
            }
            let block = if self.reverse {
                self.blocks.next_back()
            } else {
                self.blocks.next()
            };
            let Some(block) = block else { return Ok(None) };
            self.block = block;
            let cut_low = below(run.index.blocks[block].first(&run.index.directory), lower);
            let cut_high = above(run.index.blocks[block].last(&run.index.directory), upper);
            let decoded = run.block(block)?;
            let lo = if cut_low {
                decoded
                    .offsets
                    .partition_point(|&o| below(decoded.key(o), lower))
            } else {
                0
            };
            let hi = if cut_high {
                decoded
                    .offsets
                    .partition_point(|&o| !above(decoded.key(o), upper))
            } else {
                decoded.offsets.len()
            };
            self.rows = lo..hi;
        }
    }
}

impl FrozenRun {
    pub(crate) fn point_block(&self, key: &[u8]) -> Option<usize> {
        self.index.locate(key)
    }

    /// Read the block selected by point_block on this same run. On a
    /// miss, learn from every authenticated key, including deletions.
    pub(crate) fn get_with_filters(
        &mut self,
        id: usize,
        key: &[u8],
        filters: &mut crate::live_levels::BlockFilters,
    ) -> io::Result<Option<&[u8]>> {
        let count = self.index.block_count();
        let block = self.block(id)?;
        if let Some(offset) = block.find(key) {
            return Ok(Some(block.value(offset)));
        }
        filters.miss(id, count, block.offsets.iter().map(|&pos| block.key(pos)));
        Ok(None)
    }

    pub(crate) fn cursor_row(&mut self, at: (usize, u16)) -> io::Result<(&[u8], &[u8])> {
        Ok(self.block(at.0)?.row(at.1))
    }

    pub(crate) fn extent_bounds(&self) -> Option<(&[u8], &[u8])> {
        self.index.bounds()
    }
}
