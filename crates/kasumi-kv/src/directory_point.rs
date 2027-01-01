//! Operation-owned point traversal over one admitted directory page.
//!
//! A sequence of size probes and value loans often touches the same encrypted
//! records table and leaf. Only scratch already owned by this operation can
//! serve another lookup. A lent cache page is never pinned by the cursor.
use super::*;

/// A witness over the caller's exclusive page buffer. Rebinding the workspace
/// to another snapshot invalidates both the marker and the leaf. The exact root
/// binds every page reference, parent range and generation on the validated path.
#[derive(Default)]
struct PointCursor {
    root: Option<DirectoryRoot>,
    leaf: Option<PageInfo>,
    table: [u8; 32],
    table_len: usize,
    birth_seq: u64,
}

/// Keep the cursor's page inaccessible to other workspace users. Its inline
/// fields are covered by PreparedPointRead's shell admission. The single page
/// retains its existing independent lease.
pub(crate) struct PreparedDirectory {
    cursor: PointCursor,
    scratch: DirectoryReadWorkspace,
}

impl PreparedDirectory {
    pub(crate) fn new(admission: &Arc<dyn StorageAdmission>) -> Result<Self, CoreError> {
        Ok(Self {
            cursor: PointCursor::default(),
            scratch: DirectoryReadWorkspace::new(admission)?,
        })
    }

    pub(crate) fn get(
        &mut self,
        reader: &DirectoryReader<'_>,
        root: DirectoryRoot,
        key: DirectoryKey<'_>,
    ) -> Result<Option<DirectoryValue>, CoreError> {
        self.scratch.check(&reader.admission)?;
        let buffer = &mut self.scratch.buffer;
        let cursor = &mut self.cursor;
        root.validate()?;
        key.validate()?;
        if cursor.root != Some(root) {
            cursor.root = Some(root);
            cursor.leaf = None;
            cursor.table_len = 0;
        }
        if key.row.is_none() && key.table.as_bytes() == &cursor.table[..cursor.table_len] {
            return Ok(Some(DirectoryValue::Table {
                birth_seq: cursor.birth_seq,
            }));
        }
        let Some(reference) = root.page else {
            return Ok(None);
        };
        // A whole-tree leaf also proves absence outside its stored range. For
        // deeper trees, keys outside the validated minimum..maximum may route
        // elsewhere, even when the last lookup proved their neighbor absent.
        let result = if let Some(info) = cursor.leaf
            && (root.height == 1
                || (page_entry(buffer, HEADER_BYTES, info.used)?.0.key <= key
                    && key <= page_entry(buffer, usize::from(info.last), info.used)?.0.key))
        {
            lookup_leaf(buffer, info, key)?
        } else {
            // A failed load or a lent page can leave arbitrary data in scratch.
            // Invalidate before any read, including before an unwinding loader.
            cursor.leaf = None;
            reader.with_floor_leaf(root, key, false, reference, buffer, |page, info| {
                if matches!(page, PageBytes::Buffer(_)) {
                    cursor.leaf = Some(info);
                }
                lookup_leaf(&page, info, key)
            })?
        };
        if let Some(DirectoryValue::Table { birth_seq }) = result
            && key.table.len() <= cursor.table.len()
        {
            cursor.table_len = key.table.len();
            cursor.table[..cursor.table_len].copy_from_slice(key.table.as_bytes());
            cursor.birth_seq = birth_seq;
        }
        Ok(result)
    }
}

// Fit both routes under the ordinary point traversal's single bounds grant.
// Separators longer than this use the full-size traversal below.
const PAIR_KEY_BYTES: usize = 1024;
type PairBounds = BoundsStorage<PAIR_KEY_BYTES>;
const _: () = assert!(
    2 * std::mem::size_of::<(PairBounds, DirectoryPageRef)>() <= std::mem::size_of::<Bounds>()
);

