//! A decoded block kept in memory as small, independently compressed chunks
//! of its canonical rows, so that one lookup decompresses about 4 KiB instead
//! of the whole 32 KiB block. It is built only from a block that was
//! authenticated and checked, and it lives only in memory; nothing is written.
use super::*;
use lz4_flex::block::{self, CompressTable};
use std::ops::Range;

/// Raw bytes of consecutive rows a chunk aims to hold. A row larger than
/// this is a chunk of its own.
const CHUNK_BYTES: usize = 4 << 10;
/// Marks a chunk stored without compression, which did not shrink it.
const STORED: u32 = 1 << 31;

/// Two exact allocations, so that the allocator holds what is charged:
/// `words` is three tables of one entry per chunk (where its bytes end in
/// `bytes`, its raw length with `STORED` for stored bytes, and where its
/// first key ends), and `bytes` is the chunks back to back followed by
/// every chunk's first key.
pub(crate) struct Chunked {
    words: Box<[u32]>,
    bytes: Box<[u8]>,
}

/// Reusable state for building chunks.
pub(crate) struct ChunkWriter {
    table: CompressTable,
    out: Vec<u8>,
    data: Vec<u8>,
    keys: Vec<u8>,
    words: Vec<u32>,
}

impl Default for ChunkWriter {
    fn default() -> Self {
        Self {
            table: CompressTable::small(),
            out: Vec::new(),
            data: Vec::new(),
            keys: Vec::new(),
            words: Vec::new(),
        }
    }
}

impl ChunkWriter {
    /// Heap bytes its buffers hold.
    pub(crate) fn heap_bytes(&self) -> usize {
        self.out.capacity()
            + self.data.capacity()
            + self.keys.capacity()
            + self.words.capacity() * size_of::<u32>()
    }
}

impl Chunked {
    /// Split a checked, decoded block into chunks of whole rows.
    pub(crate) fn new(decoded: &Decoded, writer: &mut ChunkWriter) -> Self {
        let ChunkWriter {
            table,
            out,
            data,
            keys,
            words,
        } = writer;
        data.clear();
        keys.clear();
        words.clear();
        let (mut ends, mut raws, mut key_ends) = (Vec::new(), Vec::new(), Vec::new());
        let rows = decoded.offsets.len();
        let mut first = 0;
        while first < rows {
            let start = decoded.offsets[first] as usize;
            let mut next = first + 1;
            while next < rows && decoded.offsets[next] as usize - start < CHUNK_BYTES {
                next += 1;
            }
            let end = decoded
                .offsets
                .get(next)
                .map_or(decoded.bytes.len(), |&at| at as usize);
            let raw = &decoded.bytes[start..end];
            out.resize(block::get_maximum_output_size(raw.len()), 0);
            match block::compress_into_with_table(raw, out, table)
                .ok()
                .filter(|&size| size < raw.len())
            {
                Some(size) => {
                    data.extend_from_slice(&out[..size]);
                    raws.push(raw.len() as u32);
                }
                None => {
                    data.extend_from_slice(raw);
                    raws.push(raw.len() as u32 | STORED);
                }
            }
            ends.push(data.len() as u32);
            keys.extend_from_slice(decoded.row(decoded.offsets[first]).0);
            key_ends.push(keys.len() as u32);
            first = next;
        }
        words.extend(ends);
        words.extend(raws);
        words.extend(key_ends);
        data.extend_from_slice(keys);
        Self {
            words: words.as_slice().into(),
            bytes: data.as_slice().into(),
        }
    }

    /// Heap bytes it holds.
    pub(crate) fn heap_bytes(&self) -> usize {
        self.bytes.len() + self.words.len() * size_of::<u32>()
    }

    fn chunks(&self) -> usize {
        self.words.len() / 3
    }

    fn end(&self, chunk: usize) -> usize {
        self.words[chunk] as usize
    }

    fn first_key(&self, chunk: usize) -> &[u8] {
        let n = self.chunks();
        let keys_at = self.end(n - 1);
        let start = chunk
            .checked_sub(1)
            .map_or(0, |prior| self.words[2 * n + prior]) as usize;
        &self.bytes[keys_at + start..keys_at + self.words[2 * n + chunk] as usize]
    }

    /// Look `key` up, decompressing the one chunk that could hold it into
    /// `scratch`: the value's range there.
    pub(crate) fn find(
        &self,
        key: &[u8],
        scratch: &mut Vec<u8>,
    ) -> io::Result<Option<Range<usize>>> {
        // The number of chunks whose first key is at most `key`.
        let (mut low, mut high) = (0, self.chunks());
        while low < high {
            let middle = low + (high - low) / 2;
            if self.first_key(middle) <= key {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        let Some(chunk) = low.checked_sub(1) else {
            return Ok(None);
        };
        let start = chunk.checked_sub(1).map_or(0, |prior| self.end(prior));
        let stored = &self.bytes[start..self.end(chunk)];
        let word = self.words[self.chunks() + chunk];
        let raw = (word & !STORED) as usize;
        // Grown only, so that a lookup does not clear what it overwrites.
        if scratch.len() < raw {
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
}
