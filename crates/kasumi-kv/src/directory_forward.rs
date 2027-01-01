//! Stream one validated leaf at a time under the enclosing snapshot's pin.
use super::*;

pub(crate) struct ForwardLeafCursor {
    // One fallibly allocated slot keeps the leaf state out of other ranges.
    // The backing retires before its grant, including on a pressure fallback.
    leaf: Vec<ForwardLeaf>,
    _lease: NativeResidentLease,
}

struct ForwardLeaf {
    buffer: PageBuffer,
    resident: Option<CachedBytes>,
    info: Option<PageInfo>,
    at: usize,
    successor: Option<DirectoryCursor>,
}

impl ForwardLeafCursor {
    pub(crate) fn new(admission: &Arc<dyn StorageAdmission>) -> Result<Self, CoreError> {
        let lease = reserve(
            admission,
            std::mem::size_of::<Self>()
                + std::mem::size_of::<ForwardLeaf>()
                + ALLOCATION_ALLOWANCE
                + std::mem::size_of::<Bounds>(),
        )?;
        let mut leaf = Vec::new();
        if leaf.try_reserve_exact(1).is_err() || leaf.capacity() != 1 {
            return Err(CoreError::new(crate::CoreErrorCause::CapacityDenied));
        }
        leaf.push(ForwardLeaf {
            buffer: PageBuffer::new(admission)?,
            resident: None,
            info: None,
            at: HEADER_BYTES,
            successor: None,
        });
        Ok(Self {
            leaf,
            _lease: lease,
        })
    }

    pub(crate) fn next<'c>(
        &'c mut self,
        reader: &DirectoryReader<'_>,
        root: DirectoryRoot,
        lower: DirectoryKey<'_>,
        exclusive: bool,
    ) -> Result<Option<(DirectoryKey<'c>, DirectoryValue)>, CoreError> {
        let leaf = &mut self.leaf[0];
        if leaf.info.is_none() {
            leaf.load(reader, root, lower, exclusive)?;
        }
        let Some(mut info) = leaf.info else {
            return Ok(None);
        };
        if leaf.at == info.used {
            // Also covers an initial seek in a gap or excluding a leaf's
            // final key. Re-descend so all ancestor bounds are checked.
            let Some(successor) = leaf.successor.take() else {
                return Ok(None);
            };
            leaf.load(reader, root, successor.key(), false)?;
            info = leaf.info.expect("nonempty root");
        }
        let page = leaf
            .resident
            .as_ref()
            .map_or(&*leaf.buffer, CachedBytes::as_bytes);
        let (entry, end) = page_entry(page, leaf.at, info.used)?;
        leaf.at = end;
        let value = DirectoryValue::decode(entry.key, entry.value, info.generation)?;
        Ok(Some((entry.key, value)))
    }
}

impl ForwardLeaf {
    fn load(
        &mut self,
        reader: &DirectoryReader<'_>,
        root: DirectoryRoot,
        lower: DirectoryKey<'_>,
        exclusive: bool,
    ) -> Result<(), CoreError> {
        root.validate()?;
        lower.validate()?;
        let Some(mut reference) = root.page else {
            return Ok(());
        };
        self.resident = None;
        let mut bounds = Bounds::root(root);
        loop {
            let (page, info) = reader.view(&mut self.buffer, root, reference, &bounds)?;
            if info.level != 0 {
                let (index, at) = floor_child(&page, info, lower)?;
                reference = bounds.child_at(&page, info, index, at)?;
                continue;
            }
            // The inherited upper bound is the exact minimum of the next
            // subtree, even when we took the last child of several branches.
            if bounds.upper_len != 0 {
                self.successor = Some(DirectoryCursor::new(
                    &bounds.upper[..bounds.upper_len],
                    &reader.admission,
                )?);
            }
            self.at =
                leaf_successor(&page, info, lower, exclusive)?.map_or(info.used, |(at, _)| at);
            self.info = Some(info);
            if let PageBytes::Lent(bytes) = page {
                self.resident = Some(bytes);
            }
            return Ok(());
        }
    }
}
