//! Snapshot cursor ownership after the first page has been served.
use super::*;
use crate::application_records::PrimaryPoint;
use crate::application_sources::{SelectedApplication, SnapshotBoundary};
use crate::document_store::{GenerationDocuments, SharedRead};
use kasumi_query::RecordKind;
use std::cmp::Ordering as Cmp;
use std::collections::BinaryHeap;
use std::time::Instant;

pub(super) enum CursorDocuments {
    Generation(Arc<crate::Generation>),
    Disk(Box<DiskCursor>),
}

pub(super) struct DiskCursor {
    selection: SelectedApplication,
    boundary: SnapshotBoundary<String>,
    collection: String,
    pub(super) resolver: Arc<dyn GenerationDocuments>,
}

fn unavailable() -> Error {
    Error::new(
        ErrorCode::Unavailable,
        "selected archived content requires bounded hydration",
    )
}

/// The heap yields the smallest remaining ID. Only references move, so the
/// pinned rows stay in result order and no ID needs a second copy.
struct ById<'a>(&'a mut PinnedRow);

impl PartialEq for ById<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.id() == other.0.id()
    }
}
impl Eq for ById<'_> {}
impl Ord for ById<'_> {
    fn cmp(&self, other: &Self) -> Cmp {
        other.0.id().cmp(self.0.id())
    }
}
impl PartialOrd for ById<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Cmp> {
        Some(self.cmp(other))
    }
}

impl DiskCursor {
    fn with_headers(
        &self,
        reads: &DocumentReads,
        visit: impl FnOnce(&kasumi_store::ordered_pages::TreeReader<'_>) -> Result<()>,
    ) -> Result<()> {
        self.selection
            .with_primary_boundary(
                reads.shared().map(SharedRead::selected),
                &self.boundary,
                |tree, memory, _| {
                    let _workspace =
                        crate::document_restore::ReadAdmissionFailure::reserve(memory, 2048)?;
                    Ok(visit(tree))
                },
            )
            .map_err(document_load_error)?
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::Corruption,
                    "cursor lost its verified primary directory",
                )
            })?
    }

    fn live_version(
        &self,
        tree: &kasumi_store::ordered_pages::TreeReader<'_>,
        id: &str,
    ) -> Result<u64> {
        match crate::application_records::primary_header(
            tree,
            &self.collection,
            id,
            self.boundary.revision,
        )
        .map_err(document_load_error)?
        {
            Some((version, RecordKind::Live)) => Ok(version),
            _ => Err(unavailable()),
        }
    }

    /// A sorted full snapshot omits only the rows already served. Merge the
    /// remaining IDs with primary headers, allowing those gaps anywhere.
    pub(super) fn fill_versions<W: kasumi_query::QueryWorkspace>(
        &self,
        rows: &mut [PinnedRow],
        page_size: usize,
        reads: &DocumentReads,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> Result<()> {
        let check = || {
            cancellation.check()?;
            reads.check_deadline()
        };
        check()?;
        // Admit the required tree reader before requesting optional scratch.
        self.with_headers(reads, |tree| {
            memory.scope(|memory| -> Result<_> {
                let bytes = kasumi_query::vec_bytes::<ById<'_>>(rows.len())?;
                if let Err(error) = memory.reserve(bytes) {
                    if error.code != ErrorCode::ResourceExhausted {
                        return Err(error);
                    }
                    for row in rows {
                        check()?;
                        row.version = self.live_version(tree, row.id())?;
                    }
                    return Ok(((), 0));
                }
                let mut pending = BinaryHeap::with_capacity(rows.len());
                for row in rows {
                    check()?;
                    pending.push(ById(row));
                }
                let mut result = Ok(());
                let mut skipped = 0;
                crate::application_records::visit_snapshot_headers_from(
                    tree,
                    &self.collection,
                    std::ops::Bound::Unbounded,
                    self.boundary.revision,
                    |id, version, kind| {
                        result = check().and_then(|()| {
                            let next = pending.peek().ok_or_else(unavailable)?;
                            match id.cmp(next.0.id()) {
                                Cmp::Less if skipped < page_size => skipped += 1,
                                Cmp::Equal if kind == RecordKind::Live => {
                                    pending.pop().expect("peeked row").0.version = version;
                                }
                                _ => return Err(unavailable()),
                            }
                            Ok(())
                        });
                        Ok(result.is_ok() && !pending.is_empty())
                    },
                )
                .map_err(document_load_error)?;
                result?;
                if !pending.is_empty() {
                    return Err(unavailable());
                }
                Ok(((), 0))
            })
        })?;
        check()
    }

    /// A plain snapshot page leaves a contiguous suffix in primary ID order.
    /// Start at the first unserved ID, even when the page filled on bytes.
    fn visit_header_tail<'a>(
        &self,
        tree: &kasumi_store::ordered_pages::TreeReader<'_>,
        remaining: impl ExactSizeIterator<Item = (&'a str, Option<f32>)>,
        check: impl Fn() -> Result<()>,
        mut visit: impl FnMut(&str, Option<f32>, u64, u64) -> Result<()>,
    ) -> Result<()> {
        let mut rows = remaining.peekable();
        let Some(&(first, _)) = rows.peek() else {
            return Ok(());
        };
        check()?;
        // Keep cancellation, deadline and admission failures out of the
        // storage error conversion. Stop on the first unexpected header.
        let mut result = Ok(());
        crate::application_records::visit_snapshot_headers_from(
            tree,
            &self.collection,
            std::ops::Bound::Included(first),
            self.boundary.revision,
            |id, version, kind| {
                result = match rows.next() {
                    Some((expected, score)) if id == expected && kind == RecordKind::Live => {
                        visit(expected, score, version, 0).and_then(|()| check())
                    }
                    _ => Err(unavailable()),
                };
                Ok(result.is_ok() && rows.len() != 0)
            },
        )
        .map_err(document_load_error)?;
        result?;
        if rows.len() != 0 {
            return Err(unavailable());
        }
        Ok(())
    }
}

