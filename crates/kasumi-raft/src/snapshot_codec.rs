//! Canonical typed transport with bounded metadata, custody receipts/events and
//! payload chunks. Final counts and one digest authenticate every record.
use crate::ensure_result as ensure;
use crate::storage::{SnapshotEnvelope, SnapshotKind};
use anyhow::{Context, Result};
use kasumi_store::ScratchOperationFailure;
use kasumi_store::{EncryptedSpool, SnapshotImage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

const MAGIC: &[u8; 8] = b"KASUMIS3";
const METADATA: u8 = 1;
const COMMAND: u8 = 2;
const AUDIT: u8 = 3;
const DATA: u8 = 4;
const END: u8 = 5;
const CHUNK: usize = 64 << 10;
pub(crate) const MAX_METADATA: usize = 2 << 20;

struct StoredSource<'a> {
    view: &'a kasumi_store::TenantReadView,
    layout: kasumi_store::StoredSnapshotLayout,
    check: &'a dyn Fn() -> Result<()>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    version: u32,
    kind: SnapshotKind,
    meta: openraft::SnapshotMeta<u64, crate::BasicNode>,
    retirement: Option<crate::snapshot_custody::SnapshotRetirement>,
    first_membership: Option<crate::control::FirstAppliedMembership>,
    #[serde(deserialize_with = "kasumi_types::require_explicit_option")]
    initialization_association: Option<crate::initialization_association::AssociationState>,
}
impl Header {
    fn validate(&self) -> Result<()> {
        crate::initialization_association::validate_snapshot(
            &self.meta,
            self.first_membership.as_ref(),
            self.initialization_association.as_ref(),
        )?;
        crate::control::validate_snapshot_first_membership(
            &self.meta,
            self.first_membership.as_ref(),
        )?;
        if let Some(retirement) = &self.retirement {
            retirement.validate(&self.meta)?;
        }
        Ok(())
    }
}

/// Both a frozen backend image and a producer use exactly the same framing.
/// The terminal digest covers the prefix. Extending the same hash state with
/// the footer gives the digest of every byte sent to the staging writer.
struct Frames<'a> {
    writer: &'a mut dyn Write,
    limit: u64,
    len: u64,
    digest: Sha256,
    total: u64,
    records: u64,
    commands: u64,
    audit: u64,
}

impl<'a> Frames<'a> {
    fn start(
        writer: &'a mut dyn Write,
        limit: u64,
        header: &Header,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Self> {
        let mut frames = Self {
            writer,
            limit,
            len: 0,
            digest: Sha256::new(),
            total: 0,
            records: 0,
            commands: 0,
            audit: 0,
        };
        let bytes = serde_json::to_vec(header)?;
        ensure!(
            bytes.len() <= MAX_METADATA,
            "snapshot metadata limit exceeded"
        );
        frames.bytes(MAGIC)?;
        frames.frame(METADATA, &bytes)?;
        if let Some(retirement) = &header.retirement {
            retirement.verified_records()?.visit(|tag, bytes| {
                check()?;
                let command = tag == 1;
                frames.frame(if command { COMMAND } else { AUDIT }, bytes)?;
                let count = if command {
                    &mut frames.commands
                } else {
                    &mut frames.audit
                };
                *count = count
                    .checked_add(1)
                    .context("custody record count overflow")?;
                Ok(())
            })?;
        }
        Ok(frames)
    }

    fn bytes(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let next = self
            .len
            .checked_add(bytes.len() as u64)
            .filter(|len| *len <= self.limit)
            .ok_or(std::io::ErrorKind::StorageFull)?;
        self.writer.write_all(bytes)?;
        self.digest.update(bytes);
        self.len = next;
        Ok(())
    }

    fn frame(&mut self, tag: u8, bytes: &[u8]) -> std::io::Result<()> {
        let mut header = [0; 9];
        header[0] = tag;
        header[1..].copy_from_slice(&(bytes.len() as u64).to_be_bytes());
        self.bytes(&header)?;
        self.bytes(bytes)
    }

    fn data(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.frame(DATA, bytes)?;
        // Both counts are bounded by the checked encoded length above.
        self.total += bytes.len() as u64;
        self.records += 1;
        Ok(())
    }

    fn finish(&mut self) -> std::io::Result<()> {
        let mut footer = [0; 65];
        footer[0] = END;
        for (slot, count) in footer[1..33].chunks_exact_mut(8).zip([
            self.total,
            self.records,
            self.commands,
            self.audit,
        ]) {
            slot.copy_from_slice(&count.to_be_bytes());
        }
        footer[33..].copy_from_slice(&self.digest.clone().finalize());
        self.bytes(&footer)
    }
}

/// The caller compares both passes before publishing any staged chunks.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StreamDigest {
    pub(crate) len: u64,
    pub(crate) sha256: String,
    pub(crate) backend_len: u64,
    pub(crate) backend_sha256: String,
}

