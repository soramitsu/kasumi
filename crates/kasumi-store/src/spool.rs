//! Seekable scratch storage. Only independently authenticated ciphertext reaches
//! the temporary file; the random key dies with the final spool owner.
use crate::{ScratchDisk, SecretKey};
use chacha20poly1305::{KeyInit, Tag, XChaCha20Poly1305, XNonce, aead::AeadInPlace};
use kasumi_kv::BackendCloseOutcome;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::{Deref, DerefMut};
use std::os::fd::IntoRawFd;
use std::os::unix::fs::FileExt;
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

const BLOCK: usize = 64 << 10;
const SLOT: u64 = BLOCK as u64 + 40;
// Native directory headers are 4 KiB and pages are a multiple of that. Keeping
// the same authenticated granularity avoids decrypting 64 KiB on every cold
// header/page alternation. Sequential images retain their streaming granularity.
pub(crate) const NATIVE_BLOCK: usize = 4 << 10;
/// Within a ciphertext extent its owner has already reserved, EOF grows in
/// steps of this size rather than by one slot per flushed block: each
/// extension is a filesystem metadata update.
const EXTENT_STEP: u64 = 4 << 20;
pub(crate) const NATIVE_SLOT: u64 = NATIVE_BLOCK as u64 + 40;
// A group serializes append and resize under one owner. Its existing resize
// buffer sets the shared workspace bound for both operations.
pub(crate) const NATIVE_IO_WORKSPACE: usize = BLOCK;
#[derive(Clone, Copy)]
enum SpoolLayout {
    Sequential,
    Native,
}
impl SpoolLayout {
    const fn block_bytes(self) -> usize {
        match self {
            Self::Sequential => BLOCK,
            Self::Native => NATIVE_BLOCK,
        }
    }
    const fn slot_bytes(self) -> u64 {
        match self {
            Self::Sequential => SLOT,
            Self::Native => NATIVE_SLOT,
        }
    }
    fn offset(self, index: u64) -> io::Result<u64> {
        index
            .checked_mul(self.slot_bytes())
            .ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }
    fn ciphertext_len(self, length: u64) -> io::Result<u64> {
        self.offset(length.div_ceil(self.block_bytes() as u64))
    }
}

/// The File must leave Rust ownership before its one observable native close.
/// A missing value means no subsequent destructor may retry the descriptor.
struct NativeFile(Option<std::fs::File>);
impl Deref for NativeFile {
    type Target = std::fs::File;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref().expect("open spool descriptor")
    }
}
impl DerefMut for NativeFile {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut().expect("open spool descriptor")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeClosePhase {
    Open,
    Attempting,
    Drained,
    Unknown(i32),
}

struct FenceOnNativeUnwind<'a>(&'a crate::scratch_disk::Charge, bool);
impl Drop for FenceOnNativeUnwind<'_> {
    fn drop(&mut self) {
        if self.1 {
            self.0.fail_owner();
        }
    }
}

pub struct EncryptedSpool {
    file: NativeFile,
    native_close: NativeClosePhase,
    #[cfg(test)]
    close_entered: bool,
    key: SecretKey,
    id: [u8; 16],
    length: u64,
    // Ciphertext EOF of the owned descriptor. Only this spool resizes or
    // extends it, so block flushes need no fstat to find EOF.
    physical_len: u64,
    position: u64,
    limit: u64,
    layout: SpoolLayout,
    #[cfg(test)]
    authenticated_bytes_read: u64,
    #[cfg(test)]
    ciphertext_writes: u64,
    cached_index: Option<u64>,
    cached: Zeroizing<Vec<u8>>,
    ciphertext: Zeroizing<Vec<u8>>,
    dirty: bool,
    append_digest: Option<Sha256>,
    // Retire the actual file, key and both buffer allocations before the last
    // field makes this anonymous extent's credit available to another owner.
    charge: crate::scratch_disk::Charge,
}

impl std::fmt::Debug for EncryptedSpool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncryptedSpool")
            .field("length", &self.length)
            .field("position", &self.position)
            .field("limit", &self.limit)
            .finish_non_exhaustive()
    }
}

impl EncryptedSpool {
    /// Plan a sequential copy against the full encrypted, rounded extent,
    /// including the installed per-file allowance. This is only a sample.
    /// Every real allocation still goes through file creation and reserve.
    pub fn fits_budget(disk: &ScratchDisk, length: u64) -> io::Result<bool> {
        Self::fits_copies(disk, length, 1)
    }

