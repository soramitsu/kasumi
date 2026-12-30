//! Install a verified transport bundle without a second payload-sized copy.
//! Preparation can read indexed records but cannot write document objects.
//! Only the post-custody staging pass may add content-addressed rows. Until
//! the paired commit, no directory or snapshot selects the new generation.
use super::*;
use crate::{
    admission::{DocumentReadBudget, NodeAdmission, Reservation},
    snapshot_codec::StreamSummary,
    state::snapshot_bundle::InstallFrames,
};
use kasumi_store::{ScratchOperationFailure, SnapshotImage};
use std::cell::{Cell, OnceCell};

pub(crate) struct Install {
    pub(crate) frames: InstallFrames,
    pub(crate) summary: StreamSummary,
    // Both overflow tables are acquired while failures can still carry
    // native constructor custody. Staging consumes this builder exactly once.
    pending: Cell<Option<Builder>>,
    staged: OnceCell<StagedDocuments>,
    admission: Arc<NodeAdmission>,
    // LAST: keep the original grant through staging, reconciliation and
    // the handoff to the selected generation, including error paths.
    reservation: Arc<Reservation>,
}

impl Install {
    pub(crate) fn admit(
        store: &Arc<TenantStore>,
        admission: &Arc<NodeAdmission>,
        image: &SnapshotImage,
    ) -> Result<Box<Self>> {
        const INITIAL: u64 = 64 << 20;
        store.check_access()?;
        admission.memory().require_store_memory(store)?;
        ensure!(
            Arc::ptr_eq(store.scratch_disk(), image.disk()),
            "install snapshot and store have different scratch owners"
        );
        let mut reservation = admission.reserve(INITIAL, None)?;
        let (summary, frames) = InstallFrames::inspect(image)?;
        reservation.reserve_additional(
            summary
                .install_workspace()?
                .checked_sub(INITIAL)
                .context("install workspace overflow")?,
        )?;
        Ok(Box::new(Self {
            frames,
            summary,
            pending: Cell::new(None),
            staged: OnceCell::new(),
            admission: admission.clone(),
            reservation: Arc::new(reservation),
        }))
    }

    // The same partition can be rebound for staging only after the decode
    // scope and its last loan have retired. Never keep thread-local authority
    // in the prepared restore or across a call back into Raft.
    pub(crate) fn budget(&self) -> Result<Option<Arc<DocumentReadBudget>>> {
        let bytes = self.summary.document_workspace()?;
        if bytes == 0 {
            return Ok(None);
        }
        let other = self
            .summary
            .install_workspace()?
            .checked_sub(bytes)
            .and_then(|n| n.checked_sub(DocumentReadBudget::CONTROL_BYTES))
            .context("install document workspace overflow")?;
        Ok(Some(DocumentReadBudget::bind_shared(
            &self.admission,
            self.reservation.clone(),
            other,
            bytes,
        )?))
    }

    pub(crate) fn prepare(
        &mut self,
        generation: &crate::Generation,
    ) -> std::result::Result<(), ScratchOperationFailure> {
        let documents = generation
            .staged_documents
            .as_ref()
            .context("install documents absent")?;
        if !documents.has_bodies {
            return Ok(());
        }
        let state = &generation.state;
        let cap = state
            .limits
            .max_snapshot_bytes
            .checked_mul(8)
            .and_then(|n| n.checked_add(64 << 20))
            .context("document staging budget overflow")?;
        let builder = Builder::for_snapshot(
            &documents.tables.disk,
            cap,
            &state.tenant,
            &state.incarnation,
            None,
        )?;
        self.pending.set(Some(builder));
        Ok(())
    }