pub(crate) struct StreamingSnapshot<'a> {
    pub(crate) meta: &'a openraft::SnapshotMeta<u64, crate::BasicNode>,
    pub(crate) backend: &'a crate::CapturedSnapshot,
    pub(crate) retirement: Option<&'a crate::snapshot_custody::SnapshotRetirement>,
    pub(crate) first_membership: Option<&'a crate::control::FirstAppliedMembership>,
    pub(crate) initialization_association:
        Option<&'a crate::initialization_association::AssociationState>,
}

impl StreamingSnapshot<'_> {
    pub(crate) fn encode(
        &self,
        writer: &mut dyn Write,
        limit: u64,
        check: impl Fn() -> Result<()>,
    ) -> Result<StreamDigest, ScratchOperationFailure> {
        check()?;
        ensure!(
            crate::storage::current_snapshot_id(&self.meta.snapshot_id),
            "noncanonical snapshot identity"
        );
        ensure!(
            self.retirement.map(|r| &r.state) == self.backend.retirement.as_ref(),
            "snapshot retirement differs from captured backend"
        );
        let header = Header {
            version: 2,
            kind: SnapshotKind::Application,
            meta: self.meta.clone(),
            retirement: self.retirement.cloned(),
            first_membership: self.first_membership.cloned(),
            initialization_association: self.initialization_association.cloned(),
        };
        header.validate()?;
        let mut frames = Frames::start(writer, limit, &header, &check)?;
        drop(header);
        check()?;
        let mut payload = Payload {
            frames: &mut frames,
            check: &check,
            pending: Vec::with_capacity(CHUNK),
            digest: Sha256::new(),
            failed: false,
        };
        // A failed constructor may own native cleanup. Keep that exact result.
        self.backend.write(&mut payload)?;
        ensure!(!payload.failed, "snapshot producer ignored a write failure");
        check()?;
        if !payload.pending.is_empty() {
            payload.frames.data(&payload.pending)?;
            payload.digest.update(&payload.pending);
        }
        let backend_sha256 = hex::encode(payload.digest.finalize());
        frames.finish()?;
        Ok(StreamDigest {
            len: frames.len,
            sha256: hex::encode(frames.digest.finalize()),
            backend_len: frames.total,
            backend_sha256,
        })
    }
}

/// Hide producer write boundaries. Only the last DATA frame can be short,
/// even when a producer explicitly flushes between two partial writes.
struct Payload<'a, 'b> {
    frames: &'a mut Frames<'b>,
    check: &'a dyn Fn() -> Result<()>,
    pending: Vec<u8>,
    digest: Sha256,
    failed: bool,
}

impl Payload<'_, '_> {
    fn begin(&mut self) -> std::io::Result<()> {
        if self.failed {
            return Err(std::io::Error::other("snapshot output already failed"));
        }
        self.failed = true;
        // Keep the original cancellation as the source across native and JSON writes.
        (self.check)()
            .map_err(|e| std::io::Error::other(e.context("private snapshot output stopped")))
    }
}

