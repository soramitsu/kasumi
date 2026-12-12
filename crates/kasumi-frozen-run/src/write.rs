use super::*;
use lz4_flex::block;
use sha2::{Digest, Sha256};
use std::{borrow::Cow, fs::File, io::Write, path::Path};

/// Seal unique, strictly ascending binary rows. An empty run is valid.
/// Keys may be up to 4 KiB and values up to 32 MiB. The writer buffers one
/// block and its bounded sparse directory. Successful return means that the
/// file and its directory entry were synchronized. An existing destination
/// is never replaced. A directory-sync failure can leave the new file present.
pub fn seal<K, V>(
    path: impl AsRef<Path>,
    rows: impl IntoIterator<Item = (K, V)>,
) -> io::Result<[u8; 32]>
where
    K: AsRef<[u8]>,
    V: AsRef<[u8]>,
{
    seal_with_codec(path, rows, BlockCodec::Lz4)
}

/// Seal as `seal` does, compressing blocks with `codec`. A run sealed with
/// `BlockCodec::Zstd` is smaller and needs a reader that knows that codec.
pub fn seal_with_codec<K, V>(
    path: impl AsRef<Path>,
    rows: impl IntoIterator<Item = (K, V)>,
    codec: BlockCodec,
) -> io::Result<[u8; 32]>
where
    K: AsRef<[u8]>,
    V: AsRef<[u8]>,
{
    let path = path.as_ref();
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    let mut writer = RunWriter::new(codec);
    for (key, value) in rows {
        writer.push(file.as_file_mut(), key.as_ref(), value.as_ref())?;
    }
    let digest = writer.finish(file.as_file_mut())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path).map_err(|e| e.error)?;
    File::open(parent)?.sync_all()?;
    Ok(digest)
}

#[path = "write_parallel.rs"]
mod parallel;

/// Encode sorted rows as they arrive, retaining a bounded set of blocks and
/// the run's sparse directory. The caller supplies the same output stream
/// for every push and for finish, and owns publication and synchronization.
pub(super) struct RunWriter {
    codec: BlockCodec,
    encoder: BlockEncoder,
    try_parallel: bool,
    queue: Option<Box<parallel::Queue>>,
    directory: Vec<u8>,
    blocks: u32,
    raw: Vec<u8>,
    first: Vec<u8>,
    last: Vec<u8>,
}

impl RunWriter {
    pub(super) fn new(codec: BlockCodec) -> Self {
        let magic = match codec {
            BlockCodec::Lz4 => DIRECTORY_MAGIC,
            BlockCodec::Zstd => DIRECTORY_MAGIC_ZSTD,
        };
        let mut directory = Vec::from(magic.as_slice());
        directory.extend(0u32.to_le_bytes());
        Self {
            codec,
            encoder: BlockEncoder::default(),
            try_parallel: false,
            queue: None,
            directory,
            blocks: 0,
            raw: Vec::with_capacity(BLOCK_TARGET),
            first: Vec::new(),
            last: Vec::new(),
        }
    }

    #[cfg(unix)]
    pub(super) fn live(codec: BlockCodec) -> Self {
        Self {
            try_parallel: true,
            ..Self::new(codec)
        }
    }

    #[cfg(unix)]
    pub(super) fn last_key(&self) -> &[u8] {
        &self.last
    }

