//! Actual encrypted ordinary commands and the installed completion owner.
//! This is a child of application_sources::tests; it reuses that fixture's
//! registered NodeStore, exact MemoryCore and paired source/startup binding.
use super::*;
use kasumi_raft::{AppliedEntryContext, AppliedInput, AppliedResponse, StateMachineBackend as _};
use kasumi_types::{
    CollectionDefinition, CollectionRetentionClass, CollectionWriteMode, Command, ErrorCode,
    Mutation, MutationBatch, Operation, Precondition, RequestAuthorization, RequestContext,
    WriteReceipt,
};
use serde_json::json;
use sha2::{Digest, Sha256};

pub(super) struct OrdinaryFixture {
    pub(super) fixture: Fixture,
    pub(super) engine: Arc<TenantEngine>,
}
pub(super) struct Input {
    bytes: Vec<u8>,
    position: AppliedEntryContext,
}
impl OrdinaryFixture {
    pub(super) async fn new() -> crate::test_fixture_failure::FixtureResult<Self> {
        Self::with_memory(None).await
    }
    async fn with_memory(
        memory: Option<Arc<dyn crate::admission::MemorySource>>,
    ) -> crate::test_fixture_failure::FixtureResult<Self> {
        Self::over(Fixture::with_memory(1, None, memory).await?)
    }
    /// Another voter of `leader`'s group, on its own node from the same
    /// authenticated bootstrap.
    pub(super) async fn replica(leader: &Self) -> crate::test_fixture_failure::FixtureResult<Self> {
        Self::over(Fixture::with_bootstrap(2, Some(&leader.fixture.image)).await?)
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    fn over(fixture: Fixture) -> crate::test_fixture_failure::FixtureResult<Self> {
        crate::test_utils::install_fixture_audit_placement(fixture.stores.application())?;
        let engine = Arc::new(TenantEngine::from_bootstrap(
            "selected-sources",
            &fixture.image,
        )?);
        engine.install_storage_access(fixture.stores.application())?;
        engine.install_application_sources(fixture.roots.clone(), &fixture.image)?;
        Ok(Self { fixture, engine })
    }
    #[allow(
        clippy::result_large_err,
        reason = "Reopen retains the original native drain/startup errors."
    )]
    pub(super) async fn reopen(self) -> crate::test_fixture_failure::FixtureResult<Self> {
        Self::over(self.reopen_storage().await?)
    }
    #[allow(
        clippy::result_large_err,
        reason = "Reopen retains the original native drain/startup errors."
    )]
    pub(super) async fn reopen_storage(
        mut self,
    ) -> crate::test_fixture_failure::FixtureResult<Fixture> {
        self.engine.seal();
        require_positive_drain(self.fixture._buffers.drain_startup().await);
        require_positive_drain(std::future::poll_fn(|cx| self.fixture.roots.poll_drain(cx)).await);
        // Retire these exact startup/source owners. The shared admission registry
        // must remain open for this fixture's physical reopen; final Fixture::close
        // seals and drains that registry after the replacement owner is done.
        self.fixture.stores.shutdown().await?;
        self.fixture.node.shutdown().await?;
        self.fixture.node = self.fixture.storage.open_existing(
            self.fixture._directory.path().join("persistent/node.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )?;
        self.fixture.stores = TenantStorageSet::open_existing_fixture(
            self.fixture.node.clone(),
            "selected-sources".into(),
            Arc::new(LocalKeyProvider::new([119; 32])),
            Arc::new(LocalKeyProvider::new([120; 32])),
        )
        .await?;
        let (roots, binding) = SourceRoots::new(
            self.fixture.stores.clone(),
            self.fixture.storage.admission.clone(),
            RaftLimits::default(),
        )?;
        let buffers = self.fixture.storage.admission.snapshot_buffer_owner()?;
        roots.bind_lifecycle(&buffers, binding)?;
        self.fixture.roots = roots;
        self.fixture._buffers = buffers;
        drop(self.engine);
        Ok(self.fixture)
    }

    pub(super) fn input(&self, operation: Operation) -> Result<Input> {
        let current = self.engine.generation()?;
        let revision = current
            .state
            .revision
            .checked_add(1)
            .context("revision overflow")?;
        let index = revision
            .checked_sub(current.state.revision_base)
            .context("revision base")?;
        let command = Command {
            context: RequestContext {
                authorization: RequestAuthorization::service_identity(),
                principal: "owner".into(),
                tenant: "selected-sources".into(),
                scopes: [Action::Read, Action::Write, Action::Admin]
                    .into_iter()
                    .collect(),
                request_id: format!("source-completion-{revision}"),
            },
            timestamp_ms: revision,
            operation,
        };
        let bytes = serde_json::to_vec(&command)?;
        let log = |index| openraft::LogId::new(openraft::CommittedLeaderId::new(1, 1), index);
        Ok(Input {
            position: AppliedEntryContext {
                log_id: log(index),
                previous: (index > 1).then(|| log(index - 1)),
                membership: Default::default(),
                command_sha256: hex::encode(Sha256::digest(&bytes)),
                retirement_seed: None,
            },
            bytes,
        })
    }
    pub(super) fn apply(
        &self,
        input: &Input,
        after_backend: impl FnOnce(),
    ) -> Result<AppliedResponse> {
        kasumi_raft::with_application_publisher_bound_observed_for_test(
            &self.fixture._buffers,
            &self.fixture.stores,
            &input.position,
            |publisher| {
                self.engine.apply_with_publisher(
                    &input.position,
                    AppliedInput::Command(&input.bytes),
                    publisher,
                )
            },
            after_backend,
        )
    }
    pub(super) async fn close(self) -> crate::test_fixture_failure::FixtureResult<()> {
        self.engine.seal();
        drop(self.engine);
        self.fixture.close().await
    }
}
pub(super) fn definition() -> CollectionDefinition {
    CollectionDefinition {
        name: "docs".into(),
        schema: json!({"type":"object"}),
        indexes: vec![],
        strict_read_audit: false,
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
    }
}
fn put(key: &str, body: serde_json::Value, expected: Precondition) -> Operation {
    Operation::Mutate(MutationBatch {
        idempotency_key: key.into(),
        read_set: vec![],
        operations: vec![Mutation::Put {
            collection: "docs".into(),
            id: "row".into(),
            body,
            expected,
        }],
    })
}

// Each ordinary publication with a current primary owns its application selection,
// its body resolver's selection, and the primary rows for located descriptors.
const GENERATION_HANDLES: usize = 3;

fn selected(fixture: &OrdinaryFixture, input: &Input, expected_handles: usize) -> CellRef {
    let generation = fixture.engine.generation().unwrap();
    let selected = generation
        .application_selection
        .get()
        .expect("actual selected generation");
    let cell = selected.cell.clone();
    assert_eq!(cell.handles.load(Ordering::Acquire), expected_handles);
    assert!(!cell.state.lock().unwrap().closed);
    assert!(matches!(
        cell.position.get().expect("selected source proof").applied(),
        Some(kasumi_raft::SelectedAppliedRef::Entry { log_id, .. }) if log_id == input.position.log_id
    ));
    cell
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_is_last_selected_owner_through_real_outer_finish()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = OrdinaryFixture::new().await?;
    let input = fixture.input(Operation::SetPolicy(policy()))?;
    let mut witness = None;
    let response = fixture.apply(&input, || {
        // The backend guard ended on this thread. The visible generation owns
        // the pinned primary rows, and completion retains one more selection.
        assert!(fixture.engine.application_guard_available_for_test());
        let rows = {
            let generation = fixture.engine.generation().unwrap();
            let rows = generation.located_rows().expect("serving primary rows");
            assert!(rows.current_at(&generation.state));
            Arc::downgrade(&rows)
        };
        let cell = selected(&fixture, &input, GENERATION_HANDLES + 1);
        // Remove the actual visible Generation before outer finish. The CellRef
        // witness below is metadata only and cannot keep a selected/native pin.
        fixture.engine.seal();
        assert!(rows.upgrade().is_none());
        assert_eq!(cell.handles.load(Ordering::Acquire), 1);
        assert!(!cell.state.lock().unwrap().closed);
        assert!(cell.state.lock().unwrap().view.is_some());
        witness = Some(cell);
    })?;
    let outcome: kasumi_types::Result<WriteReceipt> = serde_json::from_slice(&response.data)?;
    assert!(outcome.is_ok());
    let witness = witness.expect("real post-backend observation");
    assert_eq!(witness.handles.load(Ordering::Acquire), 0);
    assert!(witness.state.lock().unwrap().closed);
    assert!(witness.state.lock().unwrap().view.is_none());
    assert!(
        !fixture
            .fixture
            .roots
            .gate
            .lock()
            .unwrap()
            .cells
            .contains_key(&witness.id)
    );
    assert!(witness.position.get().is_some());
    let settled = fixture.fixture.roots.completion_snapshot_for_test();
    assert_eq!(settled.phase, super::super::completion::Phase::Settled);
    assert!(settled.preparation_cell.is_none() && settled.queued_reader.is_none());
    assert!(settled.selected_cell.is_none() && settled.retirement_witness.is_none());
    drop(witness);
    drop(response);
    drop(input);
    fixture.close().await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_reuses_only_after_real_accept_reject_and_idempotent_finish()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = OrdinaryFixture::new().await?;
    let create = fixture.input(Operation::CreateCollection(definition()))?;
    fixture.apply(&create, || {
        selected(&fixture, &create, GENERATION_HANDLES + 1);
    })?;
    assert_eq!(
        selected(&fixture, &create, GENERATION_HANDLES)
            .handles
            .load(Ordering::Acquire),
        GENERATION_HANDLES
    );
    let accepted = fixture.input(put(
        "completion-put",
        json!({"accepted":true}),
        Precondition::Any,
    ))?;
    let response = fixture.apply(&accepted, || {
        selected(&fixture, &accepted, GENERATION_HANDLES + 1);
    })?;
    let receipt: kasumi_types::Result<WriteReceipt> = serde_json::from_slice(&response.data)?;
    let receipt = receipt?;
    let old = fixture.engine.generation()?;
    let rejected = fixture.input(put(
        "completion-reject",
        json!({"rejected":true}),
        Precondition::Version(0),
    ))?;
    let response = fixture.apply(&rejected, || {
        selected(&fixture, &rejected, GENERATION_HANDLES + 1);
    })?;
    let outcome: kasumi_types::Result<WriteReceipt> = serde_json::from_slice(&response.data)?;
    assert_eq!(outcome.unwrap_err().code, ErrorCode::Conflict);
    let after_rejection = fixture.engine.generation()?;
    assert_eq!(
        after_rejection.state.collections["docs"].documents["row"].version(),
        receipt.revision
    );
    assert!(Arc::ptr_eq(&old.indexes, &after_rejection.indexes));
    let replay = fixture.input(put(
        "completion-put",
        json!({"accepted":true}),
        Precondition::Any,
    ))?;
    let response = fixture.apply(&replay, || {
        selected(&fixture, &replay, GENERATION_HANDLES + 1);
    })?;
    let outcome: kasumi_types::Result<WriteReceipt> = serde_json::from_slice(&response.data)?;
    assert_eq!(outcome?.revision, receipt.revision);
    let current = fixture.engine.generation()?;
    assert_eq!(
        current.state.collections["docs"].documents["row"]
            .load_owned_at("docs", "row", current.document_resolver())?
            .body,
        json!({"accepted":true})
    );
    assert_eq!(
        selected(&fixture, &replay, GENERATION_HANDLES)
            .handles
            .load(Ordering::Acquire),
        GENERATION_HANDLES
    );
    drop(current);
    drop(after_rejection);
    drop(old);
    drop(response);
    drop(replay);
    drop(rejected);
    drop(accepted);
    drop(create);
    fixture.close().await
}

fn require_positive_drain(result: kasumi_types::drain::DrainResult) {
    if let Err(original) = result {
        assert_eq!(
            original.completion(),
            DrainCompletion::Complete,
            "{original:#?}"
        );
    }
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_unentered_access_refusal_keeps_original_and_drains_before_reopen()
-> crate::test_fixture_failure::FixtureResult<()> {
    use kasumi_raft::{ApplyObservationRef as O, RetainedApplyReport};
    let fixture = OrdinaryFixture::new().await?;
    let input = fixture.input(Operation::SetPolicy(policy()))?;
    let before = fixture.fixture.roots.gate.lock().unwrap().next;
    let returned = kasumi_raft::with_application_publisher_bound_observed_for_test(
        &fixture.fixture._buffers,
        &fixture.fixture.stores,
        &input.position,
        |publisher| {
            fixture.engine.apply_with_publisher(
                &input.position,
                AppliedInput::Command(&input.bytes),
                &mut SealAtPublication {
                    actual: publisher,
                    application: fixture.fixture.stores.application(),
                    phase: PublicationSealPhase::BeforeCommit,
                },
            )
        },
        || {},
    )
    .err()
    .context("sealed Entry sink acknowledged")?;
    let inspect = || {
        fixture
            .fixture
            ._buffers
            .try_with_retained_apply_report(|report| {
                let RetainedApplyReport::Ordinary(report) = report else {
                    panic!("ordinary original");
                };
                let O::Error(original) = report.sink else {
                    panic!("exact access refusal");
                };
                assert_eq!(
                    original.root_cause().to_string(),
                    "tenant is sealed: key-access lease unavailable or expired"
                );
                assert!(report.response.is_some());
                assert!(report.violation.is_none());
                assert!(matches!(report.action, O::Returned));
                assert!(matches!(report.backend, O::Returned));
                assert!(matches!(report.finish, O::Returned));
                (
                    std::ptr::from_ref::<dyn std::error::Error + Send + Sync>(original.as_ref())
                        as *const () as usize,
                    report.response.unwrap().data.as_ptr() as usize,
                )
            })
            .unwrap()
            .unwrap()
    };
    let exact = inspect();
    assert_eq!(
        fixture.fixture.roots.gate.lock().unwrap().next,
        before,
        "unentered refusal prepared a source"
    );
    drop(returned);
    fixture.engine.seal();
    require_positive_drain(fixture.fixture._buffers.drain_startup().await);
    assert_eq!(inspect(), exact);
    let next = fixture
        .apply(&input, || panic!("closed original reentered finish"))
        .err()
        .context("failed apply owner reset")?;
    assert_eq!(inspect(), exact);
    drop(next);
    drop(input);
    drop(fixture.engine);
    require_positive_drain(
        fixture
            .fixture
            .storage
            .admission
            .drain_snapshot_startups()
            .await,
    );
    fixture.fixture.stores.shutdown().await?;
    fixture.fixture.node.shutdown().await?;
    Ok(())
}

#[derive(Clone, Copy)]
enum PublicationSealPhase {
    BeforeCommit,
    AfterCommit,
}
struct SealAtPublication<'a> {
    actual: &'a mut dyn kasumi_raft::ApplyPublisher,
    application: &'a kasumi_store::TenantStore,
    phase: PublicationSealPhase,
}
struct SealAtPublicationAction<'a> {
    actual: &'a mut dyn kasumi_raft::CompletionAction,
    application: &'a kasumi_store::TenantStore,
    phase: PublicationSealPhase,
}
impl kasumi_raft::CompletionAction for SealAtPublicationAction<'_> {
    fn run(
        &mut self,
        invocation: &kasumi_raft::CompletionInvocation<'_>,
        publisher: &mut dyn kasumi_raft::ApplyPublisher,
    ) -> std::result::Result<(), kasumi_store::ScratchOperationFailure> {
        self.actual.run(
            invocation,
            &mut SealAtPublication {
                actual: publisher,
                application: self.application,
                phase: self.phase,
            },
        )
    }
}
impl kasumi_raft::ApplyPublisher for SealAtPublication<'_> {
    fn with_completion(
        &mut self,
        expected: &kasumi_raft::CompletionIdentity,
        action: &mut dyn kasumi_raft::CompletionAction,
    ) -> std::result::Result<(), kasumi_raft::CompletionCallError> {
        self.actual.with_completion(
            expected,
            &mut SealAtPublicationAction {
                actual: action,
                application: self.application,
                phase: self.phase,
            },
        )
    }
    fn commit(
        &mut self,
        response: AppliedResponse,
        writes: &[kasumi_store::WriteOp],
    ) -> std::result::Result<(), kasumi_raft::PublishCallError> {
        self.actual.commit(response, writes)
    }
    fn commit_with_selection<'call>(
        &mut self,
        response: AppliedResponse,
        writes: &[kasumi_store::WriteOp],
        preparer: &mut dyn kasumi_raft::SelectionPreparer,
        challenge: kasumi_raft::PublicationChallenge<'call>,
    ) -> std::result::Result<
        kasumi_raft::JointPublicationReceipt<'call>,
        kasumi_raft::PublishCallError,
    > {
        if matches!(self.phase, PublicationSealPhase::BeforeCommit) {
            // Acquisition has passed the original Store fence. Refuse at the
            // actual sink before it can enter a planner or native preparation.
            self.application.seal();
        }
        let receipt = self
            .actual
            .commit_with_selection(response, writes, preparer, challenge)?;
        if matches!(self.phase, PublicationSealPhase::AfterCommit) {
            // The real paired commit returned; expire precisely before capture
            // of its prequeued source, preserving the exact receipt and cursor.
            self.application.seal();
        }
        Ok(receipt)
    }
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_exact_capture_error_retires_reader_and_keeps_original_credit()
-> crate::test_fixture_failure::FixtureResult<()> {
    use super::super::capture_access_test_hook::{Arm, Mode};
    use kasumi_raft::{ApplyObservationRef as O, RetainedApplyReport};
    for late in [None, Some(Mode::Bare), Some(Mode::OwningContext)] {
        let fixture = OrdinaryFixture::new().await?;
        let input = fixture.input(Operation::SetPolicy(policy()))?;
        let previous = fixture.engine.generation()?;
        let hook = late.map(Arm::new);
        let returned = kasumi_raft::with_application_publisher_bound_for_test(
            &fixture.fixture._buffers,
            &fixture.fixture.stores,
            &input.position,
            |publisher| {
                if late.is_some() {
                    fixture.engine.apply_with_publisher(
                        &input.position,
                        AppliedInput::Command(&input.bytes),
                        publisher,
                    )
                } else {
                    fixture.engine.apply_with_publisher(
                        &input.position,
                        AppliedInput::Command(&input.bytes),
                        &mut SealAtPublication {
                            actual: publisher,
                            application: fixture.fixture.stores.application(),
                            phase: PublicationSealPhase::AfterCommit,
                        },
                    )
                }
            },
        )
        .err()
        .context("failed post-publication capture acknowledged")?;
        let inspect = || {
            fixture
                .fixture
                ._buffers
                .try_with_retained_apply_report(|report| {
                    let RetainedApplyReport::Ordinary(report) = report else {
                        panic!("ordinary original");
                    };
                    assert!(matches!(report.sink, O::Returned));
                    let O::Error(original) = report.action else {
                        panic!("original capture failure");
                    };
                    let outer: &(dyn std::error::Error + Send + Sync) = original.as_ref();
                    let source = outer
                        .downcast_ref::<SourceFailure>()
                        .expect("exact outer recorded capture owner");
                    assert_eq!(
                        super::super::captured_key_access_denied(original).is_some(),
                        late != Some(Mode::OwningContext),
                    );
                    let selection = source
                        .owner
                        .original
                        .downcast_ref::<SelectionFailure<Workspace>>();
                    assert_eq!(selection.is_some(), late.is_some());
                    assert_eq!(
                        source
                            .original()
                            .downcast_ref::<SelectionFailure<Workspace>>()
                            .is_some(),
                        late == Some(Mode::Bare),
                    );
                    let selection_addresses = selection.map(|selection| {
                        // Borrow only the known whole producer slot; the owning
                        // context never supplies diagnostic authority.
                        let denial: &(dyn std::error::Error + Send + Sync) =
                            selection.original_error().as_ref();
                        let denial = denial
                            .downcast_ref::<kasumi_store::KeyAccessDenied>()
                            .unwrap();
                        (
                            std::ptr::from_ref(selection) as usize,
                            std::ptr::from_ref(denial) as usize,
                        )
                    });
                    if let Some(hook) = &hook {
                        let observed = hook.observation();
                        assert_eq!(
                            selection_addresses,
                            observed.selection_address.zip(observed.denial_address)
                        );
                        let reader = observed
                            .reader
                            .expect("original queued reader really began");
                        assert!(
                            kasumi_store::RegisteredNodeRead::retained(
                                fixture.fixture.node.persistent_disk().memory().clone(),
                                reader,
                            )
                            .is_none()
                        );
                    }
                    assert_eq!(
                        original.root_cause().to_string(),
                        "tenant is sealed: key-access lease unavailable or expired"
                    );
                    assert!(report.response.is_some());
                    assert!(report.violation.is_none());
                    assert!(matches!(report.backend, O::Returned));
                    assert!(matches!(report.finish, O::Returned));
                    (
                        std::ptr::from_ref::<dyn std::error::Error + Send + Sync>(original.as_ref())
                            as *const () as usize,
                        std::ptr::from_ref(source.owner.as_ref()) as usize,
                        source.owner.credit_address(),
                        report.response.unwrap().data.as_ptr() as usize,
                        selection_addresses,
                    )
                })
                .unwrap()
                .unwrap()
        };
        let exact = inspect();
        fixture
            .fixture
            ._buffers
            .try_with_retained_apply_report(|report| {
                let RetainedApplyReport::Ordinary(report) = report else {
                    panic!("ordinary original");
                };
                assert!(!report.custody_guards.action_error_retired);
                let O::Error(original) = report.action else {
                    panic!("original capture failure");
                };
                let outer: &(dyn std::error::Error + Send + Sync) = original.as_ref();
                let source = outer.downcast_ref::<SourceFailure>().unwrap();
                // This owns the same real failure/credit, but an outer context must
                // not supply the private captured-owner diagnostic through anyhow.
                let wrapped = anyhow::Error::new(source.clone()).context("owned source context");
                assert!(wrapped.downcast_ref::<SourceFailure>().is_some());
                assert!(super::super::captured_key_access_denied(&wrapped).is_none());
            })
            .unwrap()
            .unwrap();
        let held = fixture.fixture.roots.completion_snapshot_for_test();
        let cell_id = held.preparation_cell.expect("actual failed capture cell");
        assert!(
            !fixture
                .fixture
                .roots
                .gate
                .lock()
                .unwrap()
                .cells
                .contains_key(&cell_id),
            "positively retired capture remained in the source census"
        );
        assert!(held.selected_cell.is_none());
        // Fill remaining ordinary bytes after the exact native work retired. Drain
        // must consume existing owners, without acquiring replacement funding.
        let filler = fixture.fixture.storage.admission.reserve_resident(
            fixture.fixture.budget - fixture.fixture.storage.admission.snapshot().reserved_bytes,
        )?;
        let filled = fixture.fixture.storage.admission.snapshot();
        drop(returned);
        fixture.engine.seal();
        drop(previous);
        require_positive_drain(fixture.fixture._buffers.drain_startup().await);
        fixture
            .fixture
            ._buffers
            .try_with_retained_apply_report(|report| {
                let RetainedApplyReport::Ordinary(report) = report else {
                    panic!("ordinary original");
                };
                assert!(report.custody_guards.action_error_retired);
            })
            .unwrap()
            .unwrap();
        assert_eq!(
            inspect(),
            exact,
            "original allocation or grant was reconstructed"
        );
        let settled = fixture.fixture.roots.completion_snapshot_for_test();
        assert!(
            settled.preparation_cell.is_none()
                && settled.selected_cell.is_none()
                && settled.retirement_witness.is_none()
        );
        assert!(fixture.fixture.roots.is_drained());
        assert!(
            fixture.fixture.storage.admission.snapshot().reserved_bytes <= filled.reserved_bytes
        );
        let refused = fixture
            .apply(&input, || panic!("failed source owner reentered"))
            .err()
            .context("failed capture owner reset")?;
        assert_eq!(inspect(), exact);
        drop(refused);
        drop(filler);
        drop(input);
        drop(fixture.engine);
        require_positive_drain(
            fixture
                .fixture
                .storage
                .admission
                .drain_snapshot_startups()
                .await,
        );
        fixture.fixture.stores.shutdown().await?;
        fixture.fixture.node.shutdown().await?;
    }
    Ok(())
}

