//! Raft snapshots transport their immutable audit dependencies with the logical
//! state. Only a complete verified bundle can publish a new engine generation.
//! Frame and segment buffers are bounded independently of retained history.
//!
//! A standalone group's own snapshot ([`write_local`]) is the one exception: it is
//! never transported, and the immutable audit archive chain it depends on already
//! lives in this node's tenant archive cache, which never deletes a segment. It
//! carries the logical state only, and every reopen verifies that exact chain in
//! place, as [`verify_local_checked`] does. Re-embedding the whole chain in every
//! periodic snapshot rewrote the entire archive each time (7.7 GB for one tenant on
//! 2026-11-04) and made each superseded copy compaction garbage.
#[cfg(test)]
use super::CapturedValidation;
use super::{Generation, TenantEngine, ValidationBaseline};
use anyhow::{Context, Result, ensure};
use kasumi_store::{InspectedAuditDependency, StoragePurpose, TenantStore};
use kasumi_types::{AuditArchiveLink, AuditArchiveReference, MAX_AUDIT_SEGMENT_BYTES, TenantState};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek, SeekFrom, Write};

const MAGIC: &[u8; 8] = b"KASUMID1";
/// A standalone group's own snapshot: the logical state, with its archive chain
/// verified in this node's cache instead of embedded. Accepted only on reopen.
const LOCAL_MAGIC: &[u8; 8] = b"KASUMIL1";
const CHUNK: usize = 64 << 10;
const SOURCE_LIMIT: usize = 64 << 10;
const LOGICAL: u8 = 1;
const LOGICAL_END: u8 = 2;
const ARCHIVE: u8 = 3;
const END: u8 = 4;

#[derive(Default, Debug, PartialEq, Eq)]
struct Counts {
    logical_bytes: u64,
    logical_records: u64,
    archive_bytes: u64,
    archive_records: u64,
}
impl Counts {
    fn record(&mut self, archive: bool, length: usize) -> io::Result<()> {
        let (bytes, records) = if archive {
            (&mut self.archive_bytes, &mut self.archive_records)
        } else {
            (&mut self.logical_bytes, &mut self.logical_records)
        };
        *bytes = bytes.checked_add(length as u64).ok_or_else(overflow)?;
        *records = records.checked_add(1).ok_or_else(overflow)?;
        Ok(())
    }
    fn encode(&self) -> [u8; 32] {
        let mut result = [0; 32];
        for (index, count) in [
            self.logical_bytes,
            self.logical_records,
            self.archive_bytes,
            self.archive_records,
        ]
        .into_iter()
        .enumerate()
        {
            result[index * 8..index * 8 + 8].copy_from_slice(&count.to_be_bytes());
        }
        result
    }
}
fn overflow() -> io::Error {
    io::Error::other("snapshot count overflow")
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

struct Encoder<'a> {
    writer: &'a mut dyn Write,
    digest: Sha256,
    counts: Counts,
}
impl Encoder<'_> {
    fn bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.writer.write_all(bytes)?;
        self.digest.update(bytes);
        Ok(())
    }
    fn record(&mut self, tag: u8, bytes: &[u8]) -> io::Result<()> {
        self.bytes(&[tag])?;
        self.bytes(&(bytes.len() as u64).to_be_bytes())?;
        self.bytes(bytes)?;
        self.counts.record(tag == ARCHIVE, bytes.len())
    }
}
struct LogicalWriter<'a, 'b> {
    encoder: &'a mut Encoder<'b>,
    buffer: Vec<u8>,
}
impl LogicalWriter<'_, '_> {
    fn finish(self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            self.encoder.record(LOGICAL, &self.buffer)?;
        }
        self.encoder.bytes(&[LOGICAL_END])
    }
}
impl Write for LogicalWriter<'_, '_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let length = bytes.len();
        let mut remaining = bytes;
        while !remaining.is_empty() {
            let take = (CHUNK - self.buffer.len()).min(remaining.len());
            self.buffer.extend_from_slice(&remaining[..take]);
            remaining = &remaining[take..];
            if self.buffer.len() == CHUNK {
                self.encoder.record(LOGICAL, &self.buffer)?;
                self.buffer.clear();
            }
        }
        Ok(length)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.encoder.writer.flush()
    }
}

fn same_snapshot_resource(source: &StoragePurpose, current: &StoragePurpose) -> bool {
    source.same_application_resource(current)
        || matches!(
            (source, current),
            (StoragePurpose::NodeControl, StoragePurpose::NodeControl)
        )
}
fn authorize_root(
    state: &TenantState,
    source: &StoragePurpose,
    current: &StoragePurpose,
) -> Result<()> {
    ensure!(
        same_snapshot_resource(source, current),
        "snapshot source installation differs"
    );
    if matches!(source, StoragePurpose::NodeControl) {
        // Control metadata uses its own installed Raft group, incarnation and
        // immutable lifecycle installation checks in prepare_state. This is not
        // application-backup authority or historical audit-key authorization.
        ensure!(
            state.tenant == "__kasumi_control"
                && state.restore_lineage.is_empty()
                && state.restored_from.is_none(),
            "invalid Control snapshot domain"
        );
        return Ok(());
    }
    crate::authorize_audit_source(state, source, source)
}

/// How a bundle carries the audit archive chain its logical state depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArchiveForm {
    /// Every segment, so any installation of the same resource can restore it.
    Embedded,
    /// None: this node's own cache holds the chain and each reopen verifies it.
    LocalReference,
}

/// A transportable snapshot: the logical state with its whole archive chain.
pub(super) fn write(
    generation: &Generation,
    store: &TenantStore,
    writer: &mut dyn Write,
) -> Result<()> {
    write_bundle(generation, store, writer, ArchiveForm::Embedded)
}

/// A standalone group's own snapshot for its reopen only. The archive chain is
/// verified in this node's cache now, exactly as an embedded write verifies it,
/// but no segment is copied into the snapshot.
pub(super) fn write_local(
    generation: &Generation,
    store: &TenantStore,
    writer: &mut dyn Write,
) -> Result<()> {
    write_bundle(generation, store, writer, ArchiveForm::LocalReference)
}

fn write_bundle(
    generation: &Generation,
    store: &TenantStore,
    writer: &mut dyn Write,
    form: ArchiveForm,
) -> Result<()> {
    store.check_access()?;
    let source = store.storage_access().purpose();
    authorize_root(&generation.state, source, store.storage_access().purpose())?;
    let encoded = serde_json::to_vec(source)?;
    ensure!(
        encoded.len() <= SOURCE_LIMIT,
        "snapshot source exceeds limit"
    );
    let mut encoder = Encoder {
        writer,
        digest: Sha256::new(),
        counts: Counts::default(),
    };
    encoder.bytes(match form {
        ArchiveForm::Embedded => MAGIC,
        ArchiveForm::LocalReference => LOCAL_MAGIC,
    })?;
    encoder.bytes(&(encoded.len() as u64).to_be_bytes())?;
    encoder.bytes(&encoded)?;
    let mut logical = LogicalWriter {
        encoder: &mut encoder,
        buffer: Vec::with_capacity(CHUNK),
    };
    TenantEngine::encode_generation(generation, &mut logical)?;
    logical.finish()?;
    let retention = &generation.state.audit_retention;
    if form == ArchiveForm::LocalReference {
        verify_local_chain(generation, store)?;
        encoder.bytes(&[END])?;
        encoder.bytes(&encoder.counts.encode())?;
        let digest = encoder.digest.finalize();
        encoder.writer.write_all(&digest)?;
        store.check_access()?;
        return Ok(());
    }
    let mut expected = retention
        .archive_head
        .as_ref()
        .map(|head| head.object.clone());
    if expected.is_some() {
        let placement = store.tenant_audit_archive()?;
        while let Some(link) = expected {
            let ciphertext = placement.cache().read_blocking(&link)?;
            let reference =
                verify_dependency(&generation.state, source, store, &ciphertext, &link)?;
            if encoder.counts.archive_records == 0 {
                ensure!(
                    retention.archive_head.as_ref() == Some(&reference),
                    "snapshot archive head differs"
                );
            }
            encoder.record(ARCHIVE, &ciphertext)?;
            ensure!(
                encoder.counts.archive_bytes <= retention.archive_bytes
                    && encoder.counts.archive_records <= retention.archive_segments,
                "snapshot archive budget exceeded"
            );
            expected = reference.previous;
        }
    }
    ensure!(
        encoder.counts.archive_bytes == retention.archive_bytes
            && encoder.counts.archive_records == retention.archive_segments,
        "snapshot archive accounting differs"
    );
    encoder.bytes(&[END])?;
    encoder.bytes(&encoder.counts.encode())?;
    let digest = encoder.digest.finalize();
    encoder.writer.write_all(&digest)?;
    store.check_access()?;
    Ok(())
}