impl CursorDocuments {
    pub(super) fn capture(
        generation: &Arc<crate::Generation>,
        collection: &str,
        available: u64,
        memory: &mut QueryMemory<Reservation>,
    ) -> Result<(Self, u64)> {
        if let (Some(selection), Some(resolver)) = (
            generation.cursor_primary(),
            generation.document_sources.get(),
        ) {
            // Covers the boxed reader, its three copied strings and allocations.
            let bytes = (std::mem::size_of::<DiskCursor>()
                + 128
                + collection.len()
                + generation.state.tenant.len()
                + generation.state.incarnation.len()) as u64;
            if bytes > available {
                return Err(cursor_budget_exceeded());
            }
            memory.reserve(bytes)?;
            return Ok((
                Self::Disk(Box::new(DiskCursor {
                    selection: selection.clone(),
                    boundary: (&generation.state).into(),
                    collection: collection.to_owned(),
                    resolver: resolver.clone(),
                })),
                bytes,
            ));
        }
        Ok((Self::Generation(generation.clone()), 0))
    }

    pub(super) fn revision(&self) -> u64 {
        match self {
            Self::Generation(generation) => generation.state.revision,
            Self::Disk(disk) => disk.boundary.revision,
        }
    }

    /// With at least a page left, the header walk visits at most twice as
    /// many rows as we pin. Keep sparse and archivable requests on points.
    pub(super) fn sorted_tail(
        &self,
        generation: &crate::Generation,
        request: &QueryRequest,
        remaining: usize,
    ) -> Option<&DiskCursor> {
        let Self::Disk(disk) = self else {
            return None;
        };
        (remaining >= request.page_size().max(2)
            && !request.sort.is_empty()
            && request.paging.is_snapshot()
            && request.filter.is_all()
            && request.search.is_none()
            && !request.is_aggregate()
            && request.group_by.is_empty()
            && generation
                .state
                .collections
                .get(&request.collection)?
                .definition
                .retention_class
                == CollectionRetentionClass::Operational)
            .then_some(disk)
    }

