//! An unpublished canonical image with a bounded, encrypted point index. Values
//! contain offsets only: source records remain in the immutable encrypted image.
//! This type proves framing and structural references, never application semantics.
use crate::snapshot_codec::{Record, RecordPosition, StreamSummary};
use anyhow::{Result, ensure};
use kasumi_store::{EncryptedTable, EncryptedTableBatch, SnapshotImage};
use std::io::{Read, Seek, SeekFrom};

type Key = (u8, String, String);
#[path = "snapshot_index_locations.rs"]
mod locations;
const KINDS: usize = crate::snapshot_codec::RECORD_KINDS as usize;

pub(crate) struct StagedSnapshot {
    image: SnapshotImage,
    index: EncryptedTable,
    counts: [u64; KINDS],
    spans: [Option<(u64, u64)>; KINDS],
    summary: StreamSummary,
}

impl StagedSnapshot {
    /// Fixed-workspace structural inspection, with the original worker's live
    /// cancellation/deadline check on every bounded encrypted read.
    pub(crate) fn inspect(
        image: &SnapshotImage,
        check: &mut impl FnMut() -> Result<()>,
    ) -> Result<StreamSummary> {
        struct Checked<'a, F> {
            reader: kasumi_store::SnapshotReader,
            check: &'a mut F,
        }
        impl<F: FnMut() -> Result<()>> Read for Checked<'_, F> {
            fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
                (self.check)()
                    .map_err(crate::state::snapshot_encoding_failure::checked_io_failure)?;
                self.reader.read(bytes)
            }
        }
        let summary = crate::snapshot_codec::inspect(&mut Checked {
            reader: image.reader(),
            check: &mut *check,
        })?;
        check()?;
        Ok(summary)
    }
    pub(crate) fn new(
        image: SnapshotImage,
        max_index_disk_bytes: u64,
        mut check: impl FnMut() -> Result<()>,
    ) -> std::result::Result<Self, kasumi_store::ScratchOperationFailure> {
        check().map_err(kasumi_store::ScratchOperationFailure::Operation)?;
        let phase = crate::backup_verify::VerificationPhase::start("snapshot.index_setup", None);
        let index = EncryptedTable::new(
            image.disk(),
            max_index_disk_bytes,
            image.disk().native_cache_config(),
        )?;
        phase.complete();
        kasumi_store::ScratchOperationFailure::ordinary(|| {
            let mut counts = [0u64; KINDS];
            let mut spans = [None; KINDS];
            let mut previous_change_item = None;
            let mut group: Option<(u8, String, u64, u64, u64)> = None;
            let mut pending = PendingIndex::new(&index);
            let mut locations: Option<locations::LocationPage> = None;
            let summary = crate::snapshot_codec::visit::<anyhow::Error>(
                &mut image.reader(),
                |position, record| {
                    check()?;
                    let key = record.order();
                    let kind_changed = group
                        .as_ref()
                        .is_some_and(|(kind, _, _, _, _)| *kind != key.0);
                    if group
                        .as_ref()
                        .is_some_and(|(kind, primary, _, _, _)| *kind != key.0 || primary != &key.1)
                    {
                        if let Some(page) = &mut locations {
                            page.flush(&mut pending, &mut check)?;
                        }
                        write_group(
                            &mut pending,
                            group.take().expect("present group"),
                            &mut check,
                        )?;
                    }
                    // The canonical stream groups records in increasing kind order. Every
                    // structural dependency below points to an earlier kind (header,
                    // collection, stage, change, recovery operation or phase), so make
                    // that kind's bounded batches visible before any dependent lookup.
                    if kind_changed {
                        pending.flush(&mut check)?;
                    }
                    match &record {
                        // Records in a canonical (kind, primary) group share this
                        // parent in an earlier, already committed immutable kind.
                        Record::Document(collection, _) | Record::Archived(collection, _, _)
                            if group.is_none() =>
                        {
                            require(&index, &(2, collection.clone(), String::new()))?;
                        }
                        Record::StageChunk(stage, _, _) | Record::ActiveStage(stage)
                            if group.is_none() =>
                        {
                            require(&index, &(6, stage.clone(), String::new()))?;
                        }
                        Record::ChangeItem(sequence, item, _) => {
                            if group.is_none() {
                                require(&index, &(9, format!("{sequence:020}"), String::new()))?;
                            }
                            let expected = match previous_change_item {
                                Some((old, next)) if old == *sequence => next,
                                _ => 0,
                            };
                            ensure!(*item == expected, "change record sequence differs");
                            previous_change_item = Some((
                                *sequence,
                                item.checked_add(1)
                                    .ok_or_else(|| anyhow::anyhow!("change item count overflow"))?,
                            ));
                        }
                        Record::RecoveryPhase(_, record) => {
                            require(
                                &index,
                                &(18, record.operation_id.to_string(), String::new()),
                            )?;
                        }
                        Record::RecoveryCompletionHistory(_, history) => {
                            require(
                                &index,
                                &(18, history.operation_id.to_string(), String::new()),
                            )?;
                            require(
                                &index,
                                &(19, history.scope.intent.to_string(), String::new()),
                            )?;
                            require(&index, &(19, history.terminal.to_string(), String::new()))?;
                            require(
                                &index,
                                &(19, history.successor_intent.to_string(), String::new()),
                            )?;
                        }
                        Record::RecoveryTarget(_, operation) => {
                            require(&index, &(18, operation.to_string(), String::new()))?;
                        }
                        Record::BackupBinding(_) | Record::LifecycleIntentHistory(_) => {
                            let header =
                                get_record(&image, &index, &(0, String::new(), String::new()))?;
                            ensure!(
                                matches!(header, Some(Record::Header(head))
                        if head.tenant == crate::control::CONTROL_TENANT),
                                "backup binding point row requires installed Control"
                            );
                        }
                        Record::RecoveryOperation(_, _) => {
                            let header =
                                get_record(&image, &index, &(0, String::new(), String::new()))?;
                            ensure!(
                                matches!(header, Some(Record::Header(head)) if head.tenant == crate::control::CONTROL_TENANT && head.lifecycle_control.is_some()),
                                "recovery coordinator requires installed Control state"
                            );
                        }
                        Record::Intent(_, _) | Record::ControlChange(_, _) => {
                            // The header is independently point-addressed. Embedded maps
                            // have already been rejected by the canonical decoder.
                            let header =
                                get_record(&image, &index, &(0, String::new(), String::new()))?;
                            ensure!(
                                matches!(header, Some(Record::Header(head)) if head.lifecycle_control.is_some()),
                                "control installation missing"
                            );
                        }
                        _ => {}
                    }
                    let kind = usize::from(key.0);
                    counts[kind] = counts[kind]
                        .checked_add(1)
                        .ok_or_else(|| anyhow::anyhow!("snapshot index count overflow"))?;
                    let end = position
                        .offset
                        .checked_add(position.bytes)
                        .ok_or_else(|| anyhow::anyhow!("snapshot index offset overflow"))?;
                    let first = spans[kind].map(|(first, _)| first).unwrap_or(
                        position.offset - crate::snapshot_codec::FRAME_HEADER_BYTES as u64,
                    );
                    spans[kind] = Some((first, end));
                    let group = group.get_or_insert((
                        key.0,
                        key.1.clone(),
                        position.offset - crate::snapshot_codec::FRAME_HEADER_BYTES as u64,
                        end,
                        0,
                    ));
                    group.3 = end;
                    group.4 = group
                        .4
                        .checked_add(1)
                        .ok_or_else(|| anyhow::anyhow!("snapshot group count overflow"))?;
                    let mut location = [0u8; 16];
                    location[..8].copy_from_slice(&position.offset.to_be_bytes());
                    location[8..].copy_from_slice(&position.bytes.to_be_bytes());
                    if locations::packed(key.0) {
                        if locations.is_none() {
                            locations = Some(locations::LocationPage::new(&image)?);
                        }
                        locations.as_mut().expect("installed location page").push(
                            &key,
                            &location,
                            &mut pending,
                            &mut check,
                        )?;
                    } else {
                        pending.insert(&serde_json::to_vec(&key)?, &location, &mut check)?;
                    }
                    check()
                },
            )?;
            if let Some(page) = &mut locations {
                page.flush(&mut pending, &mut check)?;
            }
            if let Some(group) = group {
                write_group(&mut pending, group, &mut check)?;
            }
            ensure!(
                summary.bytes == image.len(),
                "snapshot image length differs"
            );
            pending.flush(&mut check)?;
            drop(pending);
            check()?;
            Ok(Self {
                image,
                index,
                counts,
                spans,
                summary,
            })
        })
    }

    pub(crate) fn get(&self, kind: u8, primary: &str, secondary: &str) -> Result<Option<Record>> {
        get_record(
            &self.image,
            &self.index,
            &(kind, primary.to_owned(), secondary.to_owned()),
        )
    }

    /// Whether the canonical stream holds this key. The structural index was
    /// built from the same verified records, so no source record is reread.
    pub(crate) fn contains(&self, kind: u8, primary: &str, secondary: &str) -> Result<bool> {
        let key = (kind, primary.to_owned(), secondary.to_owned());
        Ok(if locations::packed(kind) {
            locations::get(&self.index, &key)?.is_some()
        } else {
            self.index.get(&serde_json::to_vec(&key)?)?.is_some()
        })
    }

    pub(crate) fn count(&self, kind: u8) -> Result<u64> {
        self.counts
            .get(usize::from(kind))
            .copied()
            .ok_or_else(|| anyhow::anyhow!("unsupported snapshot record kind"))
    }

    /// Exact payload and typed length-prefix bytes for one canonical record kind.
    pub(crate) fn framed_bytes(&self, kind: u8) -> Result<u64> {
        let span = self
            .spans
            .get(usize::from(kind))
            .ok_or_else(|| anyhow::anyhow!("unsupported snapshot record kind"))?;
        Ok(span.map_or(0, |(start, end)| end - start))
    }

    pub(crate) fn image(&self) -> &SnapshotImage {
        &self.image
    }

    pub(crate) fn summary(&self) -> StreamSummary {
        self.summary
    }

    /// Category ranges refer to the validated physical stream, not a potentially
    /// large in-memory key listing. A callback may perform bounded point reads.
    pub(crate) fn visit(
        &self,
        kind: u8,
        mut visitor: impl FnMut(Record) -> Result<()>,
    ) -> Result<()> {
        for record in self.cursor(kind, None)? {
            visitor(record?)?;
        }
        Ok(())
    }

    pub(crate) fn cursor(&self, kind: u8, primary: Option<&str>) -> Result<RecordCursor> {
        let span = self
            .spans
            .get(usize::from(kind))
            .ok_or_else(|| anyhow::anyhow!("unsupported snapshot record kind"))?;
        let (start, end, count) = if let Some(primary) = primary {
            match self
                .index
                .get(&serde_json::to_vec(&(255u8, kind, primary))?)?
            {
                Some(bytes) => serde_json::from_slice(&bytes)?,
                None => (0, 0, 0),
            }
        } else {
            span.map(|(start, end)| (start, end, self.count(kind).unwrap_or(0)))
                .unwrap_or((0, 0, 0))
        };
        Ok(RecordCursor {
            image: self.image.clone(),
            offset: start,
            end,
            count,
            kind,
            primary: primary.map(str::to_owned),
            failed: false,
        })
    }
}

