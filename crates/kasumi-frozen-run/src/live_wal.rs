//! A generation-bound append log. Each checksum-protected frame is one atomic
//! batch. Its separately checked header bounds allocation and identifies a torn
//! final frame without interpreting a corrupted length as a crash tail.

#[path = "live_wal_serial.rs"]
mod serial;
use crate::{MAX_KEY, MAX_VALUE, invalid};
use lz4_flex::block;
use serial::SerialWriter;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};

const MAGIC: &[u8; 8] = b"KSLVWAL1";
const WAL_HEADER: usize = 80;
const FRAME_MAGIC: &[u8; 4] = b"KWB1";
const FIELDS: usize = 24;
const DIGEST: usize = 16;
const HEADER: usize = FIELDS + DIGEST;
const PACKED: u32 = 1 << 31;
pub const MAX_WAL_BATCH_BYTES: usize = 64 << 20;
pub const MAX_WAL_BATCH_OPS: usize = 65_536;

/// One ordered mutation. Empty binary keys and values are supported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalOp<'a> {
    Put(&'a [u8], &'a [u8]),
    Delete(&'a [u8]),
}

#[cfg(test)]
std::thread_local! {
    /// File and directory synchronizations this thread has requested, so a
    /// test can require that an operation made none.
    pub(crate) static SYNCS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Make this thread's next unsynchronized WAL write fail, after the
    /// writer has marked itself uncertain, as a device error would.
    pub(crate) static FAIL_NEXT_WRITE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The test-injected write error, if one is due; never otherwise.
#[inline]
pub(crate) fn injected_write_failure() -> io::Result<()> {
    #[cfg(test)]
    if FAIL_NEXT_WRITE.take() {
        return Err(io::Error::from_raw_os_error(libc::EIO));
    }
    Ok(())
}

/// Count one synchronization request for tests; nothing otherwise.
#[inline]
pub(crate) fn note_sync() {
    #[cfg(test)]
    SYNCS.with(|count| count.set(count.get() + 1));
}

/// Flush file data through the device's volatile write cache before acknowledgment.
pub(crate) fn sync_durable(file: &File) -> io::Result<()> {
    sync_to(file, Reach::Durable)
}

/// How far a synchronization carries a file's writes and metadata. Apple
/// systems distinguish these; elsewhere every reach is `fsync`, which is
/// durable on return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Through the device's volatile write cache: durable on return
    /// (`F_FULLFSYNC`).
    Durable,
    /// To the device, ordered before every later write, possibly still in
    /// its volatile cache (`F_BARRIERFSYNC`).
    Ordered,
    /// To the device only (`fsync`). A later `Durable` synchronization of
    /// any file on the device, which flushes the whole cache, makes it
    /// durable; nothing written before that may depend on it.
    Handed,
}

/// Synchronize a file or directory to `reach`.
pub(crate) fn sync_to(file: &File, reach: Reach) -> io::Result<()> {
    note_sync();
    #[cfg(target_vendor = "apple")]
    {
        use std::os::fd::AsRawFd;
        let command = match reach {
            Reach::Durable => libc::F_FULLFSYNC,
            Reach::Ordered => libc::F_BARRIERFSYNC,
            Reach::Handed => return file.sync_data_handed(),
        };
        loop {
            // The command has no argument and does not retain the borrowed fd.
            if unsafe { libc::fcntl(file.as_raw_fd(), command) } == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            match error.kind() {
                io::ErrorKind::Interrupted => {}
                // A file system without barriers flushes instead.
                _ if command == libc::F_BARRIERFSYNC
                    && matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) =>
                {
                    return sync_to(file, Reach::Durable);
                }
                _ => return Err(error),
            }
        }
    }
    #[cfg(not(target_vendor = "apple"))]
    {
        let _ = reach;
        file.sync_all()
    }
}

/// `fsync` without the device cache flush that `File::sync_all` adds on
/// Apple systems.
#[cfg(target_vendor = "apple")]
trait Handed {
    fn sync_data_handed(&self) -> io::Result<()>;
}

