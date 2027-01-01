//! Concrete installed Control and issuer channels. No caller-supplied signed DTO
//! can stand in for the current Control quorum observation used here.
use crate::{
    runtime::{parse_certificate_pin, read_bounded},
    serving_runtime::{CredentialSource, RuntimeLease, ServingAuthorityConfig},
};
use anyhow::{Context, Result, ensure};
use kasumi_client::{
    KasumiAuthorityPool, KasumiClientConfig, KasumiLifecyclePool, KasumiRecoveryPool,
};
use kasumi_engine::{
    InitialDispatchReservation, TargetJournal, TargetLifecycleInvocation, TargetOperation,
    TargetOperationScope, TargetRequestAdmission,
};
use kasumi_serving::{
    AuthorityTrust, ControlTrust, LeaseDiscovery, LifecycleBoot, LifecycleGate, NodeIdentity,
    VerifiedControlIntent,
};
use kasumi_types::{
    Action, LifecyclePhase, RecoveryPhaseRequest, RequestContext, TargetInitialDispatchIdentity,
    TargetRuntimeRequest,
};
#[cfg(test)]
use std::sync::atomic::AtomicU64;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;
use zeroize::Zeroizing;

fn phase_drain_due(
    credential_remaining: Duration,
    grant_remaining: Duration,
    lifetime: Duration,
) -> bool {
    const RESERVE: Duration = Duration::from_secs(10);
    // A healthy grant normally renews after a third of its lifetime. Keep
    // the final quarter for drain if renewal stops before the credential ends.
    credential_remaining <= RESERVE || grant_remaining <= RESERVE.min(lifetime / 4)
}

fn phase_observation_error(error: kasumi_client::ClientError) -> anyhow::Error {
    if error.is_inactive_target_callback() {
        // Every installed member answered this read. No target effect was
        // issued and this response establishes no historical authority.
        kasumi_types::Error::new(
            kasumi_types::ErrorCode::Unavailable,
            "no active Control dispatch for this target status",
        )
        .into()
    } else {
        error.into()
    }
}

/// Fresh installed-Control authorization for one still-unresolved exact
/// initial packet. Retained rows and caller-supplied originals are not inputs.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn observe_initial_dispatch_from_control(
    configured: &super::target_runtime_config::TargetRecoveryConfig,
    reader_context: &RequestContext,
    reader_bearer: &Zeroizing<String>,
    request: &TargetRuntimeRequest,
    identity: &TargetInitialDispatchIdentity,
    target_incarnation: Uuid,
    admission: &TargetRequestAdmission,
    #[cfg(test)] marked_read_count: &AtomicU64,
) -> Result<(VerifiedControlIntent, kasumi_types::RecoveryPhaseRecord)> {
    admission.require_context(reader_context)?;
    reader_context.authorization.check_live()?;
    reader_context
        .authorization
        .require_control(&configured.control_root.control_incarnation.to_string())?;
    ensure!(
        reader_context.tenant == "__kasumi_control"
            && reader_context.scopes.contains(&Action::Admin),
        "current installed Control Admin required"
    );
    identity.validate_for(configured.node.node_id, request)?;

    let connections = configured.control_connections()?;
    let trust = ControlTrust::install(configured.control_root.clone())?;
    let credential = reader_bearer.clone();
    let mut control = KasumiLifecyclePool::new(
        connections.clone(),
        trust,
        Arc::new(move || Ok(credential.clone())),
    )?;
    let original = admission
        .run(async {
            control
                .observe_intent(request.command_id, admission.remaining_response()?)
                .await
                .map_err(phase_observation_error)
        })
        .await?;
    let intent = &original.observation().intent;
    ensure!(
        intent.request.target_incarnation == target_incarnation
            && intent.request.tenant == request.tenant,
        "historical target generation differs from signed Control intent"
    );
    let committed_node = intent
        .request
        .target_nodes
        .get(&configured.node.node_id)
        .context("historical target node absent from signed Control intent")?;
    ensure!(
        committed_node.node_id == configured.node.node_id
            && committed_node.verifier == configured.node.verifier
            && committed_node.principal == configured.node.principal
            && committed_node.certificate_sha256 == configured.node.certificate_sha256,
        "historical signed Control intent differs from installed target"
    );

    let credential = reader_bearer.clone();
    let mut recovery =
        KasumiRecoveryPool::new(connections, Arc::new(move || Ok(credential.clone())))?;
    let marked = admission
        .run(async {
            recovery
                .read_phase(
                    &RecoveryPhaseRequest {
                        operation_id: identity.operation_id,
                        phase_id: identity.phase_id,
                    },
                    admission.remaining_response()?,
                )
                .await
                .map_err(phase_observation_error)
        })
        .await?;
    identity.validate_marked_phase(
        &configured.control_root,
        configured.node.node_id,
        request,
        intent,
        &marked,
    )?;
    admission.check()?;
    #[cfg(test)]
    marked_read_count.fetch_add(1, Ordering::AcqRel);
    Ok((original, marked))
}

