use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    ops::{Bound, Range},
    path::Path,
    sync::Arc,
};

/// One directory entry. Its boundary keys stay in the authenticated directory
/// bytes that the reader retains, so opening a run allocates no key copies.
struct Block {
    offset: u64,
    digest: [u8; 32],
    packed: u32,
    raw: u32,
    /// Zero for a canonical block: a prefix-coded length is at least eight.
    prefix_len: u32,
    /// The stored bytes are a Zstandard frame instead of an LZ4 block.
    zstd: bool,
    /// Where the first key starts in the directory; the last key follows it.
    keys_at: u32,
    first_len: u16,
    last_len: u16,
}

impl Block {
    fn first<'a>(&self, directory: &'a [u8]) -> &'a [u8] {
        let at = self.keys_at as usize;
        &directory[at..at + self.first_len as usize]
    }

    fn last<'a>(&self, directory: &'a [u8]) -> &'a [u8] {
        let at = self.keys_at as usize + self.first_len as usize;
        &directory[at..at + self.last_len as usize]
    }

    /// Expand authenticated bytes into the canonical or prefix-coded buffer.
    fn expand(&self, packed: &[u8], rows: &mut Vec<u8>, prefixed: &mut Vec<u8>) -> io::Result<()> {
        let (stored_len, out) = if self.prefix_len != 0 {
            (self.prefix_len as usize, prefixed)
        } else {
            (self.raw as usize, rows)
        };
        if self.zstd {
            // The replacement owns its output. Release the old allocation before
            // constructing it, including when this buffer held a larger block.
            *out = Vec::new();
            *out = codec::zstd_expand(packed, stored_len)?;
            return Ok(());
        }
        // Every byte up to the length is overwritten, so the old contents need
        // not be cleared.
        out.reserve_exact(stored_len.saturating_sub(out.len()));
        out.resize(stored_len, 0);
        let size = lz4_flex::block::decompress_into(packed, out)
            .map_err(|_| invalid("invalid LZ4 block"))?;
        if size != stored_len {
            return Err(invalid("sorted-run decoded length differs"));
        }
        Ok(())
    }
}

/// One verified, decoded block: its canonical rows and where each begins.
pub(crate) struct Decoded {
    id: usize,
    bytes: Vec<u8>,
    // Larger blocks have exactly one row, at offset zero. A reused working
    // block keeps the capacity; a cached block keeps only what it holds.
    offsets: Vec<u16>,
    // Every eighth key contributes four bytes, only after repeated point reads.
    heads: Box<[u32]>,
    shared: u16,
    point_reads: u8,
}
const _: () = assert!(BLOCK_TARGET <= u16::MAX as usize);
const HEAD_STRIDE: usize = 8;
const INDEX_AFTER_READS: u8 = 4;
const CACHE_SETS: usize = 32;
const _: () = assert!(CACHE_SETS == u32::BITS as usize);

// Zero padding preserves lexical order. Equal heads still need a key comparison.
fn key_head(suffix: &[u8]) -> u32 {
    let bytes = match suffix {
        [a, b, c, d, ..] => [*a, *b, *c, *d],
        [a, b, c] => [*a, *b, *c, 0],
        [a, b] => [*a, *b, 0, 0],
        [a] => [*a, 0, 0, 0],
        [] => [0; 4],
    };
    u32::from_be_bytes(bytes)
}