    /// Include each file's encryption, rounding and separate allowance when
    /// choosing between detached copies and a streaming plan. This hint does
    /// not reserve capacity or replace any actual admission check.
    pub fn fits_copies(disk: &ScratchDisk, length: u64, copies: u64) -> io::Result<bool> {
        let charge = disk
            .file_ceiling(SpoolLayout::Sequential.ciphertext_len(length)?)?
            .checked_mul(copies)
            .ok_or_else(|| io::Error::other("scratch copy charge overflow"))?;
        let sample = disk.snapshot();
        if !sample.filesystem_admission_ready {
            return Err(io::Error::other("scratch filesystem admission unavailable"));
        }
        let margin = sample
            .filesystem_headroom_bytes
            .ok_or_else(|| io::Error::other("scratch filesystem margin unavailable"))?;
        Ok(
            charge <= sample.max_bytes.saturating_sub(sample.charged_bytes)
                && i128::from(charge) <= i128::from(margin),
        )
    }

    pub fn new(disk: &Arc<ScratchDisk>, limit: u64) -> io::Result<Self> {
        Self::new_with_layout(disk, limit, SpoolLayout::Sequential)
    }
    pub(crate) fn new_native(disk: &Arc<ScratchDisk>, limit: u64) -> io::Result<Self> {
        Self::new_with_layout(disk, limit, SpoolLayout::Native)
    }
    fn new_with_layout(
        disk: &Arc<ScratchDisk>,
        limit: u64,
        layout: SpoolLayout,
    ) -> io::Result<Self> {
        if layout.ciphertext_len(limit)? > i64::MAX as u64 {
            return Err(io::Error::other(
                "spool limit exceeds supported file offsets",
            ));
        }
        let key = SecretKey::random().map_err(io::Error::other)?;
        let id = *uuid::Uuid::new_v4().as_bytes();
        let (file, charge) = disk.file()?;
        // Unnamed temporary files have owner-only permissions and cannot be
        // reopened after a crash. No key or pathname is persisted.
        Ok(Self {
            file: NativeFile(Some(file)),
            native_close: NativeClosePhase::Open,
            #[cfg(test)]
            close_entered: false,
            charge,
            key,
            id,
            length: 0,
            physical_len: 0,
            position: 0,
            limit,
            layout,
            #[cfg(test)]
            authenticated_bytes_read: 0,
            #[cfg(test)]
            ciphertext_writes: 0,
            cached_index: None,
            cached: Zeroizing::new(vec![0; layout.block_bytes()]),
            ciphertext: Zeroizing::new(vec![0; layout.slot_bytes() as usize]),
            dirty: false,
            append_digest: Some(Sha256::new()),
        })
    }
    pub fn disk(&self) -> &Arc<ScratchDisk> {
        self.charge.disk()
    }
    pub fn len(&self) -> u64 {
        self.length
    }
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }
    pub fn limit(&self) -> u64 {
        self.limit
    }

    /// Per-operation check without a syscall: the descriptor is still owned
    /// and the shared accounting still admits work. Identity is re-verified
    /// whenever this extent's allocation is observed (`Charge::observe`).
    pub(crate) fn check_owner(&self) -> io::Result<()> {
        if self.file.0.is_none() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.charge.check_admission()
    }

    pub(crate) fn owner_failed(&self) {
        self.charge.fail_owner();
    }

    pub(crate) fn reserve_growth(&mut self, current: u64, requested: u64) -> io::Result<()> {
        self.check_owner()?;
        if current != self.length || requested < current {
            self.owner_failed();
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        self.reserve_length(requested)
    }

    fn reserve_length(&mut self, requested: u64) -> io::Result<()> {
        self.check_owner()?;
        if requested > self.limit {
            return Err(io::Error::from(io::ErrorKind::StorageFull));
        }
        self.charge.grow(self.layout.ciphertext_len(requested)?)
    }

    pub(crate) fn settle_growth(&mut self, actual: u64) -> io::Result<()> {
        self.check_owner()?;
        if actual != self.length {
            self.owner_failed();
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        self.flush_block()?;
        let exact = self.layout.ciphertext_len(actual)?;
        if self.physical_len > exact {
            // EOF grew ahead within the reservation (`flush_block`); the
            // settled extent ends at the last written slot.
            self.file
                .set_len(exact)
                .inspect_err(|_| self.owner_failed())?;
            self.physical_len = exact;
        }
        self.charge.shrink(&self.file, exact)
    }

    /// Admit this stream's growth to `length` before writing it, when the
    /// caller knows a bound. Its extent then grows in steps within that
    /// reservation instead of one block at a time. Freezing the spool settles
    /// whatever it did not write.
    pub fn reserve(&mut self, length: u64) -> io::Result<()> {
        self.reserve_length(length.max(self.length))
    }

    /// Settle a reservation beyond the written stream, if one remains.
    fn settle_reservation(&mut self) -> io::Result<()> {
        if self.charge.reserved_len() > self.layout.ciphertext_len(self.length)? {
            self.settle_growth(self.length)?;
        }
        Ok(())
    }

    /// Write the cached block into the anonymous extent, without device
    /// synchronization. The extent is unlinked before its first write, private
    /// to this process and authenticated block by block, so a crash discards
    /// it and a lost or damaged write fails its read. Synchronizing it would
    /// add no safety; only extent settlement may still need one
    /// (`Charge::shrink`), when the filesystem over-reports allocation.
    pub(crate) fn flush_extent(&mut self) -> io::Result<()> {
        self.check_owner()?;
        self.flush_block()
    }

    /// Enter flush and native closure once without consuming the exact spool.
    /// The caller may dispose it only after Drained is positively observed.
    #[cfg(test)]
    pub(crate) fn close_once(&mut self) -> BackendCloseOutcome {
        self.close_once_with(Self::flush_extent)
    }

    #[cfg(test)]
    fn close_once_with(
        &mut self,
        flush: impl FnOnce(&mut Self) -> io::Result<()>,
    ) -> BackendCloseOutcome {
        if self.close_entered {
            return BackendCloseOutcome::retained(io::ErrorKind::BrokenPipe.into());
        }
        self.close_entered = true;
        let result = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| flush(self))) {
            Ok(result) => result,
            Err(payload) => {
                self.owner_failed();
                std::panic::resume_unwind(payload)
            }
        };
        match result {
            Ok(()) => self.close_native_after_flush(),
            Err(error) => BackendCloseOutcome::retained(error),
        }
    }

    /// The authenticated ciphertext has already been flushed. Consume the
    /// actual descriptor before calling close; a failed syscall is uncertain
    /// and its numeric descriptor must never be retried or rewrapped as File.
    fn close_native_after_flush(&mut self) -> BackendCloseOutcome {
        self.close_native_with(|descriptor| {
            // SAFETY: the File owner is consumed by close_native_with.
            if unsafe { libc::close(descriptor) } == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        })
    }

    fn close_native_with(
        &mut self,
        closer: impl FnOnce(i32) -> io::Result<()>,
    ) -> BackendCloseOutcome {
        if self.native_close != NativeClosePhase::Open {
            return BackendCloseOutcome::retained(io::ErrorKind::BrokenPipe.into());
        }
        self.native_close = NativeClosePhase::Attempting;
        self.charge.native_close_entered();
        let file = self.file.0.take().expect("open spool descriptor");
        let descriptor = file.into_raw_fd();
        self.native_close = NativeClosePhase::Unknown(descriptor);
        let mut fence = FenceOnNativeUnwind(&self.charge, true);
        match closer(descriptor) {
            Ok(()) => {
                fence.1 = false;
                drop(fence);
                self.charge.native_close_drained();
                self.native_close = NativeClosePhase::Drained;
                BackendCloseOutcome::drained(Ok(()))
            }
            Err(error) => BackendCloseOutcome::retained(error),
        }
    }

    pub(crate) fn resize(&mut self, length: u64) -> io::Result<()> {
        self.check_owner()?;
        let block_bytes = self.layout.block_bytes();
        // No cache flush, digest change, logical resize, or physical write occurs
        // until the complete ciphertext resize has been admitted atomically.
        self.reserve_length(length)?;
        self.append_digest = None;
        let saved = self.position;
        if length > self.length {
            self.position = self.length;
            let zeroes = [0; BLOCK];
            while self.length < length {
                let count = (length - self.length).min(block_bytes as u64) as usize;
                self.write_all(&zeroes[..count])?;
            }
        } else if length < self.length {
            self.flush_block()?;
            self.cached_index = None;
            let physical = self.layout.ciphertext_len(length)?;
            self.file
                .set_len(physical)
                .inspect_err(|_| self.owner_failed())?;
            self.physical_len = physical;
            self.length = length;
            if !length.is_multiple_of(block_bytes as u64) {
                self.block(length / block_bytes as u64)?;
                self.cached[(length % block_bytes as u64) as usize..].fill(0);
                self.dirty = true;
                self.flush_block()?;
            }
            self.charge.shrink(&self.file, physical)?;
        }
        self.position = saved.min(length);
        Ok(())
    }
    fn aad(&self, index: u64) -> [u8; 24] {
        let mut aad = [0; 24];
        aad[..16].copy_from_slice(&self.id);
        aad[16..].copy_from_slice(&index.to_be_bytes());
        aad
    }
    fn extend_ciphertext(&mut self, end: u64) -> io::Result<()> {
        if self.physical_len < end {
            // Writing across EOF can trigger speculative filesystem allocation
            // beyond the admitted ciphertext extent. Extend EOF first, validate
            // its allocation, then write entirely within it. EOF grows by a
            // step, but never past the ciphertext extent already reserved, so
            // a stream reserved ahead (`reserve`) extends rarely and any other
            // grows one slot at a time. Reservation alone must not change EOF:
            // unused growth can settle back to the prior authenticated extent
            // without a physical resize.
            let slot = self.layout.slot_bytes();
            let step = self
                .physical_len
                .checked_add(EXTENT_STEP)
                .map(|bytes| bytes / slot * slot)
                .unwrap_or(end);
            let target = end.max(step.min(self.charge.reserved_len()));
            self.file
                .set_len(target)
                .inspect_err(|_| self.owner_failed())?;
            self.physical_len = target;
            self.charge.observe(&self.file)?;
        }
        Ok(())
    }
    fn seal_slot(
        cipher: &XChaCha20Poly1305,
        aad: &[u8; 24],
        plaintext: &[u8],
        slot: &mut [u8],
    ) -> io::Result<()> {
        let (nonce, rest) = slot.split_at_mut(24);
        getrandom::fill(nonce).map_err(|_| io::ErrorKind::Other)?;
        let (payload, tag) = rest.split_at_mut(plaintext.len());
        payload.copy_from_slice(plaintext);
        let mac = cipher
            .encrypt_in_place_detached(XNonce::from_slice(nonce), aad, payload)
            .map_err(|_| io::ErrorKind::InvalidData)?;
        tag.copy_from_slice(&mac);
        Ok(())
    }
    fn flush_block(&mut self) -> io::Result<()> {
        self.check_owner()?;
        if self.dirty {
            let index = self.cached_index.expect("dirty spool has a cached block");
            let cipher = XChaCha20Poly1305::new(self.key.as_bytes().into());
            Self::seal_slot(
                &cipher,
                &self.aad(index),
                &self.cached,
                &mut self.ciphertext,
            )
            .inspect_err(|_| self.owner_failed())?;
            let offset = self.layout.offset(index)?;
            let end = offset
                .checked_add(self.layout.slot_bytes())
                .ok_or(io::ErrorKind::InvalidInput)?;
            self.extend_ciphertext(end)?;
            self.file
                .write_all_at(&self.ciphertext, offset)
                .inspect_err(|_| self.owner_failed())?;
            self.charge.observe(&self.file)?;
            #[cfg(test)]
            {
                self.ciphertext_writes += 1;
            }
            self.dirty = false;
        }
        Ok(())
    }

    /// Native directory pages and segment records append while the group owns its one
    /// serialized I/O workspace. Small or in-place writes use the block cache.
    pub(crate) fn write_native(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.position != self.length || bytes.len() < 3 * NATIVE_BLOCK {
            return self.write_all(bytes);
        }
        self.check_owner()?;
        let end = self
            .length
            .checked_add(bytes.len() as u64)
            .ok_or(io::ErrorKind::StorageFull)?;
        self.reserve_length(end)?;
        let offset = (self.position % NATIVE_BLOCK as u64) as usize;
        let prefix = (NATIVE_BLOCK - offset) % NATIVE_BLOCK;
        self.write_all(&bytes[..prefix])?;
        self.flush_block()?;
        let rest = &bytes[prefix..];
        let full = rest.len() / NATIVE_BLOCK * NATIVE_BLOCK;
        self.append_native_blocks(&rest[..full])?;
        self.write_all(&rest[full..])
    }

    #[inline(never)]
    fn append_native_blocks(&mut self, bytes: &[u8]) -> io::Result<()> {
        debug_assert!(matches!(self.layout, SpoolLayout::Native));
        debug_assert!(
            self.position == self.length && self.length.is_multiple_of(NATIVE_BLOCK as u64)
        );
        const BLOCKS: usize = 8;
        const { assert!(BLOCKS * NATIVE_SLOT as usize <= NATIVE_IO_WORKSPACE) };
        let mut slots = Zeroizing::new([0u8; BLOCKS * NATIVE_SLOT as usize]);
        let cipher = XChaCha20Poly1305::new(self.key.as_bytes().into());
        for chunk in bytes.chunks(BLOCKS * NATIVE_BLOCK) {
            self.check_owner()?;
            let first = self.length / NATIVE_BLOCK as u64;
            let count = chunk.len() / NATIVE_BLOCK;
            let ciphertext = &mut slots[..count * NATIVE_SLOT as usize];
            for (i, (plain, slot)) in chunk
                .chunks_exact(NATIVE_BLOCK)
                .zip(ciphertext.chunks_exact_mut(NATIVE_SLOT as usize))
                .enumerate()
            {
                Self::seal_slot(&cipher, &self.aad(first + i as u64), plain, slot)
                    .inspect_err(|_| self.owner_failed())?;
            }
            self.extend_ciphertext(self.layout.offset(first + count as u64)?)?;
            self.file
                .write_all_at(ciphertext, self.layout.offset(first)?)
                .inspect_err(|_| self.owner_failed())?;
            self.charge.observe(&self.file)?;
            #[cfg(test)]
            {
                self.ciphertext_writes += 1;
            }
            if let Some(digest) = &mut self.append_digest {
                digest.update(chunk);
            }
            self.length += chunk.len() as u64;
            self.position = self.length;
        }
        Ok(())
    }
    fn block(&mut self, index: u64) -> io::Result<()> {
        self.check_owner()?;
        let block_bytes = self.layout.block_bytes();
        if self.cached_index == Some(index) {
            return Ok(());
        }
        self.flush_block()?;
        self.cached_index = None;
        self.cached.fill(0);
        if index < self.length.div_ceil(block_bytes as u64) {
            self.file
                .read_exact_at(&mut self.ciphertext, self.layout.offset(index)?)
                .inspect_err(|_| self.owner_failed())?;
            let nonce: [u8; 24] = self.ciphertext[..24].try_into().expect("fixed nonce");
            let tag: [u8; 16] = self.ciphertext[24 + block_bytes..]
                .try_into()
                .expect("fixed tag");
            let aad = self.aad(index);
            let cipher = XChaCha20Poly1305::new(self.key.as_bytes().into());
            cipher
                .decrypt_in_place_detached(
                    XNonce::from_slice(&nonce),
                    &aad,
                    &mut self.ciphertext[24..24 + block_bytes],
                    Tag::from_slice(&tag),
                )
                .map_err(|_| {
                    self.owner_failed();
                    io::Error::from(io::ErrorKind::InvalidData)
                })?;
            self.cached
                .copy_from_slice(&self.ciphertext[24..24 + block_bytes]);
            #[cfg(test)]
            {
                self.authenticated_bytes_read += self.layout.slot_bytes();
            }
        }
        self.cached_index = Some(index);
        Ok(())
    }
}

