//! A decoded block kept in memory as small, independently compressed chunks
//! of its canonical rows, so that one lookup decompresses about 2 KiB instead
//! of the whole 32 KiB block. It is built only from a block that was
//! authenticated and checked, and it lives only in memory; nothing is written.
use super::*;
use lz4_flex::block::{self, CompressTable};
use std::ops::Range;

/// Raw bytes of consecutive rows a chunk aims to hold. A row larger than
/// this is a chunk of its own.
const CHUNK_BYTES: usize = 2 << 10;
/// Marks a chunk stored without compression, which did not shrink it.
const STORED: u32 = 1 << 31;

/// Each chunk stores its first key followed by its compressed or verbatim rows.
#[derive(Clone, Copy)]
struct Chunk {
    end: u32,
    raw: u32,
    key_len: u16,
}

/// Two exact allocations, made after the cache has admitted their combined size.
pub(crate) struct Chunked {
    chunks: Box<[Chunk]>,
    bytes: Box<[u8]>,
}

#[derive(Default)]
pub(crate) struct ChunkWriter {
    table: CompressTable,
    chunks: Vec<Chunk>,
    data: Vec<u8>,
}

impl ChunkWriter {
    /// Split a checked block into chunks. The caller reuses its packed input
    /// buffer as the LZ4 destination after decoding has finished.
    pub(crate) fn prepare(&mut self, decoded: &Decoded, scratch: &mut Vec<u8>) {
        self.chunks.clear();
        self.data.clear();
        let raw_len = decoded.bytes.len();
        // Stored data never exceeds the canonical bytes. First keys are a
        // subset of those bytes, or just one key for an oversized single row.
        let keys_bound = if raw_len > BLOCK_TARGET {
            MAX_KEY
        } else {
            raw_len
        };
        self.data.reserve_exact(raw_len + keys_bound);
        let rows = decoded.offsets.len();
        let mut first = 0;
        while first < rows {
            let offset = decoded.offsets[first];
            let start = offset as usize;
            let mut next = first + 1;
            while next < rows && decoded.offsets[next] as usize - start < CHUNK_BYTES {
                next += 1;
            }
            let end = decoded.offsets.get(next).map_or(raw_len, |&at| at as usize);
            let raw = &decoded.bytes[start..end];
            let key = decoded.row(offset).0;
            self.data.extend_from_slice(key);
            let bound = block::get_maximum_output_size(raw.len());
            if scratch.len() < bound {
                scratch.reserve_exact(bound - scratch.len());
                scratch.resize(bound, 0);
            }
            let word = match block::compress_into_with_table(raw, scratch, &mut self.table) {
                Ok(size) if size < raw.len() => {
                    self.data.extend_from_slice(&scratch[..size]);
                    raw.len() as u32
                }
                _ => {
                    self.data.extend_from_slice(raw);
                    raw.len() as u32 | STORED
                }
            };
            self.chunks.push(Chunk {
                end: self.data.len() as u32,
                raw: word,
                key_len: key.len() as u16,
            });
            first = next;
        }
    }

    pub(crate) fn prepared_bytes(&self) -> usize {
        self.data.len() + self.chunks.len() * size_of::<Chunk>()
    }

    pub(crate) fn finish(&self) -> Chunked {
        Chunked {
            chunks: self.chunks.as_slice().into(),
            bytes: self.data.as_slice().into(),
        }
    }
}

impl Chunked {
    pub(crate) fn heap_bytes(&self) -> usize {
        self.bytes.len() + size_of_val(&*self.chunks)
    }

    /// Look `key` up, decompressing the one chunk that could hold it into
    /// `scratch`: the value's range there.
    pub(crate) fn find(
        &self,
        key: &[u8],
        scratch: &mut Vec<u8>,
    ) -> io::Result<Option<Range<usize>>> {
        // Upper bound on the ordered first keys. The preceding chunk is
        // the only one that can contain the requested row.
        let (mut low, mut high) = (0, self.chunks.len());
        while low < high {
            let middle = low + (high - low) / 2;
            let start = self.start(middle);
            let end = start + self.chunks[middle].key_len as usize;
            if &self.bytes[start..end] <= key {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        let Some(index) = low.checked_sub(1) else {
            return Ok(None);
        };
        let chunk = self.chunks[index];
        let start = self.start(index) + chunk.key_len as usize;
        let stored = &self.bytes[start..chunk.end as usize];
        let word = chunk.raw;
        let raw = (word & !STORED) as usize;
        // Grown only, so that a lookup does not clear what it overwrites.
        if scratch.len() < raw {
            scratch.reserve_exact(raw - scratch.len());
            scratch.resize(raw, 0);
        }
        let out = &mut scratch[..raw];
        if word & STORED != 0 {
            out.copy_from_slice(stored);
        } else if block::decompress_into(stored, out).ok() != Some(raw) {
            return Err(invalid("invalid cached chunk"));
        }
        let mut input = &scratch[..raw];
        while !input.is_empty() {
            let key_len = u16_from(&mut input)?;
            let value_len = u32_from(&mut input)?;
            let found = take(&mut input, key_len)?;
            let value_at = raw - input.len();
            take(&mut input, value_len)?;
            match found.cmp(key) {
                std::cmp::Ordering::Less => {}
                std::cmp::Ordering::Equal => return Ok(Some(value_at..value_at + value_len)),
                std::cmp::Ordering::Greater => break,
            }
        }
        Ok(None)
    }

    fn start(&self, index: usize) -> usize {
        index
            .checked_sub(1)
            .map_or(0, |prior| self.chunks[prior].end as usize)
    }
}