#[cfg(test)]
std::thread_local! {
    pub(super) static ROW_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Run directories whose footer this thread attempted to read.
    pub(crate) static DIRECTORY_OPENS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Blocks this thread read from a file and authenticated.
    pub(crate) static BLOCK_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Default for Decoded {
    /// A block with no rows, whose buffers the decoder can fill.
    fn default() -> Self {
        Self {
            id: usize::MAX,
            bytes: Vec::new(),
            offsets: Vec::new(),
            heads: Box::default(),
            shared: 0,
            point_reads: 0,
        }
    }
}

impl Decoded {
    fn record(&self, offset: u16) -> &[u8] {
        #[cfg(test)]
        ROW_PROBES.with(|count| count.set(count.get() + 1));
        &self.bytes[offset as usize..]
    }

    fn key(&self, offset: u16) -> &[u8] {
        let record = self.record(offset);
        let len = u16::from_le_bytes(record[..2].try_into().unwrap()) as usize;
        &record[ROW_HEADER..ROW_HEADER + len]
    }

    fn build_heads(&mut self) {
        #[cfg(feature = "makoto-blocks")]
        if let Some((shared, heads)) = blocks::heads(&self.bytes, &self.offsets) {
            self.shared = shared;
            self.heads = heads;
            return;
        }
        let first = self.key(self.offsets[0]);
        let last = self.key(*self.offsets.last().unwrap());
        let shared = first.iter().zip(last).take_while(|(a, b)| a == b).count();
        self.shared = shared as u16;
        self.heads = self
            .offsets
            .chunks_exact(HEAD_STRIDE)
            .map(|group| key_head(&self.key(group[HEAD_STRIDE - 1])[shared..]))
            .collect();
    }

    /// The byte offset of an exact key routed into this block by its directory.
    pub(crate) fn find(&mut self, key: &[u8]) -> Option<u16> {
        if self.point_reads < INDEX_AFTER_READS {
            // Routing put the key between the verified first and last keys.
            // In a one-row block both bounds are the row at byte zero.
            if self.offsets.len() == 1 {
                return Some(0);
            }
            if self.offsets.len() >= 2 * HEAD_STRIDE {
                self.point_reads += 1;
                if self.point_reads == INDEX_AFTER_READS {
                    self.build_heads();
                }
            }
        }
        #[cfg(feature = "makoto-blocks")]
        if let Some(found) = blocks::find(&self.bytes, &self.offsets, &self.heads, self.shared, key)
        {
            return found;
        }
        // Directory routing guarantees first <= key <= last, so the query
        // shares the block's common prefix even for an unsuccessful lookup.
        let skip = self.shared as usize;
        let suffix = &key[skip..];
        let mut offsets = self.offsets.as_slice();
        if !self.heads.is_empty() {
            let head = key_head(suffix);
            let low = self.heads.partition_point(|&h| h < head);
            // A repeated head may span several groups and the start of the next.
            let high = if self.heads.get(low) == Some(&head) {
                low + self.heads[low..].partition_point(|&h| h == head)
            } else {
                low
            };
            let start = low * HEAD_STRIDE;
            offsets = &offsets[start..((high + 1) * HEAD_STRIDE).min(offsets.len())];
        }
        let index = offsets
            .binary_search_by(|&offset| self.key(offset)[skip..].cmp(suffix))
            .ok()?;
        Some(offsets[index])
    }

    /// Borrow the value at an offset returned by `find`.
    pub(crate) fn value(&self, offset: u16) -> &[u8] {
        self.row(offset).1
    }

    fn row(&self, offset: u16) -> (&[u8], &[u8]) {
        let record = self.record(offset);
        let key_len = u16::from_le_bytes(record[..2].try_into().unwrap()) as usize;
        let value_len = u32::from_le_bytes(record[2..6].try_into().unwrap()) as usize;
        let value_at = ROW_HEADER + key_len;
        (
            &record[ROW_HEADER..value_at],
            &record[value_at..value_at + value_len],
        )
    }

    /// Record where each canonical row of a decoded block begins, checking
    /// every row boundary and limit, the key order and the directory's first
    /// and last keys.
    fn index_plain(
        bytes: &[u8],
        first: &[u8],
        last: &[u8],
        offsets: &mut Vec<u16>,
    ) -> io::Result<()> {
        #[cfg(feature = "makoto-blocks")]
        if let Some(checked) = blocks::index_plain(bytes, first, last, offsets) {
            return checked;
        }
        let mut input = bytes;
        let mut previous = None;
        while !input.is_empty() {
            offsets.push((bytes.len() - input.len()) as u16);
            let mut header = take(&mut input, ROW_HEADER)?;
            let key_len = u16_from(&mut header)?;
            let value_len = u32_from(&mut header)?;
            if key_len > MAX_KEY || value_len > MAX_VALUE {
                return Err(invalid("sorted-run row exceeds limits"));
            }
            let row = take(&mut input, key_len + value_len)?;
            let key = &row[..key_len];
            let ordered = match previous {
                None => key == first,
                Some(prior) => key > prior,
            };
            if !ordered {
                return Err(invalid("sorted-run keys or first boundary differ"));
            }
            previous = Some(key);
            if bytes.len() > BLOCK_TARGET && !input.is_empty() {
                return Err(invalid("oversized sorted-run block must contain one row"));
            }
        }
        if previous != Some(last) {
            return Err(invalid("sorted-run last boundary differs"));
        }
        Ok(())
    }
}

/// A verified sparse index and a bounded, per-reader cache of decoded blocks.
/// Independent readers can open the same sealed file.
pub struct FrozenRun {
    index: RunIndex,
    cache: [Option<Decoded>; 2 * CACHE_SETS],
    // One bit per set, set when its second slot was used more recently.
    recent: u32,
    oversized: Option<Decoded>,
}

impl FrozenRun {
    /// Verify the directory against a digest supplied by the trusted owner.
    pub fn open(path: impl AsRef<Path>, expected_root: [u8; 32]) -> io::Result<Self> {
        Self::from_file(File::open(path)?, expected_root)
    }

    /// Verify an already opened regular file. The caller supplies its trusted
    /// expected digest independently of the file being opened.
    pub fn from_file(file: File, expected_root: [u8; 32]) -> io::Result<Self> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(invalid("missing sorted-run footer"));
        }
        Self::from_extent(Arc::new(file), 0, metadata.len(), expected_root)
    }

    /// Open a run embedded in a caller-validated extent of a larger file. The
    /// run shares that file's descriptor and reads only by absolute position.
    pub(super) fn from_extent(
        file: Arc<File>,
        start: u64,
        end: u64,
        expected_root: [u8; 32],
    ) -> io::Result<Self> {
        Ok(Self {
            index: RunIndex::open(file, start, end, expected_root)?,
            cache: std::array::from_fn(|_| None),
            recent: 0,
            oversized: None,
        })
    }
}