impl Write for Payload<'_, '_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.begin()?;
        let count = (CHUNK - self.pending.len()).min(bytes.len());
        if count == CHUNK {
            self.frames.data(&bytes[..CHUNK])?;
            self.digest.update(&bytes[..CHUNK]);
        } else {
            self.pending.extend_from_slice(&bytes[..count]);
            if self.pending.len() == CHUNK {
                self.frames.data(&self.pending)?;
                self.digest.update(&self.pending);
                self.pending.clear();
            }
        }
        self.failed = false;
        Ok(count)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.begin()?;
        self.frames.writer.flush()?;
        self.failed = false;
        Ok(())
    }
}

impl SnapshotEnvelope {
    pub(crate) fn encode(&self, limit: u64) -> Result<SnapshotImage> {
        self.encode_while(limit, || Ok(()))
    }
    pub(crate) fn encode_while(
        &self,
        limit: u64,
        check: impl Fn() -> Result<()>,
    ) -> Result<SnapshotImage> {
        self.encode_records(limit, true, check)
    }
    fn encode_records(
        &self,
        limit: u64,
        check_metadata: bool,
        check: impl Fn() -> Result<()>,
    ) -> Result<SnapshotImage> {
        check()?;
        let header = Header {
            version: self.version,
            kind: self.kind,
            meta: self.meta.clone(),
            retirement: self.retirement.clone(),
            first_membership: self.first_membership.clone(),
            initialization_association: self.initialization_association.clone(),
        };
        if check_metadata {
            header.validate()?;
        }
        SnapshotImage::capture(self.backend.disk(), limit, |writer| {
            let mut frames = Frames::start(writer, limit, &header, &check)?;
            let mut reader = self.backend.reader();
            let mut buffer = vec![0; CHUNK];
            while frames.total < self.backend.len() {
                check()?;
                let count = (self.backend.len() - frames.total).min(CHUNK as u64) as usize;
                reader.read_exact(&mut buffer[..count])?;
                frames.data(&buffer[..count])?;
            }
            Ok(frames.finish()?)
        })
    }
    /// Decode the envelope frozen in `image`. Its length bounds the payload,
    /// whose extent is then reserved before the first record
    /// (`EncryptedSpool::reserve`).
    pub(crate) fn decode_image(
        image: &SnapshotImage,
        limit: u64,
    ) -> Result<Self, ScratchOperationFailure> {
        Self::decode_bounded(image.disk(), &mut image.reader(), limit, Some(image.len()))
    }
    pub(crate) fn decode(
        disk: &std::sync::Arc<kasumi_store::ScratchDisk>,
        reader: &mut dyn Read,
        limit: u64,
    ) -> Result<Self, ScratchOperationFailure> {
        Self::decode_bounded(disk, reader, limit, None)
    }
    pub(super) fn decode_bounded(
        disk: &std::sync::Arc<kasumi_store::ScratchDisk>,
        reader: &mut dyn Read,
        limit: u64,
        encoded: Option<u64>,
    ) -> Result<Self, ScratchOperationFailure> {
        Self::decode_records(disk, reader, limit, encoded, None)
    }