/// The archive chain `generation` names, verified in this node's own cache. A
/// tenant without an archive has nothing to verify and must account for none.
fn verify_local_chain(generation: &Generation, store: &TenantStore) -> Result<()> {
    let retention = &generation.state.audit_retention;
    if retention.archive_head.is_none() {
        ensure!(
            retention.archive_bytes == 0 && retention.archive_segments == 0,
            "local audit archive accounting differs"
        );
        return Ok(());
    }
    verify_local_checked(generation, store, || Ok(()))
}

/// Logical candidates are never sufficient evidence to publish a pruned state.
/// A caller with a locally installed store must independently verify the whole
/// already-preserved chain in an owned blocking worker.
#[cfg(any(test, feature = "test-utils"))]
pub(super) fn verify_local(generation: &Generation, store: &TenantStore) -> Result<()> {
    verify_local_checked(generation, store, || Ok(()))
}
pub(super) fn verify_local_checked(
    generation: &Generation,
    store: &TenantStore,
    check: impl Fn() -> Result<()>,
) -> Result<()> {
    let placement = store.tenant_audit_archive()?;
    verify_chain_in(generation, store, placement.cache(), check)
}

/// Verify the whole archive chain `generation` names in `cache`, which need
/// not be the installed placement's: every object from the head back to the
/// stream's first segment authenticates under its original source, and the
/// totals equal the generation's archive accounting.
pub(super) fn verify_chain_in(
    generation: &Generation,
    store: &TenantStore,
    cache: &kasumi_store::FilesystemAuditArchive,
    check: impl Fn() -> Result<()>,
) -> Result<()> {
    visit_chain(generation, store, cache, check, |_| Ok(()))
}

fn visit_chain(
    generation: &Generation,
    store: &TenantStore,
    cache: &kasumi_store::FilesystemAuditArchive,
    check: impl Fn() -> Result<()>,
    mut visit: impl FnMut(&AuditArchiveReference) -> Result<()>,
) -> Result<()> {
    check()?;
    store.check_access()?;
    let source = store.storage_access().purpose();
    authorize_root(&generation.state, source, store.storage_access().purpose())?;
    let retention = &generation.state.audit_retention;
    let mut expected = retention
        .archive_head
        .as_ref()
        .map(|head| head.object.clone());
    let mut counts = Counts::default();
    while let Some(link) = expected {
        check()?;
        let ciphertext = cache.read_blocking(&link)?;
        let reference = verify_dependency(&generation.state, source, store, &ciphertext, &link)?;
        if counts.archive_records == 0 {
            ensure!(
                retention.archive_head.as_ref() == Some(&reference),
                "local audit head differs"
            );
        }
        counts.record(true, ciphertext.len())?;
        ensure!(
            counts.archive_bytes <= retention.archive_bytes
                && counts.archive_records <= retention.archive_segments,
            "local audit archive budget exceeded"
        );
        visit(&reference)?;
        expected = reference.previous;
    }
    ensure!(
        counts.archive_bytes == retention.archive_bytes
            && counts.archive_records == retention.archive_segments,
        "local audit archive accounting differs"
    );
    check()?;
    store.check_access()?;
    Ok(())
}

pub(crate) fn verify_dependency(
    state: &TenantState,
    source: &StoragePurpose,
    store: &TenantStore,
    bytes: &[u8],
    link: &AuditArchiveLink,
) -> Result<AuditArchiveReference> {
    let inspected = InspectedAuditDependency::from_link(bytes, link)?;
    Ok(
        verify_inspected_dependency(state, source, store, &inspected)?
            .reference()
            .clone(),
    )
}

pub(crate) fn verify_inspected_dependency(
    state: &TenantState,
    source: &StoragePurpose,
    store: &TenantStore,
    inspected: &InspectedAuditDependency<'_>,
) -> Result<kasumi_store::VerifiedAuditSegment> {
    ensure!(
        inspected.source_tenant() == state.tenant
            && inspected.reference().stream_id == state.audit_retention.stream_id,
        "snapshot archive stream differs"
    );
    // The caller owns a blocking worker until verification and publication end.
    let runtime = tokio::runtime::Handle::try_current()?;
    let verified = if matches!(source, StoragePurpose::NodeControl) {
        authorize_root(state, source, store.storage_access().purpose())?;
        ensure!(
            inspected.source_purpose() == source,
            "Control audit source purpose differs"
        );
        runtime.block_on(inspected.verify_current(store))?
    } else {
        crate::authorize_audit_source(state, source, inspected.source_purpose())?;
        runtime.block_on(store.verify_historical_audit(inspected, inspected.source_purpose()))?
    };
    Ok(verified)
}

struct Decoder<'a> {
    reader: &'a mut dyn Read,
    digest: Sha256,
    counts: Counts,
}
impl Decoder<'_> {
    fn bytes(&mut self, bytes: &mut [u8]) -> io::Result<()> {
        self.reader.read_exact(bytes)?;
        self.digest.update(bytes);
        Ok(())
    }
    fn tag(&mut self) -> io::Result<u8> {
        let mut bytes = [0];
        self.bytes(&mut bytes)?;
        Ok(bytes[0])
    }
    fn length(&mut self, maximum: usize) -> io::Result<usize> {
        let mut bytes = [0; 8];
        self.bytes(&mut bytes)?;
        let length = u64::from_be_bytes(bytes);
        if length == 0 || length > maximum as u64 {
            return Err(invalid("snapshot record length exceeds limit"));
        }
        usize::try_from(length).map_err(|_| overflow())
    }
}
impl Decoder<'_> {
    fn finish(mut self) -> Result<Counts> {
        let mut counts = [0; 32];
        self.bytes(&mut counts)?;
        ensure!(
            counts == self.counts.encode(),
            "snapshot final counts differ"
        );
        let actual = self.digest.finalize();
        let mut digest = [0; 32];
        self.reader.read_exact(&mut digest)?;
        ensure!(actual.as_slice() == digest, "snapshot final digest differs");
        let mut extra = [0];
        ensure!(
            self.reader.read(&mut extra)? == 0,
            "snapshot trailing bytes"
        );
        Ok(self.counts)
    }
}

/// Verify both framing layers and their actual typed counts/digests with fixed
/// buffers. No JSON DTO or aggregate permanent history is allocated here.
pub(super) fn inspect(reader: &mut dyn Read) -> Result<crate::snapshot_codec::StreamSummary> {
    inspect_form(reader, false).map(|(summary, _)| summary)
}
pub(crate) fn inspect_reopening(
    reader: &mut dyn Read,
) -> Result<crate::snapshot_codec::StreamSummary> {
    inspect_form(reader, true).map(|(summary, _)| summary)
}

/// Positions within an inspected, transported bundle. LogicalReader proves
/// fixed-size records except for the final short one. Never derive a class
/// position from the aggregate bundle length, which includes the archive.
#[derive(Clone, Copy)]
pub(crate) struct InstallFrames {
    first: u64,
    bytes: u64,
}

impl InstallFrames {
    pub(crate) fn inspect(
        image: &kasumi_store::SnapshotImage,
    ) -> Result<(crate::snapshot_codec::StreamSummary, Self)> {
        ensure!(image.is_stored(), "install requires a pinned bundle");
        inspect_form(&mut image.reader(), false)
    }

    pub(crate) fn bytes(self) -> u64 {
        self.bytes
    }

    /// Resolve a logical record during validation without copying the
    /// bundle to scratch. The image reader itself traverses the outer Raft
    /// framing and checks the pinned root's access on every read.
    pub(crate) fn read_at(
        self,
        image: &kasumi_store::SnapshotImage,
        mut position: u64,
        mut output: &mut [u8],
        check: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        ensure!(
            position
                .checked_add(u64::try_from(output.len())?)
                .is_some_and(|end| end <= self.bytes),
            "install record outside logical payload"
        );
        let mut reader = image.reader();
        while !output.is_empty() {
            check()?;
            let ordinal = position / CHUNK as u64;
            let within = position % CHUNK as u64;
            let length = (self.bytes - (position - within)).min(CHUNK as u64);
            let offset = ordinal
                .checked_mul(CHUNK as u64 + 9)
                .and_then(|delta| self.first.checked_add(delta))
                .context("install frame offset overflow")?;
            reader.seek(SeekFrom::Start(offset))?;
            let mut header = [0u8; 9];
            reader.read_exact(&mut header)?;
            ensure!(
                header[0] == LOGICAL && header[1..] == length.to_be_bytes(),
                "install logical frame differs"
            );
            reader.seek(SeekFrom::Current(i64::try_from(within)?))?;
            let take = output.len().min(usize::try_from(length - within)?);
            reader.read_exact(&mut output[..take])?;
            position += u64::try_from(take)?;
            output = &mut output[take..];
        }
        Ok(())
    }