/// A run's authenticated directory without any decoded blocks, for a reader
/// that keeps blocks in a cache of its own.
pub(crate) struct RunIndex {
    file: Arc<File>,
    /// The authenticated directory. Block boundary keys borrow from it.
    directory: Vec<u8>,
    blocks: Vec<Block>,
}

impl RunIndex {
    /// Verify a run's directory against its trusted digest; see
    /// [`FrozenRun::from_extent`].
    pub(crate) fn open(
        file: Arc<File>,
        start: u64,
        end: u64,
        expected_root: [u8; 32],
    ) -> io::Result<Self> {
        Self::open_if(file, start, end, expected_root, |_, _| true)?
            .ok_or_else(|| invalid("unexpected directory rejection"))
    }

    /// Offer the raw directory size before reading it, then the combined
    /// raw and parsed sizes with the authenticated block count. The caller
    /// can reserve room for all associated metadata before it is allocated.
    pub(crate) fn open_if(
        file: Arc<File>,
        start: u64,
        end: u64,
        expected_root: [u8; 32],
        mut admit: impl FnMut(usize, usize) -> bool,
    ) -> io::Result<Option<Self>> {
        #[cfg(test)]
        DIRECTORY_OPENS.with(|count| count.set(count.get() + 1));
        if end.checked_sub(start).is_none_or(|n| n < 16) {
            return Err(invalid("missing sorted-run footer"));
        }
        let mut footer = [0u8; 16];
        read_exact_at(&file, &mut footer, end - 16)?;
        let size = u64::from_le_bytes(footer[..8].try_into().unwrap());
        // Version 1 has canonical LZ4 blocks only, version 2 adds prefix
        // coding, and version 3 adds Zstandard as a per-block alternative.
        let (version, directory_magic) = match &footer[8..] {
            magic if magic == FOOTER_MAGIC_ZSTD => (3, DIRECTORY_MAGIC_ZSTD),
            magic if magic == FOOTER_MAGIC => (2, DIRECTORY_MAGIC),
            magic if magic == FOOTER_MAGIC_V1 => (1, DIRECTORY_MAGIC_V1),
            _ => return Err(invalid("invalid sorted-run footer")),
        };
        if size > MAX_DIRECTORY as u64 || size > end - start - 16 {
            return Err(invalid("invalid sorted-run footer"));
        }
        let payload_end = end - 16 - size;
        if !admit(size as usize, 0) {
            return Ok(None);
        }
        let mut directory = vec![0; size as usize];
        read_exact_at(&file, &mut directory, payload_end)?;
        if <[u8; 32]>::from(Sha256::digest(&directory)) != expected_root {
            return Err(invalid("sorted-run root digest differs"));
        }
        let mut input = directory.as_slice();
        if take(&mut input, 8)? != directory_magic {
            return Err(invalid("unknown sorted-run format"));
        }
        let count = u32_from(&mut input)?;
        if count > MAX_BLOCKS || count > input.len() / DIRECTORY_ENTRY_HEADER {
            return Err(invalid("invalid sorted-run block count"));
        }
        if !admit(directory.capacity() + count * size_of::<Block>(), count) {
            return Ok(None);
        }
        let mut blocks: Vec<Block> = Vec::with_capacity(count);
        let mut offset = start;
        for _ in 0..count {
            let tagged = u32_from(&mut input)? as u32;
            let raw = u32_from(&mut input)?;
            if !(ROW_HEADER..=MAX_RAW).contains(&raw) {
                return Err(invalid("invalid sorted-run expanded length"));
            }
            // Each flag exists only from the version that introduced it;
            // before that its bit is part of the stored length.
            let zstd = version == 3 && tagged & ZSTD_FLAG != 0;
            let tagged = if version == 3 {
                tagged & !ZSTD_FLAG
            } else {
                tagged
            };
            let (packed, prefix_len) = if version >= 2 && tagged & PREFIX_FLAG != 0 {
                let len = u32_from(&mut input)?;
                if raw > BLOCK_TARGET
                    || !(ROW_HEADER + 2..=prefix::max_encoded_len(raw)).contains(&len)
                {
                    return Err(invalid("invalid sorted-run prefix length"));
                }
                ((tagged & !PREFIX_FLAG) as usize, Some(len))
            } else {
                (tagged as usize, None)
            };
            let digest = take(&mut input, 32)?.try_into().unwrap();
            let first_len = u16_from(&mut input)?;
            let last_len = u16_from(&mut input)?;
            let stored_len = prefix_len.unwrap_or(raw);
            let packed_bound = if zstd {
                codec::zstd_bound(stored_len)
            } else {
                if !codec::lz4_lengths_possible(packed, stored_len) {
                    return Err(invalid("impossible sorted-run LZ4 length"));
                }
                lz4_flex::block::get_maximum_output_size(stored_len)
            };
            if packed == 0 || packed > packed_bound || first_len > MAX_KEY || last_len > MAX_KEY {
                return Err(invalid("invalid sorted-run block lengths"));
            }
            let keys_at = directory.len() - input.len();
            let first = take(&mut input, first_len)?;
            let last = take(&mut input, last_len)?;
            if first > last
                || blocks
                    .last()
                    .is_some_and(|prior| prior.last(&directory) >= first)
            {
                return Err(invalid("unordered sorted-run block boundaries"));
            }
            // Every narrowed field was bounded above: the directory by
            // MAX_DIRECTORY, the lengths by MAX_RAW, its codec's compression
            // bound and MAX_KEY.
            blocks.push(Block {
                offset,
                digest,
                packed: packed as u32,
                raw: raw as u32,
                prefix_len: prefix_len.unwrap_or(0) as u32,
                zstd,
                keys_at: keys_at as u32,
                first_len: first_len as u16,
                last_len: last_len as u16,
            });
            offset = offset
                .checked_add(packed as u64)
                .filter(|&next| next <= payload_end)
                .ok_or_else(|| invalid("sorted-run extent differs"))?;
        }
        if !input.is_empty() || offset != payload_end {
            return Err(invalid("sorted-run extent differs"));
        }
        Ok(Some(Self {
            file,
            directory,
            blocks,
        }))
    }