pub(crate) struct RecordCursor {
    image: SnapshotImage,
    offset: u64,
    end: u64,
    count: u64,
    kind: u8,
    primary: Option<String>,
    failed: bool,
}
impl Iterator for RecordCursor {
    type Item = Result<Record>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || (self.offset == self.end && self.count == 0) {
            return None;
        }
        let result = (|| {
            ensure!(
                self.offset < self.end && self.count > 0,
                "snapshot indexed count differs"
            );
            let mut reader = self.image.reader();
            let offset = self.offset;
            reader.seek(SeekFrom::Start(offset))?;
            let mut length = [0; 8];
            reader.read_exact(&mut length)?;
            let position = RecordPosition {
                offset: offset
                    .checked_add(crate::snapshot_codec::FRAME_HEADER_BYTES as u64)
                    .ok_or_else(|| anyhow::anyhow!("snapshot index offset overflow"))?,
                bytes: u64::from_be_bytes(length),
            };
            self.offset = position
                .offset
                .checked_add(position.bytes)
                .filter(|offset| *offset <= self.end)
                .ok_or_else(|| anyhow::anyhow!("snapshot index span differs"))?;
            let record = read_record(&self.image, position)?;
            let key = record.order();
            ensure!(
                key.0 == self.kind && self.primary.as_ref().is_none_or(|p| p == &key.1),
                "snapshot indexed kind differs"
            );
            self.count -= 1;
            Ok(record)
        })();
        if result.is_err() {
            self.failed = true;
        }
        Some(result)
    }
}