    /// Replay just the logical stream from the same already verified root.
    /// Staging starts only after the enclosing bundle, state and custody
    /// have all passed verification. It never selects an object or cursor.
    pub(crate) fn visit_documents(
        self,
        image: &kasumi_store::SnapshotImage,
        expected: &crate::snapshot_codec::StreamSummary,
        mut visit: impl FnMut(&kasumi_types::Document) -> Result<()>,
    ) -> Result<()> {
        use crate::snapshot_codec::Record;
        let mut reader = image.reader();
        reader.seek(SeekFrom::Start(self.first))?;
        let mut decoder = Decoder {
            reader: &mut reader,
            digest: Sha256::new(),
            counts: Counts::default(),
        };
        let mut logical = LogicalReader {
            decoder: &mut decoder,
            buffer: Vec::with_capacity(CHUNK),
            offset: 0,
            short: false,
            ended: false,
        };
        let actual = crate::snapshot_codec::visit::<anyhow::Error>(&mut logical, |_, record| {
            match record {
                Record::Document(_, document) => visit(&document)?,
                Record::ChangeItem(_, _, change) => {
                    if let Some(document) = change.document {
                        visit(&document)?;
                    }
                }
                _ => {}
            }
            Ok(())
        })?;
        ensure!(
            logical.ended && &actual == expected && actual.bytes == self.bytes,
            "replayed install framing differs"
        );
        Ok(())
    }
}

fn inspect_form(
    reader: &mut dyn Read,
    reopen: bool,
) -> Result<(crate::snapshot_codec::StreamSummary, InstallFrames)> {
    let mut decoder = Decoder {
        reader,
        digest: Sha256::new(),
        counts: Counts::default(),
    };
    let mut magic = [0; 8];
    decoder.bytes(&mut magic)?;
    ensure!(
        &magic == MAGIC || (reopen && &magic == LOCAL_MAGIC),
        "unsupported tenant snapshot bundle format"
    );
    let mut buffer = vec![0; CHUNK];
    let length = decoder.length(SOURCE_LIMIT)?;
    decoder.bytes(&mut buffer[..length])?;
    let mut logical = LogicalReader {
        decoder: &mut decoder,
        buffer: Vec::with_capacity(CHUNK),
        offset: 0,
        short: false,
        ended: false,
    };
    let summary = crate::snapshot_codec::inspect(&mut logical)?;
    ensure!(logical.ended, "logical snapshot end missing");
    ensure!(
        decoder.counts.logical_records != 0,
        "logical snapshot absent"
    );
    loop {
        match decoder.tag()? {
            ARCHIVE if &magic == MAGIC => {
                let length = decoder.length(MAX_AUDIT_SEGMENT_BYTES)?;
                let mut remaining = length;
                while remaining != 0 {
                    let take = remaining.min(CHUNK);
                    decoder.bytes(&mut buffer[..take])?;
                    remaining -= take;
                }
                decoder.counts.record(true, length)?;
            }
            END => break,
            _ => anyhow::bail!("invalid audit snapshot record"),
        }
    }
    ensure!(
        decoder.finish()?.logical_bytes == summary.bytes,
        "snapshot logical framed bytes differ"
    );
    Ok((
        summary,
        InstallFrames {
            // The magic, encoded purpose length and bounded purpose precede
            // the first logical record header.
            first: MAGIC.len() as u64 + 8 + u64::try_from(length)?,
            bytes: summary.bytes,
        },
    ))
}

struct LogicalReader<'a, 'b> {
    decoder: &'a mut Decoder<'b>,
    buffer: Vec<u8>,
    offset: usize,
    short: bool,
    ended: bool,
}
impl Read for LogicalReader<'_, '_> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() || self.ended {
            return Ok(0);
        }
        if self.offset == self.buffer.len() {
            match self.decoder.tag()? {
                LOGICAL_END => {
                    self.ended = true;
                    return Ok(0);
                }
                LOGICAL if !self.short => {
                    let length = self.decoder.length(CHUNK)?;
                    self.short = length < CHUNK;
                    self.buffer.resize(length, 0);
                    self.decoder.bytes(&mut self.buffer)?;
                    self.decoder.counts.record(false, length)?;
                    self.offset = 0;
                }
                _ => return Err(invalid("noncanonical logical snapshot frames")),
            }
        }
        let take = output.len().min(self.buffer.len() - self.offset);
        output[..take].copy_from_slice(&self.buffer[self.offset..self.offset + take]);
        self.offset += take;
        Ok(take)
    }
}

/// Read and verify a bundle. `reopen` is true only when a standalone group reopens
/// its own stored snapshot: only then is a [`LOCAL_MAGIC`] bundle accepted, and its
/// archive chain must already be in this node's cache. Every installed, transported
/// or API-provided bundle must embed its chain.
pub(super) fn read(
    engine: &TenantEngine,
    baseline: &ValidationBaseline<'_>,
    reader: &mut dyn Read,
    expected: Option<crate::snapshot_codec::StreamSummary>,
    reopen: bool,
) -> std::result::Result<Generation, kasumi_store::ScratchOperationFailure> {
    read_checked(engine, baseline, reader, expected, reopen, &|| Ok(()))
}

/// Reopen this replica's own snapshot. Its receipt rows are compared with the
/// durable checkpoint rows while decoding instead of being staged.
pub(super) fn read_reopening(
    engine: &TenantEngine,
    baseline: &ValidationBaseline<'_>,
    reader: &mut dyn Read,
    rows: &crate::snapshot_codec::ReopenRows<'_>,
) -> std::result::Result<Generation, kasumi_store::ScratchOperationFailure> {
    read_inner(
        engine,
        baseline,
        reader,
        None,
        true,
        Some(crate::snapshot_codec::RestoreRows::Reopen(rows)),
        &|| Ok(()),
    )
}

pub(super) fn read_install(
    engine: &TenantEngine,
    baseline: &ValidationBaseline<'_>,
    image: &kasumi_store::SnapshotImage,
    summary: &crate::snapshot_codec::StreamSummary,
    frames: InstallFrames,
) -> std::result::Result<Generation, kasumi_store::ScratchOperationFailure> {
    read_inner(
        engine,
        baseline,
        &mut image.reader(),
        Some(*summary),
        false,
        Some(crate::snapshot_codec::RestoreRows::Install(
            crate::snapshot_codec::IndexedRows {
                image,
                summary,
                install: Some(frames),
            },
        )),
        &|| Ok(()),
    )
}

pub(super) fn read_checked(
    engine: &TenantEngine,
    baseline: &ValidationBaseline<'_>,
    reader: &mut dyn Read,
    expected: Option<crate::snapshot_codec::StreamSummary>,
    reopen: bool,
    check: &(dyn Fn() -> anyhow::Result<()> + Send + Sync),
) -> std::result::Result<Generation, kasumi_store::ScratchOperationFailure> {
    read_inner(engine, baseline, reader, expected, reopen, None, check)
}