    /// Canonical size from the authenticated directory, before any block I/O.
    #[cfg(unix)]
    pub(crate) fn raw_bytes(&self, id: usize) -> usize {
        self.blocks[id].raw as usize
    }

    /// How many blocks the run has.
    #[cfg(unix)]
    pub(crate) fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// The block whose key range could hold `key`, if any.
    pub(crate) fn locate(&self, key: &[u8]) -> Option<usize> {
        let directory = self.directory.as_slice();
        let id = self
            .blocks
            .partition_point(|block| block.last(directory) < key);
        self.blocks
            .get(id)
            .is_some_and(|block| block.first(directory) <= key)
            .then_some(id)
    }

    /// Read block `id`'s stored bytes into `packed` and authenticate them.
    pub(crate) fn read_block(&self, id: usize, packed: &mut Vec<u8>) -> io::Result<()> {
        #[cfg(test)]
        BLOCK_READS.with(|count| count.set(count.get() + 1));
        let block = &self.blocks[id];
        let len = block.packed as usize;
        packed.reserve_exact(len.saturating_sub(packed.len()));
        packed.resize(len, 0);
        read_exact_at(&self.file, packed, block.offset)?;
        if <[u8; 32]>::from(Sha256::digest(&packed[..])) != block.digest {
            return Err(invalid("sorted-run block digest differs"));
        }
        Ok(())
    }