#[cfg(target_vendor = "apple")]
impl Handed for File {
    fn sync_data_handed(&self) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        loop {
            // The descriptor is borrowed for the call only.
            if unsafe { libc::fsync(self.as_raw_fd()) } == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

fn reserve<T>(buffer: &mut Vec<T>, additional: usize) -> io::Result<()> {
    buffer
        .try_reserve_exact(additional)
        .map_err(|_| io::ErrorKind::OutOfMemory.into())
}

fn varint_len(value: usize) -> usize {
    ((usize::BITS - value.leading_zeros()) as usize)
        .max(1)
        .div_ceil(7)
}

fn put_varint(out: &mut Vec<u8>, mut value: usize) {
    while value >= 128 {
        out.push(value as u8 | 128);
        value >>= 7;
    }
    out.push(value as u8);
}

fn get_varint(input: &mut &[u8]) -> io::Result<usize> {
    let mut value = 0u32;
    for index in 0..5 {
        let (&byte, rest) = input
            .split_first()
            .ok_or_else(|| invalid("truncated WAL length"))?;
        *input = rest;
        if index == 4 && byte > 15 {
            break;
        }
        value |= u32::from(byte & 127) << (7 * index);
        if byte < 128 {
            if index != 0 && byte == 0 {
                break;
            }
            return Ok(value as usize);
        }
    }
    Err(invalid("invalid WAL length"))
}

/// Validate every operation before touching the file and return the exact raw
/// payload length, including all operation and length fields.
pub(crate) fn validate_wal_batch(ops: &[WalOp<'_>]) -> io::Result<usize> {
    let limit = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "WAL batch exceeds storage limits",
        )
    };
    if ops.len() > MAX_WAL_BATCH_OPS {
        return Err(limit());
    }
    let mut size = 0usize;
    for op in ops {
        let (key, value) = match *op {
            WalOp::Put(key, value) => (key, Some(value)),
            WalOp::Delete(key) => (key, None),
        };
        if key.len() > MAX_KEY || value.is_some_and(|value| value.len() > MAX_VALUE) {
            return Err(limit());
        }
        size += varint_len(key.len() * 2 + usize::from(value.is_none())) + key.len();
        if let Some(value) = value {
            size += varint_len(value.len()) + value.len();
        }
        if size > MAX_WAL_BATCH_BYTES {
            return Err(limit());
        }
    }
    Ok(size)
}

fn encode_ops(out: &mut Vec<u8>, ops: &[WalOp<'_>]) {
    for op in ops {
        match *op {
            WalOp::Put(key, value) => {
                put_varint(out, key.len() * 2);
                put_varint(out, value.len());
                out.extend_from_slice(key);
                out.extend_from_slice(value);
            }
            WalOp::Delete(key) => {
                put_varint(out, key.len() * 2 + 1);
                out.extend_from_slice(key);
            }
        }
    }
}

fn decode_ops(mut raw: &[u8], count: usize) -> io::Result<Vec<WalOp<'_>>> {
    let mut ops = Vec::new();
    reserve(&mut ops, count)?;
    for _ in 0..count {
        let code = get_varint(&mut raw)?;
        let key_size = code >> 1;
        if key_size > MAX_KEY {
            return Err(invalid("WAL key exceeds storage limit"));
        }
        if code & 1 != 0 {
            ops.push(WalOp::Delete(crate::take(&mut raw, key_size)?));
        } else {
            let value_size = get_varint(&mut raw)?;
            if value_size > MAX_VALUE {
                return Err(invalid("WAL value exceeds storage limit"));
            }
            let key = crate::take(&mut raw, key_size)?;
            let value = crate::take(&mut raw, value_size)?;
            ops.push(WalOp::Put(key, value));
        }
    }
    if !raw.is_empty() {
        return Err(invalid("unexpected bytes after WAL operations"));
    }
    Ok(ops)
}

pub(crate) fn wal_header(base: u64, root: [u8; 32]) -> [u8; WAL_HEADER] {
    let mut bytes = [0; WAL_HEADER];
    bytes[..8].copy_from_slice(MAGIC);
    bytes[8..16].copy_from_slice(&base.to_le_bytes());
    bytes[16..48].copy_from_slice(&root);
    let digest = Sha256::digest(&bytes[..48]);
    bytes[48..].copy_from_slice(&digest);
    bytes
}

fn generation_digest(header: &[u8; WAL_HEADER]) -> [u8; DIGEST] {
    header[WAL_HEADER - DIGEST..].try_into().unwrap()
}

struct Frame {
    count: usize,
    raw: usize,
    stored: usize,
    compressed: bool,
}

fn frame_header(
    previous: &[u8; DIGEST],
    sequence: u64,
    count: usize,
    raw: usize,
    stored: usize,
    compressed: bool,
) -> [u8; HEADER] {
    let mut header = [0; HEADER];
    header[..4].copy_from_slice(FRAME_MAGIC);
    header[4..12].copy_from_slice(&sequence.to_le_bytes());
    header[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    header[16..20].copy_from_slice(&(raw as u32).to_le_bytes());
    let encoded = stored as u32 | if compressed { PACKED } else { 0 };
    header[20..24].copy_from_slice(&encoded.to_le_bytes());
    let digest = frame_digest(previous, &header[..FIELDS]);
    header[FIELDS..].copy_from_slice(&digest[..DIGEST]);
    header
}

fn parse_header(bytes: &[u8; HEADER], previous: &[u8; DIGEST], sequence: u64) -> io::Result<Frame> {
    let fields = &bytes[..FIELDS];
    if &fields[..4] != FRAME_MAGIC
        || fields[4..12] != sequence.to_le_bytes()
        || frame_digest(previous, fields) != bytes[FIELDS..]
    {
        return Err(invalid("WAL frame header checksum or sequence mismatch"));
    }
    frame_bounds(fields).ok_or_else(|| invalid("invalid WAL frame bounds"))
}

/// The little-endian header word at `at`, if the prefix holds all of it.
fn field_word(fields: &[u8], at: usize) -> Option<usize> {
    let bytes = fields.get(at..at + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().unwrap()) as usize)
}

/// The values a header word can still take, given the low bytes of it that
/// a prefix holds: `low` plus any multiple of `step`.
#[derive(Clone, Copy)]
struct Word {
    low: u64,
    step: u64,
}

impl Word {
    fn of(fields: &[u8], at: usize) -> Self {
        let present = fields.get(at..).unwrap_or_default();
        let present = &present[..present.len().min(4)];
        let mut word = [0; 4];
        word[..present.len()].copy_from_slice(present);
        Self {
            low: u64::from(u32::from_le_bytes(word)),
            step: 1 << (8 * present.len()),
        }
    }