fn read_inner(
    engine: &TenantEngine,
    baseline: &ValidationBaseline<'_>,
    reader: &mut dyn Read,
    expected: Option<crate::snapshot_codec::StreamSummary>,
    reopen: bool,
    rows: Option<crate::snapshot_codec::RestoreRows<'_>>,
    check: &(dyn Fn() -> anyhow::Result<()> + Send + Sync),
) -> std::result::Result<Generation, kasumi_store::ScratchOperationFailure> {
    let (store, mut decoder, source, form) =
        kasumi_store::ScratchOperationFailure::ordinary(|| {
            check()?;
            baseline.current_for(engine)?;
            let store = engine
                .snapshot_store
                .get()
                .context("snapshot storage not installed")?;
            store.check_access()?;
            let mut decoder = Decoder {
                reader,
                digest: Sha256::new(),
                counts: Counts::default(),
            };
            let mut magic = [0; 8];
            decoder.bytes(&mut magic)?;
            let form = if &magic == MAGIC {
                ArchiveForm::Embedded
            } else if &magic == LOCAL_MAGIC {
                ensure!(
                    reopen,
                    "a local snapshot is accepted only when its own group reopens"
                );
                ArchiveForm::LocalReference
            } else {
                anyhow::bail!("unsupported tenant snapshot bundle format");
            };
            let length = decoder.length(SOURCE_LIMIT)?;
            let mut encoded = vec![0; length];
            decoder.bytes(&mut encoded)?;
            let source: StoragePurpose = serde_json::from_slice(&encoded)?;
            ensure!(
                serde_json::to_vec(&source)? == encoded,
                "noncanonical snapshot source purpose"
            );
            ensure!(
                same_snapshot_resource(&source, store.storage_access().purpose()),
                "snapshot source installation differs"
            );
            Ok((store, decoder, source, form))
        })?;
    let mut logical = LogicalReader {
        decoder: &mut decoder,
        buffer: Vec::with_capacity(CHUNK),
        offset: 0,
        short: false,
        ended: false,
    };
    let generation = engine
        .prepare_snapshot_reader_checked(
            baseline,
            store.scratch_disk(),
            &mut logical,
            expected,
            rows,
            check,
        )
        .map_err(crate::SnapshotFailure::into_scratch_failure)?;
    let logical_ended = logical.ended;
    drop(logical);
    kasumi_store::ScratchOperationFailure::ordinary(|| {
        ensure!(logical_ended, "logical snapshot end missing");
        authorize_root(&generation.state, &source, store.storage_access().purpose())?;
        let retention = &generation.state.audit_retention;
        if form == ArchiveForm::LocalReference {
            // Nothing is copied: the exact chain must already be in this cache.
            if retention.archive_segments == 0 {
                verify_local_chain(&generation, store)?;
            } else {
                let placement = store.tenant_audit_archive()?;
                let mut directory =
                    crate::tenant_audit_directory::Rebuild::new(store, retention.archive_segments)?;
                visit_chain(&generation, store, placement.cache(), check, |reference| {
                    directory.visit(reference)
                })?;
                directory.finish()?;
            }
            ensure!(
                decoder.tag()? == END,
                "a local snapshot carries no archive record"
            );
            decoder.finish()?;
            store.check_access()?;
            engine.reopened_local_snapshot(true);
            return Ok(generation);
        }
        let mut expected = retention
            .archive_head
            .as_ref()
            .map(|head| head.object.clone());
        if expected.is_some() {
            let placement = store.tenant_audit_archive()?;
            let mut directory =
                crate::tenant_audit_directory::Rebuild::new(store, retention.archive_segments)?;
            while let Some(link) = expected {
                check()?;
                ensure!(
                    decoder.tag()? == ARCHIVE,
                    "snapshot archive dependency missing"
                );
                let length = decoder.length(MAX_AUDIT_SEGMENT_BYTES)?;
                let mut ciphertext = vec![0; length];
                decoder.bytes(&mut ciphertext)?;
                let reference =
                    verify_dependency(&generation.state, &source, store, &ciphertext, &link)?;
                if decoder.counts.archive_records == 0 {
                    ensure!(
                        retention.archive_head.as_ref() == Some(&reference),
                        "snapshot archive head differs"
                    );
                }
                directory.visit(&reference)?;
                expected = reference.previous.clone();
                decoder.counts.record(true, length)?;
                ensure!(
                    decoder.counts.archive_bytes <= retention.archive_bytes
                        && decoder.counts.archive_records <= retention.archive_segments,
                    "snapshot archive budget exceeded"
                );
                // Verified immutable orphans are harmless on a later failure. No
                // pruning watermark is published until this whole bundle succeeds.
                placement
                    .cache()
                    .publish_blocking(&store.copy_audit_segment(reference, &ciphertext)?)?;
            }
            directory.finish()?;
        }
        ensure!(
            decoder.counts.archive_bytes == retention.archive_bytes
                && decoder.counts.archive_records == retention.archive_segments,
            "snapshot archive accounting differs"
        );
        ensure!(
            decoder.tag()? == END,
            "snapshot trailing dependency or missing final record"
        );
        decoder.finish()?;
        store.check_access()?;
        if reopen {
            engine.reopened_local_snapshot(false);
        }
        Ok(generation)
    })
}

#[cfg(test)]
mod tests {
    include!("snapshot_restore_document_tests.rs");
    use super::*;
    use kasumi_raft::StateMachineBackend;
    use kasumi_store::{AuditSegmentBuilder, NodeStore, test_utils::LocalKeyProvider};
    use kasumi_types::{Action, AuditEvent, Grant, Limits, Policy};
    use std::sync::Arc;