    /// Decode authenticated stored bytes into reusable buffers, checking every
    /// row, the key order and the directory's boundary keys.
    #[cfg(unix)]
    pub(crate) fn decode_into(
        &self,
        id: usize,
        packed: &[u8],
        target: &mut Decoded,
        temp: &mut Vec<u8>,
    ) -> io::Result<()> {
        let block = &self.blocks[id];
        block.expand(packed, &mut target.bytes, temp)?;
        self.index_decoded(id, target, temp)
    }

    fn index_decoded(&self, id: usize, target: &mut Decoded, prefixed: &[u8]) -> io::Result<()> {
        let block = &self.blocks[id];
        let first = block.first(&self.directory);
        let last = block.last(&self.directory);
        target.heads = Box::default();
        target.point_reads = 0;
        target.shared = 0;
        if block.prefix_len != 0 {
            blocks::decode_into(
                prefixed,
                block.raw as usize,
                first,
                last,
                &mut target.bytes,
                &mut target.offsets,
            )?;
        } else {
            target.offsets.clear();
            Decoded::index_plain(&target.bytes, first, last, &mut target.offsets)?;
        }
        target.id = id;
        Ok(())
    }

    fn load_block(&self, id: usize) -> io::Result<Decoded> {
        let block = &self.blocks[id];
        let mut decoded = Decoded::default();
        let mut prefixed = Vec::new();
        {
            // Release the packed allocation before expanding prefix-coded rows
            // and building the row index.
            let mut packed = Vec::new();
            self.read_block(id, &mut packed)?;
            block.expand(&packed, &mut decoded.bytes, &mut prefixed)?;
        }
        let raw = block.raw as usize;
        decoded.offsets.reserve_exact(if raw > BLOCK_TARGET {
            1
        } else {
            raw / ROW_HEADER
        });
        self.index_decoded(id, &mut decoded, &prefixed)?;
        // Cached blocks retain only the offsets of the rows they hold.
        decoded.offsets.shrink_to_fit();
        Ok(decoded)
    }