    pub(super) fn decode_stored(
        reader: &mut dyn Read,
        limit: u64,
        view: &kasumi_store::TenantReadView,
        layout: kasumi_store::StoredSnapshotLayout,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Self, ScratchOperationFailure> {
        let disk = view.scratch_disk().clone();
        Self::decode_records(
            &disk,
            reader,
            limit,
            Some(layout.encoded_bytes),
            Some(StoredSource {
                view,
                layout,
                check,
            }),
        )
    }

    fn decode_records(
        disk: &std::sync::Arc<kasumi_store::ScratchDisk>,
        reader: &mut dyn Read,
        limit: u64,
        encoded: Option<u64>,
        stored: Option<StoredSource<'_>>,
    ) -> Result<Self, ScratchOperationFailure> {
        let mut magic = [0; 8];
        reader.read_exact(&mut magic)?;
        ensure!(&magic == MAGIC, "unsupported snapshot stream format");
        let mut digest = Sha256::new();
        digest.update(magic);
        let mut header: Option<Header> = None;
        let mut custody: Option<crate::custody_records::Builder> = None;
        let mut spool = if stored.is_none() {
            let mut spool = EncryptedSpool::new(disk, limit)?;
            if let Some(encoded) = encoded {
                spool.reserve(encoded.min(limit))?;
            }
            Some(spool)
        } else {
            None
        };
        let mut payload_start = None;
        let mut payload_bytes = 0u64;
        let mut backend_digest = Sha256::new();
        let (mut records, mut commands, mut audit) = (0u64, 0u64, 0u64);
        let mut encoded_bytes = 8u64;
        let mut previous_tag = 0u8;
        let mut previous_command: Option<String> = None;
        let mut short_record = false;
        loop {
            let mut tag = [0];
            reader.read_exact(&mut tag)?;
            if tag[0] == END {
                let mut footer = [0; 64];
                reader.read_exact(&mut footer)?;
                ensure!(header.is_some(), "snapshot metadata absent");
                for (slot, expected) in [payload_bytes, records, commands, audit]
                    .into_iter()
                    .enumerate()
                {
                    ensure!(
                        u64::from_be_bytes(footer[slot * 8..slot * 8 + 8].try_into()?) == expected,
                        "snapshot terminal count differs"
                    );
                }
                ensure!(
                    digest.finalize().as_slice() == &footer[32..],
                    "snapshot terminal authentication differs"
                );
                ensure!(
                    encoded_bytes
                        .checked_add(65)
                        .is_some_and(|bytes| bytes <= limit),
                    "snapshot exceeds byte limit"
                );
                ensure!(reader.read(&mut tag)? == 0, "trailing snapshot bytes");
                break;
            }
            ensure!(tag[0] >= previous_tag, "invalid snapshot record ordering");
            let mut length = [0; 8];
            reader.read_exact(&mut length)?;
            let size = u64::from_be_bytes(length);
            let cap = match tag[0] {
                METADATA if header.is_none() => MAX_METADATA,
                COMMAND | AUDIT if custody.is_some() => crate::custody_tables::RECORD_BYTES,
                DATA if header.is_some() && !short_record => CHUNK,
                _ => return Err(anyhow::anyhow!("invalid snapshot record ordering").into()),
            };
            ensure!(
                size > 0 && size <= cap as u64,
                "snapshot record size invalid"
            );
            encoded_bytes = encoded_bytes
                .checked_add(9)
                .and_then(|n| n.checked_add(size))
                .filter(|n| *n <= limit)
                .context("snapshot exceeds byte limit")?;
            let mut bytes = vec![0; size as usize];
            reader.read_exact(&mut bytes)?;
            digest.update(tag);
            digest.update(length);
            digest.update(&bytes);
            match tag[0] {
                METADATA => {
                    let value: Header = serde_json::from_slice(&bytes)?;
                    ensure!(
                        value.version == 2
                            && crate::storage::current_snapshot_id(&value.meta.snapshot_id)
                            && serde_json::to_vec(&value)? == bytes,
                        "noncanonical snapshot metadata"
                    );
                    if let Some(retirement) = &value.retirement {
                        retirement.validate(&value.meta)?;
                        custody = Some(crate::custody_records::Builder::new(
                            disk,
                            retirement.custody.clone(),
                        )?);
                    }
                    header = Some(value);
                }
                COMMAND => {
                    let value: kasumi_types::CustodyReceipt = serde_json::from_slice(&bytes)?;
                    ensure!(
                        previous_command
                            .as_ref()
                            .is_none_or(|old| old < &value.command_id),
                        "noncanonical custody command ordering"
                    );
                    previous_command = Some(value.command_id);
                    custody
                        .as_mut()
                        .context("custody head absent")?
                        .command(&bytes)?;
                    commands = commands.checked_add(1).context("custody count overflow")?;
                }
                AUDIT => {
                    custody
                        .as_mut()
                        .context("custody head absent")?
                        .audit(&audit.to_be_bytes(), &bytes)?;
                    audit = audit.checked_add(1).context("custody count overflow")?;
                }
                DATA => {
                    // Frames are ordered and all but the last DATA frame
                    // are full. Their fixed nine-byte headers define a
                    // seekable backend inside the selected encrypted chunks.
                    if let Some(spool) = &mut spool {
                        spool.write_all(&bytes)?;
                    } else {
                        payload_start.get_or_insert(encoded_bytes - size);
                        backend_digest.update(&bytes);
                    }
                    payload_bytes = payload_bytes
                        .checked_add(size)
                        .context("snapshot payload overflow")?;
                    records = records.checked_add(1).context("snapshot count overflow")?;
                    short_record = size < CHUNK as u64;
                }
                _ => unreachable!("record tag checked above"),
            }
            previous_tag = tag[0];
        }
        let mut header = header.context("snapshot metadata absent")?;
        crate::initialization_association::validate_snapshot(
            &header.meta,
            header.first_membership.as_ref(),
            header.initialization_association.as_ref(),
        )?;
        crate::control::validate_snapshot_first_membership(
            &header.meta,
            header.first_membership.as_ref(),
        )?;
        if let Some(builder) = custody {
            let records = builder.finish()?;
            let retirement = header
                .retirement
                .as_mut()
                .context("custody metadata absent")?;
            ensure!(
                records.sha256() == retirement.history_sha256,
                "custody history digest differs"
            );
            retirement.records = Some(records);
        }
        let backend = match (spool, stored) {
            (Some(spool), None) => SnapshotImage::freeze(spool)?,
            (
                None,
                Some(StoredSource {
                    view,
                    mut layout,
                    check,
                }),
            ) => {
                ensure!(
                    encoded_bytes.checked_add(65) == Some(layout.encoded_bytes),
                    "stored snapshot length differs"
                );
                layout.payload_start = payload_start.unwrap_or(encoded_bytes);
                layout.payload_bytes = payload_bytes;
                layout.frame_bytes = CHUNK as u64;
                layout.gap_bytes = 9;
                let image = SnapshotImage::from_stored_frames(view.fork()?, layout, check)?;
                ensure!(
                    image.sha256() == hex::encode(backend_digest.finalize()),
                    "stored snapshot payload differs from validated frames"
                );
                image
            }
            _ => unreachable!("one snapshot backing"),
        };
        Ok(Self {
            version: header.version,
            kind: header.kind,
            meta: header.meta,
            retirement: header.retirement,
            first_membership: header.first_membership,
            initialization_association: header.initialization_association,
            backend,
        })
    }
}

/// Deliberately malformed metadata for receiver-validation tests. Production
/// capture always validates metadata; this helper retains the original private
/// record owner so serialization cannot accidentally erase the test's history.
#[cfg(test)]
pub(crate) fn unvalidated_snapshot(
    changed: &SnapshotEnvelope,
    original: &SnapshotEnvelope,
    limit: u64,
) -> Result<openraft::Snapshot<crate::TypeConfig>> {
    let mut changed = changed.clone();
    if let Some(retirement) = &mut changed.retirement {
        retirement.records = original.retirement.as_ref().and_then(|r| r.records.clone());
    }
    Ok(openraft::Snapshot {
        meta: changed.meta.clone(),
        snapshot: Box::new(crate::SnapshotBuffer::from_image(
            changed.encode_records(limit, false, || Ok(()))?,
            &crate::SnapshotBufferOwner::fixture(),
        )?),
    })
}

#[cfg(test)]
mod initial_association_format_tests {
    use super::*;
    #[test]
    fn snapshot_header_requires_explicit_initial_association_state() {
        let header = Header {
            version: 2,
            kind: SnapshotKind::Application,
            meta: openraft::SnapshotMeta {
                last_log_id: None,
                last_membership: openraft::StoredMembership::default(),
                snapshot_id: uuid::Uuid::new_v4().to_string(),
            },
            retirement: None,
            first_membership: None,
            initialization_association: None,
        };
        let mut encoded = serde_json::to_value(&header).unwrap();
        assert!(serde_json::from_value::<Header>(encoded.clone()).is_ok());
        encoded
            .as_object_mut()
            .unwrap()
            .remove("initialization_association");
        assert!(serde_json::from_value::<Header>(encoded).is_err());
    }
}
