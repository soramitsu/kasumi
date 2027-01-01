//! Admitted public outputs and directory-only decisions for the Core facade.
use super::*;
use crate::core::{AdmittedValue, CommittedPosition, ScanDirection, ScanLeaf};
use crate::directory::{ForwardLeafCursor, ReverseLeafCursor};
use std::ops::{Bound, RangeBounds};

fn check_scan_bounds(lower: Bound<&[u8]>, upper: Bound<&[u8]>) -> Result<(), CoreError> {
    for bound in [lower, upper] {
        if matches!(bound, Bound::Included(key) | Bound::Excluded(key) if key.len() > crate::MAX_KEY_BYTES)
        {
            return Err(CoreError::new(crate::CoreErrorCause::InvalidInput(
                "range key exceeds storage limit",
            )));
        }
    }
    Ok(())
}

fn scan_lower(lower: Bound<&[u8]>) -> (&[u8], bool) {
    match lower {
        Bound::Included(key) => (key, false),
        Bound::Excluded(key) => (key, true),
        Bound::Unbounded => (&[], false),
    }
}

fn scan_upper(upper: Bound<&[u8]>) -> (&[u8], bool) {
    match upper {
        Bound::Included(key) => (key, false),
        Bound::Excluded(key) => (key, true),
        // The largest possible stored key belongs to an unbounded interval.
        Bound::Unbounded => (&[0xff; crate::MAX_KEY_BYTES], false),
    }
}

/// One inline successful table-marker proof per owner. Long table names use
/// the ordinary lookup. The fixed shell is funded with the enclosing DiskState.
pub(super) struct RecentTable {
    enabled: bool,
    root: Option<DirectoryRoot>,
    name: [u8; 64],
    len: usize,
}

impl RecentTable {
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            root: None,
            name: [0; 64],
            len: 0,
        }
    }
}

impl DiskState {
    pub(crate) fn generation(&self) -> Result<u64, CoreError> {
        self.owner.check()?;
        Ok(self.selected.generation)
    }

    pub(crate) fn committed_position(&self) -> Result<Option<CommittedPosition>, CoreError> {
        self.owner.check()?;
        Ok(self
            .owner
            .lock()?
            .directory()
            .map(|commit| CommittedPosition {
                segment_id: commit.start.position.segment_id,
                offset: commit.start.position.offset,
            }))
    }

    fn point_row(
        &mut self,
        root: DirectoryRoot,
        table: &str,
        key: &[u8],
    ) -> Result<Option<DirectoryValue>, CoreError> {
        if !self.recent_table.enabled {
            return DirectoryReader::new(&self.pages, self.owner.admission.clone())
                .get_row(root, table, key);
        }
        if !self.table_at(root, table, None)? {
            return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
        }
        DirectoryReader::new(&self.pages, self.owner.admission.clone())
            .get(root, DirectoryKey::row(table, key))
    }

    pub(crate) fn get_admitted(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        key: &[u8],
        max_value_bytes: usize,
    ) -> Result<Option<AdmittedValue>, CoreError> {
        self.get_in_table(pin, table, key, max_value_bytes, false)
    }