/// At most one existing bounded native staging transaction is retained. Its
/// destructor aborts the pending rows on framing, reference or caller failure;
/// already committed batches are still confined to this unpublished index.
pub(crate) struct PendingIndex<'a> {
    index: &'a EncryptedTable,
    batch: Option<EncryptedTableBatch>,
    bytes: usize,
    entries: usize,
}
impl<'a> PendingIndex<'a> {
    pub(crate) fn new(index: &'a EncryptedTable) -> Self {
        Self {
            index,
            batch: None,
            bytes: 0,
            entries: 0,
        }
    }
    pub(crate) fn insert(
        &mut self,
        key: &[u8],
        value: &[u8],
        check: &mut impl FnMut() -> Result<()>,
    ) -> Result<()> {
        check()?;
        let bytes = key
            .len()
            .checked_add(value.len())
            .ok_or_else(|| anyhow::anyhow!("snapshot index entry byte overflow"))?;
        ensure!(
            bytes <= EncryptedTableBatch::MAX_BYTES,
            "snapshot index entry exceeds batch bound"
        );
        if self
            .batch
            .as_ref()
            .is_some_and(|batch| self.entries == batch.entry_limit())
            || self
                .bytes
                .checked_add(bytes)
                .is_none_or(|n| n > EncryptedTableBatch::MAX_BYTES)
        {
            self.flush(check)?;
        }
        if self.batch.is_none() {
            self.batch = Some(self.index.begin_index_batch()?);
        }
        self.batch
            .as_mut()
            .expect("pending index batch")
            .insert(key, value)?;
        self.entries += 1;
        self.bytes += bytes;
        Ok(())
    }
    pub(crate) fn flush(&mut self, check: &mut impl FnMut() -> Result<()>) -> Result<()> {
        if self.batch.is_some() {
            check()?;
            let phase =
                crate::backup_verify::VerificationPhase::start("snapshot.index_batch", None);
            tracing::debug!(
                target: "kasumi_engine::restore_phase",
                event = "snapshot_index_batch",
                entries = self.entries as u64,
                bytes = self.bytes as u64,
                "restore structural index batch"
            );
            self.batch.take().expect("pending index batch").commit()?;
            phase.complete();
            self.bytes = 0;
            self.entries = 0;
            check()?;
        }
        Ok(())
    }
}

