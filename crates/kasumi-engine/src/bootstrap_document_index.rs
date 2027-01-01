//! A large bootstrap already has an immutable, authenticated row sequence.
//! Index content addresses into that sequence instead of staging another
//! copy of every body and proof blob. A pinned Raft replacement borrows
//! the same index until it stages objects and releases its source.
use super::*;
use crate::{
    application_sources::DocumentReader,
    bootstrap::{CHUNK, NS},
    snapshot_codec::{self, FRAME_HEADER_BYTES, KindLayout, Record, RecordPosition},
};
use kasumi_store::{ApplicationBootstrapManifest, SnapshotImage};
use kasumi_types::{DocumentSlot, OwnedDocument};
use std::{
    io::{Read, Seek, SeekFrom},
    sync::{Mutex, OnceLock},
};
use zeroize::Zeroizing;

const HEADER: u64 = FRAME_HEADER_BYTES as u64;
const FOOTER: u64 = 56;
const DOCUMENT_KINDS: [u8; 2] = [3, 10];
const ROW_BYTES: usize = 1 + 8 + 8 + 32 + 32;
const KEY_BYTES: usize = 64 + 1 + 8;

fn ordinal(kind: u8) -> Result<usize> {
    match kind {
        3 => Ok(0),
        10 => Ok(1),
        _ => anyhow::bail!("not an indexed bootstrap document class"),
    }
}

pub(super) struct Index {
    classes: [KindLayout; 2],
    starts: [u64; 2],
    // Before installation only: the caller owns the authenticated replay
    // driver or pinned image. No clone may survive the handoff to selection.
    original: Mutex<Option<SnapshotImage>>,
    install: Option<crate::state::snapshot_bundle::InstallFrames>,
    bound: OnceLock<Binding>,
}

struct Binding {
    starts: [u64; 2],
    manifest: Vec<u8>,
}

#[derive(Clone, Copy)]
pub(super) struct Position {
    kind: u8,
    relative: u64, // payload, relative to this class's first frame header
    bytes: u64,
    original_identity: [u8; 32],
}

impl Position {
    fn check(self, index: &Index) -> Result<KindLayout> {
        let layout = index.classes[ordinal(self.kind)?];
        ensure!(
            self.relative >= HEADER
                && self.bytes > 0
                && self.bytes <= snapshot_codec::record_limit(self.kind)?
                && self.bytes <= layout.maximum_payload_bytes
                && self
                    .relative
                    .checked_add(self.bytes)
                    .is_some_and(|end| end <= layout.framed_bytes),
            "indexed bootstrap document outside authenticated class"
        );
        Ok(layout)
    }

    fn start(self, starts: [u64; 2]) -> Result<u64> {
        starts[ordinal(self.kind)?]
            .checked_add(self.relative)
            .and_then(|offset| offset.checked_sub(HEADER))
            .context("bootstrap frame offset overflow")
    }
}

// The immutable index attests the exact encoding and structural claims
// obtained from the original canonical document. Identical bodies may be
// shared across live documents, versions and retained feed records.
fn original_identity(document: &Document) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(document.version.to_be_bytes());
    hash.update(document.id.as_bytes());
    hash.finalize().into()
}

fn claim(d: &StoredDocument) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(d.body_object);
    hash.update(d.body_sha256);
    for n in [
        d.body_bytes,
        d.body_object_bytes,
        d.body_decode_work,
        d.body_manifest_work,
    ] {
        hash.update(n.to_be_bytes());
    }
    hash.finalize().into()
}

impl Builder {
    pub(super) fn index_frames(&mut self, rows: snapshot_codec::IndexedRows<'_>) -> Result<()> {
        let snapshot_codec::IndexedRows {
            image,
            summary,
            install,
        } = rows;
        let bytes = match install {
            Some(frames) => {
                ensure!(image.is_stored(), "install index needs a pinned image");
                frames.bytes()
            }
            None => image.len(),
        };
        ensure!(
            !self.failed
                && !self.has_bodies
                && self.comparing.is_none()
                && self.tables.index.is_none(),
            "bootstrap indexing must precede every document"
        );
        self.failed = true;
        ensure!(
            Arc::ptr_eq(&self.tables.disk, image.disk()) && summary.bytes == bytes,
            "bootstrap index owner or extent differs"
        );
        let starts = [summary.kind_offset(3)?, summary.kind_offset(10)?];
        let classes = DOCUMENT_KINDS.map(|kind| summary.kinds[usize::from(kind)]);
        for (start, class) in starts.into_iter().zip(classes) {
            ensure!(
                start
                    .checked_add(class.framed_bytes)
                    .and_then(|n| n.checked_add(FOOTER))
                    .is_some_and(|end| end <= bytes),
                "bootstrap class exceeds image"
            );
        }
        let tables = Arc::get_mut(&mut self.tables).context("bootstrap builder already shared")?;
        tables.index = Some(Index {
            classes,
            starts,
            original: Mutex::new(Some(image.clone())),
            install,
            bound: OnceLock::new(),
        });
        self.failed = false;
        Ok(())
    }