    pub(crate) fn get_in_table(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        key: &[u8],
        max_value_bytes: usize,
        table_verified: bool,
    ) -> Result<Option<AdmittedValue>, CoreError> {
        self.run(|state| {
            let root = state.check_snapshot(pin)?;
<<<<<<< HEAD
            if !table_verified && !state.table_at(root, table, None)? {
                return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
            }
            let reader = DirectoryReader::new(&state.pages, state.owner.admission.clone());
            match reader.get(root, DirectoryKey::row(table, key))? {
=======
            match state.point_row(root, table, key)? {
>>>>>>> origin/master
                None => Ok(None),
                Some(DirectoryValue::Row { value, .. }) => state
                    .value_admitted(value, table, key, max_value_bytes)
                    .map(Some),
                Some(DirectoryValue::Table { .. }) => Err(CoreError::new(
                    crate::CoreErrorCause::Corrupt("row lookup returned a table"),
                )),
            }
        })
    }

    /// The caller has validated the snapshot pin. A successful marker lookup is
    /// a proof about this exact immutable root, even if its page is later evicted.
    pub(super) fn table_at(
        &mut self,
        root: DirectoryRoot,
        table: &str,
        workspace: Option<&mut crate::directory::PreparedDirectory>,
    ) -> Result<bool, CoreError> {
        let proof = &mut self.recent_table;
        if proof.root == Some(root) && table.as_bytes() == &proof.name[..proof.len] {
            return Ok(true);
        }
        let reader = DirectoryReader::new(&self.pages, self.owner.admission.clone());
        let marker = DirectoryKey::table(table);
        let exists = match workspace {
            Some(ws) => ws.get(&reader, root, marker)?,
            None => reader.get(root, marker)?,
        }
        .is_some();
        if exists && proof.enabled && table.len() <= proof.name.len() {
            proof.root = Some(root);
            proof.len = table.len();
            proof.name[..table.len()].copy_from_slice(table.as_bytes());
        }
        Ok(exists)
    }

    /// Reads and size preflight share the pinned root's table proof.
    fn point_location_prepared(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        key: &[u8],
        workspace: &mut crate::core::PreparedPointRead,
    ) -> Result<Option<ValueLocation>, CoreError> {
        let root = self.check_snapshot(pin)?;
        if !self.table_at(root, table, Some(&mut workspace.directory))? {
            return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
        }
        let reader = DirectoryReader::new(&self.pages, self.owner.admission.clone());
        match workspace
            .directory
            .get(&reader, root, DirectoryKey::row(table, key))?
        {
            None => Ok(None),
            Some(DirectoryValue::Row { value, .. }) => Ok(Some(value)),
            Some(DirectoryValue::Table { .. }) => Err(CoreError::new(
                crate::CoreErrorCause::Corrupt("row lookup returned a table"),
            )),
        }
    }

    pub(crate) fn point_length_prepared(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        key: &[u8],
        workspace: &mut crate::core::PreparedPointRead,
    ) -> Result<Option<usize>, CoreError> {
        self.run(|state| {
            state
                .point_location_prepared(pin, table, key, workspace)
                .map(|value| value.map(|value| value.len as usize))
        })
    }

    pub(crate) fn get_prepared(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        key: &[u8],
        max_value_bytes: usize,
        workspace: &mut crate::core::PreparedPointRead,
    ) -> Result<Option<usize>, CoreError> {
        self.run(|state| {
            let Some(value) = state.point_location_prepared(pin, table, key, workspace)? else {
                return Ok(None);
            };
            let length = value.len as usize;
            if length > max_value_bytes || length > workspace.output.bytes.len() {
                return Err(CoreError::new(crate::CoreErrorCause::InvalidInput(
                    "value exceeds the caller's read bound",
                )));
            }
            state.value_into(value, table, key, &mut workspace.output.bytes[..length])?;
            Ok(Some(length))
        })
    }

    pub(crate) fn key_exists(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        key: &[u8],
    ) -> Result<bool, CoreError> {
        self.run(|state| {
            let root = state.check_snapshot(pin)?;
            match state.point_row(root, table, key)? {
                None => Ok(false),
                Some(DirectoryValue::Row { .. }) => Ok(true),
                Some(DirectoryValue::Table { .. }) => Err(CoreError::new(
                    crate::CoreErrorCause::Corrupt("row lookup returned a table"),
                )),
            }
        })
    }

    // Called inside run, which checks the owner before and after the read.
    fn bounded_record(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        direction: ScanDirection,
    ) -> Result<Option<DirectoryRecord>, CoreError> {
        check_scan_bounds(lower, upper)?;
        let root = self.check_snapshot(pin)?;
        if !self.table_at(root, table, None)? {
            return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
        }
        let reader = DirectoryReader::new(&self.pages, self.owner.admission.clone());
        let record = match direction {
            ScanDirection::Ascending => {
                let (key, exclusive) = scan_lower(lower);
                reader.next(root, DirectoryKey::row(table, key), exclusive)?
            }
            ScanDirection::Descending => {
                let (key, exclusive) = scan_upper(upper);
                reader.previous(root, DirectoryKey::row(table, key), exclusive)?
            }
        };
        Ok(record.filter(|record| {
            let key = record.key();
            key.table == table && key.row.is_some_and(|row| (lower, upper).contains(row))
        }))
    }

    pub(crate) fn open_descending(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
    ) -> Result<ReverseLeafCursor, CoreError> {
        self.run(|state| {
            check_scan_bounds(lower, upper)?;
            let root = state.check_snapshot(pin)?;
            if !state.table_at(root, table, None)? {
                return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
            }
            ReverseLeafCursor::new(&state.owner.admission)
        })
    }

    pub(crate) fn next_in_leaf(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        max_value_bytes: usize,
        leaf: ScanLeaf<'_>,
    ) -> Result<Option<(AdmittedValue, AdmittedValue)>, CoreError> {
        self.run(|state| {
            let root = state.check_snapshot(pin)?;
            let next = match leaf {
                ScanLeaf::Ascending(slot) => {
                    // Ascending ranges open lazily. The validated marker is
                    // good for the lifetime of this exact pinned root.
                    let leaf = match slot {
                        Some(leaf) => leaf,
                        None => {
                            check_scan_bounds(lower, upper)?;
                            if !state.table_at(root, table, None)? {
                                return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
                            }
                            slot.insert(ForwardLeafCursor::new(&state.owner.admission)?)
                        }
                    };
                    let reader = DirectoryReader::new(&state.pages, state.owner.admission.clone());
                    let (start, exclusive) = scan_lower(lower);
                    leaf.next(&reader, root, DirectoryKey::row(table, start), exclusive)?
                }
                ScanLeaf::Descending(leaf) => {
                    let reader = DirectoryReader::new(&state.pages, state.owner.admission.clone());
                    let (start, exclusive) = scan_upper(upper);
                    leaf.next(&reader, root, DirectoryKey::row(table, start), exclusive)?
                }
            };
            let Some((key, value)) = next else {
                return Ok(None);
            };
            let Some(row) = key
                .row
                .filter(|row| key.table == table && (lower, upper).contains(row))
            else {
                return Ok(None);
            };
            let DirectoryValue::Row { value, .. } = value else {
                return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                    "row seek returned a table",
                )));
            };
            let key = AdmittedValue::copy(&state.owner.admission, row)?;
            let value = state.value_admitted(value, table, row, max_value_bytes)?;
            Ok(Some((key, value)))
        })
    }

    pub(crate) fn seek_key_admitted(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        direction: ScanDirection,
    ) -> Result<Option<AdmittedValue>, CoreError> {
        self.run(|state| {
            let Some(record) = state.bounded_record(pin, table, lower, upper, direction)? else {
                return Ok(None);
            };
            let key = record.key().row.expect("bounded record is a row");
            AdmittedValue::copy(&state.owner.admission, key).map(Some)
        })
    }

    pub(crate) fn seek_admitted(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        direction: ScanDirection,
        max_value_bytes: usize,
    ) -> Result<Option<(AdmittedValue, AdmittedValue)>, CoreError> {
        self.run(|state| {
            let Some(record) = state.bounded_record(pin, table, lower, upper, direction)? else {
                return Ok(None);
            };
            state.admit_record(record, table, max_value_bytes).map(Some)
        })
    }

    pub(crate) fn next_admitted(
        &mut self,
        pin: &SnapshotPin,
        table: &str,
        prefix: &[u8],
        after: Option<&[u8]>,
        max_value_bytes: usize,
    ) -> Result<Option<(AdmittedValue, AdmittedValue)>, CoreError> {
        self.run(|state| {
            let Some(record) = state.next_record(pin, table, prefix, after)? else {
                return Ok(None);
            };
            state.admit_record(record, table, max_value_bytes).map(Some)
        })
    }

    fn admit_record(
        &self,
        record: DirectoryRecord,
        table: &str,
        max_value_bytes: usize,
    ) -> Result<(AdmittedValue, AdmittedValue), CoreError> {
        let (Some(key), DirectoryValue::Row { value, .. }) = (record.key().row, record.value)
        else {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "row seek returned a table",
            )));
        };
        let output_key = AdmittedValue::copy(&self.owner.admission, key)?;
        let output_value = self.value_admitted(value, table, key, max_value_bytes)?;
        Ok((output_key, output_value))
    }

    // Called only inside `run`, which verifies the owner around the whole read.
    fn value_admitted(
        &self,
        value: ValueLocation,
        table: &str,
        key: &[u8],
        max_value_bytes: usize,
    ) -> Result<AdmittedValue, CoreError> {
        self.owner.check_live()?;
        value.validate()?;
        if value.len as usize > max_value_bytes {
            return Err(CoreError::new(crate::CoreErrorCause::InvalidInput(
                "value exceeds the caller's read bound",
            )));
        }
        // Reserve the required output first. Optional caching cannot turn a
        // readable value into an allocation failure by consuming its headroom.
        let mut output = AdmittedValue::allocate(&self.owner.admission, value.len as usize)?;
        self.value_into(value, table, key, &mut output.bytes)?;
        Ok(output)
    }

    // Shared authenticated/cached physical read for owned outputs and prepared
    // loans. Optional retention retains its normal-demand full-fit policy.
    // Called only inside `run`, like `value_admitted`. A cold value is read
    // through the segment's own verified descriptor and checked by CRC.
    fn value_into(
        &self,
        value: ValueLocation,
        table: &str,
        key: &[u8],
        output: &mut [u8],
    ) -> Result<(), CoreError> {
        self.owner.check_live()?;
        value.validate()?;
        if output.len() != value.len as usize {
            return Err(CoreError::new(crate::CoreErrorCause::InvalidInput(
                "value output length differs",
            )));
        }
        let identity = NativeIdentity::value(self.owner.group_id, value, table, key)?;
        let cached = self
            .cache
            .lock()
            .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?
            .load_or_read_into(identity, output, |out| {
                self.owner.check_live()?;
                self.owner
                    .backend
                    .read(GroupFile::segment(value.segment_id), value.offset, out)?;
                self.owner.check_live()?;
                if crc32c(out) != value.crc {
                    return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                        "value checksum differs",
                    )));
                }
                Ok(())
            })
            .map_err(|error| match error {
                CacheLoadError::Admission(error) => error.into(),
                CacheLoadError::Load(error) => error,
            })?;
        self.owner.check_live()?;
        if let Some(cached) = cached {
            if cached.as_bytes().len() != value.len as usize
                || crc32c(cached.as_bytes()) != value.crc
            {
                return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                    "cached value identity differs",
                )));
            }
            output.copy_from_slice(cached.as_bytes());
        }
        self.owner.check_live()?;
        Ok(())
    }
}