impl Read for EncryptedSpool {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.check_owner()?;
        let block_bytes = self.layout.block_bytes();
        if self.position >= self.length || bytes.is_empty() {
            return Ok(0);
        }
        let index = self.position / block_bytes as u64;
        self.block(index)?;
        let offset = (self.position % block_bytes as u64) as usize;
        let count = bytes
            .len()
            .min(block_bytes - offset)
            .min((self.length - self.position) as usize);
        bytes[..count].copy_from_slice(&self.cached[offset..offset + count]);
        self.position += count as u64;
        Ok(count)
    }
}
impl Write for EncryptedSpool {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.check_owner()?;
        let block_bytes = self.layout.block_bytes();
        if bytes.is_empty() {
            return Ok(0);
        }
        if self
            .position
            .checked_add(bytes.len() as u64)
            .is_none_or(|end| end > self.limit)
        {
            return Err(io::Error::from(io::ErrorKind::StorageFull));
        }
        // Seeking is bounded to the existing stream: sparse holes cannot turn
        // one peer's tiny write into unbounded allocation or disk work.
        let index = self.position / block_bytes as u64;
        let offset = (self.position % block_bytes as u64) as usize;
        let count = bytes.len().min(block_bytes - offset);
        let end = self.length.max(self.position + count as u64);
        self.reserve_length(end)?;
        self.block(index)?;
        self.cached[offset..offset + count].copy_from_slice(&bytes[..count]);
        if self.position == self.length {
            if let Some(digest) = &mut self.append_digest {
                digest.update(&bytes[..count]);
            }
        } else {
            self.append_digest = None;
        }
        self.position += count as u64;
        self.length = self.length.max(self.position);
        self.dirty = true;
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.flush_block()
    }
}
impl Seek for EncryptedSpool {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.check_owner()?;
        let position = match position {
            SeekFrom::Start(value) => i128::from(value),
            SeekFrom::Current(value) => i128::from(self.position) + i128::from(value),
            SeekFrom::End(value) => i128::from(self.length) + i128::from(value),
        };
        if position < 0 || position > i128::from(self.length) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        self.position = position as u64;
        Ok(self.position)
    }
}