    pub(crate) fn push_at(
        &mut self,
        doc: &Document,
        kind: u8,
        position: RecordPosition,
    ) -> Result<StoredDocument> {
        let Some(index) = self.tables.index.as_ref() else {
            return self.push(doc);
        };
        ensure!(!self.failed, "document restore builder previously failed");
        self.failed = true;
        let relative = position
            .offset
            .checked_sub(index.starts[ordinal(kind)?])
            .context("bootstrap document precedes class")?;
        let located = Position {
            kind,
            relative,
            bytes: position.bytes,
            original_identity: original_identity(doc),
        };
        located.check(index)?;
        let measured = DocumentMeasurement::new(doc)?;
        let _workspace = self
            .tables
            .disk
            .memory()
            .clone()
            .reserve_document_decode(measured.workspace()?)?;
        let descriptor = measured.indexed_descriptor()?;
        let mut key = [0u8; KEY_BYTES];
        key[..64].copy_from_slice(&self.tables.scope.key(descriptor.body_object));
        key[64] = kind;
        key[65..].copy_from_slice(&relative.to_be_bytes());
        let mut value = [0u8; ROW_BYTES];
        value[0] = kind;
        value[1..9].copy_from_slice(&relative.to_be_bytes());
        value[9..17].copy_from_slice(&position.bytes.to_be_bytes());
        value[17..49].copy_from_slice(&claim(&descriptor));
        value[49..].copy_from_slice(&located.original_identity);
        // A frame suffix permits duplicate body addresses without a resident
        // digest set or a read against an uncommitted native writer.
        if self
            .bodies
            .batch
            .as_ref()
            .is_some_and(|batch| !batch.has_capacity_for(KEY_BYTES + ROW_BYTES))
        {
            self.bodies.flush()?;
        }
        if self.bodies.batch.is_none() {
            let backing = self
                .tables
                .backing
                .as_ref()
                .context("bootstrap index backing absent")?;
            self.bodies.batch = Some(backing.bodies.begin_index_batch()?);
        }
        self.bodies
            .batch
            .as_mut()
            .context("bootstrap index batch absent")?
            .insert(&key, &value)?;
        self.has_bodies = true;
        self.failed = false;
        Ok(descriptor)
    }
}

impl Index {
    // The canonical target encoder copies both classes verbatim. Traverse
    // only intervening frame headers, skipping each entire unchanged class.
    // The caller has already authenticated the complete final image and its
    // selected digest. Never infer a class offset from the total length delta.
    fn rebound_starts(&self, image: &SnapshotImage) -> Result<[u64; 2]> {
        let mut reader = image.reader();
        let mut magic = [0u8; 8];
        reader.read_exact(&mut magic)?;
        ensure!(&magic == b"KASUMIT8", "bootstrap document format differs");
        let mut offset = magic.len() as u64;
        let terminal = image
            .len()
            .checked_sub(FOOTER)
            .context("bootstrap footer absent")?;
        let mut starts = [0u64; 2];
        let mut previous = 0u8;
        for (slot, wanted) in DOCUMENT_KINDS.into_iter().enumerate() {
            let layout = self.classes[slot];
            loop {
                ensure!(offset <= terminal, "bootstrap document scan exceeded image");
                if offset == terminal {
                    ensure!(layout.framed_bytes == 0, "bootstrap document class missing");
                    starts[slot] = offset;
                    break;
                }
                reader.seek(SeekFrom::Start(offset))?;
                let mut frame = [0; FRAME_HEADER_BYTES];
                reader.read_exact(&mut frame)?;
                let kind = frame[8];
                let bytes = u64::from_be_bytes(frame[..8].try_into()?);
                ensure!(
                    kind >= previous && bytes > 0 && bytes <= snapshot_codec::record_limit(kind)?,
                    "invalid bootstrap document framing"
                );
                if kind >= wanted {
                    ensure!(
                        (kind == wanted) == (layout.framed_bytes != 0),
                        "bootstrap document class differs"
                    );
                    starts[slot] = offset;
                    offset = offset
                        .checked_add(layout.framed_bytes)
                        .filter(|end| *end <= terminal)
                        .context("bootstrap document class overflow")?;
                    previous = wanted + 1;
                    break;
                }
                previous = kind;
                offset = offset
                    .checked_add(HEADER)
                    .and_then(|n| n.checked_add(bytes))
                    .context("bootstrap document scan overflow")?;
            }
        }
        if offset < terminal {
            reader.seek(SeekFrom::Start(offset))?;
            let mut next = [0; FRAME_HEADER_BYTES];
            reader.read_exact(&mut next)?;
            ensure!(next[8] > 10, "bootstrap document class extent differs");
        }
        Ok(starts)
    }
}