    pub(super) fn push(
        &mut self,
        file: &mut impl Write,
        key: &[u8],
        value: &[u8],
    ) -> io::Result<()> {
        if key.len() > MAX_KEY || value.len() > MAX_VALUE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "row exceeds sorted-run limits",
            ));
        }
        // A block is only flushed on the next push, so raw is nonempty
        // after every successful push, even for an empty key and value.
        if !self.raw.is_empty() && key <= self.last.as_slice() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "keys must strictly increase",
            ));
        }
        let record_len = ROW_HEADER + key.len() + value.len();
        if !self.raw.is_empty() && self.raw.len() + record_len > BLOCK_TARGET {
            self.flush_block(file)?;
        }
        if self.raw.is_empty() {
            self.first.clear();
            self.first.extend_from_slice(key);
        }
        self.raw.extend((key.len() as u16).to_le_bytes());
        self.raw.extend((value.len() as u32).to_le_bytes());
        self.raw.extend_from_slice(key);
        self.raw.extend_from_slice(value);
        self.last.clear();
        self.last.extend_from_slice(key);
        Ok(())
    }

    fn flush_block(&mut self, file: &mut impl Write) -> io::Result<()> {
        // Amortize thread creation across large live pieces. Tiny runs,
        // deletion runs and standalone seals stay on the caller thread.
        if self.try_parallel && self.blocks >= 8 {
            self.try_parallel = false;
            self.queue = parallel::Queue::start(self.codec);
        }
        if let Some(queue) = &mut self.queue {
            if self.raw.len() <= BLOCK_TARGET && queue.fits(&self.directory, self.blocks) {
                queue.submit(
                    file,
                    &mut self.directory,
                    &mut self.blocks,
                    &mut self.raw,
                    &mut self.first,
                    &mut self.last,
                )?;
                self.raw.clear();
                return Ok(());
            }
            queue.drain(file, &mut self.directory, &mut self.blocks)?;
        }
        let allow_prefix = check_block(self.directory.len(), self.blocks, &self.first, &self.last)?;
        let encoded = self.encoder.encode(&self.raw, allow_prefix, self.codec)?;
        emit_block(
            file,
            &mut self.directory,
            self.raw.len(),
            &self.first,
            &self.last,
            encoded,
        )?;
        self.blocks += 1;
        // An oversized row is encoded on this thread only. Do not hand
        // its allocation to a worker with the next small block.
        if self.raw.capacity() > BLOCK_TARGET && (self.try_parallel || self.queue.is_some()) {
            self.raw = Vec::with_capacity(BLOCK_TARGET);
        } else {
            self.raw.clear();
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, file: &mut impl Write) -> io::Result<[u8; 32]> {
        if !self.raw.is_empty() {
            self.flush_block(file)?;
        }
        if let Some(queue) = &mut self.queue {
            queue.drain(file, &mut self.directory, &mut self.blocks)?;
        }
        let footer_magic = match self.codec {
            BlockCodec::Lz4 => FOOTER_MAGIC,
            BlockCodec::Zstd => FOOTER_MAGIC_ZSTD,
        };
        self.directory[8..12].copy_from_slice(&self.blocks.to_le_bytes());
        let digest = Sha256::digest(&self.directory).into();
        file.write_all(&self.directory)?;
        file.write_all(&(self.directory.len() as u64).to_le_bytes())?;
        file.write_all(footer_magic)?;
        // The next live piece can reuse both the workers and the buffers.
        self.directory.truncate(DIRECTORY_MAGIC.len() + 4);
        self.blocks = 0;
        if self.raw.capacity() > BLOCK_TARGET {
            self.raw = Vec::with_capacity(BLOCK_TARGET);
        }
        Ok(digest)
    }
}

/// Check the next directory entry and allow front coding only if its
/// intermediate length also fits. Singletons always use canonical rows.
fn check_block(directory_len: usize, blocks: u32, first: &[u8], last: &[u8]) -> io::Result<bool> {
    let metadata_end = directory_len + DIRECTORY_ENTRY_HEADER + first.len() + last.len();
    if blocks as usize >= MAX_BLOCKS || metadata_end > MAX_DIRECTORY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "sorted-run directory limit exceeded",
        ));
    }
    Ok(first != last && metadata_end + 4 <= MAX_DIRECTORY)
}

/// The two LZ4 candidates share a hash table. Keep their initialized
/// output buffers and the front-coded rows for the next ordinary block.
#[derive(Default)]
struct BlockEncoder {
    table: block::CompressTable,
    canonical: Vec<u8>,
    prefixed: Vec<u8>,
    packed_prefix: Vec<u8>,
}

struct EncodedBlock<'a> {
    bytes: Cow<'a, [u8]>,
    prefix_len: Option<u32>,
    zstd: bool,
    digest: [u8; 32],
}

impl BlockEncoder {
    fn compress<'a>(
        table: &mut block::CompressTable,
        input: &[u8],
        output: &'a mut Vec<u8>,
    ) -> io::Result<&'a [u8]> {
        debug_assert!(input.len() < u16::MAX as usize);
        let needed = block::get_maximum_output_size(input.len());
        if output.len() < needed {
            output.reserve_exact(needed - output.len());
            output.resize(needed, 0);
        }
        let len = block::compress_into_with_table(input, &mut output[..needed], table)
            .map_err(|_| invalid("could not compress sorted-run block"))?;
        Ok(&output[..len])
    }

    fn encode(
        &mut self,
        raw: &[u8],
        allow_prefix: bool,
        codec: BlockCodec,
    ) -> io::Result<EncodedBlock<'_>> {
        let mut bytes = if raw.len() > BLOCK_TARGET {
            // Never retain an oversized output or upgrade the table. The
            // large table hashes differently, changing subsequent blocks.
            debug_assert!(!allow_prefix);
            Cow::Owned(block::compress(raw))
        } else {
            Cow::Borrowed(Self::compress(&mut self.table, raw, &mut self.canonical)?)
        };
        let mut prefix_len = None;
        if allow_prefix {
            prefix::encode_into(raw, &mut self.prefixed)?;
            let candidate =
                Self::compress(&mut self.table, &self.prefixed, &mut self.packed_prefix)?;
            // Charge the additional directory field. A tie keeps canonical rows.
            if candidate.len() + 4 < bytes.len() {
                bytes = Cow::Borrowed(candidate);
                prefix_len = Some(self.prefixed.len() as u32);
            }
        }
        let mut zstd = false;
        if codec == BlockCodec::Zstd {
            // Compress only the representation LZ4 preferred. A tie keeps LZ4.
            let stored = if prefix_len.is_some() {
                &self.prefixed[..]
            } else {
                raw
            };
            let candidate = codec::zstd_compress(stored)?;
            if candidate.len() < bytes.len() {
                bytes = Cow::Owned(candidate);
                zstd = true;
            }
        }
        Ok(EncodedBlock {
            digest: Sha256::digest(&bytes).into(),
            bytes,
            prefix_len,
            zstd,
        })
    }
}

