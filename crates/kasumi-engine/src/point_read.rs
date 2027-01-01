//! Point-result custody. The lookup owns only its registration workspace;
//! native/archive sources admit their decoding separately, and owned outputs
//! admit their exact cloned representation before allocation.
use super::*;
use crate::application_records::PrimaryPoint;
use std::mem::size_of;

pub(super) fn point_arc_bytes<T>() -> Result<u64> {
    size_of::<T>()
        .checked_add(2 * size_of::<usize>())
        .and_then(usize::checked_next_power_of_two)
        .and_then(|bytes| bytes.checked_add(64))
        .and_then(|bytes| u64::try_from(bytes).ok())
        .ok_or_else(query_workspace_overflow)
}

// Every selected source and history chunk dies before the ledger. Registration
// backing is also admitted by that ledger, so it precedes the charge fields.
pub(super) struct PointRead {
    pub(super) document: Option<history_reads::ReadDocument>,
    pub(super) generation: Option<Arc<crate::Generation>>,
    history: history_reads::HistoryReadCache,
    pub(super) registration: Option<Arc<WorkRegistration>>,
    memory: Option<QueryMemory<Reservation>>,
    charge: Option<Arc<Reservation>>,
    primary_bytes: u64,
}
impl PointRead {
    pub(super) fn new(reservation: Reservation) -> Self {
        Self {
            document: None,
            generation: None,
            history: history_reads::HistoryReadCache::new(),
            registration: None,
            memory: Some(QueryMemory::empty(reservation)),
            charge: None,
            primary_bytes: 0,
        }
    }
    fn claim(&mut self, bytes: u64) -> Result<()> {
        self.memory
            .as_mut()
            .expect("point workspace present")
            .reserve(bytes)
    }
    fn retain_charge(&mut self) -> Arc<Reservation> {
        let memory = self.memory.take().expect("point workspace present");
        // The lookup strings and typed primary descriptor have been dropped.
        // Only the registration and the selected output survive this handoff.
        let retained = memory.live_bytes() - self.primary_bytes;
        let mut reservation = memory.into_workspace();
        reservation.retain(retained);
        let charge = Arc::new(reservation);
        self.charge = Some(charge.clone());
        charge
    }
    pub(super) fn owned(&mut self) -> Result<AdmittedOutput<Document>> {
        let bytes = kasumi_query::document_clone_bytes(
            self.document.as_deref().expect("selected point document"),
        )?
        .checked_add(OUTPUT_CHARGE_BYTES)
        .ok_or_else(query_workspace_overflow)?;
        self.claim(bytes)?;
        // Both source and admitted clone coexist until PointRead is destroyed.
        let document = self
            .document
            .as_deref()
            .expect("selected point document")
            .clone();
        Ok(AdmittedOutput::new(document, self.retain_charge()))
    }
    pub(super) fn shared(&mut self) -> Result<SharedDocument> {
        if matches!(self.document.as_ref(), Some(OwnedDocument::Stored(_))) {
            self.claim(OUTPUT_CHARGE_BYTES)?;
            let OwnedDocument::Stored(document) =
                self.document.take().expect("selected point document")
            else {
                unreachable!()
            };
            // Native decoding already supplied an independently admitted owner.
            // The point workspace stays with registration through final release,
            // then retires instead of becoming a second output memory charge.
            self.retain_charge();
            return Ok(document);
        }
        self.claim(
            point_arc_bytes::<SharedPointOwner>()?
                .checked_add(OUTPUT_CHARGE_BYTES)
                .ok_or_else(query_workspace_overflow)?,
        )?;
        let charge = self.retain_charge();
        let owner = Arc::new(SharedPointOwner {
            document: self.document.take().expect("selected point document"),
            // A cold point's document Arc alone does not retain the chunk's
            // charge. Transfer the entire bounded single-point cache with it.
            _history: std::mem::replace(&mut self.history, history_reads::HistoryReadCache::new()),
            _charge: charge,
        });
        Ok(SharedDocument::from_admitted_owner(owner))
    }
}

struct SharedPointOwner {
    document: history_reads::ReadDocument,
    _history: history_reads::HistoryReadCache,
    _charge: Arc<Reservation>,
}
impl AdmittedDocumentOwner for SharedPointOwner {
    fn document(&self) -> &Document {
        self.document.as_ref()
    }
}

// The additional Arc refers to the same reservation, not another ledger slot.
// It keeps registration backing charged on failure as response is destroyed.
struct RegisteredPoint<T> {
    response: T,
    _registration: Arc<WorkRegistration>,
    _charge: Arc<Reservation>,
}
pub(super) enum SelectedPoint<T> {
    Live(T),
    Archived(Arc<ArchivedDocument>),
    Missing,
}

fn point_deadline_error() -> Error {
    Error::new(ErrorCode::ResourceExhausted, "point read deadline exceeded")
}