    pub(super) fn visit_versions<'a>(
        &self,
        request: &QueryRequest,
        remaining: impl ExactSizeIterator<Item = (&'a str, Option<f32>)>,
        reads: &DocumentReads,
        cancellation: &QueryCancellation,
        mut visit: impl FnMut(&str, Option<f32>, u64, u64) -> Result<()>,
    ) -> Result<()> {
        let check = || {
            cancellation.check()?;
            reads.check_deadline()
        };
        check()?;
        match self {
            Self::Generation(generation) => {
                let documents = &generation.state.collections[&request.collection].documents;
                for (id, score) in remaining {
                    check()?;
                    let slot = documents.get(id).ok_or_else(unavailable)?;
                    visit(id, score, slot.version(), pinned_slot_bytes(slot)?)?;
                }
            }
            Self::Disk(disk) => disk.with_headers(reads, |tree| {
                if remaining.len() > 1
                    && request.paging.is_snapshot()
                    && request.filter.is_all()
                    && request.search.is_none()
                    && request.sort.is_empty()
                    && !request.is_aggregate()
                    && request.group_by.is_empty()
                {
                    return disk.visit_header_tail(tree, remaining, check, visit);
                }
                for (id, score) in remaining {
                    check()?;
                    visit(id, score, disk.live_version(tree, id)?, 0)?;
                }
                Ok(())
            })?,
        }
        check()
    }

    pub(super) fn copy_page(
        &self,
        request: &QueryRequest,
        rows: &[PinnedRow],
        bound: kasumi_query::PageBound,
        cancellation: &QueryCancellation,
        deadline: Instant,
        memory: &mut QueryMemory<Reservation>,
    ) -> Result<Vec<QueryRow>> {
        let rows = rows.iter().map(|row| (row.id(), row.version, row.score()));
        match self {
            Self::Generation(generation) => with_document_reads(generation, deadline, |reads| {
                kasumi_query::copy_page_from_source(
                    &reads.source(&request.collection)?,
                    rows,
                    &request.select,
                    bound,
                    cancellation,
                    memory,
                )
                .map_err(source_read_error)
            }),
            Self::Disk(disk) => {
                if disk.collection != request.collection {
                    return Err(Error::new(
                        ErrorCode::Corruption,
                        "cursor collection differs",
                    ));
                }
                let check = || {
                    cancellation.check()?;
                    if Instant::now() >= deadline {
                        return Err(DocumentReads::deadline_error());
                    }
                    Ok(())
                };
                check()?;
                let shared = disk.resolver.shared_read().map_err(document_load_error)?;
                let result = kasumi_query::copy_page_with_reader(
                    rows,
                    &request.select,
                    bound,
                    cancellation,
                    memory,
                    |id, version, copy| {
                        check()?;
                        let selected = disk
                            .selection
                            .with_primary_boundary(
                                shared.as_deref().map(SharedRead::selected),
                                &disk.boundary,
                                |tree, memory, _| {
                                    crate::application_records::admitted_snapshot_point(
                                        tree,
                                        memory,
                                        &disk.collection,
                                        id,
                                        disk.boundary.revision,
                                        || Ok(check()?),
                                    )
                                },
                            )
                            .map_err(document_load_error)?;
                        let Some((PrimaryPoint::Live(slot), _leases, _)) = selected else {
                            return Err(Error::new(
                                ErrorCode::Corruption,
                                "cursor lost its selected live point",
                            ));
                        };
                        if !slot.has_id(id) || slot.version() != version {
                            return Err(Error::new(
                                ErrorCode::Corruption,
                                "cursor live point identity differs",
                            ));
                        }
                        check()?;
                        let resolver: &dyn DocumentResolver = match shared.as_deref() {
                            Some(read) => read,
                            None => disk.resolver.as_ref(),
                        };
                        let document = slot
                            .load_owned(Some(resolver))
                            .map_err(document_load_error)?;
                        check()?;
                        let result = copy(document.as_ref())?;
                        check()?;
                        Ok(result)
                    },
                );
                retire_document_read(result, shared.map_or(Ok(()), SharedRead::finish))
            }
        }
    }
}