/// Emit a block whose directory entry has already passed `check_block`.
fn emit_block(
    file: &mut impl Write,
    directory: &mut Vec<u8>,
    raw_len: usize,
    first: &[u8],
    last: &[u8],
    encoded: EncodedBlock<'_>,
) -> io::Result<()> {
    let EncodedBlock {
        bytes,
        prefix_len,
        zstd,
        digest,
    } = encoded;
    file.write_all(&bytes)?;
    let mut tagged = bytes.len() as u32;
    if prefix_len.is_some() {
        tagged |= PREFIX_FLAG;
    }
    if zstd {
        tagged |= ZSTD_FLAG;
    }
    directory.extend(tagged.to_le_bytes());
    directory.extend((raw_len as u32).to_le_bytes());
    if let Some(len) = prefix_len {
        directory.extend(len.to_le_bytes());
    }
    directory.extend(digest);
    directory.extend((first.len() as u16).to_le_bytes());
    directory.extend((last.len() as u16).to_le_bytes());
    directory.extend_from_slice(first);
    directory.extend_from_slice(last);
    Ok(())
}

#[cfg(test)]
mod encoder_tests {
    use super::*;

    #[test]
    fn reuse_across_oversized_rows_matches_independent_compression() {
        let mut raw = Vec::new();
        for i in 0..400 {
            let key = format!("networkSnapshots/block/{i:010}/timestamp/{i:08}");
            raw.extend((key.len() as u16).to_le_bytes());
            raw.extend(1u32.to_le_bytes());
            raw.extend_from_slice(key.as_bytes());
            raw.push(1);
        }
        assert!(raw.len() < BLOCK_TARGET);
        let mut oversized = Vec::new();
        let size = 3 * BLOCK_TARGET;
        oversized.extend(0u16.to_le_bytes());
        oversized.extend((size as u32).to_le_bytes());
        oversized.resize(ROW_HEADER + size, 42);

        let mut encoder = BlockEncoder::default();
        for codec in [BlockCodec::Lz4, BlockCodec::Zstd] {
            for (rows, allow_prefix) in [
                (&raw, true),
                (&oversized, false),
                (&raw, false),
                (&raw, true),
            ] {
                // The original single-use compressor chooses a fresh hash
                // table for each input, including after a large singleton.
                let mut expected = block::compress(rows);
                let mut prefixed = Vec::new();
                let mut prefix_len = None;
                if allow_prefix {
                    prefix::encode_into(rows, &mut prefixed).unwrap();
                    let candidate = block::compress(&prefixed);
                    if candidate.len() + 4 < expected.len() {
                        expected = candidate;
                        prefix_len = Some(prefixed.len() as u32);
                    }
                }
                let mut zstd = false;
                if codec == BlockCodec::Zstd {
                    let source = if prefix_len.is_some() {
                        &prefixed
                    } else {
                        rows
                    };
                    let candidate = codec::zstd_compress(source).unwrap();
                    if candidate.len() < expected.len() {
                        expected = candidate;
                        zstd = true;
                    }
                }
                let actual = encoder.encode(rows, allow_prefix, codec).unwrap();
                assert_eq!(actual.bytes.as_ref(), expected.as_slice());
                assert_eq!(actual.prefix_len, prefix_len);
                assert_eq!(actual.zstd, zstd);
                assert_eq!(actual.digest, <[u8; 32]>::from(Sha256::digest(&expected)));
                assert!(matches!(encoder.table, block::CompressTable::Small(_)));
                assert!(encoder.canonical.len() <= block::get_maximum_output_size(BLOCK_TARGET));
            }
        }
    }

    #[test]
    fn directory_limits_account_for_the_optional_prefix_length() {
        let room = MAX_DIRECTORY - DIRECTORY_ENTRY_HEADER - 2;
        assert!(check_block(room - 4, 0, b"a", b"b").unwrap());
        assert!(!check_block(room - 3, 0, b"a", b"b").unwrap());
        assert!(!check_block(room, 0, b"a", b"b").unwrap());
        assert!(!check_block(0, 0, b"a", b"a").unwrap());
        assert!(check_block(room + 1, 0, b"a", b"b").is_err());
        assert!(check_block(0, MAX_BLOCKS as u32, b"a", b"b").is_err());
    }
}