fn write_group(
    pending: &mut PendingIndex<'_>,
    (kind, primary, start, end, count): (u8, String, u64, u64, u64),
    check: &mut impl FnMut() -> Result<()>,
) -> Result<()> {
    pending.insert(
        &serde_json::to_vec(&(255u8, kind, primary))?,
        &serde_json::to_vec(&(start, end, count))?,
        check,
    )
}

fn require(index: &EncryptedTable, key: &Key) -> Result<()> {
    ensure!(
        index.get(&serde_json::to_vec(key)?)?.is_some(),
        "snapshot structural parent missing"
    );
    Ok(())
}

fn get_record(image: &SnapshotImage, index: &EncryptedTable, key: &Key) -> Result<Option<Record>> {
    let location = if locations::packed(key.0) {
        locations::get(index, key)?
    } else {
        index
            .get(&serde_json::to_vec(key)?)?
            .map(|row| {
                <[u8; 16]>::try_from(row.as_bytes())
                    .map_err(|_| anyhow::anyhow!("snapshot index location differs"))
            })
            .transpose()?
    };
    let Some(bytes) = location else {
        return Ok(None);
    };
    let position = RecordPosition {
        offset: u64::from_be_bytes(bytes[..8].try_into()?),
        bytes: u64::from_be_bytes(bytes[8..].try_into()?),
    };
    let record = read_record(image, position)?;
    ensure!(&record.order() == key, "snapshot index identity differs");
    Ok(Some(record))
}

fn read_record(image: &SnapshotImage, position: RecordPosition) -> Result<Record> {
    ensure!(
        position.offset >= 8 + crate::snapshot_codec::FRAME_HEADER_BYTES as u64
            && position.bytes > 0
            && position.bytes <= 32 << 20
            && position
                .offset
                .checked_add(position.bytes)
                .is_some_and(|end| end <= image.len()),
        "snapshot index location outside image"
    );
    let mut reader = image.reader();
    reader.seek(SeekFrom::Start(position.offset - 1))?;
    let mut kind = [0];
    reader.read_exact(&mut kind)?;
    ensure!(
        position.bytes <= crate::snapshot_codec::record_limit(kind[0])?,
        "snapshot typed point record exceeds limit"
    );
    let mut bytes = vec![0u8; usize::try_from(position.bytes)?];
    reader.read_exact(&mut bytes)?;
    // The immutable image was canonically decoded and terminally verified before
    // this index was returned. Every point read still authenticates spool frames.
    let record: Record = serde_json::from_slice(&bytes)?;
    ensure!(
        record.order().0 == kind[0],
        "snapshot point kind differs from payload"
    );
    Ok(record)
}

#[cfg(test)]
#[path = "snapshot_index_tests.rs"]
mod tests;
