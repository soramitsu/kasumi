//! Copy every page on the paths of one run of row edits exactly once.
//!
//! A commit's rows are spread over many leaves that share their ancestors.
//! Editing one leaf after another copies the shared branches and the root for
//! each of them, and reads each copy back for the next. Here the first pass
//! reads the union of the paths and proves that every changed leaf keeps its
//! minimum and its size within a page, so that no separator, branch size or
//! height can change; the second replaces the leaves and then each ancestor
//! once, from the leaves up. One admitted page buffer per level suffices: a
//! branch stays in its buffer while its children are visited below it.
use super::*;

/// Page buffers an edit workspace holds at most. A taller tree, which needs
/// billions of rows, keeps the ordinary editor.
pub(super) const MAX_PATH_LEVELS: usize = 6;

/// Where the first pass found an edit's place in its leaf: the entry it
/// replaces or deletes, or the empty range it is inserted at.
#[derive(Clone, Copy, Default)]
struct Position {
    start: usize,
    end: usize,
}

/// `Bounds` for a page whose ancestors stay loaded: it borrows the separator
/// keys instead of copying them.
#[derive(Clone, Copy)]
struct Span<'p> {
    lower: Option<DirectoryKey<'p>>,
    upper: Option<DirectoryKey<'p>>,
    entries: u64,
    level: u8,
    generation: u64,
}

impl Span<'_> {
    fn check(&self, bytes: &[u8], info: PageInfo) -> Result<(), CoreError> {
        if info.level != self.level
            || info.entries != self.entries
            || info.generation > self.generation
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory child shape differs from parent",
            )));
        }
        if let Some(lower) = self.lower
            && nth_entry(bytes, info, 0)?.key != lower
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory child minimum differs from parent",
            )));
        }
        if let Some(upper) = self.upper
            && page_entry(bytes, usize::from(info.last), info.used)?.0.key >= upper
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory child exceeds parent range",
            )));
        }
        Ok(())
    }
}

/// One child of a loaded branch: where its entry ends, and the first edit
/// that belongs to a later child.
struct Route<'p> {
    reference: DirectoryPageRef,
    span: Span<'p>,
    next: usize,
    end: usize,
}

struct Paths<'a, 'e> {
    editor: &'a Editor<'a>,
    reader: DirectoryReader<'a>,
    root: DirectoryRoot,
    generation: u64,
    edits: &'a [DirectoryEdit<'e>],
    positions: [Position; MAX_DIRECTORY_BATCH_EDITS],
    allow_missed_deletes: bool,
    first_path: [Option<(DirectoryPageRef, PageInfo)>; MAX_PATH_LEVELS],
}

impl DirectoryMutator<'_> {
    /// Apply a whole ordered run of distinct row edits, writing the previous
<<<<<<< HEAD
    /// value of each into `previous`. On refusal, return the nonempty range
    /// routed to the first unsupported leaf, or the whole run if unsupported
    /// at the root. No page has been appended and `previous` is unspecified.
    /// Discard this attempt's observations before retrying a fitting prefix
    /// or using the ordinary editor.
=======
    /// value of each into `previous`. Decline runs that require a split or
    /// new minimum, or leave a visited leaf unchanged. On refusal no page
    /// has been appended, `previous` is unspecified and the mutator is reusable.
    /// The caller drops what its backend observed of that attempt before it
    /// uses the ordinary editor.