pub(crate) struct RuntimeTargetPhase {
    // Admission is monotonic even while live capabilities remain for Raft drain.
    admission_sealed: AtomicBool,
    scope: Arc<TargetOperationScope>,
    serving: Option<Arc<RuntimeLease>>,
    control: AsyncMutex<KasumiLifecyclePool>,
    original: VerifiedControlIntent,
    authority: AsyncMutex<KasumiAuthorityPool>,
    authority_admin: AsyncMutex<KasumiAuthorityPool>,
    boot: LifecycleBoot,
    renewal: Arc<crate::runtime_worker::RuntimeWorker>,
    drain_report: AsyncMutex<kasumi_types::drain::DrainReport>,
}
enum ObservationBudget<'a> {
    Admission(&'a TargetRequestAdmission),
    Operation(&'a TargetOperation),
    Renewal(&'a LifecycleGate),
}
impl ObservationBudget<'_> {
    fn remaining(&self) -> Result<Duration> {
        Ok(match self {
            Self::Admission(admission) => admission.remaining_response()?,
            Self::Operation(operation) => operation.remaining_response()?,
            Self::Renewal(gate) => gate.remaining()?,
        })
    }

    async fn observe(
        &self,
        control: &mut KasumiLifecyclePool,
        original: &VerifiedControlIntent,
    ) -> Result<VerifiedControlIntent> {
        let remaining = self.remaining()?;
        let command_id = original.observation().intent.request.command_id;
        match self {
            Self::Admission(_) => observe_request(control, command_id, remaining).await,
            Self::Operation(_) => observe_operation(control, original, remaining).await,
            Self::Renewal(_) => Ok(control.observe_intent(command_id, remaining).await?),
        }
    }
}

/// Only a concrete installed ObservePhase read can construct this diagnostic.
/// The pool must receive an inactive reply from every member in a single pass.
/// A closed callback gives no authority and says nothing about the effect.
#[derive(Debug)]
pub(crate) struct InactiveTargetCallback {
    operation: Option<OperationObservation>,
}

#[derive(Debug)]
struct OperationObservation {
    phase: LifecyclePhase,
    #[cfg(test)]
    command_id: Uuid,
}

impl std::fmt::Display for InactiveTargetCallback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.operation {
            Some(operation) => write!(
                f,
                "no active Control callback for target {:?} revalidation",
                operation.phase
            ),
            None => f.write_str("no active Control callback for target request validation"),
        }
    }
}

impl std::error::Error for InactiveTargetCallback {}

impl InactiveTargetCallback {
    #[cfg(test)]
    pub(crate) fn operation(&self) -> Option<(LifecyclePhase, Uuid)> {
        self.operation.as_ref().map(|op| (op.phase, op.command_id))
    }

    fn request_error(error: kasumi_client::ClientError) -> anyhow::Error {
        if error.is_canonical_inactive_target_callback() {
            Self { operation: None }.into()
        } else {
            error.into()
        }
    }
}

pub(crate) async fn observe_operation(
    control: &mut KasumiLifecyclePool,
    original: &VerifiedControlIntent,
    remaining: Duration,
) -> Result<VerifiedControlIntent> {
    let request = &original.observation().intent.request;
    let error = match control.observe_intent(request.command_id, remaining).await {
        Ok(current) => return Ok(current),
        Err(error) => error,
    };
    if error.is_canonical_inactive_target_callback() {
        return Err(InactiveTargetCallback {
            operation: Some(OperationObservation {
                phase: request.phase,
                #[cfg(test)]
                command_id: request.command_id,
            }),
        }
        .into());
    }
    Err(error.into())
}