impl StagedDocuments {
    /// Hand the sole engine alias to the staging pass. A failed pass
    /// cannot retry or bind this index to a selected bootstrap.
    pub(super) fn take_install_image(
        &self,
    ) -> Result<(SnapshotImage, crate::state::snapshot_bundle::InstallFrames)> {
        let index = self.tables.index.as_ref().context("install index absent")?;
        let frames = index.install.context("install bundle framing absent")?;
        ensure!(index.bound.get().is_none(), "install index already bound");
        let image = index
            .original
            .lock()
            .map_err(|_| anyhow::anyhow!("install index poisoned"))?
            .take()
            .context("install image already consumed")?;
        Ok((image, frames))
    }

    pub(crate) fn bind_bootstrap(&self, image: &SnapshotImage) -> Result<()> {
        let Some(index) = &self.tables.index else {
            return Ok(());
        };
        ensure!(
            index.install.is_none() && Arc::ptr_eq(&self.tables.disk, image.disk()),
            "bound bootstrap source differs"
        );
        let mut original = index
            .original
            .lock()
            .map_err(|_| anyhow::anyhow!("bootstrap index poisoned"))?;
        let source = original.as_ref().context("bootstrap index already bound")?;
        let starts = if source == image {
            index.starts
        } else {
            index.rebound_starts(image)?
        };
        let manifest = serde_json::to_vec(&ApplicationBootstrapManifest {
            format: 2,
            bytes: image.len(),
            chunks: image.len().div_ceil(CHUNK as u64),
            digest: image.sha256().to_owned(),
        })?;
        ApplicationBootstrapManifest::decode(&manifest)?;
        index
            .bound
            .set(Binding { starts, manifest })
            .map_err(|_| anyhow::anyhow!("bootstrap index already bound"))?;
        drop(original.take());
        Ok(())
    }

    // This is an additional per-source peak for pre-admitted apply and
    // backup. Stateful readers need only one point at a time. Quote the
    // largest encrypted row, its admitted plaintext and the native operation
    // workspace in addition to our wire buffer and structural decode.
    pub(crate) fn bootstrap_workspace(&self) -> Result<u64> {
        let Some(index) = &self.tables.index else {
            return Ok(0);
        };
        let payload = index
            .classes
            .iter()
            .map(|c| c.maximum_payload_bytes)
            .max()
            .unwrap_or(0);
        let decode = index
            .classes
            .iter()
            .map(|c| c.maximum_decode_work)
            .max()
            .unwrap_or(0);
        Self::frame_workspace(payload, decode)
    }

    // For a bounded mutation ask the same immutable index the reader uses.
    // A replacement can reuse an older body's address, even under a new ID.
    // Consult only the descriptor and position, never the body or chunk cache.
    pub(crate) fn bootstrap_target_workspace(
        &self,
        collection: &str,
        id: &str,
        slot: &DocumentSlot,
        resolver: Option<&dyn DocumentResolver>,
    ) -> Result<u64> {
        let Some(index) = &self.tables.index else {
            return Ok(0);
        };
        if matches!(slot, DocumentSlot::Pending(_)) {
            return Ok(0);
        }
        let descriptor = slot.descriptor(collection, id, resolver)?;
        ensure!(descriptor.id == id, "bootstrap target identity differs");
        let Some(position) = self.indexed_position(&descriptor)? else {
            return Ok(0);
        };
        // A canonical Document or ChangeItem embeds the measured body
        // verbatim. At most one structural site starts per remaining byte,
        // even when the indexed frame belongs to a different ID or version.
        let envelope = position
            .bytes
            .checked_sub(descriptor.body_bytes)
            .context("bootstrap frame smaller than its body")?;
        let decode = snapshot_codec::bounded_json_work(envelope, envelope)?
            .checked_add(descriptor.body_decode_work)
            .context("bootstrap target decode quote overflow")?
            .min(position.check(index)?.maximum_decode_work);
        Self::frame_workspace(position.bytes, decode)
    }