impl DirectoryReader<'_> {
    /// A non-prepared lookup with no retained table proof can usually answer
    /// both questions from the same leaf. Reuse one page even on a split.
    pub(crate) fn get_row(
        &self,
        root: DirectoryRoot,
        table: &str,
        key: &[u8],
    ) -> Result<Option<DirectoryValue>, CoreError> {
        self.admission
            .check_owner_live()
            .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?;
        root.validate()?;
        let marker = DirectoryKey::table(table);
        marker.validate()?;
        let Some(reference) = root.page else {
            return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
        };
        let _workspace = reserve(&self.admission, std::mem::size_of::<Bounds>())?;
        let mut buffer = PageBuffer::new(&self.admission)?;
        let row = DirectoryKey::row(table, key);
        if root.height == 2
            && row.encoded_len() <= PAIR_KEY_BYTES
            && let Some(value) = self.try_get_row_pair(root, reference, marker, row, &mut buffer)?
        {
            return Ok(value);
        }
        let mut marker_found = false;
        let value =
            self.with_floor_leaf(root, marker, false, reference, &mut buffer, |page, info| {
                marker_found = lookup_leaf(&page, info, marker)?.is_some();
                if !marker_found {
                    return Ok(None);
                }
                row.validate()?;
                // The marker sorts before every row. A row past the leaf's last
                // key may lie on another path, unless this is the entire tree.
                if root.height == 1
                    || row <= page_entry(&page, usize::from(info.last), info.used)?.0.key
                {
                    lookup_leaf(&page, info, row).map(Some)
                } else {
                    Ok(None)
                }
            })?;
        if !marker_found {
            return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
        }
        match value {
            Some(value) => Ok(value),
            None => self.get_in(root, row, reference, &mut buffer),
        }
    }

    /// Resolve both leaves from one validated branch. The outer None
    /// declines the shortcut before any leaf read. The marker's exclusive
    /// upper bound also covers the gap after its last stored key.
    fn try_get_row_pair(
        &self,
        root: DirectoryRoot,
        reference: DirectoryPageRef,
        marker: DirectoryKey<'_>,
        row: DirectoryKey<'_>,
        buffer: &mut [u8],
    ) -> Result<Option<Option<DirectoryValue>>, CoreError> {
        let mut marker_bounds = PairBounds::root(root);
        let mut row_bounds = PairBounds::root(root);
        let (branch, info) = self.view(buffer, root, reference, &marker_bounds)?;
        let Some((index, at)) = info.floor_child(&branch, marker, false)? else {
            return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
        };
        let Some(marker_ref) = marker_bounds.try_child_at(&branch, info, index, at)? else {
            return Ok(None);
        };
        let row_ref = if marker_bounds.upper_len == 0
            || row < decode_key(&marker_bounds.upper[..marker_bounds.upper_len])?.0
        {
            None
        } else {
            let Some((index, at)) = info.floor_child(&branch, row, false)? else {
                return Ok(None);
            };
            let Some(reference) = row_bounds.try_child_at(&branch, info, index, at)? else {
                return Ok(None);
            };
            Some(reference)
        };
        drop(branch);
        // Never load another leaf on behalf of a missing table.
        let (leaf, info) = self.view(buffer, root, marker_ref, &marker_bounds)?;
        if lookup_leaf(&leaf, info, marker)?.is_none() {
            return Err(CoreError::new(crate::CoreErrorCause::MissingTable));
        }
        row.validate()?;
        let Some(reference) = row_ref else {
            return lookup_leaf(&leaf, info, row).map(Some);
        };
        drop(leaf);
        let (leaf, info) = self.view(buffer, root, reference, &row_bounds)?;
        lookup_leaf(&leaf, info, row).map(Some)
    }
}

pub(super) fn lookup_leaf(
    page: &[u8],
    info: PageInfo,
    key: DirectoryKey<'_>,
) -> Result<Option<DirectoryValue>, CoreError> {
    #[cfg(feature = "makoto-directory")]
    if let Some(floor) = makoto::floor(page, &info, key, false) {
        let Some(found) = floor.filter(|found| found.equal) else {
            return Ok(None);
        };
        // The entry has this key, so its value follows it.
        let value = &page[found.at + key.encoded_len()..][..LEAF_VALUE_BYTES];
        return DirectoryValue::decode(key, value, info.generation).map(Some);
    }
    let (indices, mut at) = info.floor_window(page, key, false)?;
    for _ in indices {
        let (entry, end) = page_entry(page, at, info.used)?;
        match entry.key.cmp(&key) {
            Ordering::Greater => break,
            Ordering::Equal => {
                return DirectoryValue::decode(entry.key, entry.value, info.generation).map(Some);
            }
            Ordering::Less => at = end,
        }
    }
    Ok(None)
}