// Both acquisition and initial membership inspection use the request budget.
// Do not infer an operation phase from an unverified request, or a safe retry
// from the absence of a callback. Inspection may run after local acceptance.
pub(crate) async fn observe_request(
    control: &mut KasumiLifecyclePool,
    command_id: Uuid,
    remaining: Duration,
) -> Result<VerifiedControlIntent> {
    control
        .observe_intent(command_id, remaining)
        .await
        .map_err(InactiveTargetCallback::request_error)
}

pub(crate) async fn read_request_phase(
    recovery: &mut KasumiRecoveryPool,
    request: &RecoveryPhaseRequest,
    remaining: Duration,
) -> Result<kasumi_types::RecoveryPhaseRecord> {
    recovery
        .read_phase(request, remaining)
        .await
        .map_err(InactiveTargetCallback::request_error)
}

impl Drop for RuntimeTargetPhase {
    fn drop(&mut self) {
        self.admission_sealed.store(true, Ordering::Release);
        self.scope.close();
        self.renewal.close();
    }
}
impl RuntimeTargetPhase {
    pub(crate) fn seal_admission(&self) {
        self.admission_sealed.store(true, Ordering::Release);
        self.scope.seal_admission();
    }
    /// A continuously live lifecycle grant alone does not permit another
    /// operation once drain began or the independent storage lease expired.
    pub(crate) fn is_reusable(&self) -> bool {
        !self.admission_sealed.load(Ordering::Acquire)
            && self.scope.invocation().check().is_ok()
            && self
                .serving
                .as_ref()
                .is_none_or(|serving| serving.gate().check().is_ok())
            && !self.admission_sealed.load(Ordering::Acquire)
    }
    /// Called under the generation lock. Leave an idle replica time to join
    /// Raft while both of its storage capabilities are still live.
    pub(crate) fn idle_drain_due(&self) -> Result<bool> {
        if !self.scope.is_idle() {
            return Ok(false);
        }
        let gate = self.scope.invocation().gate();
        let now = gate.admission_time_ms()?;
        let credential_remaining =
            Duration::from_millis(self.original_expires_at_ms().saturating_sub(now));
        let lifecycle_remaining = gate.remaining()?;
        let remaining = match &self.serving {
            Some(serving) => lifecycle_remaining.min(serving.gate().remaining()?),
            None => lifecycle_remaining,
        };
        let lifetime = Duration::from_millis(self.boot.authority().manifest().max_lease_ms);
        Ok(phase_drain_due(credential_remaining, remaining, lifetime))
    }
    pub(crate) async fn drain_detached(&self) {
        self.scope.drain_detached().await;
    }
    pub(crate) async fn shutdown(&self) -> kasumi_types::drain::DrainResult {
        use kasumi_types::drain::DrainCompletion;
        self.seal_admission();
        self.renewal.close();
        let mut report = self.drain_report.lock().await;
        let mut retained = None;
        if let Err(error) = self.renewal.drain().await {
            report.merge(&error);
            if error.completion() == DrainCompletion::Retained {
                retained = Some(error);
            }
        }
        if retained.is_some() {
            return report.outcome(retained);
        }
        // A replica's group registration survives finite operation work and
        // releases only when the replica closes. Keep both storage gates live
        // through that owned drain, including a canceled shutdown waiter.
        self.scope.drain().await;
        self.close();
        if let Some(serving) = &self.serving
            && let Err(error) = serving.shutdown().await
        {
            report.merge(&error);
            if error.completion() == DrainCompletion::Retained {
                retained = Some(error);
            }
        }
        report.outcome(retained)
    }
    pub(crate) fn close(&self) {
        self.admission_sealed.store(true, Ordering::Release);
        self.scope.close();
        // Close both capabilities before waiting. Every original finite renewal
        // retains its owner until it completes; shutdown never grants more time.
        if let Some(serving) = &self.serving {
            serving.close();
        }
        self.renewal.close();
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn acquire(
        configured: &super::target_runtime_config::TargetRecoveryConfig,
        journal: &Arc<TargetJournal>,
        signer: &kasumi_engine::TargetSigner,
        authority: &ServingAuthorityConfig,
        trust: AuthorityTrust,
        credential: CredentialSource,
        node_id: u64,
        original_context: RequestContext,
        original_bearer: Zeroizing<String>,
        request: &TargetRuntimeRequest,
        initial_dispatch: Option<&TargetInitialDispatchIdentity>,
        diagnostic: &mut crate::target_runtime::MembershipDiagnostic,
        #[cfg(test)] marked_read_count: &AtomicU64,
        admission: &TargetRequestAdmission,
    ) -> Result<(Arc<Self>, Option<kasumi_engine::VerifiedInitialMembership>)> {
        admission.require_context(&original_context)?;
        original_context.authorization.check_live()?;
        original_context
            .authorization
            .require_control(&configured.control_root.control_incarnation.to_string())?;
        ensure!(
            original_context.tenant == "__kasumi_control"
                && original_context.scopes.contains(&Action::Admin),
            "current installed Control Admin required"
        );
        authority.validate()?;
        let control_connections = configured.control_connections()?;
        let recovery_connections = initial_dispatch.map(|_| control_connections.clone());
        let control_trust = ControlTrust::install(configured.control_root.clone())?;
        let original_credential = original_bearer.clone();
        let mut control = KasumiLifecyclePool::new(
            control_connections,
            control_trust,
            Arc::new(move || Ok(original_credential.clone())),
        )?;
        let original = admission
            .run(async {
                observe_request(
                    &mut control,
                    request.command_id,
                    admission.remaining_response()?,
                )
                .await
            })
            .await?;
        let intent = &original.observation().intent;
        ensure!(
            intent.original_principal == original_context.principal,
            "current invocation differs from original phase actor"
        );
        let partition = authority.manifest.partition(&intent.request.tenant)?;
        ensure!(
            authority.manifest.control_partition(partition)?
                == original.observation().authority_partition
                && authority
                    .manifest
                    .lifecycle_controls
                    .get(&intent.control_incarnation)
                    == Some(&configured.control_root.public_key),
            "phase belongs to another installed issuer"
        );
        let endpoints = &authority.endpoints[&partition];
        let tls = authority.tls.load()?;
        let node = NodeIdentity {
            node_id,
            verifier: trust.verifier_identity()?,
            principal: authority.principal.clone(),
            certificate_sha256: hex::encode(tls.certificate_pin()),
        };
        let committed_node = intent
            .request
            .target_nodes
            .get(&node_id)
            .context("target node not approved")?;
        ensure!(
            configured.node == node
                && committed_node.verifier == node.verifier
                && committed_node.principal == node.principal
                && committed_node.certificate_sha256 == node.certificate_sha256,
            "actual target TLS identity differs from committed placement"
        );
        let mut initial_start = None;
        if let Some(identity) = initial_dispatch {
            // These installed TLS endpoints are the same Control members used
            // for the signed lifecycle read. ReadPhase crosses their live
            // quorum barrier; an envelope alone never authenticates a marker.
            let original_credential = original_bearer.clone();
            let mut recovery = KasumiRecoveryPool::new(
                recovery_connections.context("installed Control recovery route absent")?,
                Arc::new(move || Ok(original_credential.clone())),
            )?;
            let marked = admission
                .run(async {
                    read_request_phase(
                        &mut recovery,
                        &RecoveryPhaseRequest {
                            operation_id: identity.operation_id,
                            phase_id: identity.phase_id,
                        },
                        admission.remaining_response()?,
                    )
                    .await
                })
                .await?;
            identity.validate_marked_phase(
                &configured.control_root,
                node_id,
                request,
                intent,
                &marked,
            )?;
            admission.check()?;
            #[cfg(test)]
            marked_read_count.fetch_add(1, Ordering::AcqRel);
            let decision = match journal.reserve_initial_dispatch(
                &configured.control_root,
                &marked,
                intent,
                request,
            ) {
                Err(error) if error.is::<kasumi_engine::MissingTargetWriter>() => {
                    let read = journal.begin_dispatch_writer_read(&original)?;
                    let enrollment = signer.sign_writer_challenge(&read)?;
                    let signed = admission
                        .run(async {
                            Ok::<_, anyhow::Error>(
                                control
                                    .observe_target_writer(
                                        &enrollment,
                                        admission.remaining_response()?,
                                    )
                                    .await?,
                            )
                        })
                        .await?;
                    admission.check()?;
                    let writer = read.admit(&signed)?;
                    journal.reserve_observed_initial_dispatch(
                        &configured.control_root,
                        &marked,
                        intent,
                        request,
                        &writer,
                    )?
                }
                result => result?,
            };
            let InitialDispatchReservation::NewlyAccepted(prebind) = decision else {
                return Err(kasumi_types::Error::new(
                    kasumi_types::ErrorCode::Conflict,
                    "accepted first-membership dispatch is status-only; historical resolution required",
                )
                .into());
            };
            diagnostic.accepted(&request.step, identity.phase_id);
            admission.check()?;
            initial_start =
                Some(prebind.verify_initial_membership(node_id, LifecyclePhase::Initialize)?);
        }
        diagnostic.stage = "configure_issuer";
        let connections = endpoints
            .iter()
            .map(|(id, endpoint)| {
                Ok((
                    *id,
                    KasumiClientConfig {
                        endpoint: endpoint.endpoint.clone(),
                        identity: tls.clone(),
                        trusted_ca_pem: read_bounded(&authority.server_ca, 1 << 20)?,
                        server_certificate_pins: endpoint
                            .certificate_pins
                            .iter()
                            .map(|p| parse_certificate_pin(p))
                            .collect::<Result<_>>()?,
                    },
                ))
            })
            .collect::<Result<_>>()?;
        ensure!(
            trust.manifest() == &authority.manifest,
            "installed live phase verifier differs"
        );
        let accepted = kasumi_serving::LifecycleAuthorityRequest::AcceptIntent(Box::new(
            original.signed().clone(),
        ));
        let admin_env = configured
            .issuer_admin_bearer_file
            .get(&authority.manifest.authority_id)
            .context("installed issuer control-admission credential missing")?;
        let path = admin_env.clone();
        let source = credential.clone();
        let mut issuer_admin =
            KasumiAuthorityPool::new(connections, trust.clone(), Arc::new(move || source(&path)))?;
        // Give the original one-shot issuer effect more time to resolve through
        // its exact receipt. The enclosing admission still enforces the original
        // target deadline and credential lifetime; this does not replay an effect.
        diagnostic.stage = "issuer_accept";
        admission
            .run(async {
                Ok::<_, anyhow::Error>(
                    issuer_admin
                        .execute_lifecycle(&accepted, Duration::from_secs(15))
                        .await?,
                )
            })
            .await?;
        diagnostic.stage = "acquire_lifecycle_grant";
        // The receipt identified a responsive installed issuer. Keep its TLS
        // connection and select the node credential for every grant request.
        let node_bearer = authority.bearer_files[&partition].clone();
        let mut issuer = issuer_admin
            .clone()
            .with_credential(Arc::new(move || credential(&node_bearer)));
        let boot = LifecycleBoot::new(trust.clone(), node.clone())?;
        // Anchored before credential acquisition and dispatch; retries construct
        // distinct attempts, never reset the deadline of an earlier response.
        let attempt = boot.begin(&original)?;
        let lease = admission
            .run(async {
                Ok::<_, anyhow::Error>(
                    issuer
                        .acquire_lifecycle(
                            &attempt,
                            admission
                                .remaining_response()?
                                .min(Duration::from_millis(authority.manifest.max_lease_ms)),
                        )
                        .await?,
                )
            })
            .await?;
        let purpose = lease.signed().claims.application_purpose;
        let gate = LifecycleGate::new(original_context, lease)?;
        let scope = TargetOperationScope::new(TargetLifecycleInvocation::from_verified(gate)?)?;
        diagnostic.stage = "acquire_storage_grant";
        let serving = if intent.request.phase == LifecyclePhase::StopLocal {
            None
        } else {
            let purpose = purpose.context("issuer phase has no application role")?;
            Some(
                admission
                    .run(RuntimeLease::acquire_for_phase(
                        issuer.clone(),
                        trust,
                        LeaseDiscovery {
                            tenant: intent.request.tenant.clone(),
                            incarnation: intent.request.target_incarnation,
                            purpose,
                            node,
                        },
                        || {
                            Ok(admission
                                .remaining_response()?
                                .min(scope.invocation().gate().remaining()?))
                        },
                    ))
                    .await?,
            )
        };
        let runtime = Arc::new(Self {
            admission_sealed: AtomicBool::new(false),
            scope,
            serving,
            control: AsyncMutex::new(control),
            original,
            authority: AsyncMutex::new(issuer),
            boot,
            authority_admin: AsyncMutex::new(issuer_admin),
            renewal: Default::default(),
            drain_report: Default::default(),
        });
        diagnostic.stage = "observe_current_control";
        let budget = ObservationBudget::Admission(admission);
        admission.run(runtime.check_current(&budget)).await?;
        diagnostic.stage = "start_renewal";
        let weak = Arc::downgrade(&runtime);
        let wake = runtime.renewal.wake();
        let partition = runtime
            .boot
            .authority()
            .manifest()
            .partition(&runtime.original.observation().intent.request.tenant)?;
        runtime.boot.authority().start_background_work(
            partition,
            runtime.renewal.work(),
            async move {
                let mut failed = false;
                loop {
                    let delay = {
                        let Some(runtime) = weak.upgrade() else { break };
                        if runtime.renewal.is_closed() {
                            break;
                        }
                        let Ok(remaining) = runtime.scope.invocation().gate().remaining() else {
                            break;
                        };
                        if failed {
                            (remaining / 4).min(Duration::from_millis(100))
                        } else {
                            remaining / 3
                        }
                    };
                    tokio::select! {
                        _ = wake.notified() => {},
                        _ = tokio::time::sleep(delay) => {},
                    }
                    let Some(runtime) = weak.upgrade() else { break };
                    #[cfg(test)]
                    runtime.renewal.after_upgrade().await;
                    if runtime.renewal.is_closed() {
                        break;
                    }
                    let Ok(remaining) = runtime.scope.invocation().gate().remaining() else {
                        runtime.scope.close();
                        break;
                    };
                    failed = !matches!(
                        tokio::time::timeout(remaining, runtime.renew()).await,
                        Ok(Ok(()))
                    );
                    if runtime.scope.invocation().check().is_err() {
                        runtime.scope.close();
                        break;
                    }
                }
            },
        )?;
        admission.check()?;
        Ok((runtime, initial_start))
    }
    pub(crate) fn scope(&self) -> &Arc<TargetOperationScope> {
        &self.scope
    }
    #[cfg(test)]
    pub(crate) fn test_wake_renewal(&self) {
        self.renewal.wake().notify_one();
    }
    #[cfg(test)]
    pub(crate) fn test_grant_remaining(&self) -> (Option<Duration>, Option<Duration>) {
        (
            self.scope.invocation().gate().remaining().ok(),
            self.serving
                .as_ref()
                .and_then(|lease| lease.gate().remaining().ok()),
        )
    }
    #[cfg(test)]
    pub(crate) fn test_pause_renewal_after_issuer(
        &self,
    ) -> Arc<crate::runtime_worker::WorkerPause> {
        self.renewal.pause_next_after_issuer()
    }
    pub(crate) fn original(&self) -> &VerifiedControlIntent {
        &self.original
    }
    pub(crate) fn original_expires_at_ms(&self) -> u64 {
        self.original
            .observation()
            .intent
            .original_credential_expires_at_ms
    }
    pub(crate) fn access(&self) -> Result<kasumi_store::StorageAccess> {
        self.scope.invocation().check()?;
        kasumi_store::StorageAccess::target_phase(
            self.serving
                .as_ref()
                .context("cleanup cannot open target payload")?
                .gate()
                .clone(),
            self.scope.invocation().gate().clone(),
        )
    }
    /// This live check uses the exact installed Control route and original
    /// credential, not a historical signature or a renewable node lease alone.
    async fn check_current(&self, budget: &ObservationBudget<'_>) -> Result<()> {
        self.scope.invocation().check()?;
        let mut control = self.control.lock().await;
        let fresh = budget.observe(&mut control, &self.original).await?;
        ensure!(
            fresh.observation().intent == self.original.observation().intent
                && fresh.observation().root == self.original.observation().root
                && fresh.observation().authority_partition
                    == self.original.observation().authority_partition,
            "current Control phase differs"
        );
        self.scope.invocation().check()?;
        Ok(())
    }
    pub(crate) async fn check_request(
        &self,
        admission: &TargetRequestAdmission,
        context: &RequestContext,
        bearer: &str,
    ) -> Result<()> {
        admission.require_context(context)?;
        context.authorization.require_control(
            &self
                .original
                .observation()
                .root
                .control_incarnation
                .to_string(),
        )?;
        ensure!(
            context.principal == self.original.observation().intent.original_principal
                && context.tenant == "__kasumi_control"
                && context.scopes.contains(&Action::Admin),
            "current request actor or resource differs"
        );
        let budget = ObservationBudget::Admission(admission);
        admission.run(self.check_current(&budget)).await?;
        admission.run(self.observe_with(bearer, &budget)).await?;
        admission.check()?;
        Ok(())
    }
    pub(crate) async fn check_operation(
        &self,
        operation: &TargetOperation,
        bearer: &str,
    ) -> Result<()> {
        operation.check()?;
        ensure!(
            Arc::ptr_eq(
                operation.invocation().gate(),
                self.scope.invocation().gate()
            ),
            "operation belongs to another target phase"
        );
        let budget = ObservationBudget::Operation(operation);
        operation.run(self.check_current(&budget)).await?;
        operation.run(self.observe_with(bearer, &budget)).await?;
        operation.check()
    }
    async fn observe_with(&self, bearer: &str, budget: &ObservationBudget<'_>) -> Result<()> {
        let credential = Zeroizing::new(bearer.to_owned());
        let mut control = self
            .control
            .lock()
            .await
            .clone()
            .with_credential(Arc::new(move || Ok(credential.clone())));
        let fresh = budget.observe(&mut control, &self.original).await?;
        ensure!(
            fresh.observation().intent == self.original.observation().intent
                && fresh.observation().root == self.original.observation().root
                && fresh.observation().authority_partition
                    == self.original.observation().authority_partition,
            "fresh request Control observation differs"
        );
        Ok(())
    }
    pub(crate) async fn activation_receipt(
        &self,
        id: Uuid,
    ) -> Result<kasumi_serving::SignedAuthorityReceipt> {
        self.scope.invocation().check()?;
        let mut issuer = self.authority_admin.lock().await;
        let signed = issuer
            .receipt(
                &self.original.observation().intent.request.tenant,
                id,
                Duration::from_secs(5),
            )
            .await?
            .context("issuer activation outcome not retained")?;
        self.scope
            .invocation()
            .gate()
            .current()?
            .authority()
            .verify_activation(signed.clone())?;
        self.scope.invocation().check()?;
        Ok(signed)
    }
    pub(crate) async fn target_stop(
        &self,
        operation: &TargetOperation,
        reference: &kasumi_serving::TargetStopReference,
    ) -> Result<kasumi_serving::VerifiedTargetStop> {
        operation.check()?;
        let proof = operation
            .run(async {
                let mut issuer = self.authority_admin.lock().await;
                Ok::<_, anyhow::Error>(
                    issuer
                        .verify_target_stop(reference, Duration::from_secs(5))
                        .await?,
                )
            })
            .await?;
        operation.check()?;
        Ok(proof)
    }
    async fn renew(&self) -> Result<()> {
        let budget = ObservationBudget::Renewal(self.scope.invocation().gate());
        self.check_current(&budget).await?;
        let mut issuer = self.authority.lock().await;
        let attempt = self.boot.begin(&self.original)?;
        let lease = issuer
            .acquire_lifecycle(
                &attempt,
                self.scope
                    .invocation()
                    .gate()
                    .remaining()?
                    .min(Duration::from_secs(5)),
            )
            .await?;
        drop(issuer);
        #[cfg(test)]
        let held = self.renewal.after_issuer().await;
        if matches!(
            self.original.observation().intent.request.phase,
            LifecyclePhase::Initialize | LifecyclePhase::Activate
        ) {
            // A sibling dispatch can finish, abort or be superseded while the
            // issuer is answering. Only an independently current original
            // Control read may publish this renewal into the existing live gate.
            let current = self.check_current(&budget).await;
            #[cfg(test)]
            if let Some(held) = &held {
                let _ = held.resumed_read.set(current.is_ok());
                if let Err(error) = &current {
                    let _ = held.resumed_error.set(format!("{error:#}"));
                }
            }
            current?;
        }
        self.scope.invocation().gate().renew(lease)?;
        Ok(())
    }
}

/// Read the original immutable cause through installed current Control channels.
/// The active operation supplies the fresh inspection authority and deadline;
/// expired Start/Initialize caps remain historical inputs only.
pub(crate) async fn observe_initial_inspection_from_control(
    configured: &super::target_runtime_config::TargetRecoveryConfig,
    context: &RequestContext,
    bearer: &Zeroizing<String>,
    input: &kasumi_types::TargetInitialMembershipStatusInput,
    current: &VerifiedControlIntent,
    admission: &TargetRequestAdmission,
) -> Result<VerifiedControlIntent> {
    admission.require_context(context)?;
    context.authorization.check_live()?;
    context
        .authorization
        .require_control(&configured.control_root.control_incarnation.to_string())?;
    ensure!(
        context.tenant == "__kasumi_control" && context.scopes.contains(&Action::Admin),
        "initial inspection requires current installed Control Admin"
    );
    input.digest()?;
    let connections = configured.control_connections()?;
    let credential = bearer.clone();
    let mut control = KasumiLifecyclePool::new(
        connections.clone(),
        ControlTrust::install(configured.control_root.clone())?,
        Arc::new(move || Ok(credential.clone())),
    )?;
    let verified = admission
        .run(async {
            observe_request(
                &mut control,
                current.observation().intent.request.command_id,
                admission.remaining_response()?,
            )
            .await
        })
        .await?;
    ensure!(
        verified.observation().root == configured.control_root
            && verified.observation().intent == current.observation().intent
            && verified.observation().intent.request.phase
                == LifecyclePhase::InspectInitialMembership
            && verified.observation().intent.request.phase_input_sha256 == input.digest()?,
        "initial inspection current lifecycle differs from authenticated Control read"
    );
    let node = input
        .original_intent
        .request
        .target_nodes
        .get(&configured.node.node_id)
        .context("initial inspection original target node absent")?;
    ensure!(
        node.node_id == configured.node.node_id
            && node.verifier == configured.node.verifier
            && node.principal == configured.node.principal
            && node.certificate_sha256 == configured.node.certificate_sha256,
        "initial inspection original installed node differs"
    );
    let credential = bearer.clone();
    let mut recovery =
        KasumiRecoveryPool::new(connections, Arc::new(move || Ok(credential.clone())))?;
    for expected in input
        .starts
        .values()
        .chain(std::iter::once(&input.initialize))
    {
        let current = admission
            .run(async {
                read_request_phase(
                    &mut recovery,
                    &RecoveryPhaseRequest {
                        operation_id: expected.operation_id,
                        phase_id: expected.phase_id,
                    },
                    admission.remaining_response()?,
                )
                .await
            })
            .await?;
        ensure!(
            &current == expected,
            "initial inspection original phase differs from current Control read"
        );
    }
    admission.check()?;
    Ok(verified)
}

#[cfg(test)]
mod proactive_close_tests {
    use super::*;