impl PointRead {
    fn resident(
        generation: &crate::Generation,
        collection: &str,
        id: &str,
    ) -> Result<PrimaryPoint> {
        let state = &generation.state;
        let selected = state
            .collections
            .get(collection)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "collection not found"))?;
        PrimaryPoint::resident(selected, id, state.revision, generation.document_resolver())
    }

    fn lookup_primary(
        &mut self,
        generation: &Arc<crate::Generation>,
        collection: &str,
        id: &str,
        token: &QueryCancellation,
        deadline: tokio::time::Instant,
    ) -> Result<PrimaryPoint> {
        let state = &generation.state;
        let selection = generation
            .application_selection
            .get()
            .expect("application selection checked above");
        with_document_reads(generation, deadline.into_std(), |reads| {
            token.check()?;
            reads.check_deadline()?;
            let point = selection
                .primary_point(
                    reads
                        .shared()
                        .map(crate::document_store::SharedRead::selected),
                    state,
                    collection,
                    id,
                    |bytes| {
                        let work =
                            crate::snapshot_codec::inspect_external_json_work(bytes, &mut || {
                                token.check()?;
                                Ok(())
                            })?;
                        self.claim(
                            work.checked_add((bytes.len() as u64).saturating_mul(2))
                                .and_then(|n| n.checked_add(256))
                                .ok_or_else(query_workspace_overflow)?,
                        )?;
                        Ok(())
                    },
                )
                .map_err(document_load_error)?;
            // Snapshots written by deployed revisions precede the directory.
            let point = match point {
                Some(point) => point,
                None => Self::resident(generation, collection, id)?,
            };
            if let (Some(source), PrimaryPoint::Live(slot)) = (reads.shared(), &point) {
                token.check()?;
                reads.check_deadline()?;
                self.document = Some(slot.load_owned(Some(source)).map_err(document_load_error)?);
            }
            Ok(point)
        })
    }

    /// A single registered child looks up the descriptor, loads the body and
    /// selects the output. A cancelled waiter cannot release its source, input
    /// credit or worker permit while any of those steps are running.
    pub(super) async fn read_native<T: Send + 'static>(
        mut self,
        collection: &str,
        id: &str,
        deadline: tokio::time::Instant,
        permit: tokio::sync::OwnedSemaphorePermit,
        cancellation: &QueryCancellation,
        select: fn(&mut Self) -> Result<T>,
    ) -> Result<(SelectedPoint<T>, Self, tokio::sync::OwnedSemaphorePermit)> {
        enum Lookup {
            Resident(Arc<DocumentSlot>),
            Primary { collection: String, id: String },
        }
        let generation = self
            .generation
            .as_ref()
            .expect("selected point generation")
            .clone();
        let before_primary = self
            .memory
            .as_ref()
            .expect("point workspace present")
            .live_bytes();
        let lookup = if generation.application_selection.get().is_none() {
            match Self::resident(&generation, collection, id)? {
                PrimaryPoint::Live(slot) => Lookup::Resident(slot),
                PrimaryPoint::Missing => return Ok((SelectedPoint::Missing, self, permit)),
                PrimaryPoint::Archived(reference) => {
                    return Ok((SelectedPoint::Archived(reference), self, permit));
                }
            }
        } else {
            if validate_name(id).is_err() {
                return Ok((SelectedPoint::Missing, self, permit));
            }
            // Charge the lookup strings and typed descriptor before taking ownership.
            self.claim((collection.len() + id.len()) as u64 + 4096)?;
            Lookup::Primary {
                collection: collection.to_owned(),
                id: id.to_owned(),
            }
        };
        let owner = self
            .memory
            .as_ref()
            .expect("point workspace present")
            .workspace()
            .blocking_owner();
        let worker = owner.read_child(
            cancellation.clone(),
            Some(DocumentReads::deadline_error),
            move |token| {
                let point = match lookup {
                    Lookup::Resident(slot) => PrimaryPoint::Live(slot),
                    Lookup::Primary { collection, id } => {
                        self.lookup_primary(&generation, &collection, &id, token, deadline)?
                    }
                };
                // The waiter may not have polled its timer while the reader was
                // busy. Do not start a fallback load or clone after the deadline.
                let check = || {
                    token.check()?;
                    if std::time::Instant::now() >= deadline.into_std() {
                        return Err(DocumentReads::deadline_error());
                    }
                    Ok(())
                };
                check()?;
                self.primary_bytes = self
                    .memory
                    .as_ref()
                    .expect("point workspace present")
                    .live_bytes()
                    - before_primary;
                // The shared view has retired. Drop the descriptor before selection
                // releases the temporary lookup charge.
                let response = match point {
                    PrimaryPoint::Live(slot) => {
                        if self.document.is_none() {
                            self.document = Some(
                                slot.load_owned(generation.document_resolver())
                                    .map_err(document_load_error)?,
                            );
                            check()?;
                        }
                        drop(slot);
                        let response = select(&mut self)?;
                        drop(self.document.take());
                        SelectedPoint::Live(response)
                    }
                    PrimaryPoint::Archived(reference) => SelectedPoint::Archived(reference),
                    PrimaryPoint::Missing => SelectedPoint::Missing,
                };
                Ok((response, self, permit))
            },
        );
        tokio::select! {
            result = tokio::time::timeout_at(deadline, worker) => result.map_err(|_| point_deadline_error())?,
            _ = cancelled(cancellation) => Err(cancelled_error()),
        }
    }
}