#[path = "composite_snapshot.rs"]
mod composite_snapshot;
pub use composite_snapshot::SnapshotAssembly;
#[path = "pinned_snapshot.rs"]
mod pinned_snapshot;
pub use pinned_snapshot::StoredSnapshotLayout;
#[path = "replay_snapshot.rs"]
mod replay_snapshot;
pub use replay_snapshot::SnapshotReplay;

#[derive(Clone, Debug)]
enum ImageBacking {
    Spool(Arc<Mutex<EncryptedSpool>>),
    Stored(Arc<Mutex<pinned_snapshot::Pinned>>),
    Replay(Arc<Mutex<replay_snapshot::Replay>>),
    Composite(Arc<Mutex<composite_snapshot::Composite>>),
}

/// An immutable, encrypted snapshot with cheap clones and independent readers.
/// Digest and length are computed only after the producer completes successfully.
#[derive(Clone, Debug)]
pub struct SnapshotImage {
    disk: Arc<ScratchDisk>,
    backing: ImageBacking,
    length: u64,
    sha256: String,
}
impl PartialEq for SnapshotImage {
    fn eq(&self, other: &Self) -> bool {
        self.length == other.length && self.sha256 == other.sha256
    }
}
impl Eq for SnapshotImage {}
impl SnapshotImage {
    pub fn disk(&self) -> &Arc<ScratchDisk> {
        &self.disk
    }
    pub fn capture(
        disk: &Arc<ScratchDisk>,
        limit: u64,
        write: impl FnOnce(&mut dyn Write) -> anyhow::Result<()>,
    ) -> anyhow::Result<Self> {
        let mut spool = EncryptedSpool::new(disk, limit)?;
        write(&mut spool)?;
        Self::freeze(spool)
    }
    pub fn from_bytes(disk: &Arc<ScratchDisk>, bytes: &[u8]) -> anyhow::Result<Self> {
        Self::capture(disk, bytes.len() as u64, |writer| {
            Ok(writer.write_all(bytes)?)
        })
    }
    pub fn freeze(mut spool: EncryptedSpool) -> anyhow::Result<Self> {
        spool.flush()?;
        spool.settle_reservation()?;
        let digest = if let Some(digest) = spool.append_digest.take() {
            digest
        } else {
            spool.rewind()?;
            let mut digest = Sha256::new();
            let mut buffer = Zeroizing::new(vec![0; BLOCK]);
            loop {
                let count = spool.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                digest.update(&buffer[..count]);
            }
            digest
        };
        let length = spool.len();
        Ok(Self {
            disk: spool.disk().clone(),
            backing: ImageBacking::Spool(Arc::new(Mutex::new(spool))),
            length,
            sha256: hex::encode(digest.finalize()),
        })
    }
    pub fn len(&self) -> u64 {
        self.length
    }
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }
    /// Whether this image holds a pinned native read view.
    pub fn is_stored(&self) -> bool {
        matches!(self.backing, ImageBacking::Stored(_))
    }
    /// Whether this image joins newly encoded metadata to unchanged ranges.
    pub fn is_composite(&self) -> bool {
        matches!(self.backing, ImageBacking::Composite(_))
    }
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
    pub fn reader(&self) -> SnapshotReader {
        SnapshotReader {
            image: self.clone(),
            position: 0,
        }
    }
    /// Use only for objects already bounded by a per-record budget.
    pub fn read_bounded(&self, limit: usize) -> anyhow::Result<Vec<u8>> {
        anyhow::ensure!(
            self.length <= limit as u64,
            "snapshot exceeds record budget"
        );
        let mut bytes = Vec::with_capacity(usize::try_from(self.length)?);
        self.reader().read_to_end(&mut bytes)?;
        Ok(bytes)
    }
    fn read_at(&self, position: u64, bytes: &mut [u8]) -> io::Result<usize> {
        match &self.backing {
            ImageBacking::Spool(spool) => {
                let mut spool = spool
                    .lock()
                    .map_err(|_| io::Error::other("snapshot spool poisoned"))?;
                spool.seek(SeekFrom::Start(position))?;
                spool.read(bytes)
            }
            ImageBacking::Stored(pinned) => pinned
                .lock()
                .map_err(|_| io::Error::other("pinned snapshot poisoned"))?
                .read(position, bytes),
            ImageBacking::Replay(replay) => replay
                .lock()
                .map_err(|_| io::Error::other("snapshot replay poisoned"))?
                .read(position, bytes),
            ImageBacking::Composite(composite) => composite
                .lock()
                .map_err(|_| io::Error::other("composite snapshot poisoned"))?
                .read(position, bytes),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SnapshotReader {
    image: SnapshotImage,
    position: u64,
}
impl Read for SnapshotReader {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let count = self.image.read_at(self.position, bytes)?;
        self.position += count as u64;
        Ok(count)
    }
}
impl Seek for SnapshotReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let position = match position {
            SeekFrom::Start(value) => i128::from(value),
            SeekFrom::Current(value) => i128::from(self.position) + i128::from(value),
            SeekFrom::End(value) => i128::from(self.image.length) + i128::from(value),
        };
        if position < 0 || position > i128::from(self.image.length) {
            return Err(io::Error::other("snapshot seek outside stream"));
        }
        self.position = position as u64;
        Ok(self.position)
    }
}