    /// The first and last keys of the run.
    #[cfg(unix)]
    pub(crate) fn bounds(&self) -> Option<(&[u8], &[u8])> {
        Some((
            self.blocks.first()?.first(&self.directory),
            self.blocks.last()?.last(&self.directory),
        ))
    }

    /// Heap bytes of the authenticated directory and its parsed entries.
    #[cfg(unix)]
    pub(crate) fn heap_bytes(&self) -> usize {
        self.blocks.capacity() * size_of::<Block>() + self.directory.capacity()
    }
}

/// Bounds are always in ascending key order, regardless of traversal direction.
#[derive(Clone, Copy)]
pub(crate) struct Scan<'a> {
    pub(crate) lower: Bound<&'a [u8]>,
    pub(crate) upper: Bound<&'a [u8]>,
    pub(crate) reverse: bool,
}

impl<'a> Scan<'a> {
    pub(crate) const fn new(lower: Bound<&'a [u8]>, upper: Bound<&'a [u8]>, reverse: bool) -> Self {
        Self {
            lower,
            upper,
            reverse,
        }
    }

    pub(crate) fn next<I: DoubleEndedIterator>(&self, iter: &mut I) -> Option<I::Item> {
        if self.reverse {
            iter.next_back()
        } else {
            iter.next()
        }
    }

    fn below(&self, key: &[u8]) -> bool {
        match self.lower {
            Bound::Included(k) => key < k,
            Bound::Excluded(k) => key <= k,
            Bound::Unbounded => false,
        }
    }

    fn above(&self, key: &[u8]) -> bool {
        match self.upper {
            Bound::Included(k) => key > k,
            Bound::Excluded(k) => key >= k,
            Bound::Unbounded => false,
        }
    }
}

/// Walk the intersecting blocks in scan order. Only the first and last
/// blocks in key order can require a binary search within their rows.
struct ScanBlocks {
    bounds: Range<usize>,
    remaining: Range<usize>,
}

impl ScanBlocks {
    fn new(index: &RunIndex, scan: Scan<'_>) -> Self {
        let start = match scan.lower {
            Bound::Unbounded => 0,
            _ => index
                .blocks
                .partition_point(|b| scan.below(b.last(&index.directory))),
        };
        let end = match scan.upper {
            Bound::Unbounded => index.blocks.len(),
            _ => index
                .blocks
                .partition_point(|b| !scan.above(b.first(&index.directory))),
        };
        Self {
            bounds: start..end,
            remaining: start..end,
        }
    }

    fn next<'a>(
        &mut self,
        run: &'a mut FrozenRun,
        scan: Scan<'_>,
    ) -> io::Result<Option<(&'a Decoded, Range<usize>)>> {
        let Some(id) = scan.next(&mut self.remaining) else {
            return Ok(None);
        };
        let index = &run.index;
        let cut_lower =
            id == self.bounds.start && scan.below(index.blocks[id].first(&index.directory));
        let cut_upper =
            id + 1 == self.bounds.end && scan.above(index.blocks[id].last(&index.directory));
        let block = run.block(id)?;
        let lo = if cut_lower {
            block
                .offsets
                .partition_point(|&offset| scan.below(block.key(offset)))
        } else {
            0
        };
        let hi = if cut_upper {
            block
                .offsets
                .partition_point(|&offset| !scan.above(block.key(offset)))
        } else {
            block.offsets.len()
        };
        Ok(Some((block, lo..hi)))
    }
}

impl FrozenRun {
    #[cfg(unix)]
    /// Heap capacity retained by the authenticated index once decoded rows have been released.
    pub(super) fn index_heap_bytes(&self) -> usize {
        self.index.heap_bytes()
    }

    #[cfg(unix)]
    pub(super) fn discard_decoded(&mut self) {
        self.cache.fill_with(|| None);
        self.recent = 0;
        self.oversized = None;
    }