    fn frame_workspace(payload: u64, decode: u64) -> Result<u64> {
        let point = kasumi_store::plaintext_get_workspace_bytes(1024, NS.len(), 8, CHUNK)?;
        point
            .checked_add(3 * CHUNK as u64)
            .and_then(|n| n.checked_add(payload))
            .and_then(|n| n.checked_add(decode))
            .and_then(|n| n.checked_add(2 * FLOOR))
            .context("bootstrap document workspace overflow")
    }

    pub(super) fn indexed_chunks(&self) -> Result<Option<Arc<Chunks>>> {
        let Some(index) = &self.tables.index else {
            return Ok(None);
        };
        ensure!(
            index.bound.get().is_some(),
            "bootstrap documents still using original image"
        );
        Ok(Some(Arc::new(Chunks::default())))
    }

    pub(super) fn indexed_position(&self, descriptor: &StoredDocument) -> Result<Option<Position>> {
        descriptor.validate()?;
        let index = self
            .tables
            .index
            .as_ref()
            .context("bootstrap index absent")?;
        let _lookup = self.read_grant(FLOOR)?;
        let table = &self
            .tables
            .backing
            .as_ref()
            .context("bootstrap table absent")?
            .bodies;
        let prefix = self.tables.scope.key(descriptor.body_object);
        let Some(value) = table.first_at_or_after(&prefix, &prefix)? else {
            return Ok(None);
        };
        let row = value.as_bytes();
        ensure!(
            row.len() == ROW_BYTES && row[17..49] == claim(descriptor),
            "indexed bootstrap descriptor differs"
        );
        let position = Position {
            kind: row[0],
            relative: u64::from_be_bytes(row[1..9].try_into()?),
            bytes: u64::from_be_bytes(row[9..17].try_into()?),
            original_identity: row[49..].try_into()?,
        };
        position.check(index)?;
        Ok(Some(position))
    }

    pub(super) fn load_original(
        &self,
        descriptor: &StoredDocument,
        check: &(dyn Fn() -> Result<()> + Send + Sync),
    ) -> Result<SharedDocument> {
        let position = self
            .indexed_position(descriptor)?
            .context("bootstrap document missing")?;
        let index = self
            .tables
            .index
            .as_ref()
            .context("bootstrap index absent")?;
        self.load_indexed(descriptor, position, check, |bytes| {
            let original = index
                .original
                .lock()
                .map_err(|_| anyhow::anyhow!("bootstrap index poisoned"))?;
            let source = original
                .as_ref()
                .context("bound bootstrap requires its selected source")?;
            let start = position.start(index.starts)?;
            if let Some(frames) = index.install {
                return frames.read_at(source, start, bytes, check);
            }
            let mut reader = source.reader();
            reader.seek(SeekFrom::Start(start))?;
            for part in bytes.chunks_mut(64 << 10) {
                check()?;
                reader.read_exact(part)?;
            }
            Ok(())
        })
    }

    pub(super) fn load_selected(
        &self,
        descriptor: &StoredDocument,
        position: Position,
        reader: &DocumentReader,
        chunks: &Chunks,
        check: &(dyn Fn() -> Result<()> + Send + Sync),
    ) -> Result<SharedDocument> {
        let binding = self
            .tables
            .index
            .as_ref()
            .and_then(|index| index.bound.get())
            .context("bootstrap document source not installed")?;
        self.load_indexed(descriptor, position, check, |bytes| {
            chunks.read(
                reader,
                &binding.manifest,
                position.start(binding.starts)?,
                bytes,
            )
        })
    }