    #[test]
    fn exact_callback_status_rejects_unrelated_metadata_details_and_sources() {
        use kasumi_client::ClientError;
        use kasumi_types::{Error, ErrorCode, INACTIVE_TARGET_CALLBACK_HEADER as HEADER};
        use tonic::metadata::MetadataValue;

        let one = MetadataValue::from_static("1");
        let mut status = crate::api::status(Error::new(
            ErrorCode::Unavailable,
            kasumi_types::INACTIVE_TARGET_CALLBACK_REASON,
        ));
        let exact = |s| ClientError::Transport(s).is_canonical_inactive_target_callback();
        assert!(!exact(status.clone()));
        status.metadata_mut().insert(HEADER, one.clone());
        assert!(exact(status.clone()));
        status.metadata_mut().insert(
            "content-type",
            MetadataValue::from_static("application/grpc"),
        );
        assert!(exact(status.clone()));
        let mut extra = status.clone();
        extra.metadata_mut().append("other", one.clone());
        assert!(!exact(extra));
        let mut duplicate = status.clone();
        duplicate.metadata_mut().append(HEADER, one);
        assert!(!exact(duplicate));
        let mut details = status.details().to_vec();
        details.push(b' ');
        let altered = tonic::Status::with_details_and_metadata(
            status.code(),
            status.message(),
            details.into(),
            status.metadata().clone(),
        );
        assert!(ClientError::Transport(altered.clone()).is_inactive_target_callback());
        assert!(!exact(altered));
        status.set_source(Arc::new(std::io::Error::other("opaque owner")));
        assert!(!exact(status));
    }

    #[test]
    fn idle_phase_drains_before_the_first_authority_expires() {
        let credential = Duration::from_secs(240);
        let lease = Duration::from_secs(60);
        let reserve = Duration::from_secs(10);
        let tick = Duration::from_millis(1);
        assert!(!phase_drain_due(credential, reserve + tick, lease));
        assert!(phase_drain_due(credential, reserve, lease));
        assert!(phase_drain_due(reserve, lease, lease));

        let short = Duration::from_millis(100);
        assert!(!phase_drain_due(credential, short, short));
        assert!(!phase_drain_due(credential, short / 4 + tick, short));
        assert!(phase_drain_due(credential, short / 4, short));
    }
}