    fn complete(self) -> bool {
        self.step == 1 << 32
    }

    /// The largest value this word can take that is at most `limit`.
    fn most(self, limit: u64) -> Option<u64> {
        (self.low <= limit).then(|| self.low + (limit - self.low) / self.step * self.step)
    }

    /// Whether this word and `other` can hold one common value of at most
    /// `limit`: their known low bytes agree and the larger fits.
    fn meets(self, other: Word, limit: u64) -> bool {
        let step = self.step.min(other.step);
        self.low % step == other.low % step && self.low.max(other.low) <= limit
    }
}

/// Whether a header prefix could begin a valid frame: every field, including
/// one cut short, can still take a value that meets the frame bounds
/// together with the others.
fn plausible_fields(fields: &[u8]) -> bool {
    if fields.len() >= FIELDS {
        // A batch also holds at most its operations at their largest.
        return frame_bounds(fields)
            .is_some_and(|frame| frame.raw as u64 <= frame.count as u64 * max_op_bytes());
    }
    let count = Word::of(fields, 12);
    let raw = Word::of(fields, 16);
    let encoded = Word::of(fields, 20);
    let (ops, bytes) = (MAX_WAL_BATCH_OPS as u64, MAX_WAL_BATCH_BYTES as u64);
    let Some(raw_most) = raw.most(bytes) else {
        return false;
    };
    if count.most(ops).is_none() || count.low > raw_most {
        return false;
    }
    if count.complete() && raw.low > count.low * max_op_bytes() {
        return false;
    }
    // An empty batch has an empty payload, and only an empty batch does.
    let zero = Word {
        low: 0,
        step: 1 << 32,
    };
    if (count.complete() && count.low == 0 && !raw.meets(zero, 0))
        || (raw.complete() && raw.low == 0 && !count.meets(zero, 0))
    {
        return false;
    }
    if fields.len() <= 20 {
        return true;
    }
    // The stored length is the raw length when unpacked, or a shorter packed
    // length from which LZ4 can expand the raw length (at least one 255th of
    // it, and nonzero), as `frame_bounds` requires of a complete header. The
    // cut word's top flag bit is unknown. Take the least such length that
    // the present low bytes allow.
    let floor = raw_most.div_ceil(255).max(1);
    let least_packed = floor + (encoded.low + encoded.step - floor % encoded.step) % encoded.step;
    encoded.meets(raw, bytes) || least_packed < raw_most
}

/// The most bytes one operation can occupy: a put with both lengths at
/// their limits.
fn max_op_bytes() -> u64 {
    (varint_len(MAX_KEY * 2) + MAX_KEY + varint_len(MAX_VALUE) + MAX_VALUE) as u64
}

/// A varint prefix: its value when complete, None when the input ends inside
/// it, or an error when no further bytes could make it canonical.
fn varint_prefix(input: &mut &[u8]) -> io::Result<Option<usize>> {
    let mut probe = *input;
    match get_varint(&mut probe) {
        Ok(value) => {
            *input = probe;
            Ok(Some(value))
        }
        Err(_) if input.len() < 5 && input.iter().all(|&byte| byte >= 128) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether a put whose code and key take `base` bytes can, with some value
/// length, occupy between `lo` and `hi` bytes in all. The value length must
/// be congruent to `low` modulo `modulus`, at least `least` and encoded in at
/// least `min_len` bytes, as the present bytes of its length require.
fn value_fits(
    base: usize,
    (lo, hi): (usize, usize),
    (low, modulus, least, min_len): (usize, usize, usize, usize),
) -> bool {
    (min_len.max(1)..=varint_len(MAX_VALUE)).any(|len| {
        let encodable_lo = if len == 1 { 0 } else { 1 << (7 * (len - 1)) };
        let encodable_hi = (1usize << (7 * len)) - 1;
        let Some(hi) = hi.checked_sub(base + len) else {
            return false;
        };
        let lo = encodable_lo.max(least).max(lo.saturating_sub(base + len));
        let hi = encodable_hi.min(MAX_VALUE).min(hi);
        lo <= hi && lo + (low + modulus - lo % modulus) % modulus <= hi
    })
}

/// The values a cut varint can still complete to, given its present bytes
/// (all with the continuation bit set): their low bits and the modulus and
/// least value that fix them.
fn completion(prefix: &[u8]) -> (usize, usize, usize) {
    let low = prefix.iter().enumerate().fold(0, |low, (i, &byte)| {
        low | usize::from(byte & 127) << (7 * i)
    });
    let modulus = 1 << (7 * prefix.len());
    let least = if prefix.is_empty() { 0 } else { low + modulus };
    (low, modulus, least)
}

/// Whether the present bytes of an unpacked payload of `raw` bytes could
/// begin its `count` operations. Every length read so far must be canonical
/// and within the storage limits, and some completion of what is cut short
/// must let the operations, each one byte to its largest, fill the batch
/// exactly.
fn plausible_ops(mut rest: &[u8], count: usize, raw: usize) -> io::Result<()> {
    let beyond = || invalid("WAL operations do not fit their batch");
    let largest = max_op_bytes() as usize;
    let mut start = 0;
    for done in 0..count {
        let after = count - done - 1;
        let remaining = raw.checked_sub(start).ok_or_else(beyond)?;
        // The sizes this operation can have so that those after it fit.
        let Some(hi) = remaining.checked_sub(after) else {
            return Err(beyond());
        };
        let span = (remaining.saturating_sub(after.saturating_mul(largest)), hi);
        let fits = |size: usize| (span.0..=span.1).contains(&size);
        let code_bytes = rest.len();
        let code = match varint_prefix(&mut rest)? {
            Some(code) => code,
            None => {
                // Some key length and kind the present bytes allow must fit.
                let (low, modulus, least) = completion(rest);
                let mut codes = (least..=2 * MAX_KEY + 1)
                    .skip((low + modulus - least % modulus) % modulus)
                    .step_by(modulus);
                let any = codes.any(|code| {
                    let base = varint_len(code) + (code >> 1);
                    if code & 1 == 1 {
                        fits(base)
                    } else {
                        value_fits(base, span, (0, 1, 0, 1))
                    }
                });
                return if any { Ok(()) } else { Err(beyond()) };
            }
        };
        let key = code >> 1;
        if key > MAX_KEY {
            return Err(invalid("WAL key exceeds storage limit"));
        }
        let code_len = code_bytes - rest.len();
        let (value_len, value) = if code & 1 == 0 {
            let value_bytes = rest.len();
            match varint_prefix(&mut rest)? {
                Some(value) if value > MAX_VALUE => {
                    return Err(invalid("WAL value exceeds storage limit"));
                }
                Some(value) => (value_bytes - rest.len(), value),
                None => {
                    let (low, modulus, least) = completion(rest);
                    let shape = (low, modulus, least, rest.len() + 1);
                    return if least <= MAX_VALUE && value_fits(code_len + key, span, shape) {
                        Ok(())
                    } else {
                        Err(beyond())
                    };
                }
            }
        } else {
            (0, 0)
        };
        if !fits(code_len + key + value_len + value) {
            return Err(beyond());
        }
        if rest.len() < key + value {
            return Ok(());
        }
        rest = &rest[key + value..];
        start += code_len + key + value_len + value;
    }
    Ok(())
}

/// The frame that complete header fields describe, if they are within bounds.
fn frame_bounds(fields: &[u8]) -> Option<Frame> {
    let count = field_word(fields, 12)?;
    let raw = field_word(fields, 16)?;
    let encoded = field_word(fields, 20)? as u32;
    let stored = (encoded & !PACKED) as usize;
    let compressed = encoded & PACKED != 0;
    if raw > MAX_WAL_BATCH_BYTES
        || count > MAX_WAL_BATCH_OPS
        || count > raw
        || (count == 0 && raw != 0)
        || (compressed && (stored >= raw || !crate::codec::lz4_lengths_possible(stored, raw)))
        || (!compressed && stored != raw)
    {
        return None;
    }
    Some(Frame {
        count,
        raw,
        stored,
        compressed,
    })
}

/// Expand a stored payload into the raw batch encoding when it is packed.
fn expand<'a>(frame: &Frame, stored: &'a [u8], decoded: &'a mut Vec<u8>) -> io::Result<&'a [u8]> {
    if !frame.compressed {
        return Ok(stored);
    }
    decoded.clear();
    reserve(decoded, frame.raw)?;
    decoded.resize(frame.raw, 0);
    let size = block::decompress_into(stored, decoded)
        .map_err(|_| invalid("invalid WAL compressed payload"))?;
    if size != frame.raw {
        return Err(invalid("WAL decompressed size mismatch"));
    }
    Ok(decoded.as_slice())
}

fn frame_digest(prefix: &[u8], stored: &[u8]) -> [u8; DIGEST] {
    let mut hasher = Sha256::new();
    hasher.update(prefix);
    hasher.update(stored);
    hasher.finalize()[..DIGEST].try_into().unwrap()
}

/// Visit every complete frame and return the last sequence, the end of the
/// last complete frame, the file length and the last frame digest. A final
/// frame cut short ends the scan. With `check_torn_tail`, what such a frame
/// already has must also be able to begin a valid frame: header fields within
/// bounds, checksum bytes that match what they cover, and a complete payload
/// that decodes. An incomplete compressed payload cannot be checked and is
/// skipped on its header alone. Only such prefixes are taken for a torn
/// append.
fn read_frames(
    file: &File,
    base: u64,
    root: [u8; 32],
    check_torn_tail: bool,
    visit: impl FnMut(u64, &[WalOp<'_>]) -> io::Result<()>,
) -> io::Result<(u64, u64, u64, [u8; DIGEST])> {
    read_frames_with(file, base, root, check_torn_tail, false, visit)
}

/// [`read_frames`], and with `discard_invalid` the scan also ends at the
/// first frame that is not valid, wherever its damage lies: what a WAL
/// written without per-commit synchronization can hold after a power loss.
fn read_frames_with(
    file: &File,
    base: u64,
    root: [u8; 32],
    check_torn_tail: bool,
    discard_invalid: bool,
    mut visit: impl FnMut(u64, &[WalOp<'_>]) -> io::Result<()>,
) -> io::Result<(u64, u64, u64, [u8; DIGEST])> {
    let length = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    reader.seek(SeekFrom::Start(0))?;
    let mut start = [0; WAL_HEADER];
    reader.read_exact(&mut start)?;
    if start != wal_header(base, root) {
        return Err(invalid("WAL generation or header checksum mismatch"));
    }
    let mut end = WAL_HEADER as u64;
    let mut sequence = base;
    let mut previous = generation_digest(&start);
    let mut stored = Vec::new();
    let mut decoded = Vec::new();
    // Only damage ends a discarding scan; I/O and allocation errors do not.
    let damaged = |error: &io::Error| discard_invalid && error.kind() == io::ErrorKind::InvalidData;
    while end < length {
        let next = sequence
            .checked_add(1)
            .ok_or_else(|| invalid("WAL sequence overflow"))?;
        let read = read_frame(
            &mut reader,
            length - end,
            &previous,
            next,
            check_torn_tail,
            &mut stored,
            &mut decoded,
        );
        let (frame, frame_bytes, digest) = match read {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(error) if damaged(&error) => break,
            Err(error) => return Err(error),
        };
        let ops = match expand(&frame, &stored, &mut decoded)
            .and_then(|raw| decode_ops(raw, frame.count))
        {
            Ok(ops) => ops,
            Err(error) if damaged(&error) => break,
            Err(error) => return Err(error),
        };
        visit(next, &ops)?;
        previous = digest;
        sequence = next;
        end += frame_bytes;
    }
    Ok((sequence, end, length, previous))
}

/// Read the frame at the reader's position, `remaining` bytes before the
/// end of the file, into `stored`: its fields, length and digest once its
/// checksums hold, or None for a final frame cut short.
fn read_frame(
    reader: &mut BufReader<&File>,
    remaining: u64,
    previous: &[u8; DIGEST],
    next: u64,
    check_torn_tail: bool,
    stored: &mut Vec<u8>,
    decoded: &mut Vec<u8>,
) -> io::Result<Option<(Frame, u64, [u8; DIGEST])>> {
    let head_bytes = remaining.min(HEADER as u64) as usize;
    let mut header = [0; HEADER];
    reader.read_exact(&mut header[..head_bytes])?;
    if head_bytes < HEADER {
        // A valid short write begins with the expected frame marker and sequence.
        let marker = FRAME_MAGIC.len().min(head_bytes);
        let seq_bytes = head_bytes.saturating_sub(marker).min(8);
        if header[..marker] != FRAME_MAGIC[..marker]
            || header[marker..marker + seq_bytes] != next.to_le_bytes()[..seq_bytes]
        {
            return Err(invalid("unexpected bytes at WAL tail"));
        }
        if check_torn_tail {
            let fields = &header[..head_bytes.min(FIELDS)];
            if !plausible_fields(fields) {
                return Err(invalid("WAL tail fields out of bounds"));
            }
            if head_bytes > FIELDS
                && header[FIELDS..head_bytes]
                    != frame_digest(previous, &header[..FIELDS])[..head_bytes - FIELDS]
            {
                return Err(invalid("WAL tail checksum mismatch"));
            }
        }
        return Ok(None);
    }
    let frame = parse_header(&header, previous, next)?;
    let frame_bytes = (HEADER + frame.stored + DIGEST) as u64;
    if remaining < frame_bytes {
        let present = remaining - HEADER as u64;
        if check_torn_tail && !plausible_fields(&header[..FIELDS]) {
            return Err(invalid("WAL tail fields out of bounds"));
        }
        if check_torn_tail {
            // Allocation failure is reported as such, not as damage.
            let damage = |error: io::Error| match error.kind() {
                io::ErrorKind::OutOfMemory => error,
                _ => invalid("WAL tail payload is not a valid batch"),
            };
            let have = present.min(frame.stored as u64) as usize;
            // A packed prefix cannot be checked before it is complete.
            if have < frame.stored && frame.compressed {
                return Ok(None);
            }
            stored.clear();
            reserve(stored, have)?;
            stored.resize(have, 0);
            reader.read_exact(stored)?;
            if have == frame.stored {
                let trailer = (present - frame.stored as u64) as usize;
                let mut digest = [0; DIGEST];
                reader.read_exact(&mut digest[..trailer])?;
                if digest[..trailer] != frame_digest(&header, stored)[..trailer] {
                    return Err(invalid("WAL tail checksum mismatch"));
                }
                expand(&frame, stored, decoded)
                    .and_then(|raw| decode_ops(raw, frame.count))
                    .map_err(damage)?;
            } else {
                plausible_ops(stored, frame.count, frame.raw).map_err(damage)?;
            }
        }
        return Ok(None);
    }
    stored.clear();
    reserve(stored, frame.stored)?;
    stored.resize(frame.stored, 0);
    reader.read_exact(stored)?;
    let mut digest = [0; DIGEST];
    reader.read_exact(&mut digest)?;
    if frame_digest(&header, stored) != digest {
        return Err(invalid("WAL payload checksum mismatch"));
    }
    Ok(Some((frame, frame_bytes, digest)))
}

/// Reuse both encodings between commits. The compressed scratch remains
/// initialized up to its largest request. Only the returned frame is emitted.
struct FrameEncoder {
    raw: Vec<u8>,
    packed: Vec<u8>,
    table: block::CompressTable,
}

impl FrameEncoder {
    fn new() -> Self {
        Self {
            raw: Vec::new(),
            packed: Vec::new(),
            table: block::CompressTable::small(),
        }
    }

    fn encode(
        &mut self,
        ops: &[WalOp<'_>],
        size: usize,
        next: u64,
        previous: &[u8; DIGEST],
    ) -> io::Result<(&[u8], [u8; DIGEST])> {
        self.raw.clear();
        reserve(&mut self.raw, HEADER + size + DIGEST)?;
        push_raw_frame(&mut self.raw, ops);
        let frame =
            compress_frame(&self.raw, &mut self.packed, &mut self.table)?.unwrap_or(&mut self.raw);
        let digest = seal_frame(frame, ops.len(), size, next, previous);
        Ok((frame, digest))
    }
}

// Leave space for the generation-dependent header and checksum. A replay
// can prepare the payload before the writer knows whether it must rotate.
fn push_raw_frame(out: &mut Vec<u8>, ops: &[WalOp<'_>]) {
    out.resize(out.len() + HEADER, 0);
    encode_ops(out, ops);
    out.resize(out.len() + DIGEST, 0);
}

// Return the packed frame only when it actually saves space. The scratch
// buffer belongs to the current WAL generation and is reused in frame order.
fn compress_frame<'a>(
    raw: &[u8],
    packed: &'a mut Vec<u8>,
    table: &mut block::CompressTable,
) -> io::Result<Option<&'a mut [u8]>> {
    let size = raw.len() - HEADER - DIGEST;
    if size < 128 {
        return Ok(None);
    }
    let capacity = block::get_maximum_output_size(size);
    let needed = HEADER + capacity + DIGEST;
    if needed > packed.len() {
        reserve(packed, needed - packed.len())?;
        packed.resize(needed, 0);
    }
    let bytes = block::compress_into_with_table(
        &raw[HEADER..HEADER + size],
        &mut packed[HEADER..HEADER + capacity],
        table,
    )
    .map_err(|_| invalid("could not compress WAL batch"))?;
    Ok((bytes < size).then(|| &mut packed[..HEADER + bytes + DIGEST]))
}

fn seal_frame(
    frame: &mut [u8],
    count: usize,
    size: usize,
    next: u64,
    previous: &[u8; DIGEST],
) -> [u8; DIGEST] {
    let trailer = frame.len() - DIGEST;
    let stored = trailer - HEADER;
    let header = frame_header(previous, next, count, size, stored, stored < size);
    frame[..HEADER].copy_from_slice(&header);
    let digest = frame_digest(&header, &frame[HEADER..trailer]);
    frame[trailer..].copy_from_slice(&digest);
    digest
}

/// The file is held under the engine's exclusive lock for the complete lifetime
/// of this writer. A write or device synchronization failure seals it until reopen.
pub(crate) struct Wal {
    file: File,
    end: u64,
    sequence: u64,
    previous: [u8; DIGEST],
    fenced: bool,
    syncs: u64,
    encoder: FrameEncoder,
    serial: SerialWriter,
}

impl Wal {
    fn new(file: File, end: u64, sequence: u64, syncs: u64, previous: [u8; DIGEST]) -> Self {
        Self {
            file,
            end,
            sequence,
            previous,
            fenced: false,
            syncs,
            encoder: FrameEncoder::new(),
            serial: SerialWriter::default(),
        }
    }

    pub(crate) fn initialize(file: File, base: u64, root: [u8; 32]) -> io::Result<Self> {
        Self::initialize_to(file, base, root, Reach::Durable)
    }

    /// [`Wal::initialize`], synchronizing the header only to `reach`.
    pub(crate) fn initialize_to(
        mut file: File,
        base: u64,
        root: [u8; 32],
        reach: Reach,
    ) -> io::Result<Self> {
        if file.metadata()?.len() != 0 {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "WAL file already contains data",
            ));
        }
        file.seek(SeekFrom::Start(0))?;
        let header = wal_header(base, root);
        file.write_all(&header)?;
        sync_to(&file, reach)?;
        Ok(Self::new(
            file,
            WAL_HEADER as u64,
            base,
            1,
            generation_digest(&header),
        ))
    }

    /// Recover the WAL: replay its complete frames and truncate what follows
    /// them. A frame cut short may end it; with `discard_invalid`, so may any
    /// frame that is not valid, as a WAL written without per-commit
    /// synchronization can hold after a power loss.
    pub(crate) fn open(
        mut file: File,
        base: u64,
        root: [u8; 32],
        discard_invalid: bool,
        visit: impl FnMut(u64, &[WalOp<'_>]) -> io::Result<()>,
    ) -> io::Result<Self> {
        let (sequence, end, length, previous) =
            read_frames_with(&file, base, root, false, discard_invalid, visit)?;
        if end != length {
            file.set_len(end)?;
        }
        // A full frame may have survived only in the operating system's cache
        // after process death between write and sync. Stabilize the recovered
        // prefix, including any tail truncation, before returning a writer.
        let needs_sync = length != WAL_HEADER as u64;
        if needs_sync {
            sync_durable(&file)?;
        }
        file.seek(SeekFrom::Start(end))?;
        Ok(Self::new(
            file,
            end,
            sequence,
            u64::from(needs_sync),
            previous,
        ))
    }

    /// Visit every complete frame without repairing anything and return the
    /// last complete sequence. The file may end inside a frame only when
    /// `allow_incomplete_tail` is set; the bytes of that frame are then left
    /// in place and ignored, as recovery would before truncating them. Bytes
    /// that cannot begin the next frame fail either way. A tolerated tail must
    /// also be able to begin a valid frame: fields within bounds, checksum
    /// bytes that agree with what they cover and, once its payload is
    /// complete, a payload that decodes. An incomplete compressed payload
    /// cannot be checked before it is complete: only its header is.
    pub(crate) fn read_sealed(
        file: &File,
        base: u64,
        root: [u8; 32],
        allow_incomplete_tail: bool,
        visit: impl FnMut(u64, &[WalOp<'_>]) -> io::Result<()>,
    ) -> io::Result<u64> {
        let (sequence, end, length, _) =
            read_frames(file, base, root, allow_incomplete_tail, visit)?;
        if end != length && !allow_incomplete_tail {
            return Err(invalid("incomplete WAL in read-only database"));
        }
        Ok(sequence)
    }

    pub(crate) fn len(&self) -> u64 {
        self.end
    }
    pub(crate) fn sequence(&self) -> u64 {
        self.sequence
    }
    pub(crate) fn syncs(&self) -> u64 {
        self.syncs
    }
    pub(crate) fn is_fenced(&self) -> bool {
        self.fenced
    }

    pub(crate) fn append(&mut self, ops: &[WalOp<'_>]) -> io::Result<u64> {
        self.append_with(ops, SerialWriter::write)
    }

    /// Append one frame without synchronizing it: the caller makes it
    /// durable later. A write failure still fences the writer.
    pub(crate) fn append_unsynced(&mut self, ops: &[WalOp<'_>]) -> io::Result<u64> {
        self.append_with(ops, |_, file, _, frame| {
            injected_write_failure()?;
            file.write_all(frame)?;
            Ok(0)
        })
    }

    /// A second descriptor for this WAL, for synchronizing it from elsewhere.
    pub(crate) fn duplicate(&self) -> io::Result<File> {
        self.file.try_clone()
    }

    fn append_with(
        &mut self,
        ops: &[WalOp<'_>],
        write: impl FnOnce(&mut SerialWriter, &mut File, u64, &[u8]) -> io::Result<u64>,
    ) -> io::Result<u64> {
        if self.fenced {
            return Err(io::Error::other("WAL writer requires recovery"));
        }
        let size = validate_wal_batch(ops)?;
        let next = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| io::Error::other("WAL sequence exhausted"))?;
        let (frame, digest) = self.encoder.encode(ops, size, next, &self.previous)?;
        let end = self
            .end
            .checked_add(frame.len() as u64)
            .ok_or_else(|| io::Error::other("WAL file size exhausted"))?;
        // Mark uncertain before the first effect and keep the writer fenced on error.
        self.fenced = true;
        let syncs = write(&mut self.serial, &mut self.file, self.end, frame)?;
        self.syncs = self.syncs.saturating_add(syncs);
        self.previous = digest;
        self.sequence = next;
        self.end = end;
        self.fenced = false;
        Ok(next)
    }
}

#[path = "live_wal_group.rs"]
mod group;
pub(crate) use group::WalGroup;

#[cfg(test)]
#[path = "live_wal_tests.rs"]
mod tests;