    fn load_indexed(
        &self,
        descriptor: &StoredDocument,
        position: Position,
        check: &(dyn Fn() -> Result<()> + Send + Sync),
        read: impl FnOnce(&mut [u8]) -> Result<()>,
    ) -> Result<SharedDocument> {
        let layout = position.check(
            self.tables
                .index
                .as_ref()
                .context("bootstrap index absent")?,
        )?;
        let framed = position
            .bytes
            .checked_add(HEADER)
            .context("bootstrap document size overflow")?;
        let wire_grant = self.read_grant(
            framed
                .checked_add(FLOOR)
                .context("bootstrap wire quote overflow")?,
        )?;
        let mut frame = Zeroizing::new(vec![0; usize::try_from(framed)?]);
        read(&mut frame)?;
        check()?;
        ensure!(
            frame[8] == position.kind && frame[..8] == position.bytes.to_be_bytes(),
            "indexed bootstrap frame differs"
        );
        let payload = &frame[FRAME_HEADER_BYTES..];
        let work = snapshot_codec::inspect_external_json_work(payload, &mut || check())?;
        ensure!(
            work <= layout.maximum_decode_work,
            "bootstrap record exceeds structural bound"
        );
        let decode = self.read_grant(
            work.checked_add(4096 + 2 * descriptor.id.len() as u64)
                .context("bootstrap decode quote overflow")?,
        )?;
        let owned = match (position.kind, snapshot_codec::decode_record(payload)?) {
            (3, Record::Document(_, document)) => document,
            (10, Record::ChangeItem(_, _, change)) => change
                .document
                .context("bootstrap change has no document")?,
            _ => anyhow::bail!("bootstrap payload class differs"),
        };
        let OwnedDocument::Pending(owned) = owned else {
            anyhow::bail!("bootstrap decoder returned a published body")
        };
        let mut document = Arc::try_unwrap(owned)
            .map_err(|_| anyhow::anyhow!("bootstrap body unexpectedly shared"))?;
        drop(frame);
        drop(wire_grant);
        // The content-address lookup can select another ID or version with
        // the identical body. Restore the requested identity, then verify all
        // canonical lengths, logical content and the actual structural cost.
        ensure!(
            original_identity(&document) == position.original_identity,
            "bootstrap frame document identity differs"
        );
        document.id.clone_from(&descriptor.id);
        document.version = descriptor.version;
        let mut hash = Sha256::new();
        let ((len, work), (framed, _)) =
            snapshot_codec::measure_document_json(&document, |part| hash.update(part))?;
        ensure!(
            len == descriptor.body_bytes
                && work == descriptor.body_decode_work
                && framed == descriptor.document_bytes
                && <[u8; 32]>::from(hash.finalize()) == descriptor.body_sha256,
            "bootstrap canonical document differs"
        );
        check()?;
        Ok(SharedDocument::from_admitted_owner(Arc::new(
            DecodedOwner {
                document,
                _decode: decode,
            },
        )))
    }
}

// One plaintext row per selection. A committed apply borrows the existing
// reader and spends its own prepaid capacity. Never retain that grant in the
// generation after apply, or hold a cache lock across native callbacks.
#[derive(Default)]
pub(super) struct Chunks(Mutex<Option<(u64, PlaintextValue)>>);
impl Chunks {
    fn read(
        &self,
        reader: &DocumentReader,
        manifest: &[u8],
        mut offset: u64,
        mut dst: &mut [u8],
    ) -> Result<()> {
        while !dst.is_empty() {
            reader.check_access()?;
            let number = offset / CHUNK as u64;
            let within = usize::try_from(offset % CHUNK as u64)?;
            let copy = |chunk: &PlaintextValue, dst: &mut [u8]| -> Result<usize> {
                let source = chunk
                    .as_bytes()
                    .get(within..)
                    .context("bootstrap chunk offset outside row")?;
                let count = dst.len().min(source.len());
                ensure!(count != 0, "bootstrap document extends beyond image");
                dst[..count].copy_from_slice(&source[..count]);
                Ok(count)
            };
            let (cached, retired) = {
                let mut cache = self
                    .0
                    .lock()
                    .map_err(|_| anyhow::anyhow!("bootstrap chunk cache poisoned"))?;
                match cache.as_ref() {
                    Some((old, row)) if *old == number => (Some(copy(row, dst)?), None),
                    _ => (None, cache.take()),
                }
            };
            drop(retired);
            let n = if let Some(n) = cached {
                n
            } else {
                let chunk = reader.bootstrap_chunk(manifest, number)?;
                let n = copy(&chunk, dst)?;
                if reader.may_cache_bootstrap() {
                    let retired = self
                        .0
                        .lock()
                        .map_err(|_| anyhow::anyhow!("bootstrap chunk cache poisoned"))?
                        .replace((number, chunk));
                    drop(retired);
                }
                n
            };
            offset = offset
                .checked_add(n as u64)
                .context("bootstrap read offset overflow")?;
            dst = &mut dst[n..];
        }
        Ok(())
    }
}