impl Database {
    /// Read one document after a read barrier. A missing document is
    /// `Ok(None)`; a missing collection or denied access is an error.
    pub async fn get(
        &self,
        context: &RequestContext,
        collection: &str,
        id: &str,
    ) -> Result<Option<AdmittedOutput<Document>>> {
        let result = self
            .read_document(context, collection, id, PointRead::owned)
            .await;
        self.audit_result(context, result)
            .await
            .map(|output| output.response)
    }

    /// Return immutable previously released plaintext without cloning its JSON
    /// body. Handle clones retain the same source and real admission; current
    /// authorization, key access and read-audit gates still apply to each read.
    pub async fn get_shared(
        &self,
        context: &RequestContext,
        collection: &str,
        id: &str,
    ) -> Result<Option<SharedDocument>> {
        let result = self
            .read_document(context, collection, id, PointRead::shared)
            .await;
        self.audit_result(context, result)
            .await
            .map(|output| output.response)
    }

    async fn read_document<T: Send + 'static>(
        &self,
        context: &RequestContext,
        collection: &str,
        id: &str,
        select: fn(&mut PointRead) -> Result<T>,
    ) -> Result<RegisteredPoint<Option<T>>> {
        self.access()?;
        self.engine
            .authorize(context, Some(collection), Action::Read)?;
        let cancellation = QueryCancellation::default();
        let _cancel_on_drop = CancelOnDrop(cancellation.clone());
        let floor = point_arc_bytes::<WorkRegistration>()?;
        let waiting = self
            .admission()
            .reserve_waiting(floor, Some(cancellation.clone()))?;
        let registration = Arc::new(self.work.begin(cancellation.clone())?);
        // Point reads share the existing four read workers. Waiting requests
        // keep their registration charged without occupying active work slots.
        // The caller deadline/cancellation bounds this wait; a native timeout
        // starts only when the selected source is dispatched below.
        let permit = tokio::select! {
            result = self.query_slots.clone().acquire_owned() =>
                result.map_err(|_| Error::new(ErrorCode::Sealed, "query workers sealed"))?,
            _ = cancelled(&cancellation) => return Err(cancelled_error()),
        };
        let mut read = PointRead::new(
            self.admission()
                .reserve(floor, Some(cancellation.clone()))?,
        );
        read.claim(floor)?;
        read.registration = Some(registration);
        drop(waiting);
        tokio::select! {
            result = self.barrier() => result?,
            _ = cancelled(&cancellation) => return Err(cancelled_error()),
        }
        cancellation.check()?;
        self.engine
            .authorize(context, Some(collection), Action::Read)?;
        read.generation = Some(self.engine.generation()?);
        let generation = read.generation.as_ref().expect("selected point generation");
        let selected = generation
            .state
            .collections
            .get(collection)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "collection not found"))?;
        let revision = generation.state.revision;
        let policy_epoch = generation.state.policy_epoch;
        let strict =
            generation.state.policy.strict_read_audit || selected.definition.strict_read_audit;
        let deadline = tokio::time::Instant::now() + kasumi_store::NATIVE_READ_TIMEOUT;
        let (point, mut read, permit) = read
            .read_native(collection, id, deadline, permit, &cancellation, select)
            .await?;
        let response = match point {
            SelectedPoint::Live(response) => Some(response),
            SelectedPoint::Missing => {
                read.retain_charge();
                None
            }
            SelectedPoint::Archived(reference) => {
                let generation = read.generation.as_ref().expect("selected point generation");
                let document = tokio::select! {
                    result = tokio::time::timeout_at(deadline, self.archived_document(
                        generation, collection, id, &reference, &cancellation, &mut read.history,
                    )) => result.map_err(|_| point_deadline_error())??,
                    _ = cancelled(&cancellation) => return Err(cancelled_error()),
                };
                drop(reference);
                read.document = Some(document);
                cancellation.check()?;
                let response = Some(select(&mut read)?);
                drop(read.document.take());
                read.history = history_reads::HistoryReadCache::new();
                response
            }
        };
        drop(permit);
        // A hot returned handle retains only its exact Document, never the
        // complete Generation and unrelated indexes/history/state roots.
        drop(read.generation.take());
        tokio::select! {
            result = self.release(
                context, collection, revision, strict, policy_epoch,
            ) => result?,
            _ = cancelled(&cancellation) => return Err(cancelled_error()),
        }
        cancellation.check()?;
        self.admission().check_release(&cancellation)?;
        self.access()?;
        Ok(RegisteredPoint {
            response,
            _registration: read
                .registration
                .as_ref()
                .expect("point registration")
                .clone(),
            _charge: read.charge.as_ref().expect("retained point charge").clone(),
        })
    }
}