#[derive(Debug)]
struct FinishPanic;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_outer_finish_panic_retains_original_response_after_facade_seal()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = OrdinaryFixture::new().await?;
    let create = fixture.input(Operation::CreateCollection(definition()))?;
    fixture.apply(&create, || {})?;
    let body = json!({"proof": "ab".repeat(8192), "committed": true});
    let input = fixture.input(put("unknown-proof", body.clone(), Precondition::Absent))?;
    let original = Arc::new(FinishPanic);
    let mut witness = None;
    let failure = match fixture.apply(&input, || {
        // Verify the actual ordinary commit installed compact storage and its
        // complete proof before the subsequent finish loses acknowledgment.
        let generation = fixture.engine.generation().unwrap();
        let row = &generation.state.collections["docs"].documents["row"];
        assert!(matches!(
            row.as_ref(),
            kasumi_types::DocumentSlot::Stored(_) | kasumi_types::DocumentSlot::Located(_)
        ));
        let loaded = row
            .load_owned_at("docs", "row", generation.document_resolver())
            .unwrap();
        assert_eq!(loaded.body, body);
        assert_eq!(loaded.version, generation.state.revision);
        drop(loaded);
        drop(generation);
        let cell = selected(&fixture, &input, GENERATION_HANDLES + 1);
        fixture.engine.seal();
        assert_eq!(cell.handles.load(Ordering::Acquire), 1);
        assert!(!cell.state.lock().unwrap().closed);
        witness = Some(cell);
        std::panic::panic_any(original.clone());
    }) {
        Err(error) => error,
        Ok(_) => panic!("real after-backend unwind acknowledged"),
    };
    let witness = witness.expect("actual selected source reached outer finish");
    let inspect = || {
        fixture
            .fixture
            ._buffers
            .try_with_retained_apply_report(|report| {
                let kasumi_raft::RetainedApplyReport::Ordinary(report) = report else {
                    panic!("ordinary failure reduced to a single-error diagnostic")
                };
                assert!(matches!(
                    report.sink,
                    kasumi_raft::ApplyObservationRef::Returned
                ));
                assert!(matches!(
                    report.action,
                    kasumi_raft::ApplyObservationRef::Returned
                ));
                assert!(matches!(
                    report.backend,
                    kasumi_raft::ApplyObservationRef::Returned
                ));
                let kasumi_raft::ApplyObservationRef::Unwound(payload) = report.finish else {
                    panic!("actual finish unwind original absent")
                };
                assert!(Arc::ptr_eq(
                    payload.downcast_ref::<Arc<FinishPanic>>().unwrap(),
                    &original
                ));
                let response = report
                    .response
                    .expect("response must survive failed outer finish");
                let outcome: kasumi_types::Result<WriteReceipt> =
                    serde_json::from_slice(&response.data).unwrap();
                assert!(outcome.is_ok());
                (
                    report.ordinal,
                    payload as *const (dyn std::any::Any + Send) as *const () as usize,
                )
            })
            .expect("terminal report inspection busy")
            .expect("retained failure absent")
    };
    let first = inspect();
    assert_eq!(inspect(), first);
    assert!(witness.position.get().is_some());
    drop(failure);
    assert_eq!(inspect(), first);
    drop(witness);
    drop(input);
    drop(create);
    drop(original);
    // Terminal originals have no acknowledgment/disposal protocol in this cut.
    // Keep the real TempDir with its enrolled native/census custody; this does
    // not assert clean shutdown or reset the failed completion for another apply.
    std::mem::forget(fixture);
    Ok(())
}