    #[cfg(all(unix, test))]
    pub(super) fn has_decoded(&self) -> bool {
        self.oversized.is_some() || self.cache.iter().any(Option::is_some)
    }

    #[cfg(unix)]
    pub(crate) fn forget_oversized(&mut self) {
        self.oversized = None;
    }

    fn block(&mut self, id: usize) -> io::Result<&mut Decoded> {
        let block = &self.index.blocks[id];
        // An oversized single row cannot evict all the small lookup blocks or
        // multiply the cache bound by the maximum value size.
        let (slot, flip) = if block.raw as usize > BLOCK_TARGET {
            (&mut self.oversized, 0)
        } else {
            let set = id % CACHE_SETS;
            let mask = 1 << set;
            let recent = if self.recent & mask == 0 {
                set
            } else {
                set + CACHE_SETS
            };
            if self.cache[recent].as_ref().is_some_and(|d| d.id == id) {
                (&mut self.cache[recent], 0)
            } else {
                // The other slot either holds this block or is the LRU victim.
                (&mut self.cache[recent ^ CACHE_SETS], mask)
            }
        };
        if slot.as_ref().is_none_or(|decoded| decoded.id != id) {
            *slot = None;
            *slot = Some(self.index.load_block(id)?);
        }
        self.recent ^= flip;
        Ok(slot.as_mut().unwrap())
    }

    /// Read an exact binary key, including an empty key or value.
    pub fn get(&mut self, key: &[u8]) -> io::Result<Option<Vec<u8>>> {
        Ok(self.get_ref(key)?.map(<[u8]>::to_vec))
    }

    /// Borrow an exact value from its verified block until the next reader operation.
    pub fn get_ref(&mut self, key: &[u8]) -> io::Result<Option<&[u8]>> {
        if key.len() > MAX_KEY {
            return Ok(None);
        }
        let Some(id) = self.index.locate(key) else {
            return Ok(None);
        };
        let block = self.block(id)?;
        Ok(block.find(key).map(|offset| block.value(offset)))
    }

    /// Visit up to `limit` authenticated rows in ascending order. Empty or
    /// inverted bounds return zero. Earlier callbacks may precede an I/O error.
    pub fn visit_forward(
        &mut self,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        limit: usize,
        visit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        self.visit(Scan::new(lower, upper, false), limit, visit)
    }

    /// Visit up to `limit` rows in descending order, using the same ascending
    /// lower and upper bounds as `visit_forward`.
    pub fn visit_reverse(
        &mut self,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        limit: usize,
        visit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        self.visit(Scan::new(lower, upper, true), limit, visit)
    }

    pub(crate) fn visit(
        &mut self,
        scan: Scan<'_>,
        limit: usize,
        mut visit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        if limit == 0 {
            return Ok(0);
        }
        let mut blocks = ScanBlocks::new(&self.index, scan);
        let mut seen = 0;
        while let Some((block, mut rows)) = blocks.next(self, scan)? {
            while let Some(i) = scan.next(&mut rows) {
                let (key, value) = block.row(block.offsets[i]);
                visit(key, value)?;
                seen += 1;
                if seen == limit {
                    return Ok(seen);
                }
            }
        }
        Ok(seen)
    }
}

#[cfg(feature = "test-utils")]
#[path = "blocks_bench.rs"]
pub mod bench;

#[cfg(all(test, feature = "makoto-blocks"))]
#[path = "blocks_makoto_shadow.rs"]
pub(crate) mod shadow;

#[cfg(all(test, feature = "makoto-blocks"))]
#[path = "blocks_makoto_tests.rs"]
mod makoto_blocks;

#[cfg(unix)]
#[path = "read_chunked.rs"]
mod chunked;
#[cfg(unix)]
pub(crate) use chunked::{ChunkWriter, Chunked};

#[cfg(unix)]
#[path = "live_levels_cursor.rs"]
mod live_cursor;
#[cfg(unix)]
pub(super) use live_cursor::RunCursor;
