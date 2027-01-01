//! Pull one bounded row from a frozen run for a multi-run merge.
use super::*;

/// Keep the position for later value retrieval and borrow the key directly
/// from the same block lookup that found its offset.
type PositionedKey<'a> = ((usize, u16), &'a [u8]);

pub(crate) struct RunCursor {
    blocks: ScanBlocks,
    rows: Range<usize>,
    block: usize,
}

impl RunCursor {
    pub(crate) fn new(run: &FrozenRun, scan: Scan<'_>) -> Self {
        Self {
            blocks: ScanBlocks::new(&run.index, scan),
            rows: 0..0,
            block: 0,
        }
    }

    pub(crate) fn next<'a>(
        &mut self,
        run: &'a mut FrozenRun,
        scan: Scan<'_>,
    ) -> io::Result<Option<PositionedKey<'a>>> {
        loop {
            if let Some(row) = scan.next(&mut self.rows) {
                let decoded = run.block(self.block)?;
                let offset = decoded.offsets[row];
                return Ok(Some(((self.block, offset), decoded.key(offset))));
            }
            let Some((block, rows)) = self.blocks.next(run, scan)? else {
                return Ok(None);
            };
            self.block = block.id;
            self.rows = rows;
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