// Preconstructed, bounded fixture gate; it pauses a real checkpoint and then
// returns its original failure. It cannot certify success or create a source.
pub(crate) struct CompletionPause {
    entered:
        Mutex<Option<tokio::sync::oneshot::Sender<super::super::completion::CompletionSnapshot>>>,
    release: Mutex<std::sync::mpsc::Receiver<()>>,
    original: Mutex<Option<anyhow::Error>>,
}
struct ReleasePause(Option<std::sync::mpsc::SyncSender<()>>);
impl Drop for ReleasePause {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            let _ = release.try_send(());
        }
    }
}
impl CompletionPause {
    fn new(
        original: anyhow::Error,
    ) -> (
        Arc<Self>,
        tokio::sync::oneshot::Receiver<super::super::completion::CompletionSnapshot>,
        ReleasePause,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::sync_channel(1);
        (
            Arc::new(Self {
                entered: Mutex::new(Some(entered)),
                release: Mutex::new(blocked),
                original: Mutex::new(Some(original)),
            }),
            observed,
            ReleasePause(Some(release)),
        )
    }
    pub(crate) fn wait(
        &self,
        snapshot: super::super::completion::CompletionSnapshot,
    ) -> Result<()> {
        let entered = self
            .entered
            .lock()
            .unwrap()
            .take()
            .expect("checkpoint entered once");
        let _ = entered.send(snapshot);
        self.release
            .lock()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("fixture did not release actual completion checkpoint");
        Err(self
            .original
            .lock()
            .unwrap()
            .take()
            .expect("actual checkpoint original"))
    }
}
#[derive(Debug)]
struct CheckpointOriginal(Arc<()>);
impl std::fmt::Display for CheckpointOriginal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("actual completion checkpoint failure")
    }
}
impl std::error::Error for CheckpointOriginal {}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_cancelled_real_group_waiter_keeps_queued_source_and_original()
-> crate::test_fixture_failure::FixtureResult<()> {
    use super::super::completion::{CompletionCheckpoint, CompletionFault};
    let fixture = OrdinaryFixture::new().await?;
    let group = Arc::new(
        kasumi_raft::RaftGroup::local(
            1,
            format!(
                "selected-sources/{}",
                fixture.engine.generation()?.state.incarnation
            ),
            fixture.fixture.stores.clone(),
            fixture.engine.clone(),
            fixture.fixture._buffers.clone(),
        )
        .await?,
    );
    let input = fixture.input(Operation::SetPolicy(policy()))?;
    let original = Arc::new(());
    let (gate, reached, release) =
        CompletionPause::new(CheckpointOriginal(original.clone()).into());
    fixture.fixture.roots.arm_completion_fault_for_test(
        CompletionCheckpoint::Queued,
        CompletionFault::Pause(gate.clone()),
    );
    let writing = group.clone();
    let waiter = tokio::spawn(async move {
        writing
            .write(kasumi_raft::ApplicationProposal::generated(input.bytes))
            .await
    });
    let reached = tokio::time::timeout(std::time::Duration::from_secs(10), reached).await??;
    assert!(reached.queued_reader.is_some());
    assert!(reached.selected_cell.is_none());
    let cell_id = reached
        .preparation_cell
        .expect("actual preowned preparation");
    let cell = fixture
        .fixture
        .roots
        .gate
        .lock()
        .unwrap()
        .cells
        .get(&cell_id)
        .expect("enrolled source")
        .clone();
    assert!(cell.state.lock().unwrap().preparing);
    assert!(!cell.state.lock().unwrap().closed);
    waiter.abort();
    assert!(waiter.await.unwrap_err().is_cancelled());
    drop(group);
    let OrdinaryFixture { fixture, engine } = fixture;
    let observed_engine = Arc::downgrade(&engine);
    drop(engine);
    // The public Raft facade and its write waiter are gone while the real
    // blocking apply still owns its Engine guard and actual queued request.
    // The test's inspection alias is not claimed as a selected source owner.
    drop(release);
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let report = fixture._buffers.try_with_retained_apply_report(|report| {
                let kasumi_raft::RetainedApplyReport::Ordinary(report) = report else {
                    return false;
                };
                if !matches!(report.backend, kasumi_raft::ApplyObservationRef::Returned)
                    || !matches!(report.finish, kasumi_raft::ApplyObservationRef::Returned)
                    || !matches!(
                        report.cleanup,
                        kasumi_raft::ApplyObservationRef::Refused(
                            kasumi_raft::CompletionSettleError::Retained
                        )
                    )
                {
                    return false;
                }
                let kasumi_raft::ApplyObservationRef::Error(error) = report.sink else {
                    return false;
                };
                error
                    .downcast_ref::<CheckpointOriginal>()
                    .is_some_and(|error| Arc::ptr_eq(&error.0, &original))
            });
            if matches!(report, Ok(Some(true))) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await?;
    // This is after the actual backend and outer finish have both returned.
    // It cannot be satisfied by the former stack-only preparation lifetime.
    let held = fixture.roots.completion_snapshot_for_test();
    assert_eq!(held.ordinal, reached.ordinal);
    assert_eq!(held.preparation_cell, Some(cell_id));
    assert_eq!(held.queued_reader, reached.queued_reader);
    assert!(held.selected_cell.is_none());
    assert_eq!(held.phase, super::super::completion::Phase::Retained);
    {
        let state = cell.state.lock().unwrap();
        assert!(state.preparing);
        assert!(!state.closed && state.view.is_none());
    }
    if let Some(engine) = observed_engine.upgrade() {
        assert!(engine.application_guard_available_for_test());
        engine.seal();
    }
    assert!(
        fixture
            ._buffers
            .try_with_retained_apply_report(|report| {
                let kasumi_raft::RetainedApplyReport::Ordinary(report) = report else {
                    panic!("lost ordinary report")
                };
                let kasumi_raft::ApplyObservationRef::Error(error) = report.sink else {
                    panic!("lost queued original")
                };
                assert!(Arc::ptr_eq(
                    &error.downcast_ref::<CheckpointOriginal>().unwrap().0,
                    &original
                ));
                report.response.is_some()
            })
            .unwrap()
            .unwrap()
    );
    let retained = fixture
        .storage
        .admission
        .drain_snapshot_startups()
        .await
        .expect_err("failed delivered group disappeared from installed census");
    assert_eq!(retained.completion(), DrainCompletion::Retained);
    drop(retained);
    drop(gate);
    drop(cell);
    drop(original);
    // Delivered runtime/native disposition is intentionally retained; no claim
    // of positive group shutdown is made after dropping its public facade.
    std::mem::forget(fixture);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_bound_frozen_branch_keeps_source_without_new_preparation()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = OrdinaryFixture::new().await?;
    // Explicit branch fixture only. This sets the retired flag but preserves
    // the actual captured source; it is not an authenticated retirement proof.
    let (old, frozen) = fixture.engine.freeze_current_for_completion_test()?;
    let cell = frozen
        .application_selection
        .get()
        .expect("real selected bootstrap")
        .cell
        .clone();
    let before = fixture.fixture.roots.completion_snapshot_for_test();
    let next_source = fixture.fixture.roots.gate.lock().unwrap().next;
    let input = fixture.input(Operation::SetPolicy(policy()))?;
    let observed_commits = std::cell::Cell::new(0usize);
    let response = kasumi_raft::with_application_publisher_bound_observed_for_test(
        &fixture.fixture._buffers,
        &fixture.fixture.stores,
        &input.position,
        |publisher| {
            let mut observed = GuardObservedPublisher {
                actual: publisher,
                engine: &fixture.engine,
                commits: &observed_commits,
                thread: std::thread::current().id(),
            };
            fixture.engine.apply_with_publisher(
                &input.position,
                AppliedInput::Command(&input.bytes),
                &mut observed,
            )
        },
        || {
            assert!(fixture.engine.application_guard_available_for_test());
            assert!(Arc::ptr_eq(&frozen, &fixture.engine.generation().unwrap()));
            let completion = fixture.fixture.roots.completion_snapshot_for_test();
            assert!(completion.ordinal > before.ordinal);
            assert!(completion.preparation_cell.is_none());
            assert!(completion.queued_reader.is_none());
            assert!(completion.selected_cell.is_none());
            assert_eq!(fixture.fixture.roots.gate.lock().unwrap().next, next_source);
            // The two generations share one resolver and each retain their
            // own application selection. The frozen path adds no handle.
            assert_eq!(cell.handles.load(Ordering::Acquire), 3);
            assert!(!cell.state.lock().unwrap().closed);
        },
    )?;
    assert_eq!(observed_commits.get(), 1);
    let outcome: kasumi_types::Result<WriteReceipt> = serde_json::from_slice(&response.data)?;
    assert_eq!(outcome.unwrap_err().code, ErrorCode::Sealed);
    assert!(response.retirement.is_none());
    assert!(Arc::ptr_eq(&frozen, &fixture.engine.generation()?));
    let after = fixture.fixture.roots.completion_snapshot_for_test();
    assert!(after.preparation_cell.is_none() && after.selected_cell.is_none());
    assert_eq!(fixture.fixture.roots.gate.lock().unwrap().next, next_source);
    assert!(CellRef::ptr_eq(
        &cell,
        &fixture
            .engine
            .generation()?
            .application_selection
            .get()
            .unwrap()
            .cell
    ));
    drop(response);
    drop(input);
    drop(cell);
    drop(frozen);
    drop(old);
    fixture.close().await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_fault_checkpoints_preserve_exact_original_and_source_phase()
-> crate::test_fixture_failure::FixtureResult<()> {
    use super::super::completion::{CompletionCheckpoint as C, CompletionFault, Phase};
    for point in [
        C::BeforeQueue,
        C::Queued,
        C::Published,
        C::Captured,
        C::Installed,
        C::Visible,
    ] {
        for unwind in [false, true] {
            // Panics cover both original custodians without duplicating every
            // phase's encrypted fixture: pre-sink preparer and post-capture action.
            if unwind && !matches!(point, C::Queued | C::Captured) {
                continue;
            }
            let fixture = OrdinaryFixture::new().await?;
            let previous = fixture.engine.generation()?;
            let input = fixture.input(Operation::SetPolicy(policy()))?;
            let original = Arc::new(());
            let fault = if unwind {
                CompletionFault::Panic(Box::new(CheckpointOriginal(original.clone())))
            } else {
                CompletionFault::Error(CheckpointOriginal(original.clone()).into())
            };
            fixture
                .fixture
                .roots
                .arm_completion_fault_for_test(point, fault);
            let (namespace, key, limit) = kasumi_raft::primary_applied_cursor_read_spec_for_test();
            let before_cursor = fixture
                .fixture
                .stores
                .custody()
                .store()
                .get_bounded(namespace, key, limit)?;
            let failure = match fixture.apply(&input, || {
                if !unwind || point == C::Queued {
                    assert!(fixture.engine.application_guard_available_for_test());
                }
                let held = fixture.fixture.roots.completion_snapshot_for_test();
                assert!(held.preparation_cell.is_some(), "{point:?}");
                assert_eq!(
                    held.queued_reader.is_some(),
                    matches!(point, C::Queued | C::Published),
                    "{point:?}"
                );
                assert_eq!(
                    held.selected_cell.is_some(),
                    matches!(point, C::Captured | C::Installed | C::Visible),
                    "{point:?}"
                );
            }) {
                Err(error) => error,
                Ok(_) => panic!("faulted actual ordinary invocation acknowledged"),
            };
            let inspect = || {
                fixture
                    .fixture
                    ._buffers
                    .try_with_retained_apply_report(|report| {
                        let kasumi_raft::RetainedApplyReport::Ordinary(report) = report else {
                            panic!("lost ordinary report")
                        };
                        assert!(report.response.is_some());
                        assert!(matches!(
                            report.backend,
                            kasumi_raft::ApplyObservationRef::Returned
                        ));
                        assert!(matches!(
                            report.finish,
                            kasumi_raft::ApplyObservationRef::Returned
                        ));
                        assert!(matches!(
                            report.cleanup,
                            kasumi_raft::ApplyObservationRef::Refused(
                                kasumi_raft::CompletionSettleError::Retained
                            )
                        ));
                        let observation = if matches!(point, C::BeforeQueue | C::Queued) {
                            assert!(matches!(
                                report.action,
                                kasumi_raft::ApplyObservationRef::Returned
                            ));
                            report.sink
                        } else {
                            assert!(matches!(
                                report.sink,
                                kasumi_raft::ApplyObservationRef::Returned
                            ));
                            report.action
                        };
                        let address = match observation {
                            kasumi_raft::ApplyObservationRef::Error(error) if !unwind => {
                                let saved = error.downcast_ref::<CheckpointOriginal>().unwrap();
                                assert!(Arc::ptr_eq(&saved.0, &original));
                                saved as *const CheckpointOriginal as usize
                            }
                            kasumi_raft::ApplyObservationRef::Unwound(payload) if unwind => {
                                let saved = payload.downcast_ref::<CheckpointOriginal>().unwrap();
                                assert!(Arc::ptr_eq(&saved.0, &original));
                                saved as *const CheckpointOriginal as usize
                            }
                            _ => panic!("wrong original phase at {point:?}, unwind={unwind}"),
                        };
                        (report.ordinal, address)
                    })
                    .unwrap()
                    .unwrap()
            };
            let original_address = inspect();
            drop(failure);
            assert_eq!(inspect(), original_address);
            let next_source = fixture.fixture.roots.gate.lock().unwrap().next;
            let refused =
                match fixture.apply(&input, || panic!("failed owner reentered backend finish")) {
                    Err(error) => error,
                    Ok(_) => panic!("terminal ordinary owner reset"),
                };
            assert_eq!(fixture.fixture.roots.gate.lock().unwrap().next, next_source);
            assert_eq!(inspect(), original_address);
            drop(refused);
            let held = fixture.fixture.roots.completion_snapshot_for_test();
            if !unwind {
                assert_eq!(held.phase, Phase::Retained);
            }
            let cell = fixture
                .fixture
                .roots
                .gate
                .lock()
                .unwrap()
                .cells
                .get(&held.preparation_cell.unwrap())
                .unwrap()
                .clone();
            {
                let state = cell.state.lock().unwrap();
                let captured = matches!(point, C::Captured | C::Installed | C::Visible);
                assert_eq!(state.preparing, !captured);
                assert_eq!(state.view.is_some(), captured);
                assert!(!state.closed);
                assert_eq!(
                    cell.handles.load(Ordering::Acquire),
                    match point {
                        C::Visible => GENERATION_HANDLES + 1,
                        C::Captured | C::Installed => 1,
                        C::BeforeQueue | C::Queued | C::Published => 0,
                    }
                );
            }
            let after_cursor = fixture
                .fixture
                .stores
                .custody()
                .store()
                .get_bounded(namespace, key, limit)?;
            let committed = !matches!(point, C::BeforeQueue | C::Queued);
            assert_eq!(
                after_cursor != before_cursor,
                committed,
                "actual cursor at {point:?}"
            );
            let current = fixture.engine.generation()?;
            assert_eq!(Arc::ptr_eq(&previous, &current), point != C::Visible);
            drop(current);
            drop(previous);
            drop(cell);
            drop(before_cursor);
            drop(after_cursor);
            drop(input);
            drop(original);
            // Terminal originals are intentionally retained; no acknowledgment
            // or clean teardown is claimed by this failure-only fixture.
            std::mem::forget(fixture);
        }
    }
    Ok(())
}

#[derive(Default)]
struct CompletionWake(AtomicUsize);
impl std::task::Wake for CompletionWake {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_drain_registers_before_busy_and_wakes_after_real_guard_release()
-> crate::test_fixture_failure::FixtureResult<()> {
    use kasumi_raft::CompletionCustody;
    let fixture = Fixture::new().await?;
    let owner = fixture.roots.completion()?.clone();
    let wake = Arc::new(CompletionWake::default());
    let waker = Waker::from(wake.clone());
    let mut cx = Context::from_waker(&waker);
    fixture.roots.with_completion_state_held_for_test(|| {
        assert!(owner.poll_drain(&mut cx).is_pending());
        assert!(!owner.is_drained());
        assert_eq!(wake.0.load(Ordering::Acquire), 0);
    });
    assert_eq!(wake.0.load(Ordering::Acquire), 1);
    assert!(matches!(owner.poll_drain(&mut cx), Poll::Ready(Ok(()))));
    assert!(owner.is_drained());
    drop(owner);
    drop(waker);
    drop(wake);
    fixture.close().await
}

// Pure observation around the actual publisher/action. Both layers forward
// the same invocation and challenge, and every result comes from the real sink.
struct GuardObservedPublisher<'a> {
    actual: &'a mut dyn kasumi_raft::ApplyPublisher,
    engine: &'a TenantEngine,
    commits: &'a std::cell::Cell<usize>,
    thread: std::thread::ThreadId,
}
struct GuardObservedAction<'a> {
    actual: &'a mut dyn kasumi_raft::CompletionAction,
    engine: &'a TenantEngine,
    commits: &'a std::cell::Cell<usize>,
    thread: std::thread::ThreadId,
}
impl kasumi_raft::CompletionAction for GuardObservedAction<'_> {
    fn run(
        &mut self,
        invocation: &kasumi_raft::CompletionInvocation<'_>,
        publisher: &mut dyn kasumi_raft::ApplyPublisher,
    ) -> std::result::Result<(), kasumi_store::ScratchOperationFailure> {
        assert_eq!(std::thread::current().id(), self.thread);
        self.actual.run(
            invocation,
            &mut GuardObservedPublisher {
                actual: publisher,
                engine: self.engine,
                commits: self.commits,
                thread: self.thread,
            },
        )
    }
}
impl kasumi_raft::ApplyPublisher for GuardObservedPublisher<'_> {
    fn with_completion(
        &mut self,
        expected: &kasumi_raft::CompletionIdentity,
        action: &mut dyn kasumi_raft::CompletionAction,
    ) -> std::result::Result<(), kasumi_raft::CompletionCallError> {
        self.actual.with_completion(
            expected,
            &mut GuardObservedAction {
                actual: action,
                engine: self.engine,
                commits: self.commits,
                thread: self.thread,
            },
        )
    }
    fn commit(
        &mut self,
        response: AppliedResponse,
        writes: &[kasumi_store::WriteOp],
    ) -> std::result::Result<(), kasumi_raft::PublishCallError> {
        assert_eq!(std::thread::current().id(), self.thread);
        assert!(!self.engine.application_guard_available_for_test());
        self.commits.set(self.commits.get() + 1);
        self.actual.commit(response, writes)
    }
    fn commit_with_selection<'call>(
        &mut self,
        response: AppliedResponse,
        writes: &[kasumi_store::WriteOp],
        preparer: &mut dyn kasumi_raft::SelectionPreparer,
        challenge: kasumi_raft::PublicationChallenge<'call>,
    ) -> std::result::Result<
        kasumi_raft::JointPublicationReceipt<'call>,
        kasumi_raft::PublishCallError,
    > {
        self.actual
            .commit_with_selection(response, writes, preparer, challenge)
    }
}