    pub(crate) fn stage(
        &self,
        store: &Arc<TenantStore>,
        documents: &StagedDocuments,
    ) -> Result<()> {
        let staged = if documents.has_bodies {
            let builder = self
                .pending
                .take()
                .context("install staging already consumed")?;
            let _scope = self.budget()?.map(|budget| budget.enter()).transpose()?;
            let (image, frames) = documents.take_install_image()?;
            // The reader and this last engine alias both retire before
            // returning. Raft owns the final checked close of the pinned view.
            builder.stage_install(store, &image, frames, &self.summary)?
        } else {
            ensure!(
                documents.tables.index.is_none(),
                "empty install retained a document index"
            );
            documents.clone()
        };
        store.check_access()?;
        self.staged
            .set(staged)
            .map_err(|_| anyhow::anyhow!("install already staged"))
    }

    pub(crate) fn staged(&self) -> Result<&StagedDocuments> {
        self.staged.get().context("install documents not staged")
    }
}

impl Builder {
    /// Re-encode each original record, including historical feed-only
    /// bodies. Keep only the names of held objects, using the same bounded
    /// digest prefix and encrypted overflow as ordinary reopen. Its
    /// reconciliation rechecks every digest and the exact distinct counts.
    fn stage_install(
        mut self,
        store: &Arc<TenantStore>,
        image: &SnapshotImage,
        frames: InstallFrames,
        summary: &StreamSummary,
    ) -> Result<StagedDocuments> {
        let backing = self
            .tables
            .backing
            .as_ref()
            .context("install tables absent")?;
        let memory = self.tables.disk.memory();
        let mut published = Published {
            store: store.clone(),
            bodies: Names::new(RESIDENT_NAMES),
            blobs: Names::new(RESIDENT_NAMES),
            bootstrap: None,
        };
        let mut bodies = Correction::new(store, memory, BODIES);
        let mut blobs = Correction::new(store, memory, BLOBS);
        frames.visit_documents(image, summary, |document| {
            let measured = DocumentMeasurement::new(document)?;
            let _workspace = memory
                .clone()
                .reserve_document_decode(measured.workspace()?)?;
            let (manifest, wire) =
                document_encoding::encode_body(&document.body, measured.limits(), |object| {
                    blobs.install(&self.tables.scope, object)?;
                    published.blobs.record(
                        backing.blobs()?,
                        &mut self.blobs,
                        memory,
                        object.digest(),
                        false,
                    )
                })?;
            let object = document_encoding::EncodedObject::new(&wire);
            measured.descriptor(&manifest, object)?;
            bodies.install(&self.tables.scope, object)?;
            published.bodies.record(
                &backing.bodies,
                &mut self.bodies,
                memory,
                object.digest(),
                false,
            )
        })?;
        blobs.flush()?;
        bodies.flush()?;
        self.blobs.flush()?;
        self.bodies.flush()?;
        published.bodies.seal();
        published.blobs.seal();
        ensure!(
            published.bodies.counts().held > 0,
            "install document replay was empty"
        );
        Ok(StagedDocuments {
            tables: self.tables,
            has_bodies: true,
            published: Some(Arc::new(published)),
        })
    }
}

impl Correction<'_> {
    /// Repeated content can refer to a pending write or a flushed batch.
    /// Compare bytes in both cases. A different, valid row at the very
    /// same address is a collision, never a repair.
    fn install(
        &mut self,
        scope: &Scope,
        object: document_encoding::EncodedObject<'_>,
    ) -> Result<()> {
        let digest = object.digest();
        let key = scope.key(digest);
        let bytes = object.bytes();
        for operation in self.operations.iter().rev() {
            if let WriteOp::Put {
                key: pending,
                value,
                ..
            } = operation
                && pending.as_slice() == key
            {
                ensure!(
                    value.as_slice() == bytes,
                    "pending install content-address collision"
                );
                return Ok(());
            }
        }
        if let Some(row) = self.store.get_bounded(self.namespace, &key, bytes.len())? {
            if row.as_bytes() == bytes {
                return Ok(());
            }
            ensure!(
                <[u8; 32]>::from(Sha256::digest(row.as_bytes())) != digest,
                "published install content-address collision"
            );
        }
        self.put(&key, bytes)
    }
}