#[path = "retained_spool.rs"]
mod retained_spool;
pub use retained_spool::{RetainedSpool, SpoolClosePhase};

#[cfg(test)]
#[path = "spool_native_close_tests.rs"]
mod native_close_tests;

#[cfg(test)]
#[path = "spool_native_layout_tests.rs"]
mod native_layout_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn close_and_dispose(spool: &mut EncryptedSpool) {
        let outcome = spool.close_once();
        assert_eq!(
            outcome.native_disposition(),
            kasumi_kv::BackendNativeDisposition::Drained
        );
        outcome.into_result().unwrap();
    }

    #[test]
    fn spool_budget_includes_encryption_rounding_and_live_charges() {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = ScratchDisk::isolated_fixture(
            directory.path(),
            (2 * BLOCK) as u64,
            crate::test_utils::TestDiskMemory::new(256 << 20, 4096),
        );
        let length = BLOCK as u64;
        assert!(EncryptedSpool::fits_budget(&disk, length).unwrap());
        assert!(!EncryptedSpool::fits_budget(&disk, 2 * length).unwrap());
        assert!(!EncryptedSpool::fits_copies(&disk, 1, 2).unwrap());
        assert!(EncryptedSpool::fits_copies(&disk, 1, u64::MAX).is_err());
        assert!(EncryptedSpool::fits_budget(&disk, u64::MAX).is_err());
        assert_eq!(disk.snapshot().live_files, 0);
        let mut spool = EncryptedSpool::new(&disk, length).unwrap();
        spool.reserve(length).unwrap();
        assert!(!EncryptedSpool::fits_budget(&disk, length).unwrap());
        drop(spool);
        assert!(EncryptedSpool::fits_budget(&disk, length).unwrap());
    }

    #[test]
    fn unused_reservation_and_denied_growth_preserve_authenticated_physical_extent() {
        let fixture_memory = crate::test_utils::TestDiskMemory::new(256 << 20, 4096);
        let scratch_directory = crate::test_utils::private_tempdir().unwrap();
        use std::os::unix::fs::FileExt;

        let disk = ScratchDisk::isolated_fixture(
            scratch_directory.path(),
            256 << 10,
            fixture_memory.clone(),
        );
        let mut spool = EncryptedSpool::new(&disk, 4 << 20).unwrap();
        spool.write_all(b"original").unwrap();
        spool.flush_extent().unwrap();
        let before_len = spool.file.metadata().unwrap().len();
        let before_charge = disk.snapshot().charged_bytes;
        let mut before = vec![0; before_len as usize];
        spool.file.read_exact_at(&mut before, 0).unwrap();

        spool
            .reserve_growth(spool.len(), (2 * BLOCK) as u64)
            .unwrap();
        assert_eq!(spool.file.metadata().unwrap().len(), before_len);
        assert_eq!(spool.len(), 8);
        assert!(disk.snapshot().charged_bytes > before_charge);
        spool.settle_growth(spool.len()).unwrap();
        assert_eq!(disk.snapshot().charged_bytes, before_charge);
        assert_eq!(spool.file.metadata().unwrap().len(), before_len);

        assert_eq!(
            spool.resize((4 * BLOCK) as u64).unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(spool.file.metadata().unwrap().len(), before_len);
        assert_eq!(spool.len(), 8);
        assert_eq!(disk.snapshot().charged_bytes, before_charge);
        let mut after = vec![0; before_len as usize];
        spool.file.read_exact_at(&mut after, 0).unwrap();
        assert_eq!(after, before);
        spool.rewind().unwrap();
        let mut plaintext = [0; 8];
        spool.read_exact(&mut plaintext).unwrap();
        assert_eq!(&plaintext, b"original");
        close_and_dispose(&mut spool);
        drop(spool);
        assert_eq!(disk.snapshot().charged_bytes, 0);
        assert!(disk.snapshot().filesystem_admission_ready);
    }

    #[test]
    fn a_reserved_stream_extends_its_extent_in_steps_and_freezing_settles_it() {
        let fixture_memory = crate::test_utils::TestDiskMemory::new(256 << 20, 4096);
        let scratch_directory = crate::test_utils::private_tempdir().unwrap();
        let disk = ScratchDisk::isolated_fixture(
            scratch_directory.path(),
            64 << 20,
            fixture_memory.clone(),
        );
        let data: Vec<_> = (0..BLOCK * 3 + 5).map(|i| (i % 251) as u8).collect();

        // Unreserved, EOF never passes the slot being written.
        let mut plain = EncryptedSpool::new(&disk, 32 << 20).unwrap();
        plain.write_all(&data[..BLOCK + 1]).unwrap();
        plain.flush_extent().unwrap();
        assert_eq!(plain.file.metadata().unwrap().len(), 2 * SLOT);
        close_and_dispose(&mut plain);
        drop(plain);
        let idle = disk.snapshot().charged_bytes;

        let mut spool = EncryptedSpool::new(&disk, 32 << 20).unwrap();
        spool.reserve(16 << 20).unwrap();
        assert_eq!(spool.file.metadata().unwrap().len(), 0);
        spool.write_all(&data).unwrap();
        // The first flushed block extended EOF one step, within the reservation.
        let step = EXTENT_STEP / SLOT * SLOT;
        assert_eq!(spool.physical_len, step);
        assert_eq!(spool.file.metadata().unwrap().len(), step);
        let reserved = disk.snapshot().charged_bytes;
        let image = SnapshotImage::freeze(spool).unwrap();
        // Freezing settles the extent at its last written slot and returns
        // the unwritten reservation.
        {
            let ImageBacking::Spool(spool) = &image.backing else {
                panic!("expected a frozen spool")
            };
            let spool = spool.lock().unwrap();
            assert_eq!(spool.physical_len, 4 * SLOT);
            assert_eq!(spool.file.metadata().unwrap().len(), 4 * SLOT);
        }
        let settled = disk.snapshot().charged_bytes;
        assert!(settled < reserved && settled > idle);
        let mut read = Vec::new();
        image.reader().read_to_end(&mut read).unwrap();
        assert_eq!(read, data);
        assert_eq!(image.sha256(), hex::encode(Sha256::digest(&data)));
        drop(image);
        assert_eq!(disk.snapshot().charged_bytes, idle);
    }

    #[test]
    fn interleaved_record_appends_preserve_admission_and_authentication() {
        let fixture_memory = crate::test_utils::TestDiskMemory::new(256 << 20, 4096);
        let scratch_directory = crate::test_utils::private_tempdir().unwrap();
        fn body(sequence: usize, bytes: &mut [u8; 1280]) -> &[u8] {
            let length = 256 + sequence * 37 % 1024;
            for (offset, byte) in bytes[..length].iter_mut().enumerate() {
                *byte = ((sequence + offset * 13) % 251) as u8;
            }
            &bytes[..length]
        }
        fn append(spool: &mut EncryptedSpool, sequence: usize, bytes: &mut [u8; 1280]) {
            let value = body(sequence, bytes);
            spool
                .write_all(&(value.len() as u64).to_be_bytes())
                .unwrap();
            spool.write_all(value).unwrap();
        }
        fn verify(spool: &mut EncryptedSpool, records: usize) {
            spool.flush().unwrap();
            spool.rewind().unwrap();
            let mut expected = [0; 1280];
            let mut actual = [0; 1280];
            for sequence in 0..records {
                let mut prefix = [0; 8];
                spool.read_exact(&mut prefix).unwrap();
                let value = body(sequence, &mut expected);
                assert_eq!(u64::from_be_bytes(prefix), value.len() as u64);
                spool.read_exact(&mut actual[..value.len()]).unwrap();
                assert_eq!(&actual[..value.len()], value);
            }
            assert_eq!(spool.read(&mut actual).unwrap(), 0);
        }

        let disk = ScratchDisk::isolated_fixture(
            scratch_directory.path(),
            64 << 20,
            fixture_memory.clone(),
        );
        let mut commands = EncryptedSpool::new(&disk, 16 << 20).unwrap();
        let mut audit = EncryptedSpool::new(&disk, 16 << 20).unwrap();
        let mut bytes = [0; 1280];
        for sequence in 0..4200 {
            append(&mut commands, sequence, &mut bytes);
            append(&mut audit, sequence * 2, &mut bytes);
            append(&mut audit, sequence * 2 + 1, &mut bytes);
        }
        assert!(commands.len() > 2 << 20);
        assert!(audit.len() > 2 << 20);
        verify(&mut commands, 4200);
        verify(&mut audit, 8400);
        close_and_dispose(&mut commands);
        close_and_dispose(&mut audit);
    }

    #[test]
    fn encrypted_spool_seek_overwrite_and_bounds() {
        let fixture_memory = crate::test_utils::TestDiskMemory::new(256 << 20, 4096);
        let scratch_directory = crate::test_utils::private_tempdir().unwrap();
        let mut spool = EncryptedSpool::new(
            &ScratchDisk::isolated_fixture(
                scratch_directory.path(),
                1 << 20,
                fixture_memory.clone(),
            ),
            (BLOCK * 3) as u64,
        )
        .unwrap();
        let data: Vec<_> = (0..BLOCK * 2 + 31).map(|i| (i % 251) as u8).collect();
        spool.write_all(&data).unwrap();
        spool.seek(SeekFrom::Start(BLOCK as u64 - 5)).unwrap();
        spool.write_all(&[252; 20]).unwrap();
        let mut expected = data;
        expected[BLOCK - 5..BLOCK + 15].fill(252);
        spool.rewind().unwrap();
        let mut actual = Vec::new();
        spool.read_to_end(&mut actual).unwrap();
        assert_eq!(actual, expected);
        assert!(spool.seek(SeekFrom::End(1)).is_err());
        assert!(spool.write_all(&vec![0; BLOCK]).is_err());
        spool.flush().unwrap();
        spool.file.rewind().unwrap();
        let mut disk = Vec::new();
        spool.file.read_to_end(&mut disk).unwrap();
        assert!(!disk.windows(100).any(|window| window == &expected[..100]));
    }
    #[test]
    fn corrupted_or_reordered_blocks_fail_authentication() {
        let fixture_memory = crate::test_utils::TestDiskMemory::new(256 << 20, 4096);
        let scratch_directory = crate::test_utils::private_tempdir().unwrap();
        let mut spool = EncryptedSpool::new(
            &ScratchDisk::isolated_fixture(
                scratch_directory.path(),
                1 << 20,
                fixture_memory.clone(),
            ),
            (BLOCK * 3) as u64,
        )
        .unwrap();
        spool.write_all(&vec![7; BLOCK * 2]).unwrap();
        spool.flush().unwrap();
        spool.file.rewind().unwrap();
        let mut first = vec![0; SLOT as usize];
        spool.file.read_exact(&mut first).unwrap();
        spool.file.write_all(&first).unwrap();
        spool.rewind().unwrap();
        let mut data = vec![0; BLOCK];
        spool.read_exact(&mut data).unwrap();
        assert!(spool.read_exact(&mut data).is_err());
    }
}

#[path = "spool_claim.rs"]
pub(crate) mod claim;