#[derive(Debug)]
struct CaptureWakeOriginal;
struct CaptureWake {
    roots: SourceRootsRef,
    cell: Mutex<Option<CellRef>>,
    original: Arc<CaptureWakeOriginal>,
    completion_wake: Option<Arc<CompletionUnwindWake>>,
}
impl std::task::Wake for CaptureWake {
    fn wake(self: Arc<Self>) {
        let cell = self.roots.gate.lock().unwrap().latest.upgrade().unwrap();
        assert_eq!(cell.handles.load(Ordering::Acquire), 1);
        assert!(!cell.state.lock().unwrap().preparing);
        assert!(self.cell.lock().unwrap().replace(cell).is_none());
        if let Some(wake) = &self.completion_wake {
            use kasumi_raft::CompletionCustody;
            let waker = Waker::from(wake.clone());
            assert!(
                self.roots
                    .completion()
                    .unwrap()
                    .poll_drain(&mut Context::from_waker(&waker))
                    .is_pending()
            );
        }
        std::panic::panic_any(self.original.clone());
    }
}
#[derive(Debug)]
struct CompletionWakeOriginal;
struct CompletionUnwindWake {
    original: Arc<CompletionWakeOriginal>,
    calls: AtomicUsize,
}
impl std::task::Wake for CompletionUnwindWake {
    fn wake(self: Arc<Self>) {
        self.calls.fetch_add(1, Ordering::AcqRel);
        std::panic::panic_any(self.original.clone());
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn ordinary_completion_capture_wake_unwind_retires_the_actual_counted_handle()
-> crate::test_fixture_failure::FixtureResult<()> {
    for unwind_completion_wake in [false, true] {
        let fixture = OrdinaryFixture::new().await?;
        let input = fixture.input(Operation::SetPolicy(policy()))?;
        let original = Arc::new(CaptureWakeOriginal);
        let second_original = Arc::new(CompletionWakeOriginal);
        let completion_wake = Arc::new(CompletionUnwindWake {
            original: second_original.clone(),
            calls: AtomicUsize::new(0),
        });
        let wake = Arc::new(CaptureWake {
            roots: fixture.fixture.roots.clone(),
            cell: Mutex::new(None),
            original: original.clone(),
            completion_wake: unwind_completion_wake.then(|| completion_wake.clone()),
        });
        // Fixture-only enrollment in the actual source waiter slot. Calling public
        // poll_drain here would seal preparation before the capture under test.
        // The callback cannot fabricate a selected owner or publication outcome.
        assert!(
            fixture
                .fixture
                .roots
                .gate
                .lock()
                .unwrap()
                .waiter
                .replace(Waker::from(wake.clone()))
                .is_none()
        );
        let failure = match fixture.apply(&input, || {}) {
            Err(error) => error,
            Ok(_) => panic!("real capture wake panic acknowledged"),
        };
        let cell = wake
            .cell
            .lock()
            .unwrap()
            .take()
            .expect("actual finish_capture wake");
        assert_eq!(
            cell.handles.load(Ordering::Acquire),
            0,
            "unwinding must drop a real SelectedApplication"
        );
        {
            let state = cell.state.lock().unwrap();
            assert!(!state.preparing && !state.closing);
            assert!(state.closed && state.view.is_none());
        }
        assert!(
            !fixture
                .fixture
                .roots
                .gate
                .lock()
                .unwrap()
                .cells
                .contains_key(&cell.id)
        );
        let held = fixture.fixture.roots.completion_snapshot_for_test();
        assert_eq!(held.preparation_cell, Some(cell.id));
        assert!(held.selected_cell.is_none());
        let inspect = || {
            fixture
                .fixture
                ._buffers
                .try_with_retained_apply_report(|report| {
                    let kasumi_raft::RetainedApplyReport::Ordinary(report) = report else {
                        panic!("lost capture unwind report")
                    };
                    assert!(matches!(
                        report.sink,
                        kasumi_raft::ApplyObservationRef::Returned
                    ));
                    assert!(matches!(
                        report.backend,
                        kasumi_raft::ApplyObservationRef::Returned
                    ));
                    assert!(matches!(
                        report.finish,
                        kasumi_raft::ApplyObservationRef::Returned
                    ));
                    let kasumi_raft::ApplyObservationRef::Unwound(payload) = report.action else {
                        panic!("lost actual wake payload")
                    };
                    let saved = payload.downcast_ref::<Arc<CaptureWakeOriginal>>().unwrap();
                    assert!(Arc::ptr_eq(saved, &original));
                    (
                        report.ordinal,
                        saved as *const Arc<CaptureWakeOriginal> as usize,
                    )
                })
                .unwrap()
                .unwrap()
        };
        let address = inspect();
        drop(failure);
        assert_eq!(inspect(), address);
        fixture
            .fixture
            .roots
            .with_completion_wake_panic_for_test(|saved| {
                if unwind_completion_wake {
                    assert!(Arc::ptr_eq(
                        saved
                            .unwrap()
                            .downcast_ref::<Arc<CompletionWakeOriginal>>()
                            .unwrap(),
                        &second_original
                    ));
                } else {
                    assert!(saved.is_none());
                }
            });
        if unwind_completion_wake {
            use kasumi_raft::CompletionCustody;
            assert_eq!(completion_wake.calls.load(Ordering::Acquire), 1);
            let owner = fixture.fixture.roots.completion()?;
            let retry_waker = Waker::from(completion_wake.clone());
            assert!(matches!(
                owner.poll_drain(&mut Context::from_waker(&retry_waker)),
                Poll::Ready(Err(kasumi_raft::CompletionSettleError::Retained))
            ));
            assert!(!owner.is_drained());
            assert_eq!(completion_wake.calls.load(Ordering::Acquire), 1);
            assert_eq!(inspect(), address);
        }
        drop(cell);
        drop(wake);
        drop(original);
        drop(input);
        std::mem::forget(fixture);
    }
    Ok(())
}

#[path = "application_source_committed_admission_tests.rs"]
mod committed_admission_tests;

#[path = "application_source_receipt_publication_tests.rs"]
mod receipt_publication_tests;