    async fn fixture(
        incarnation: &str,
    ) -> (tempfile::TempDir, Arc<TenantEngine>, Arc<TenantStore>) {
        fixture_tenant(incarnation, "tenant").await
    }
    async fn fixture_tenant(
        incarnation: &str,
        tenant: &str,
    ) -> (tempfile::TempDir, Arc<TenantEngine>, Arc<TenantStore>) {
        let directory = kasumi_store::test_utils::private_tempdir().unwrap();
        // Bundle validation overlaps the current six immutable tables with
        // its replacement, and an install then reconciles published objects
        // through one full-bound object row read beside a correction batch.
        let memory = kasumi_store::test_utils::TestDiskMemory::new(128 << 20, 128);
        kasumi_store::private_files::create_directory(&directory.path().join("persistent"))
            .unwrap();
        let disk =
            kasumi_store::ScratchDisk::fixture(directory.path().join("scratch"), memory.clone());
        let node = NodeStore::create_new_fixture(
            directory.path().join("persistent/node.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
            memory,
            disk,
        )
        .unwrap();
        fixture_on_node(directory, node, incarnation, tenant).await
    }
    type Fixture = (tempfile::TempDir, Arc<TenantEngine>, Arc<TenantStore>);
    async fn admitted_pair(
        incarnation: &str,
        config: crate::admission::AdmissionConfig,
    ) -> (Fixture, Fixture, Arc<crate::admission::NodeAdmission>, u64) {
        let left = kasumi_store::test_utils::private_tempdir().unwrap();
        let right = kasumi_store::test_utils::private_tempdir().unwrap();
        let (left_persistent, left_scratch) =
            crate::test_utils::fixture_disk_configs(left.path()).unwrap();
        let (right_persistent, right_scratch) =
            crate::test_utils::fixture_disk_configs(right.path()).unwrap();
        let metadata_bytes =
            crate::test_utils::isolated_disk_metadata_bytes(&left_persistent, &left_scratch)
                .unwrap()
                .checked_add(
                    crate::test_utils::isolated_disk_metadata_bytes(
                        &right_persistent,
                        &right_scratch,
                    )
                    .unwrap(),
                )
                .unwrap();
        // Both real installations share the original single operation allowance.
        let config = crate::test_utils::isolated_disk_config_with_metadata(
            config,
            &left_persistent,
            &left_scratch,
        )
        .unwrap();
        let config = crate::test_utils::isolated_disk_config_with_metadata(
            config,
            &right_persistent,
            &right_scratch,
        )
        .unwrap();
        let admission = crate::admission::NodeAdmission::new(config).unwrap();
        let left_storage = crate::test_utils::FixtureStorage::with_admission(
            &left_persistent,
            &left_scratch,
            admission.clone(),
        )
        .unwrap();
        let right_storage = crate::test_utils::FixtureStorage::with_admission(
            &right_persistent,
            &right_scratch,
            admission.clone(),
        )
        .unwrap();
        let left_node = left_storage
            .create_new(
                left.path().join("persistent/node.kv"),
                kasumi_store::test_utils::NODE_STORE_ID,
            )
            .unwrap();
        let right_node = right_storage
            .create_new(
                right.path().join("persistent/node.kv"),
                kasumi_store::test_utils::NODE_STORE_ID,
            )
            .unwrap();
        let left = fixture_on_node(left, left_node, incarnation, "tenant").await;
        let right = fixture_on_node(right, right_node, incarnation, "tenant").await;
        // Both live node stores now retain their admitted native KV indexes.
        assert!(crate::test_utils::reserved_payload_bytes(&admission) > metadata_bytes);
        (left, right, admission, metadata_bytes)
    }
    async fn fixture_on_node(
        directory: tempfile::TempDir,
        node: NodeStore,
        incarnation: &str,
        tenant: &str,
    ) -> Fixture {
        let store = TenantStore::initialize_catalog_fixture(
            node,
            tenant.into(),
            Arc::new(LocalKeyProvider::new([43; 32])),
        )
        .await
        .unwrap();
        let engine = Arc::new(
            TenantEngine::new(
                tenant.into(),
                incarnation.into(),
                Policy {
                    grants: vec![Grant {
                        principal: "owner".into(),
                        collection: None,
                        actions: [Action::Admin].into_iter().collect(),
                    }],
                    strict_read_audit: false,
                },
                Limits::default(),
            )
            .unwrap(),
        );
        // Both application and Control fixtures bind the same canonical
        // genesis image before installing its permanent point-table owners.
        let bootstrap = engine.logical_snapshot(store.scratch_disk()).unwrap();
        let engine = Arc::new(TenantEngine::from_bootstrap(tenant, &bootstrap).unwrap());
        // Replay requires an explicitly installed local-replica-only cache.
        crate::test_utils::install_fixture_audit_placement(&store).unwrap();
        engine.install_storage_access(&store).unwrap();
        (directory, engine, store)
    }
    fn install_chain(engine: &TenantEngine, store: &TenantStore) -> Vec<AuditArchiveReference> {
        let mut state = engine.generation().unwrap().state.clone();
        let mut references = Vec::new();
        let mut previous = None;
        for sequence in 0..3 {
            let mut builder =
                AuditSegmentBuilder::new(state.audit_retention.stream_id, sequence, previous)
                    .unwrap();
            let event = AuditEvent {
                event_id: format!("archive-{sequence}"),
                principal: "owner".into(),
                action: "read".into(),
                request_id: "request".into(),
                timestamp_ms: 1_000,
                data_revision: Some(0),
                outcome: "authorized_release".into(),
                collection: None,
            };
            assert!(
                builder
                    .push(sequence, &serde_json::to_vec(&event).unwrap())
                    .unwrap()
            );
            let segment = store.encrypt_audit_segment(builder).unwrap();
            store
                .tenant_audit_archive()
                .unwrap()
                .cache()
                .publish_blocking(&segment)
                .unwrap();
            state.audit_retention.archive_bytes += segment.reference.ciphertext_bytes;
            state.audit_retention.archive_segments += 1;
            previous = Some(segment.reference.object.clone());
            references.push(segment.reference.clone());
        }
        state.audit_retention.next_sequence = 3;
        state.audit_retention.pruned_before = 3;
        state.audit_retention.archive_head = references.last().cloned();
        engine.current.store(Some(Arc::new(
            engine
                .prepare_state(
                    &CapturedValidation::capture(engine).unwrap().baseline(),
                    state,
                    engine.generation().unwrap().receipts.clone(),
                    engine.generation().unwrap().backup_bindings.clone(),
                    engine.generation().unwrap().terminals.clone(),
                    engine.generation().unwrap().target_resolutions.clone(),
                    engine.generation().unwrap().staged_documents.clone(),
                )
                .unwrap(),
        )));
        references
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    async fn capture(
        engine: Arc<TenantEngine>,
    ) -> crate::test_fixture_failure::FixtureResult<Vec<u8>> {
        // Capture happens before owned blocking materialization, as in Raft.
        let captured = engine.capture_snapshot()?;
        tokio::task::spawn_blocking(move || -> crate::test_fixture_failure::FixtureResult<_> {
            let mut bytes = Vec::new();
            captured.write(&mut bytes)?;
            Ok(bytes)
        })
        .await?
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    async fn restore(
        engine: Arc<TenantEngine>,
        bytes: Vec<u8>,
    ) -> crate::test_fixture_failure::FixtureResult<()> {
        restore_as(engine, bytes, kasumi_raft::SnapshotRestoreMode::Install).await
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    /// A by-reference (KASUMIL1) capture: this engine alone opts in, as `serve
    /// --local-snapshot-archive reference` would for the whole process.
    async fn capture_local(
        engine: Arc<TenantEngine>,
    ) -> crate::test_fixture_failure::FixtureResult<Vec<u8>> {
        engine.fixture_reference_local_snapshots(true);
        let captured = engine.capture_local_snapshot()?;
        tokio::task::spawn_blocking(move || -> crate::test_fixture_failure::FixtureResult<_> {
            let mut bytes = Vec::new();
            captured.write(&mut bytes)?;
            Ok(bytes)
        })
        .await?
    }
    /// Read and verify a bundle as the engine does, with or without the reopen of
    /// this group's own stored snapshot; the read generation's audit retention.
    /// (Installing a reopened snapshot also needs the receipt bindings its durable
    /// publication wrote; the standalone reopen test in `bootstrap` covers that.)
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    async fn read_bundle(
        engine: Arc<TenantEngine>,
        bytes: Vec<u8>,
        reopen: bool,
    ) -> crate::test_fixture_failure::FixtureResult<kasumi_types::AuditRetentionState> {
        tokio::task::spawn_blocking(move || -> crate::test_fixture_failure::FixtureResult<_> {
            let prior = CapturedValidation::capture(&engine)?;
            let generation = read(
                &engine,
                &prior.baseline(),
                &mut bytes.as_slice(),
                None,
                reopen,
            )?;
            Ok(generation.state.audit_retention.clone())
        })
        .await?
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    async fn validate(
        engine: Arc<TenantEngine>,
        bytes: Vec<u8>,
    ) -> crate::test_fixture_failure::FixtureResult<()> {
        tokio::task::spawn_blocking(move || -> crate::test_fixture_failure::FixtureResult<_> {
            engine.validate_snapshot(&mut bytes.as_slice())?;
            Ok(())
        })
        .await?
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    async fn restore_as(
        engine: Arc<TenantEngine>,
        bytes: Vec<u8>,
        mode: kasumi_raft::SnapshotRestoreMode,
    ) -> crate::test_fixture_failure::FixtureResult<()> {
        tokio::task::spawn_blocking(move || -> crate::test_fixture_failure::FixtureResult<_> {
            // These bundle fixtures remain at genesis (no applied Raft entry).
            // Exercise prepared validation and atomic namespace publication;
            // the Raft crate separately tests the joint custody/cursor commit.
            let store = engine
                .snapshot_store
                .get()
                .context("fixture snapshot storage absent")?;
            let image = kasumi_store::SnapshotImage::from_bytes(store.scratch_disk(), &bytes)?;
            let context = kasumi_raft::SnapshotRestoreContext {
                mode,
                backend_sha256: image.sha256().into(),
                meta: kasumi_raft::SnapshotMeta {
                    last_log_id: None,
                    last_membership: Default::default(),
                    snapshot_id: uuid::Uuid::new_v4().to_string(),
                },
            };
            let prepared = engine.prepare_restore(&context, &mut image.reader())?;
            prepared.stage_application()?;
            store.write_batch(prepared.application_writes())?;
            prepared.publish().map_err(Into::into)
        })
        .await?
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn replacement_receives_complete_chain_and_restart_uses_local_dependencies() {
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (_source_dir, source, source_store) = fixture(&incarnation).await;
        let (_target_dir, target, target_store) = fixture(&incarnation).await;
        let references = install_chain(&source, &source_store);
        let snapshot = capture(source.clone()).await.unwrap();
        let logical = source
            .logical_snapshot(source_store.scratch_disk())
            .unwrap();
        let incomplete_target = target.clone();
        let candidate = logical.clone();
        assert!(
            tokio::task::spawn_blocking(move || incomplete_target.restore_candidate(&candidate))
                .await
                .unwrap()
                .is_err()
        );
        assert_eq!(
            target
                .generation()
                .unwrap()
                .state
                .audit_retention
                .pruned_before,
            0
        );
        for reference in &references {
            assert!(
                target_store
                    .tenant_audit_archive()
                    .unwrap()
                    .cache()
                    .read_blocking(&reference.object)
                    .is_err()
            );
        }
        restore(target.clone(), snapshot.clone()).await.unwrap();
        assert_eq!(
            target.generation().unwrap().state.audit_retention,
            source.generation().unwrap().state.audit_retention
        );
        for reference in &references {
            assert_eq!(
                target_store
                    .tenant_audit_archive()
                    .unwrap()
                    .cache()
                    .read_blocking(&reference.object)
                    .unwrap(),
                source_store
                    .tenant_audit_archive()
                    .unwrap()
                    .cache()
                    .read_blocking(&reference.object)
                    .unwrap()
            );
        }
        let retention = &target.generation().unwrap().state.audit_retention;
        let mut expected = references.iter().rev();
        let missing = crate::tenant_audit_directory::visit_key_references(
            &target_store,
            retention,
            |reference| {
                assert_eq!(Some(reference), expected.next());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(missing, None);
        assert!(expected.next().is_none());
        let cancellation =
            crate::tenant_audit_directory::visit_key_references(&target_store, retention, |_| {
                Err(kasumi_types::Error::new(
                    kasumi_types::ErrorCode::ResourceExhausted,
                    "inventory caller cancelled",
                ))
            })
            .unwrap_err();
        assert_eq!(
            cancellation.code,
            kasumi_types::ErrorCode::ResourceExhausted
        );
        let mut other_chain = retention.clone();
        let missing_id = uuid::Uuid::new_v4();
        other_chain
            .archive_head
            .as_mut()
            .unwrap()
            .previous
            .as_mut()
            .unwrap()
            .object_id = missing_id;
        let mut seen = Vec::new();
        let missing = crate::tenant_audit_directory::visit_key_references(
            &target_store,
            &other_chain,
            |reference| {
                seen.push(reference.object.object_id);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(seen, [references.last().unwrap().object.object_id]);
        assert_eq!(missing, Some(missing_id));
        let head = references.last().unwrap();
        for reference in &references {
            for sequence in reference.object.first_sequence..reference.object.next_sequence {
                assert_eq!(
                    &crate::tenant_audit_directory::containing(
                        &target_store,
                        head,
                        references.len() as u64,
                        sequence,
                        || Ok(())
                    )
                    .unwrap(),
                    reference
                );
            }
        }
        source_store.shutdown().await.unwrap();
        // The replacement is independently sufficient to create and reinstall
        // the snapshot while the original source is unavailable.
        let recaptured = capture(target.clone()).await.unwrap();
        assert_eq!(snapshot, recaptured);
        println!(
            "KASUMI_AUDIT_COMPONENT {}",
            serde_json::json!({
                "case":"replacement","source_bundle_sha256":hex::encode(sha2::Sha256::digest(&snapshot)),
                "replacement_bundle_sha256":hex::encode(sha2::Sha256::digest(&recaptured)),
                "replacement":target.generation().unwrap().state.audit_retention,"chain":references,
            })
        );
        restore(target.clone(), recaptured).await.unwrap();
        tokio::task::spawn_blocking(move || target.restore_candidate(&logical))
            .await
            .unwrap()
            .unwrap();
        target_store.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn local_snapshot_references_this_nodes_chain_and_is_accepted_only_on_reopen() {
        use kasumi_raft::SnapshotRestoreMode::Install;
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (_source_dir, source, source_store) = fixture(&incarnation).await;
        let (_target_dir, target, target_store) = fixture(&incarnation).await;
        let references = install_chain(&source, &source_store);
        let embedded = capture(source.clone()).await.unwrap();
        let local = capture_local(source.clone()).await.unwrap();
        assert_eq!(&local[..8], LOCAL_MAGIC);
        // Exactly the archive records are left out: each tag, length and segment.
        let archived: u64 = references
            .iter()
            .map(|reference| 9 + reference.ciphertext_bytes)
            .sum();
        assert_eq!(embedded.len() as u64 - local.len() as u64, archived);
        // At this scratch limit the logical state fits the single-encode
        // budget. Only the embedded chain pushes the snapshot over it,
        // including the last byte of archive framing.
        {
            let generation = source.generation().unwrap();
            let logical = generation.encoded_snapshot_bytes().unwrap();
            let boundary = 4 * (logical + archived);
            let streams =
                |by_reference, scratch| generation.stream_snapshot(by_reference, scratch).unwrap();
            assert!(!streams(false, boundary));
            assert!(streams(false, boundary - 1));
            assert!(!streams(true, boundary - 1));
            assert!(streams(true, 4 * logical - 1));
        }
        // It is never installed: not as a Raft install, not as a transported
        // snapshot's validation, and not on a node whose cache lacks the chain.
        let before = target.generation().unwrap().state.audit_retention.clone();
        assert!(
            restore_as(target.clone(), local.clone(), Install)
                .await
                .is_err()
        );
        assert!(validate(source.clone(), local.clone()).await.is_err());
        assert!(
            read_bundle(target.clone(), local.clone(), true)
                .await
                .is_err()
        );
        assert_eq!(target.generation().unwrap().state.audit_retention, before);
        for reference in &references {
            assert!(
                target_store
                    .tenant_audit_archive()
                    .unwrap()
                    .cache()
                    .read_blocking(&reference.object)
                    .is_err(),
                "a local snapshot copies no archive segment anywhere"
            );
        }
        // The group that wrote it reads it on reopen, verifying its own chain in
        // place. The same group also reopens the embedded snapshot.
        let retention = source.generation().unwrap().state.audit_retention.clone();
        assert_eq!(
            read_bundle(source.clone(), local.clone(), true)
                .await
                .unwrap(),
            retention
        );
        assert_eq!(
            read_bundle(source.clone(), embedded.clone(), true)
                .await
                .unwrap(),
            retention
        );
        assert!(
            read_bundle(source.clone(), local.clone(), false)
                .await
                .is_err()
        );
        // Corruption of the stream itself is refused like an embedded bundle's.
        let mut corrupt = local.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        assert!(read_bundle(source.clone(), corrupt, true).await.is_err());
        assert!(
            read_bundle(source.clone(), local[..local.len() - 1].to_vec(), true)
                .await
                .is_err()
        );
        // The transportable bundle is unchanged and still installs elsewhere.
        restore(target.clone(), embedded).await.unwrap();
        assert_eq!(
            target.generation().unwrap().state.audit_retention,
            retention
        );
        // A segment missing from this node's cache refuses both a new local
        // snapshot and the reopen of an existing one.
        let cache = source_store
            .durable_directory()
            .unwrap()
            .join("tenant-audit-archives");
        std::fs::remove_file(cache.join(format!("{}.audit", references[1].object.object_id)))
            .unwrap();
        assert!(capture_local(source.clone()).await.is_err());
        assert!(read_bundle(source.clone(), local, true).await.is_err());
        source_store.shutdown().await.unwrap();
        target_store.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn local_snapshot_of_a_tenant_without_archive_reopens() {
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (_dir, engine, store) = fixture(&incarnation).await;
        assert!(
            engine
                .generation()
                .unwrap()
                .state
                .audit_retention
                .archive_head
                .is_none()
        );
        let local = capture_local(engine.clone()).await.unwrap();
        let embedded = capture(engine.clone()).await.unwrap();
        // Without an archive both forms differ only in their magic and trailer.
        assert_eq!(local.len(), embedded.len());
        let retention = engine.generation().unwrap().state.audit_retention.clone();
        assert_eq!(
            read_bundle(engine.clone(), local.clone(), true)
                .await
                .unwrap(),
            retention
        );
        assert!(read_bundle(engine.clone(), local, false).await.is_err());
        store.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn incomplete_or_corrupt_bundle_never_publishes_pruned_state() {
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (_source_dir, source, source_store) = fixture(&incarnation).await;
        let (_target_dir, target, target_store) = fixture(&incarnation).await;
        install_chain(&source, &source_store);
        let snapshot = capture(source.clone()).await.unwrap();
        let before = target.generation().unwrap().state.audit_retention.clone();
        for truncated in [0, 8, snapshot.len() / 2, snapshot.len() - 1] {
            assert!(
                restore(target.clone(), snapshot[..truncated].to_vec())
                    .await
                    .is_err()
            );
            assert_eq!(target.generation().unwrap().state.audit_retention, before);
        }
        let mut corrupt = snapshot.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        assert!(restore(target.clone(), corrupt).await.is_err());
        let mut trailing = snapshot.clone();
        trailing.push(0);
        assert!(restore(target.clone(), trailing).await.is_err());
        assert_eq!(target.generation().unwrap().state.audit_retention, before);
        // The logical-only encoding is not a supported transport fallback.
        let logical = source
            .logical_snapshot(source_store.scratch_disk())
            .unwrap();
        let mut logical_bytes = Vec::new();
        logical.reader().read_to_end(&mut logical_bytes).unwrap();
        assert!(restore(target.clone(), logical_bytes).await.is_err());
        restore(target, snapshot).await.unwrap();
        source_store.shutdown().await.unwrap();
        target_store.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn missing_archive_and_incorrect_totals_prevent_snapshot_completion() {
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (_source_dir, source, source_store) = fixture(&incarnation).await;
        let references = install_chain(&source, &source_store);
        let mut state = source.generation().unwrap().state.clone();
        state.audit_retention.archive_bytes += 1;
        source.current.store(Some(Arc::new(
            source
                .prepare_state(
                    &CapturedValidation::capture(&source).unwrap().baseline(),
                    state,
                    source.generation().unwrap().receipts.clone(),
                    source.generation().unwrap().backup_bindings.clone(),
                    source.generation().unwrap().terminals.clone(),
                    source.generation().unwrap().target_resolutions.clone(),
                    source.generation().unwrap().staged_documents.clone(),
                )
                .unwrap(),
        )));
        assert!(capture(source.clone()).await.is_err());
        let mut state = source.generation().unwrap().state.clone();
        state.audit_retention.archive_bytes -= 1;
        source.current.store(Some(Arc::new(
            source
                .prepare_state(
                    &CapturedValidation::capture(&source).unwrap().baseline(),
                    state,
                    source.generation().unwrap().receipts.clone(),
                    source.generation().unwrap().backup_bindings.clone(),
                    source.generation().unwrap().terminals.clone(),
                    source.generation().unwrap().target_resolutions.clone(),
                    source.generation().unwrap().staged_documents.clone(),
                )
                .unwrap(),
        )));
        // The source cache directory is fixed to this private installation.
        let cache = source_store
            .durable_directory()
            .unwrap()
            .join("tenant-audit-archives");
        let name = format!("{}.audit", references[1].object.object_id);
        std::fs::remove_file(cache.join(name)).unwrap();
        assert!(capture(source).await.is_err());
        source_store.shutdown().await.unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn control_archive_transfer_uses_exact_reserved_domain_without_application_authority() {
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (_source_dir, source, source_store) =
            fixture_tenant(&incarnation, "__kasumi_control").await;
        let (_target_dir, target, target_store) =
            fixture_tenant(&incarnation, "__kasumi_control").await;
        assert_eq!(
            source_store.storage_access().purpose(),
            &StoragePurpose::NodeControl
        );
        install_chain(&source, &source_store);
        let snapshot = capture(source.clone()).await.unwrap();
        restore(target.clone(), snapshot).await.unwrap();
        assert_eq!(
            target.generation().unwrap().state.audit_retention,
            source.generation().unwrap().state.audit_retention
        );
        assert!(
            crate::authorize_audit_source(
                &source.generation().unwrap().state,
                &StoragePurpose::NodeControl,
                &StoragePurpose::NodeControl
            )
            .is_err()
        );
        source_store.shutdown().await.unwrap();
        target_store.shutdown().await.unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn snapshot_operations_reject_foreign_equal_policy_memory_before_dispatch() {
        use crate::admission::{AdmissionConfig, NodeAdmission};
        use std::{
            future::Future,
            task::{Context, Poll, Waker},
        };

        fn ready_error<T>(
            future: impl Future<Output = std::result::Result<T, crate::SnapshotFailure>>,
        ) -> crate::SnapshotFailure {
            let mut future = std::pin::pin!(future);
            match future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                Poll::Ready(Err(error)) => error,
                Poll::Ready(Ok(_)) => panic!("foreign memory owner was accepted"),
                Poll::Pending => panic!("foreign owner reached asynchronous work"),
            }
        }
        fn usage(node: &NodeAdmission) -> (u64, usize, usize) {
            let snapshot = node.snapshot();
            (
                snapshot.reserved_bytes,
                snapshot.live_reservations,
                snapshot.inflight_operations,
            )
        }
        let config = AdmissionConfig::default();
        let original_total = config.resolved_fixture_total_bytes().unwrap();
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (
            (_source_dir, source, source_store),
            (_target_dir, target, target_store),
            admission,
            metadata_bytes,
        ) = admitted_pair(&incarnation, config.clone()).await;
        let foreign_config = AdmissionConfig {
            max_inflight_bytes: Some(original_total.checked_add(metadata_bytes).unwrap()),
            ..config
        };
        admission.memory().require_policy(&foreign_config).unwrap();
        let foreign = NodeAdmission::new(foreign_config).unwrap();
        assert!(!admission.shares_memory(&foreign));
        let image = source.snapshot(admission.clone(), 60_000).await.unwrap();
        let before = (usage(&admission), usage(&foreign));
        let files = (
            source_store.scratch_disk().snapshot().live_files,
            target_store.scratch_disk().snapshot().live_files,
        );
        assert_eq!(
            ready_error(source.snapshot(foreign.clone(), 60_000))
                .operation_error()
                .unwrap()
                .code,
            kasumi_types::ErrorCode::Conflict
        );
        assert_eq!(
            ready_error(target.prepare_snapshot_restore(image.clone(), foreign.clone(), 60_000))
                .operation_error()
                .unwrap()
                .code,
            kasumi_types::ErrorCode::Conflict
        );
        // Even the no-archive shortcut must validate the supplied memory owner.
        let mut dependencies =
            std::pin::pin!(source.verify_bootstrap_dependencies_owned(foreign.clone()));
        let Poll::Ready(Err(error)) = dependencies
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("foreign dependency admission did not fail before dispatch")
        };
        assert_eq!(
            error.downcast_ref::<kasumi_types::Error>().unwrap().code,
            kasumi_types::ErrorCode::Conflict
        );
        assert_eq!((usage(&admission), usage(&foreign)), before);
        assert_eq!(
            (
                source_store.scratch_disk().snapshot().live_files,
                target_store.scratch_disk().snapshot().live_files,
            ),
            files
        );
        let prepared = target
            .prepare_snapshot_restore(image.clone(), admission.clone(), 60_000)
            .await
            .unwrap();
        assert_eq!(prepared.image(), &image);
        source
            .verify_bootstrap_dependencies_owned(admission.clone())
            .await
            .unwrap();
        // Final process drain seals the installed core. Public capture and
        // restore must refuse before either can start another filesystem job.
        admission.memory().blocking_children().seal();
        let refused = source
            .snapshot(admission.clone(), 60_000)
            .await
            .unwrap_err();
        assert_eq!(
            refused.operation_error().unwrap().code,
            kasumi_types::ErrorCode::Unavailable
        );
        let refused = target
            .prepare_snapshot_restore(image, admission.clone(), 60_000)
            .await
            .err()
            .unwrap();
        assert_eq!(
            refused.operation_error().unwrap().code,
            kasumi_types::ErrorCode::Unavailable
        );
        admission.drain_blocking_children().await.unwrap();
        source_store.shutdown().await.unwrap();
        target_store.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn public_restore_admits_resident_state_without_charging_permanent_stream_as_ram() {
        // Opt in to the same fixed-target diagnostics used by the integration
        // restore fixture, including events from its actual blocking worker.
        if std::env::var_os("KASUMI_TEST_RESTORE_TRACE").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
            tracing_subscriber::registry()
                .with(tracing_subscriber::filter::filter_fn(|metadata| {
                    metadata.target() == "kasumi_engine::restore_phase"
                        && *metadata.level() <= tracing::Level::DEBUG
                }))
                .with(
                    tracing_subscriber::fmt::layer()
                        .with_ansi(false)
                        .without_time()
                        .with_writer(std::io::stderr),
                )
                .try_init()
                .expect("restore phase diagnostics require the test's sole global subscriber");
        }
        use crate::staged_terminal::{AppliedIdentity, AppliedOrigin, Builder, Row};
        use kasumi_types::{
            ErrorCode, Mutation, Precondition, StagedChunk, StagedManifest, StagedOutcome,
            StagedTransaction, StagedTransactionScope, WriteReceipt, staged_digest,
        };

        // Preserve the same 131,072 manifest digests in the permanent stream
        // while halving durable row batches; this tests byte admission rather
        // than per-row I/O throughput under the unchanged restore deadline.
        const ROWS: u64 = 256;
        const MANIFEST_CHUNKS: usize = 512;
        let incarnation = uuid::Uuid::new_v4().to_string();
        let maximum = 80 << 20;
        let config = crate::test_utils::admission_config_with_bookkeeping(
            crate::admission::AdmissionConfig {
                max_inflight_bytes: Some(maximum),
                ..Default::default()
            },
        )
        .unwrap();
        let (
            (_source_dir, source, source_store),
            (_target_dir, target, target_store),
            admission,
            _metadata_bytes,
        ) = admitted_pair(&incarnation, config).await;
        let previous = source.generation().unwrap();
        let mut state = previous.state.clone();
        state.revision = ROWS;
        let manifest = StagedManifest::from_chunks(&vec![
            StagedChunk {
                read_set: vec![],
                operations: vec![Mutation::Delete {
                    collection: "rows".into(),
                    id: "one".into(),
                    expected: Precondition::Any,
                }],
            };
            MANIFEST_CHUNKS
        ])
        .unwrap();
        let mut builder = Builder::new(
            source_store.scratch_disk(),
            256 << 20,
            &state.tenant,
            &incarnation,
        )
        .unwrap();
        for ordinal in 1..=ROWS {
            let transaction_id = format!("terminal-{ordinal:04}");
            let row = Row {
                ordinal,
                key: super::super::staging::identity("owner", &transaction_id).unwrap(),
                previous_sha256: state.staged_terminal_head.sha256.clone(),
                applied: AppliedIdentity {
                    incarnation: incarnation.clone(),
                    revision: ordinal,
                    timestamp_ms: 1000,
                    command_sha256: "ab".repeat(32),
                    origin: AppliedOrigin::Raft {
                        term: 1,
                        leader: 1,
                        index: ordinal,
                        context_sha256: "cd".repeat(32),
                    },
                },
                stage: StagedTransaction {
                    scope: StagedTransactionScope {
                        tenant: state.tenant.clone(),
                        incarnation: incarnation.clone(),
                        principal: "owner".into(),
                    },
                    transaction_id,
                    manifest_digest: staged_digest(&manifest).unwrap().0,
                    manifest: manifest.clone(),
                    chunks: Default::default(),
                    stored_chunk_bytes: 0,
                    uploaded_payload_bytes: 0,
                    uploaded_operations: 0,
                    uploaded_read_assertions: 0,
                    expires_at_ms: None,
                    ttl_ms: 60000,
                    outcome: StagedOutcome::Aborted {
                        receipt: WriteReceipt {
                            revision: ordinal,
                            versions: Default::default(),
                        },
                    },
                },
            };
            builder.push(&row, &state).unwrap();
            crate::staged_terminal::advance(&mut state.staged_terminal_head, &row).unwrap();
        }
        state.permanent_staged_bytes = state.staged_terminal_head.encoded_bytes;
        let staged = builder.finish(&state.staged_terminal_head).unwrap();
        let install = staged
            .prepare_install(&source_store, &state, &"de".repeat(32), false)
            .unwrap();
        install.stage().unwrap();
        source_store.write_batch(install.writes()).unwrap();
        let generation = source
            .prepare_state(
                &CapturedValidation::capture(&source).unwrap().baseline(),
                state,
                previous.receipts.clone(),
                previous.backup_bindings.clone(),
                install.view.clone(),
                previous.target_resolutions.clone(),
                previous.staged_documents.clone(),
            )
            .unwrap();
        source.publish_generation(Some(Arc::new(generation)));
        drop(previous);
        // The durable source now owns the committed terminal namespace. End
        // the completed import's private table before measuring restore work.
        drop(install);
        drop(staged);
        let installed_payload = crate::test_utils::reserved_payload_bytes(&admission);

        let image = source.snapshot(admission.clone(), 60_000).await.unwrap();
        let layout = inspect(&mut image.reader()).unwrap();
        assert_eq!(layout.kinds[21].records, ROWS);
        assert!(layout.bytes.checked_mul(3).unwrap() + (64 << 20) > maximum);
        assert!(layout.materialization_workspace().unwrap() < maximum);
        let available = layout.materialization_workspace().unwrap() - 1;
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            installed_payload
        );
        let held = admission
            .reserve(maximum.checked_sub(available).unwrap(), None)
            .unwrap();
        let live_files = image.disk().snapshot().live_files;
        let error = target
            .prepare_snapshot_restore(image.clone(), admission.clone(), 60_000)
            .await
            .err()
            .expect("accounted record work must be admitted before staging");
        assert_eq!(
            error.operation_error().unwrap().code,
            ErrorCode::ResourceExhausted
        );
        assert_eq!(image.disk().snapshot().live_files, live_files);
        drop(held);
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            installed_payload
        );
        assert_eq!(admission.snapshot().inflight_operations, 0);
        let prepared = target
            .prepare_snapshot_restore(image.clone(), admission.clone(), 60_000)
            .await
            .unwrap();
        assert_eq!(prepared.revision(), ROWS);
        assert_eq!(prepared.image(), &image);
        assert_eq!(target.generation().unwrap().state.revision, 0);
        assert_eq!(target.generation().unwrap().terminals.head().count, 0);
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            installed_payload
        );
        assert_eq!(admission.snapshot().inflight_operations, 0);
        source_store.shutdown().await.unwrap();
        target_store.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn public_capture_and_restore_preparation_are_complete_admitted_and_never_publish() {
        let incarnation = uuid::Uuid::new_v4().to_string();
        let config = crate::admission::AdmissionConfig::default();
        let original_total = config.resolved_fixture_total_bytes().unwrap();
        let (
            (_source_dir, source, source_store),
            (_target_dir, target, target_store),
            admission,
            metadata_bytes,
        ) = admitted_pair(&incarnation, config).await;
        install_chain(&source, &source_store);
        let installed_payload = crate::test_utils::reserved_payload_bytes(&admission);
        let image = source.snapshot(admission.clone(), 60_000).await.unwrap();
        let before = target.generation().unwrap().state.audit_retention.clone();
        let prepared = target
            .prepare_snapshot_restore(image.clone(), admission.clone(), 60_000)
            .await
            .unwrap();
        assert_eq!(prepared.tenant(), "tenant");
        assert_eq!(prepared.incarnation(), incarnation);
        assert_eq!(
            prepared.revision(),
            source.generation().unwrap().state.revision
        );
        assert_eq!(prepared.image(), &image);
        assert_eq!(target.generation().unwrap().state.audit_retention, before);
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            installed_payload
        );
        assert!(
            target
                .prepare_snapshot_restore(
                    source
                        .logical_snapshot(source_store.scratch_disk())
                        .unwrap(),
                    admission.clone(),
                    60_000
                )
                .await
                .is_err()
        );
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            installed_payload
        );
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            installed_payload
        );
        // The live native stores retain index charges as well as disk metadata.
        // Leave the same operation headroom after accounting for all owners.
        let available = original_total
            .checked_add(metadata_bytes)
            .unwrap()
            .checked_sub(admission.snapshot().reserved_bytes)
            .unwrap();
        let held = admission
            .reserve(available.checked_sub(1 << 20).unwrap(), None)
            .unwrap();
        assert_eq!(
            source
                .snapshot(admission.clone(), 60_000)
                .await
                .unwrap_err()
                .operation_error()
                .unwrap()
                .code,
            kasumi_types::ErrorCode::ResourceExhausted
        );
        drop(held);
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            installed_payload
        );
        source_store.shutdown().await.unwrap();
        target_store.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn public_snapshot_failures_distinguish_sealed_storage_from_corrupt_input() {
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (
            (_source_dir, source, source_store),
            (_target_dir, target, target_store),
            admission,
            _,
        ) = admitted_pair(&incarnation, Default::default()).await;
        let image = source.snapshot(admission.clone(), 60_000).await.unwrap();
        // A logical image is intact, but is not a public backend bundle.
        let wrong_format = source
            .logical_snapshot(source_store.scratch_disk())
            .unwrap();
        let corrupt = target
            .prepare_snapshot_restore(wrong_format, admission.clone(), 60_000)
            .await
            .err()
            .unwrap();
        // Staged restore retains the original source error and any native
        // ownership it carries; classification must not erase that custody.
        assert!(corrupt.source_error().is_some());

        source_store.seal();
        let sealed = source
            .snapshot(admission.clone(), 60_000)
            .await
            .unwrap_err();
        assert_eq!(
            sealed.operation_error().unwrap().code,
            kasumi_types::ErrorCode::Sealed
        );
        let target_generation = target.generation().unwrap();
        target_store.seal();
        let sealed = target
            .prepare_snapshot_restore(image, admission, 60_000)
            .await
            .err()
            .unwrap();
        assert_eq!(
            sealed.operation_error().unwrap().code,
            kasumi_types::ErrorCode::Sealed
        );
        assert_eq!(target_generation.state.revision, 0);
        source_store.shutdown().await.unwrap();
        target_store.shutdown().await.unwrap();
    }

    /// A moved cache is accepted only when it holds the generation's whole
    /// chain: every segment back to the stream's first authenticates.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_moved_cache_must_hold_the_whole_archive_chain() {
        let incarnation = uuid::Uuid::new_v4().to_string();
        let (_directory, engine, store) = fixture(&incarnation).await;
        let references = install_chain(&engine, &store);
        let cache = store.tenant_audit_archive().unwrap().cache().clone();
        let moved = Arc::new(
            kasumi_store::FilesystemAuditArchive::open(
                store.durable_directory().unwrap().join("moved-cache"),
                store.persistent_disk().clone(),
            )
            .unwrap(),
        );
        let verify = |moved: &Arc<kasumi_store::FilesystemAuditArchive>| {
            let (engine, moved) = (engine.clone(), moved.clone());
            tokio::task::spawn_blocking(move || engine.verify_audit_archive_copy(&moved))
        };
        // An incomplete copy fails closed, whichever segment it lacks.
        cache
            .copy_object(&store, references[2].object.object_id, &moved)
            .unwrap();
        assert!(verify(&moved).await.unwrap().is_err());
        for reference in &references {
            let copied = cache
                .copy_object(&store, reference.object.object_id, &moved)
                .unwrap();
            assert_eq!(&copied, reference);
        }
        assert_eq!(verify(&moved).await.unwrap().unwrap(), 3);
        assert_eq!(verify(&cache).await.unwrap().unwrap(), 3);
        moved.delete_object(&references[0].object).unwrap();
        let error = verify(&moved).await.unwrap().unwrap_err();
        assert!(
            moved.read_blocking(&references[0].object).is_err(),
            "{error:#}"
        );
        // The installed cache itself was never touched.
        for reference in &references {
            cache.read_blocking(&reference.object).unwrap();
        }
        store.shutdown().await.unwrap();
    }
}