>>>>>>> origin/master
    pub(crate) fn try_set_paths(
        &mut self,
        root: DirectoryRoot,
        generation: u64,
        edits: &[DirectoryEdit<'_>],
        previous: &mut [Option<DirectoryValue>],
    ) -> Result<std::ops::ControlFlow<std::ops::Range<usize>, DirectoryRoot>, CoreError> {
        self.validate_edit_batch(root, generation, edits, 1)?;
        if previous.len() != edits.len() {
            return Err(CoreError::new(crate::CoreErrorCause::InvalidInput(
                "directory previous value count differs",
            )));
        }
        let Some(reference) = root.page else {
            return Ok(std::ops::ControlFlow::Break(0..edits.len()));
        };
        if usize::from(root.height) * DIRECTORY_PAGE_BYTES > self.buffers.len()
            || edits.iter().any(|edit| edit.key.row.is_none())
        {
            return Ok(std::ops::ControlFlow::Break(0..edits.len()));
        }
        let editor = Editor {
            backend: self.backend,
            admission: self.admission,
        };
        let mut paths = Paths {
            editor: &editor,
            reader: DirectoryReader::new(self.backend, self.admission.clone()),
            root,
            generation,
            edits,
            positions: [Position::default(); MAX_DIRECTORY_BATCH_EDITS],
            allow_missed_deletes: edits
                .iter()
                .filter(|edit| edit.value.is_some())
                .nth(1)
                .is_some(),
            first_path: [None; MAX_PATH_LEVELS],
        };
        let result = paths.apply(reference, self.buffers, previous);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}

impl Paths<'_, '_> {
    fn apply(
        &mut self,
        reference: DirectoryPageRef,
        buffers: &mut [u8],
        previous: &mut [Option<DirectoryValue>],
    ) -> Result<std::ops::ControlFlow<std::ops::Range<usize>, DirectoryRoot>, CoreError> {
        let span = Span {
            lower: None,
            upper: None,
            entries: self.root.entries,
            level: self.root.height - 1,
            generation: self.root.generation,
        };
        let run = 0..self.edits.len();
        // Every path is read and every leaf checked before the first append.
        // Besides making refusal effect-free, a recording backend then knows
        // exactly which pages this run supersedes.
        if let Some(refused) = self.plan(reference, span, run.clone(), buffers, previous)? {
            return Ok(std::ops::ControlFlow::Break(refused));
        }
        let (page, entries) = self.copy(reference, span, run, buffers)?;
        Ok(std::ops::ControlFlow::Continue(DirectoryRoot {
            generation: self.generation,
            page: Some(page),
            entries,
            ..self.root
        }))
    }

    fn load(
        &self,
        page: &mut [u8],
        reference: DirectoryPageRef,
        span: Span<'_>,
    ) -> Result<PageInfo, CoreError> {
        let lent = self.reader.lend(page, reference)?;
        let check = self.editor.backend.page_check();
        let info = validate_into(page, lent, self.root, reference, check)?;
        span.check(page, info)?;
        Ok(info)
    }

    /// The child whose entry starts at `at`, and which of the edits from
    /// `start` up to `end` it takes: the last child takes the rest.
    fn route<'p>(
        &self,
        page: &'p [u8],
        info: PageInfo,
        span: Span<'p>,
        at: usize,
        (start, end): (usize, usize),
    ) -> Result<Route<'p>, CoreError> {
        let (entry, next) = page_entry(page, at, info.used)?;
        let (upper, end) = if next < info.used {
            let upper = page_entry(page, next, info.used)?.0.key;
            let count = self.edits[start..end].partition_point(|edit| edit.key < upper);
            (Some(upper), start + count)
        } else {
            (span.upper, end)
        };
        Ok(Route {
            reference: DirectoryPageRef::decode(&entry.value[..PAGE_REF_BYTES])?,
            span: Span {
                lower: Some(entry.key),
                upper,
                entries: le_u64(&entry.value[PAGE_REF_BYTES..]),
                level: info.level - 1,
                generation: info.generation,
            },
            next,
            end,
        })
    }

    /// The first leaf run that cannot be edited in place, if any.
    fn plan(
        &mut self,
        reference: DirectoryPageRef,
        span: Span<'_>,
        run: std::ops::Range<usize>,
        buffers: &mut [u8],
        previous: &mut [Option<DirectoryValue>],
    ) -> Result<Option<std::ops::Range<usize>>, CoreError> {
        let (page, below) = buffers.split_at_mut(DIRECTORY_PAGE_BYTES);
        let info = self.load(page, reference, span)?;
        if run.start == 0 {
            self.first_path[usize::from(info.level)] = Some((reference, info));
        }
        if info.level == 0 {
            let fits = self.plan_leaf(page, info, run.clone(), previous)?;
            return Ok((!fits).then_some(run));
        }
        // Plan the first edit's path last so each buffer retains that
        // path's verified page. Copy can consume it in place in key order.
        let mut first = None;
        let mut start = run.start;
        let mut at = HEADER_BYTES;
        while start < run.end {
            let route = self.route(page, info, span, at, (start, run.end))?;
<<<<<<< HEAD
            if route.end != start
                && let Some(refused) = self.plan(
                    route.reference,
                    route.span,
                    start..route.end,
                    below,
                    previous,
                )?
            {
                return Ok(Some(refused));
=======
            let (end, next) = (route.end, route.next);
            if end != start {
                if start == 0 {
                    first = Some(route);
                } else if !self.plan(route.reference, route.span, start..end, below, previous)? {
                    return Ok(false);
                }
>>>>>>> origin/master
            }
            (start, at) = (end, next);
        }
        if let Some(route) = first {
            return self.plan(route.reference, route.span, 0..route.end, below, previous);
        }
        Ok(None)
    }

    fn plan_leaf(
        &mut self,
        page: &[u8],
        info: PageInfo,
        run: std::ops::Range<usize>,
        previous: &mut [Option<DirectoryValue>],
    ) -> Result<bool, CoreError> {
        let mut at = HEADER_BYTES;
        // Deletions of the same run do not count: while the second pass
        // applies it, the page never holds more than this.
        let mut most = info.used;
        let mut changed = false;
        for index in run {
            let edit = self.edits[index];
            let mut old = None;
            let mut end = at;
            while at < info.used {
                let (entry, next) = page_entry(page, at, info.used)?;
                if entry.key >= edit.key {
                    end = at;
                    if entry.key == edit.key {
                        old = Some(DirectoryValue::decode(
                            entry.key,
                            entry.value,
                            info.generation,
                        )?);
                        end = next;
                    }
                    break;
                }
                at = next;
                end = next;
            }
            // Multiple puts can share this path even when interleaved
            // with authenticated delete misses. A miss has no bytes to edit.
            if old.is_none() && edit.value.is_none() && self.allow_missed_deletes {
                previous[index] = None;
                continue;
            }
            // The first entry names this leaf in its parent: it may take a new
            // value, but neither leave nor lose its place.
            if old == edit.value || (at == HEADER_BYTES && old.is_some() != edit.value.is_some()) {
                return Ok(false);
            }
            if old.is_none() {
                most += edit.key.encoded_len() + LEAF_VALUE_BYTES;
                if most > DIRECTORY_PAGE_BYTES {
                    return Ok(false);
                }
            }
            self.positions[index] = Position { start: at, end };
            previous[index] = old;
            changed = true;
        }
        // The recording backend treats every visited page as superseded.
        // Never accept a leaf that contains only delete misses.
        Ok(changed)
    }

    /// Append the replacement of `reference` after those of its changed
    /// children, returning it with its entry count.
    fn copy(
        &self,
        reference: DirectoryPageRef,
        span: Span<'_>,
        run: std::ops::Range<usize>,
        buffers: &mut [u8],
    ) -> Result<(DirectoryPageRef, u64), CoreError> {
        let (page, below) = buffers.split_at_mut(DIRECTORY_PAGE_BYTES);
        let mut info = match self.first_path[usize::from(span.level)] {
            Some((old, info)) if run.start == 0 && reference == old => info,
            _ => self.load(page, reference, span)?,
        };
        if info.level == 0 {
            self.edit_leaf(page, &mut info, run);
        } else {
            let mut start = run.start;
            let mut at = HEADER_BYTES;
            while start < run.end {
                let route = self.route(page, info, span, at, (start, run.end))?;
                let (next, end) = (route.next, route.end);
                if end != start {
                    let old = route.span.entries;
                    let (child, entries) =
                        self.copy(route.reference, route.span, start..end, below)?;
                    let value = &mut page[next - BRANCH_VALUE_BYTES..next];
                    child.encode(&mut value[..PAGE_REF_BYTES]);
                    value[PAGE_REF_BYTES..].copy_from_slice(&entries.to_le_bytes());
                    info.entries =
                        (info.entries - old)
                            .checked_add(entries)
                            .ok_or(CoreError::new(crate::CoreErrorCause::InvalidInput(
                                "directory entry count overflow",
                            )))?;
                }
                (start, at) = (end, next);
            }
        }
        page[36..44].copy_from_slice(&self.generation.to_le_bytes());
        page[46..48].copy_from_slice(&(info.count as u16).to_le_bytes());
        page[48..52].copy_from_slice(&(info.used as u32).to_le_bytes());
        page[52..60].copy_from_slice(&info.entries.to_le_bytes());
        Ok((self.editor.append_rewritten_page(page)?, info.entries))
    }

    /// Apply the planned edits to the leaf in place. From the last to the
    /// first, every earlier position keeps its offset, and insertions at the
    /// same place end up in order.
    fn edit_leaf(&self, page: &mut [u8], info: &mut PageInfo, run: std::ops::Range<usize>) {
        for index in run.rev() {
            let edit = self.edits[index];
            let Position { start, end } = self.positions[index];
            let value_at = start + edit.key.encoded_len();
            if let Some(value) = edit.value {
                if start == end {
                    let bytes = edit.key.encoded_len() + LEAF_VALUE_BYTES;
                    page.copy_within(start..info.used, start + bytes);
                    edit.key.encode(&mut page[start..value_at]);
                    info.used += bytes;
                    info.count += 1;
                }
                value.encode(&mut page[value_at..value_at + LEAF_VALUE_BYTES]);
            } else if start != end {
                page.copy_within(end..info.used, start);
                let used = info.used - (end - start);
                page[used..info.used].fill(0);
                info.used = used;
                info.count -= 1;
            }
        }
        info.entries = info.count as u64;
    }
}

/// The fixed state of both passes, besides the page buffers.
pub(super) fn scratch_bytes(levels: usize) -> usize {
    std::mem::size_of::<Paths<'_, '_>>()
        + std::mem::size_of::<Editor<'_>>()
        + MAX_DIRECTORY_BATCH_EDITS * std::mem::size_of::<Option<DirectoryValue>>()
        + levels
            * (std::mem::size_of::<Route<'_>>()
                + std::mem::size_of::<Option<Route<'_>>>()
                + 2 * std::mem::size_of::<Span<'_>>()
                + 2 * std::mem::size_of::<PageInfo>()
                + 2 * std::mem::size_of::<Entry<'_>>())
}
