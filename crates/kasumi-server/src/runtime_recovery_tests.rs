// Actual installed issuer, Control dispatch, and target owners for the runtime
// TLS fixture. Signed receipts below come only from real replicated services.
use super::*;
use crate::{
    recovery_runtime::{
        ControlRecoveryCoordinator, RecoveryMember, RecoveryRoute, RecoveryRuntimeConfig,
    },
    serving_runtime::{AuthorityEndpoint, ServingAuthorityConfig, TenantServingConfig},
    target_runtime::TargetRecoveryRuntime,
    target_runtime_config::{
        TargetBackupSource, TargetRecoveryConfig, TargetRunnerLimits, TargetTenantTemplate,
    },
};
use anyhow::Result;
use kasumi_serving::{AuthorityManifest, AuthorityPartition, NodeIdentity};
use kasumi_store::private_files;
use kasumi_types::*;

const OPERATOR: &str = "operator";

// Followers still vote and replicate while their automatic campaigns are held.
pub(super) struct FollowerElectionTimers(Vec<kasumi_raft::Raft>);
impl FollowerElectionTimers {
    pub(super) fn hold_followers(
        databases: &[Arc<kasumi_engine::Database>],
        candidate: usize,
    ) -> Self {
        let followers = Self(
            databases
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != candidate)
                .map(|(_, database)| database.raft_group().raft().clone())
                .collect(),
        );
        for voter in &followers.0 {
            voter.runtime_config().elect(false);
        }
        followers
    }
}
impl Drop for FollowerElectionTimers {
    fn drop(&mut self) {
        for voter in &self.0 {
            voter.runtime_config().elect(true);
        }
    }
}

struct IsolatedGroup<'a> {
    network: &'a ClusterNetwork,
    group: &'a str,
}

impl<'a> IsolatedGroup<'a> {
    fn new(network: &'a ClusterNetwork, group: &'a str) -> Self {
        network.set_test_group_isolated(group, true).unwrap();
        Self { network, group }
    }
}

impl Drop for IsolatedGroup<'_> {
    fn drop(&mut self) {
        self.network
            .set_test_group_isolated(self.group, false)
            .unwrap();
    }
}

pub(super) async fn elect_control_member_for_local_preparation(
    controls: &[Arc<kasumi_engine::Database>],
    handles: &[Handles],
    index: usize,
) {
    assert_eq!(controls.len(), 3);
    assert_eq!(handles.len(), controls.len());
    let incumbent = quorum_ready_leader(controls, "Control before local preparation").await;
    if incumbent == index {
        return;
    }
    let _timers = FollowerElectionTimers::hold_followers(controls, index);
    let desired = controls[index].raft_group();
    let id = desired.node_id();
    let old = &controls[incumbent];
    let timeout = Some(Duration::from_secs(20));
    let group = format!(
        "{CONTROL_TENANT}/{}",
        old.engine().generation().unwrap().incarnation()
    );
    // Keep the third voter from receiving a suffix that the intended
    // candidate could miss between catching up and isolating the incumbent.
    let third = (0..controls.len())
        .find(|&i| i != index && i != incumbent)
        .unwrap();
    let third_isolated = IsolatedGroup::new(&handles[third].cluster, &group);
    quorum_ready_leader(
        std::slice::from_ref(old),
        "incumbent and candidate form a quorum",
    )
    .await;
    let old_raft = old.raft_group().raft();
    let prior_term = old_raft
        .wait(timeout)
        .metrics(
            |m| {
                m.current_leader == Some(m.id)
                    && m.replication
                        .as_ref()
                        .and_then(|r| r.get(&id))
                        .and_then(Option::as_ref)
                        .is_some_and(|matched| Some(matched.index) == m.last_log_index)
            },
            "designated Control voter caught up",
        )
        .await
        .unwrap()
        .current_term;
    // The incumbent's lease can now expire on both connected voters. Only
    // the intended candidate has its ordinary election timer enabled.
    let isolated = IsolatedGroup::new(&handles[incumbent].cluster, &group);
    drop(third_isolated);
    desired
        .raft()
        .wait(timeout)
        .metrics(
            |m| m.current_term > prior_term && m.current_leader == Some(id),
            "designated Control voter elected",
        )
        .await
        .unwrap_or_else(|error| {
            panic!(
                "Control voter {id} election failed: {error}\n{}",
                replica_diagnostics(controls)
            )
        });
    drop(isolated);
    old_raft
        .wait(timeout)
        .current_leader(id, "incumbent observed replacement")
        .await
        .unwrap();
    quorum_ready_leader(
        std::slice::from_ref(&controls[index]),
        "local preparation after rejoin",
    )
    .await;
}

// Bounded test diagnostics retain semantic counters and error classes only.
// They neither renew a dispatch nor retain a database, task or credential.
fn recovery_step_error(error: &kasumi_client::ClientError) -> String {
    use kasumi_client::ClientError;
    match error {
        ClientError::Transport(status) => format!(
            "{:?}: {}",
            status.code(),
            status.message().chars().take(384).collect::<String>()
        ),
        ClientError::DecodeRejected { code, reason, .. } => format!("decode {code:?}: {reason}"),
        ClientError::InvalidResponse(reason) => format!("invalid response: {reason}"),
        ClientError::Connection(_) => "connection".into(),
        ClientError::Json(_) => "json".into(),
        ClientError::Authorization => "authorization".into(),
        ClientError::RequestTooLarge => "request too large".into(),
        ClientError::LocalDeadline(deadline) => {
            format!("{:?}: {}", error.grpc_code(), deadline.reason())
        }
        _ => format!("{:?} database={:?}", error.grpc_code(), error.code()),
    }
}
// Failure-only borrowed metadata; emit no original error text or credentials.
fn trace_target_drain_custody(target: &TargetRecoveryRuntime) {
    // TargetCallJobs installs exactly 64 failure seats per runtime.
    for seat in 0..64 {
        target.with_retained_call_report(seat, |report| {
            let Some(report) = report else { return };
            let mut code = None;
            let mut io_kind = None;
            let mut source_class = "None";
            let original = match report.original() {
                Some(kasumi_engine::SnapshotFailure::AdmissionRefused(_)) => "AdmissionRefused",
                Some(kasumi_engine::SnapshotFailure::Creation(_)) => "Creation",
                Some(kasumi_engine::SnapshotFailure::Operation(error)) => {
                    code = Some(error.code);
                    "Operation"
                }
                Some(kasumi_engine::SnapshotFailure::Source(error)) => {
                    code = error.downcast_ref::<kasumi_types::Error>().map(|e| e.code);
                    io_kind = error.downcast_ref::<std::io::Error>().map(|e| e.kind());
                    source_class = match error.to_string().as_str() {
                        "target runtime closing" => "TargetRuntimeClosing",
                        "node is stopping" => "NodeStopping",
                        "target node original retirement remains unproved" => {
                            "PriorNodeRetirementUnproved"
                        }
                        "target serving node still owned" => "ServingNodeStillOwned",
                        "cache worker terminated before activation" => "CacheWorkerTerminated",
                        "cache worker is closed" => "CacheWorkerClosed",
                        "cache worker is not prepared" => "CacheWorkerUnprepared",
                        _ => "Other",
                    };
                    "Source"
                }
                None if report.node_startup().is_some() => "NodeStartup",
                None => "None",
            };
            let cleanup = report.cleanup().map(|failure| failure.completion());
            let cleanup_unsettled = report.cleanup_unsettled();
            let body_panic = report.with_body_panic(|_| ()).is_some();
            let future_panic = report.with_future_disposal_panic(|_| ()).is_some();
            let output_panic = report.with_output_disposal_panic(|_| ()).is_some();
            eprintln!(
                "target drain custody node={} seat={seat} original={original} code={code:?} io_kind={io_kind:?} source_class={source_class} body_entered={} body_returned={} future_disposal_returned={} output_disposal_returned={} has_output={} dispatch_error={} cleanup={cleanup:?} cleanup_unsettled={cleanup_unsettled:?} body_panic={body_panic} future_panic={future_panic} output_panic={output_panic}",
                target.node_id(),
                report.body_entered(),
                report.body_returned(),
                report.future_disposal_returned(),
                report.output_disposal_returned(),
                report.has_output(),
                report.dispatch_error().is_some(),
            );
        });
    }
}
// Failure-only metadata from existing owners. Weak references cannot keep a
// retired source or Control owner alive, and this performs no RPC or retry.
fn recovery_database_progress(owner: &std::sync::Weak<kasumi_engine::Database>) -> String {
    let Some(database) = owner.upgrade() else {
        return "owner dropped".into();
    };
    let metrics = database.raft_group().raft().metrics().borrow().clone();
    let running = format!("{:?}", metrics.running_state)
        .chars()
        .take(512)
        .collect::<String>();
    let state = match database.engine().generation() {
        Ok(generation) => format!(
            "revision={} retired={}",
            generation.state.revision, generation.state.retired
        ),
        Err(error) => format!("unavailable {:?}", error.code),
    };
    format!(
        "node={} state={:?} term={} leader={:?} running={} last_log={:?} applied={:?} snapshot={:?} quorum_ack_ms={:?} engine={}",
        metrics.id,
        metrics.state,
        metrics.current_term,
        metrics.current_leader,
        running,
        metrics.last_log_index,
        metrics.last_applied,
        metrics.snapshot,
        metrics.millis_since_quorum_ack,
        state
    )
}
/// Optional native-timing reproduction. Unset, the fixture is unchanged.
fn native_timing(name: &str) -> Option<u64> {
    let value = std::env::var(name).ok()?;
    Some(
        value
            .parse()
            .unwrap_or_else(|_| panic!("{name} must be an unsigned integer")),
    )
}

// Resume ends with the same authenticated, quorum-read and released Control
// head as Status. Use it only to choose the very next fixture observation.
// Every dispatch still performs its own fresh admission. Re-read Status after
// an ambiguous reply, a stationary head, or a terminal transition.
fn resumed_progress(before: &RecoveryRecord, next: RecoveryRecord) -> Option<RecoveryRecord> {
    assert!(next.request == before.request);
    assert!(next.original_principal == before.original_principal);
    assert_eq!(next.created_revision, before.created_revision);
    assert!(next.next_phase_sequence >= before.next_phase_sequence);
    assert!(next.updated_revision >= before.updated_revision);
    if next.updated_revision == before.updated_revision {
        assert!(
            &next == before,
            "different heads at the same recovery revision"
        );
        return None;
    }
    (!next.phase.terminal()).then_some(next)
}

fn recovery_progress(record: &RecoveryRecord) -> String {
    format!(
        "phase={:?} revision={} next={} pending={:?} last={:?} initialized={} completion_intent={:?} predecessor={:?} prepared={:?} prepare_attempt={:?} complete_attempt={:?} resolve_attempt={:?} terminal={:?} completion={:?} activated={} routed={} voters={:?}",
        record.phase,
        record.updated_revision,
        record.next_phase_sequence,
        record.pending_phase,
        record.last_phase,
        record.initialization.is_some(),
        record.completion_intent,
        record.completion_predecessor,
        record.completion_preparation,
        record.completion_preparation_attempt,
        record.completion_attempt,
        record.completion_resolution_attempt,
        record.completion_terminal,
        record.completion,
        record.activation.is_some(),
        record.route_publication.is_some(),
        record
            .voters
            .iter()
            .take(3)
            .map(|(node, voter)| (
                *node,
                voter.materialization.is_some(),
                voter.started.is_some(),
                voter.confirmation.is_some()
            ))
            .collect::<Vec<_>>()
    )
}
fn recovery_target_step(step: &TargetRuntimeStep) -> &'static str {
    match step {
        TargetRuntimeStep::Materialize(_) => "Materialize",
        TargetRuntimeStep::ResumeMaterialization(_) => "ResumeMaterialization",
        TargetRuntimeStep::Start(_) => "Start",
        TargetRuntimeStep::Initialize(_) => "Initialize",
        TargetRuntimeStep::Complete(_) => "Complete",
        TargetRuntimeStep::PrepareComplete(_) => "PrepareComplete",
        TargetRuntimeStep::ResolveComplete(_) => "ResolveComplete",
        TargetRuntimeStep::MaintainBudget { .. } => "MaintainBudget",
        TargetRuntimeStep::StartActivation { .. } => "StartActivation",
        TargetRuntimeStep::Activate { .. } => "Activate",
        TargetRuntimeStep::ConfirmActivation(_) => "ConfirmActivation",
        TargetRuntimeStep::ConfirmInspection(_) => "ConfirmInspection",
        TargetRuntimeStep::Inspect(_) => "Inspect",
        TargetRuntimeStep::InspectInitialMembership(_) => "InspectInitialMembership",
        TargetRuntimeStep::InspectCompletionAttempt(_) => "InspectCompletionAttempt",
        TargetRuntimeStep::InspectCompletionResolution(_) => "InspectCompletionResolution",
        TargetRuntimeStep::Stop(_) => "Stop",
    }
}

pub(super) struct Credentials {
    key: rcgen::KeyPair,
    pub jwks: serde_json::Value,
}
impl Credentials {
    pub fn new() -> Self {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).unwrap();
        let jwks = serde_json::json!({"keys":[{"kty":"OKP","crv":"Ed25519","alg":"EdDSA","use":"sig","kid":"runtime-recovery","x":URL_SAFE_NO_PAD.encode(key.public_key_raw())}]});
        Self { key, jwks }
    }
    fn token(&self, principal: &str, tenant: &str, resource: CredentialResource) -> String {
        self.token_with_scope(principal, tenant, resource, "kasumi:admin kasumi:read kasumi:write kasumi:audit")
    }
    fn token_with_scope(&self, principal: &str, tenant: &str, resource: CredentialResource, scope: &str) -> String {
        self.token_expiring(principal, tenant, resource, scope, 3600)
    }
    fn token_expiring(
        &self,
        principal: &str,
        tenant: &str,
        resource: CredentialResource,
        scope: &str,
        lifetime_secs: u64,
    ) -> String {
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::EdDSA);
        header.kid = Some("runtime-recovery".into());
        header.typ = Some("at+jwt".into());
        let now = kasumi_clock::EpochClock::system()
            .unwrap()
            .now_ms()
            .unwrap()
            / 1000;
        jsonwebtoken::encode(
            &header,
            &serde_json::json!({
                "sub":principal,"tenant":tenant,"kasumi_resource":resource,
                "scope":scope,
                "iss":"https://runtime-identity.example","aud":"https://runtime.example",
                "exp":now+lifetime_secs
            }),
            &jsonwebtoken::EncodingKey::from_ed_pem(self.key.serialize_pem().as_bytes()).unwrap(),
        )
        .unwrap()
    }
}

pub(super) struct Handles {
    registry: DatabaseRegistry,
    cluster: Arc<ClusterNetwork>,
    audit: Arc<SecurityAudit>,
    trusts: BTreeMap<String, kasumi_serving::AuthorityTrust>,
    verifier: Option<Arc<crate::signer_runtime::InstalledSignerVerifier>>,
    original_recoveries: crate::administration::OriginalRecoveries,
}
impl Handles {
    pub fn capture(runtime: &NodeRuntime) -> Self {
        Self {
            registry: runtime.registry.clone(),
            cluster: runtime.cluster.clone().unwrap(),
            audit: runtime.audit.clone(),
            trusts: runtime.authority_trusts.clone(),
            verifier: runtime.signer_verifier.clone(),
            original_recoveries: runtime
                .administration
                .as_ref()
                .expect("installed runtime retains its original administration donor")
                .test_original_recoveries()
                .clone(),
        }
    }
}

/// What the target-call probes observed while the original target RPCs and
/// their Control dispatch callbacks were live.
#[derive(Default)]
struct TargetCallProbes {
    /// Each opened target runtime by voter index, for its siblings' probes.
    runtimes: [std::sync::Mutex<std::sync::Weak<TargetRecoveryRuntime>>; 3],
    /// The Activate command a voter read during a sibling's Activate RPC.
    activate: [std::sync::OnceLock<Uuid>; 3],
    /// A started sibling's gate renewing past its expiry during a confirmation.
    renewed: std::sync::OnceLock<std::result::Result<String, String>>,
    /// A confirmation whose outer command differs from its proof's intent.
    cross_intent: std::sync::OnceLock<(Uuid, Uuid)>,
    /// A sibling renewal held after its issuer answered, during the final
    /// confirmation RPC, until that call has closed.
    paused: std::sync::Mutex<Option<PausedRenewal>>,
    /// That held renewal's result once the confirmation call closed.
    fenced: std::sync::OnceLock<std::result::Result<String, String>>,
    /// A sibling read on the dispatching member after a confirmation call.
    after_call: std::sync::OnceLock<std::result::Result<String, String>>,
    /// Optional Control election during the last voter's StartActivation RPC.
    election: std::sync::OnceLock<ElectionProbe>,
    elected: std::sync::OnceLock<std::result::Result<String, String>>,
}
/// Elect another Control member while a Confirm RPC is outstanding and read
/// the intent as a started sibling on both members.
struct ElectionProbe {
    controls: Vec<std::sync::Weak<kasumi_engine::Database>>,
    networks: Vec<Arc<ClusterNetwork>>,
    group: String,
    root: ControlSigningRoot,
    /// Each voter's phase bearer and its connection to each Control member.
    readers: BTreeMap<
        u64,
        (
            zeroize::Zeroizing<String>,
            BTreeMap<u64, kasumi_client::KasumiClientConfig>,
        ),
    >,
}
impl ElectionProbe {
    async fn read(
        &self,
        sibling: u64,
        member: u64,
        command: Uuid,
    ) -> std::result::Result<kasumi_serving::VerifiedControlIntent, kasumi_client::ClientError>
    {
        let (bearer, connections) = &self.readers[&sibling];
        let mut client = kasumi_client::KasumiLifecycleClient::connect(
            &connections[&member],
            kasumi_serving::ControlTrust::install(self.root.clone()).unwrap(),
        )
        .await?;
        client.observe_intent(bearer, command).await
    }
    async fn run(&self, sibling: u64, command: Uuid) -> std::result::Result<String, String> {
        let controls = self
            .controls
            .iter()
            .map(|weak| weak.upgrade().ok_or("Control owner absent"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let leader = quorum_ready_leader(&controls, "Control before Confirm election").await;
        let original = controls[leader].raft_group().node_id();
        // The dispatching member answers its started sibling.
        let before = self
            .read(sibling, original, command)
            .await
            .map_err(|error| format!("sibling {sibling} on dispatcher {original}: {error:?}"))?;
        self.networks[leader]
            .set_test_group_isolated(&self.group, true)
            .unwrap();
        let survivors = controls
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != leader)
            .map(|(_, database)| Arc::clone(database))
            .collect::<Vec<_>>();
        let replacement = quorum_ready_leader(&survivors, "Control elected during Confirm").await;
        let elected = survivors[replacement].raft_group().node_id();
        self.networks[leader]
            .set_test_group_isolated(&self.group, false)
            .unwrap();
        let rejoined = tokio::time::timeout(Duration::from_secs(60), async {
            while controls[leader].raft_group().metrics().current_leader != Some(elected) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        if rejoined.is_err() {
            return Err(format!(
                "dispatcher {original} did not follow elected {elected}"
            ));
        }
        // A read can race the first heartbeat of the new term: retry only a
        // quorum refusal, never the inactive-callback marker.
        let after = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                match self.read(sibling, original, command).await {
                    Ok(intent) => break Ok(intent),
                    Err(error)
                        if error.grpc_code() == tonic::Code::Unavailable
                            && !error.is_inactive_target_callback() =>
                    {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                    Err(error) => break Err(error),
                }
            }
        })
        .await
        .map_err(|_| format!("sibling {sibling} read on dispatcher {original} elapsed"))?
        .map_err(|error| {
            format!("dispatcher {original} refused sibling {sibling} after election: {error:?}")
        })?;
        if after.observation().intent != before.observation().intent
            || after.observation().observed_term <= before.observation().observed_term
            || controls[leader].raft_group().metrics().current_leader != Some(elected)
        {
            return Err(format!(
                "sibling {sibling} read on dispatcher {original} was not current under elected {elected}"
            ));
        }
        match self.read(sibling, elected, command).await {
            Err(error) if error.is_inactive_target_callback() => Ok(format!(
                "sibling {sibling} read on dispatcher {original} after {elected} was elected; refused by {elected}"
            )),
            other => Err(format!(
                "elected member {elected} without the callback answered sibling {sibling}: {other:?}"
            )),
        }
    }
}
struct PausedRenewal {
    sibling: u64,
    gate: Arc<kasumi_serving::LifecycleGate>,
    pause: Arc<crate::runtime_worker::WorkerPause>,
    expiry: std::time::Instant,
}
impl TargetCallProbes {
    /// The sibling's live phase for `outer`, from its own target runtime.
    async fn sibling_phase(
        &self,
        sibling: usize,
        target: Uuid,
        outer: Uuid,
    ) -> std::result::Result<
        (
            Arc<TargetRecoveryRuntime>,
            Arc<crate::target_phase_runtime::RuntimeTargetPhase>,
        ),
        String,
    > {
        let node = sibling + 1;
        let runtime = self.runtimes[sibling]
            .lock()
            .unwrap()
            .upgrade()
            .ok_or_else(|| format!("sibling {node} runtime absent"))?;
        let phase = runtime
            .test_owned_phase("acme", target)
            .await
            .ok_or_else(|| format!("sibling {node} owns no target phase"))?;
        let intent = phase.original().observation().intent.request.command_id;
        if intent != outer {
            return Err(format!(
                "sibling {node} phase intent {intent} differs from the confirmation intent {outer}"
            ));
        }
        Ok((runtime, phase))
    }
    /// During one live confirmation RPC, a different started voter's own gate
    /// must renew under the outer intent: past its initial expiry when the
    /// lease is short, at least once otherwise.
    async fn sibling_renews(
        &self,
        sibling: usize,
        target: Uuid,
        outer: Uuid,
    ) -> std::result::Result<String, String> {
        let node = sibling + 1;
        let (runtime, phase) = self.sibling_phase(sibling, target, outer).await?;
        let gate = phase.scope().invocation().gate().clone();
        let start = std::time::Instant::now();
        let first = start
            + gate
                .remaining()
                .map_err(|error| format!("sibling {node}: {error:#}"))?;
        let short = first - start <= Duration::from_secs(15);
        let deadline = start + Duration::from_secs(35);
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let now = std::time::Instant::now();
            let expiry = now
                + gate.remaining().map_err(|error| {
                    format!("sibling {node} gate lapsed during the confirmation: {error:#}")
                })?;
            if expiry > first + Duration::from_millis(500) && (!short || now > first) {
                let current = runtime.test_owned_phase("acme", target).await;
                if !current.is_some_and(|current| Arc::ptr_eq(&current, &phase)) {
                    return Err(format!("sibling {node} phase was replaced"));
                }
                return Ok(format!(
                    "sibling {node} renewed intent {outer} {:?} into the call, initial expiry after {:?}",
                    now - start,
                    first - start
                ));
            }
            if now > deadline {
                return Err(format!("sibling {node} gate did not renew during the call"));
            }
        }
    }
    /// Hold the sibling's next renewal after its issuer answered. The
    /// dispatching member releases it once the confirmation call has closed.
    async fn pause_sibling(
        &self,
        sibling: usize,
        target: Uuid,
        outer: Uuid,
    ) -> std::result::Result<PausedRenewal, String> {
        let node = sibling + 1;
        let (_, phase) = self.sibling_phase(sibling, target, outer).await?;
        let pause = phase.test_pause_renewal_after_issuer();
        if tokio::time::timeout(Duration::from_secs(30), pause.entered.notified())
            .await
            .is_err()
        {
            pause.release.notify_one();
            return Err(format!(
                "sibling {node} renewal did not reach its issuer answer"
            ));
        }
        let gate = phase.scope().invocation().gate().clone();
        let expiry = std::time::Instant::now()
            + gate
                .remaining()
                .map_err(|error| format!("sibling {node}: {error:#}"))?;
        // Never leave the renewal held if the dispatching member cannot run.
        let watchdog = pause.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(90)).await;
            watchdog.release.notify_one();
        });
        Ok(PausedRenewal {
            sibling: node as u64,
            gate,
            pause,
            expiry,
        })
    }
}

pub(super) struct Fixture {
    directory: PathBuf,
    credentials: Credentials,
    auth: AuthConfig,
    files: Vec<TlsFiles>,
    ca: PathBuf,
    root: ControlSigningRoot,
    installation: LifecycleInstallation,
    install_command: Uuid,
    manifest: AuthorityManifest,
    signing: kasumi_serving::test_utils::FixtureAuthority,
    endpoints: BTreeMap<u64, AuthorityEndpoint>,
    issuers: Vec<Arc<kasumi_authority::IndependentAuthority>>,
    issuer_stores: Vec<Arc<TenantStorageSet>>,
    issuer_nodes: Vec<NodeStore>,
    storage: crate::runtime_memory::RuntimeStorage,
    issuer_audits: Vec<Arc<SecurityAudit>>,
    issuer_signers: Vec<Arc<TenantStore>>,
    issuer_networks: Vec<Arc<ClusterNetwork>>,
    issuer_stops: Vec<watch::Sender<bool>>,
    issuer_tasks: Vec<tokio::task::JoinHandle<Result<()>>>,
    verifier_ids: Vec<kasumi_serving::TrustVerifierIdentity>,
    source: Uuid,
    pub target: Uuid,
    pub source_token: String,
    pub target_token: String,
    control_token: String,
    target_configs: Vec<RuntimeConfig>,
    source_destinations: BTreeMap<String, Arc<dyn kasumi_store::BackupDestination>>,
    targets: Vec<Arc<TargetRecoveryRuntime>>,
    target_stops: Vec<watch::Sender<bool>>,
    target_tasks: Vec<tokio::task::JoinHandle<Result<()>>>,
    native_addresses: Vec<std::net::SocketAddr>,
    control_stops: Vec<watch::Sender<bool>>,
    control_tasks: Vec<tokio::task::JoinHandle<Result<()>>>,
    control_observers: Vec<std::sync::Weak<kasumi_engine::Database>>,
    probes: Arc<TargetCallProbes>,
    source_observer: std::sync::Weak<kasumi_engine::Database>,
    control_dispatch_node: u64,
    request: Option<RecoveryStart>,
}
impl Fixture {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        directory: &std::path::Path,
        credentials: Credentials,
        files: &[TlsFiles],
        ca: PathBuf,
        source: Uuid,
        control: Uuid,
        kms: &str,
        kms_certificate: &std::path::Path,
        cluster: &crate::runtime_cluster_storage::ClusterStorage,
        fenced_source: bool,
        inspect_signer_keys: bool,
    ) -> impl std::future::Future<Output = Self> {
        Box::pin(async move {
            let directory = directory.join("canonical-recovery");
            assert!(
                directory.is_dir(),
                "shared fixture roots must precede census"
            );
            let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).unwrap();
            let root = ControlSigningRoot {
                control_incarnation: control,
                public_key: hex::encode(key.public_key_raw()),
            };
            private_files::publish(&directory.join("control.pk8"), &key.serialize_der()).unwrap();
            let issuer_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).unwrap();
            let signing_root = kasumi_serving::test_utils::FixtureSigningRoot::from_pkcs8(
                &issuer_key.serialize_der(),
            )
            .unwrap();
            let manifest = AuthorityManifest {
                authority_id: Uuid::new_v4(),
                lifecycle_controls: BTreeMap::from([(control, root.public_key.clone())]),
                partitions: BTreeMap::from([(
                    0,
                    AuthorityPartition {
                        group: "runtime-issuer".into(),
                        public_key: signing_root.public_key(),
                    },
                )]),
                // This fixture performs a full three-node backup and recovery
                // over durable native storage. Give background renewal enough
                // headroom while those synchronous writes occupy the runtime.
                // Installations issue 10 s leases: the override below runs the
                // same recovery at that renewal cadence on a quiet host.
                max_lease_ms: native_timing("KASUMI_TEST_RECOVERY_MAX_LEASE_MS").unwrap_or(60_000),
                clock_rate_error_ppm: 0,
            };
            let signing = signing_root.install(manifest.clone(), 0).unwrap();
            let partition = manifest.control_partition(0).unwrap();
            let installation = LifecycleInstallation {
                root: root.clone(),
                generation: 1,
                partitions: BTreeMap::from([(partition.key(), partition)]),
                max_intents: 1000,
                max_changes: 64,
                max_state_bytes: 8 << 20,
            };
            let auth = AuthConfig {
                issuer: "https://runtime-identity.example".into(),
                audience: "https://runtime.example".into(),
                source: crate::auth::AuthKeySource::ExternalOAuth {
                    jwks_uri: format!("{kms}/recovery-jwks"),
                    trusted_ca_pem: Some(std::fs::read_to_string(kms_certificate).unwrap()),
                },
                algorithms: vec![jsonwebtoken::Algorithm::EdDSA],
                access_token_types: BTreeSet::from(["at+jwt".into()]),
                mcp_audience: None,
                require_certificate_binding: false,
            };
            let target = Uuid::new_v4();
            let source_token = credentials.token(
                "acme-admin",
                "acme",
                CredentialResource::Database {
                    incarnation: source,
                },
            );
            let target_token = credentials.token(
                "acme-admin",
                "acme",
                CredentialResource::Database {
                    incarnation: target,
                },
            );
            let control_token = credentials.token(
                OPERATOR,
                CONTROL_TENANT,
                CredentialResource::Control {
                    incarnation: control,
                },
            );
            for (name, value) in [
                ("source.jwt", source_token.clone()),
                ("target.jwt", target_token.clone()),
                ("control.jwt", control_token.clone()),
                (
                    "custody.jwt",
                    credentials.token(
                        "acme-admin",
                        "acme",
                        CredentialResource::Custody {
                            incarnation: source,
                        },
                    ),
                ),
                (
                    "issuer-admin.jwt",
                    credentials.token(
                        OPERATOR,
                        &format!("kasumi.authority.{}.0", manifest.authority_id),
                        CredentialResource::Authority {
                            authority_id: manifest.authority_id,
                            partition: 0,
                        },
                    ),
                ),
                ("transit.token", "test-runtime-token".into()),
            ] {
                private_files::publish(&directory.join(name), value.as_bytes()).unwrap();
            }
            if inspect_signer_keys {
                let token = credentials.token_with_scope(
                    OPERATOR, &format!("kasumi.authority.{}.0", manifest.authority_id),
                    CredentialResource::Authority {authority_id: manifest.authority_id, partition: 0},
                    "kasumi:read");
                private_files::publish(&directory.join("issuer-catalog.jwt"), token.as_bytes()).unwrap();
            }
            let mut sockets = Vec::new();
            for _ in 0..3 {
                sockets.push(TcpListener::bind("127.0.0.1:0").await.unwrap());
            }
            let endpoints: BTreeMap<_, _> = sockets
                .iter()
                .enumerate()
                .map(|(index, socket)| {
                    (
                        (index + 1) as u64,
                        AuthorityEndpoint {
                            endpoint: format!(
                                "https://localhost:{}",
                                socket.local_addr().unwrap().port()
                            ),
                            certificate_pins: BTreeSet::from([hex::encode(
                                files[index].load().unwrap().certificate_pin(),
                            )]),
                        },
                    )
                })
                .collect();
            let authority_install = kasumi_authority::AuthorityInstallation {
                manifest: manifest.clone(),
                partition: 0,
            };
            // Issuer physical identities are separate from source/target verifiers.
            let authority_ids = (1..=3)
                .map(|node_id| kasumi_serving::TrustVerifierIdentity {
                    installation_id: Uuid::new_v4(),
                    node_id,
                })
                .collect::<Vec<_>>();
            let members = endpoints
                .iter()
                .map(|(id, endpoint)| {
                    (
                        *id,
                        kasumi_serving::AuthorityMember {
                            verifier: authority_ids[*id as usize - 1].clone(),
                            endpoint: endpoint.endpoint.clone(),
                            failure_domain: format!("issuer-zone-{id}"),
                            certificate_pins: endpoint.certificate_pins.clone(),
                        },
                    )
                })
                .collect::<BTreeMap<_, _>>();
            let bootstrap = kasumi_authority::AuthorityBootstrap {
                initial_signer_certificate: signing.signer.certificate().clone(),
                administrators: BTreeSet::from([OPERATOR.into()]),
                capacity: kasumi_serving::AuthorityCapacity {
                    max_tenants: 100,
                    max_state_bytes: 16 << 20,
                    maintenance_reserve_bytes: 1 << 20,
                },
                membership: kasumi_serving::AuthorityMembership {
                    voters: BTreeSet::from([1, 2, 3]),
                    members: members.clone(),
                },
            };
            let mut issuers = Vec::new();
            let mut issuer_stores = Vec::new();
            let mut issuer_nodes = Vec::new();
            let mut issuer_audits = Vec::new();
            let mut issuer_signers = Vec::new();
            let mut issuer_networks = Vec::new();
            let mut issuer_stops = Vec::new();
            let mut issuer_tasks = Vec::new();
            for (index, socket) in sockets.into_iter().enumerate() {
                let id = (index + 1) as u64;
                let admission = cluster.storage.facade(cluster.storage.policy()).unwrap();
                let disk = cluster
                    .storage
                    .open_persistent(&cluster.persistent)
                    .unwrap();
                let audit_node = NodeStore::create_new(
                    directory.join(format!("persistent/issuer-audit-{id}.kv")),
                    Uuid::new_v4(),
                    disk.clone(),
                    cluster
                        .storage
                        .open_scratch(&cluster.issuer_scratch[index][0])
                        .unwrap(),
                    disk.native_storage_config(),
                )
                .unwrap();
                issuer_nodes.push(audit_node.clone());
                let audit = SecurityAudit::initialize(
                    TenantStore::initialize_catalog_fixture(
                        audit_node,
                        kasumi_engine::SECURITY_TENANT.into(),
                        Arc::new(LocalKeyProvider::new([0xA0 + id as u8; 32])),
                    )
                    .await
                    .unwrap(),
                    AuditRetentionBudget {
                        hot_bytes: 64 << 20,
                        archive_bytes: 64 << 30,
                    },
                    admission.clone(),
                )
                .unwrap();
                let node = NodeStore::create_new(
                    directory.join(format!("persistent/issuer-{id}.kv")),
                    Uuid::new_v4(),
                    disk.clone(),
                    cluster
                        .storage
                        .open_scratch(&cluster.issuer_scratch[index][1])
                        .unwrap(),
                    disk.native_storage_config(),
                )
                .unwrap();
                issuer_nodes.push(node.clone());
                let stores = TenantStorageSet::initialize_catalogs(
                    node,
                    authority_install.tenant(),
                    Arc::new(LocalKeyProvider::new([40 + id as u8; 32])),
                    Arc::new(LocalKeyProvider::new([50 + id as u8; 32])),
                    kasumi_store::StorageAccess::independent_authority(&manifest, 0).unwrap(),
                )
                .await
                .unwrap();
                kasumi_authority::IndependentAuthority::initialize_storage(
                    &stores,
                    &authority_install,
                    &bootstrap,
                    &authority_ids[index],
                )
                .unwrap();
                let network = ClusterNetwork::new(
                    id,
                    &files[index].load().unwrap(),
                    &std::fs::read(&ca).unwrap(),
                    endpoints
                        .iter()
                        .map(|(node_id, endpoint)| crate::cluster::PeerConfig {
                            node_id: *node_id,
                            endpoint: endpoint.endpoint.clone(),
                            certificate_pins: endpoint
                                .certificate_pins
                                .iter()
                                .map(|pin| parse_certificate_pin(pin).unwrap())
                                .collect(),
                        })
                        .collect(),
                    crate::cluster::PeerLimits::default(),
                )
                .unwrap();
                network.install_audit(audit.clone()).unwrap();
                let authority = kasumi_authority::IndependentAuthority::open_existing_replicated(
                    stores.clone(),
                    authority_install.clone(),
                    signing
                        .for_verifier(authority_ids[index].clone())
                        .unwrap()
                        .signer,
                    id,
                    kasumi_authority::AuthorityNodeSettings {
                        resource_budget_bytes: 16 << 20,
                        installed_members: members.clone(),
                    },
                    network.clone(),
                    kasumi_raft::server_config(),
                    crate::authority_runtime::request_budget(&admission).unwrap(),
                    admission.snapshot_buffer_owner().unwrap(),
                )
                .await
                .unwrap();
                if inspect_signer_keys {
                    let verifier = &authority_ids[index];
                    let signer = TenantStore::initialize_catalog(
                        issuer_nodes.last().unwrap().clone(), verifier.tenant(),
                        Arc::new(LocalKeyProvider::new([80 + id as u8; 32])),
                        kasumi_store::StorageAccess::live_signer_trust(verifier.clone()).unwrap()
                    ).await.unwrap();
                    authority.install_operational_key_catalogs(audit.store(), &signer).unwrap();
                    let inventory: Arc<dyn kasumi_raft::member_catalog::MemberAuditInventory> = audit.clone();
                    authority.install_audit_archive_inventory(audit.store(), &inventory).unwrap();
                    issuer_signers.push(signer);
                }
                network
                    .register_group(
                        "runtime-issuer".into(),
                        authority.raft_group().raft().clone(),
                        BTreeSet::from([1, 2, 3]),
                    )
                    .unwrap();
                let authenticator = crate::auth::Authenticator::with_test_keys(
                    auth.clone(),
                    serde_json::from_value(credentials.jwks.clone()).unwrap(),
                )
                .await;
                authenticator.install_audit(audit.clone()).unwrap();
                let router = network.router().merge(
                    tonic::service::Routes::new(
                        crate::rpc::NativeAuthority::new(authority.clone(), authenticator)
                            .service(),
                    )
                    .into_axum_router(),
                );
                let (stop, stopped) = watch::channel(false);
                // The fenced-source test isolates startup after real signed issuer
                // enrollment. Audited issuer HA remains a separate release gate;
                // every other canonical recovery case uses the durable sink.
                let handshake_audit: Arc<dyn tls::TlsHandshakeAudit> = if fenced_source {
                    Arc::new(FixtureAudit)
                } else {
                    audit.clone()
                };
                issuer_tasks.push(tokio::spawn(tls::serve_tls(
                    socket,
                    network.server_tls(),
                    router,
                    ListenerLimits::default(),
                    handshake_audit,
                    stopped,
                )));
                issuer_stops.push(stop);
                issuer_networks.push(network);
                issuer_stores.push(stores);
                issuer_audits.push(audit);
                issuers.push(authority);
            }
            issuers[0].initialize().await.unwrap();
            tokio::time::timeout(Duration::from_secs(30), async {
                loop {
                    for issuer in &issuers {
                        let metrics = issuer.raft_group().raft().metrics().borrow().clone();
                        if metrics.current_leader == Some(metrics.id)
                            && matches!(
                                tokio::time::timeout(
                                    Duration::from_secs(2),
                                    issuer.raft_group().linearizable_barrier(),
                                )
                                .await,
                                Ok(Ok(_))
                            )
                        {
                            return;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap_or_else(|_| {
                let progress = issuers
                    .iter()
                    .map(|issuer| {
                        let metrics = issuer.raft_group().raft().metrics().borrow().clone();
                        format!(
                            "id={} leader={:?} term={} state={:?} applied={:?} running={:?}",
                            metrics.id,
                            metrics.current_leader,
                            metrics.current_term,
                            metrics.state,
                            metrics.last_applied,
                            metrics.running_state,
                        )
                    })
                    .collect::<Vec<_>>();
                let audits = issuer_audits
                    .iter()
                    .map(|audit| audit.status().map_err(|error| error.to_string()))
                    .collect::<Vec<_>>();
                let transport_free = issuer_networks
                    .iter()
                    .map(|network| network.fixture_transport_free_slots())
                    .collect::<Vec<_>>();
                let listener_finished = issuer_tasks
                    .iter()
                    .map(|task| task.is_finished())
                    .collect::<Vec<_>>();
                panic!(
                    "issuer quorum did not become linearizable: {progress:?}; audit_status={audits:?}; transport_free={transport_free:?}; listener_finished={listener_finished:?}"
                )
            });
            let verifier_ids = (1..=3)
                .map(|node_id| kasumi_serving::TrustVerifierIdentity {
                    installation_id: Uuid::new_v4(),
                    node_id,
                })
                .collect();
            let mut result = Self {
                directory,
                credentials,
                auth,
                files: files.to_vec(),
                ca,
                root,
                installation,
                install_command: Uuid::new_v4(),
                manifest,
                signing,
                endpoints,
                issuers,
                issuer_stores,
                issuer_nodes,
                storage: cluster.storage.clone(),
                issuer_audits,
                issuer_signers,
                issuer_networks,
                issuer_stops,
                issuer_tasks,
                verifier_ids,
                source,
                target,
                source_token,
                target_token,
                control_token,
                target_configs: Vec::new(),
                source_destinations: BTreeMap::new(),
                targets: Vec::new(),
                target_stops: Vec::new(),
                target_tasks: Vec::new(),
                native_addresses: Vec::new(),
                control_stops: Vec::new(),
                control_tasks: Vec::new(),
                control_observers: Vec::new(),
                probes: Default::default(),
                source_observer: std::sync::Weak::new(),
                control_dispatch_node: 0,
                request: None,
            };
            result.enroll_tenant("acme", source).await;
            result
        })
    }
    fn path(&self, name: &str) -> String {
        self.directory.join(name).display().to_string()
    }
    fn node(&self, index: usize) -> NodeIdentity {
        NodeIdentity {
            node_id: (index + 1) as u64,
            verifier: self.verifier_ids[index].clone(),
            principal: format!("runtime-node-{}", index + 1),
            certificate_sha256: hex::encode(self.files[index].load().unwrap().certificate_pin()),
        }
    }
    pub async fn enroll_tenant(&mut self, tenant: &str, incarnation: Uuid) {
        let request = kasumi_serving::AuthorityCommand {
            tenant: tenant.into(),
            command_id: Uuid::new_v4(),
            expected_policy_epoch: 1,
            not_after_ms: kasumi_clock::EpochClock::system()
                .unwrap()
                .now_ms()
                .unwrap()
                + 60_000,
            action: kasumi_serving::AuthorityAction::Enroll {
                incarnation,
                nodes: (0..3).map(|index| self.node(index)).collect(),
            },
        };
        let config = self.authority(0);
        let endpoints = config.endpoints[&0]
            .iter()
            .map(|(id, endpoint)| {
                (
                    *id,
                    kasumi_client::KasumiClientConfig {
                        endpoint: endpoint.endpoint.clone(),
                        identity: config.tls.load().unwrap(),
                        trusted_ca_pem: std::fs::read(&self.ca).unwrap(),
                        server_certificate_pins: endpoint
                            .certificate_pins
                            .iter()
                            .map(|pin| parse_certificate_pin(pin).unwrap())
                            .collect(),
                    },
                )
            })
            .collect();
        let mut pool = kasumi_client::KasumiAuthorityPool::new(
            endpoints,
            self.signing.trust.clone(),
            Arc::new(
                kasumi_transport::credentials::FileCredentialSource::new(
                    self.path("issuer-admin.jwt"),
                )
                .unwrap(),
            ),
        )
        .unwrap();
        let receipt = pool
            .execute(&request, Duration::from_secs(30))
            .await
            .unwrap();
        assert!(
            !matches!(
                receipt.receipt.outcome,
                kasumi_serving::AuthorityOutcome::Rejected { .. }
            ),
            "{:?}",
            receipt.receipt
        );
    }
    fn authority(&self, index: usize) -> ServingAuthorityConfig {
        ServingAuthorityConfig {
            manifest: self.manifest.clone(),
            endpoints: BTreeMap::from([(0, self.endpoints.clone())]),
            tls: self.files[index].clone(),
            server_ca: self.ca.clone(),
            catalog_bearer_files: if self.issuer_signers.is_empty() { BTreeMap::new() }
                else { BTreeMap::from([(0, self.path("issuer-catalog.jwt"))]) },
            bearer_files: BTreeMap::from([(0, self.path(&format!("node-{}.jwt", index + 1)))]),
            principal: self.node(index).principal,
        }
    }
    pub async fn configure(&self, config: &mut RuntimeConfig, index: usize) {
        config.auth = self.auth.clone();
        let grants = &mut config.hosted_control_mut().unwrap().initial_policy.grants;
        for member in 0..self.verifier_ids.len() {
            grants.push(Grant {
                principal: self.node(member).principal,
                collection: Some("target_recovery_observations".into()),
                actions: BTreeSet::from([Action::Read]),
            });
        }
        config.hosted_control_mut().unwrap().lifecycle =
            Some(crate::lifecycle_runtime::LifecycleRuntimeConfig {
                command_id: self.install_command,
                installation: self.installation.clone(),
                signing_key: self.directory.join("control.pk8"),
                recovery: None,
            });
        assert!(
            config
                .hosted_control()
                .unwrap()
                .initial_policy
                .grants
                .iter()
                .any(|grant| grant.principal == OPERATOR)
        );
        let token = self.credentials.token(
            &self.node(index).principal,
            &format!("kasumi.authority.{}.0", self.manifest.authority_id),
            CredentialResource::Authority {
                authority_id: self.manifest.authority_id,
                partition: 0,
            },
        );
        private_files::publish(
            &self.directory.join(format!("node-{}.jwt", index + 1)),
            token.as_bytes(),
        )
        .unwrap();
        let hosted = config.control.as_mut().unwrap();
        for keys in [
            &mut hosted.keys,
            &mut hosted.custody_keys,
            &mut config.security_audit.keys,
        ]
        .into_iter()
        .chain(
            config
                .tenants
                .iter_mut()
                .flat_map(|tenant| [&mut tenant.keys, &mut tenant.custody_keys]),
        ) {
            keys.transit_mut().unwrap().token_file = self.path("transit.token");
        }
        let mut keys = config.hosted_control().unwrap().keys.clone();
        keys.transit_mut().unwrap().key_name = format!("verifier-{}", index + 1);
        let verifier = crate::signer_runtime::SignerVerifierConfig {
            max_background_workers: 64,
            identity: self.verifier_ids[index].clone(),
            database_path: self
                .directory
                .join(format!("persistent/verifier-{}/trust.kv", index + 1)),
            keys,
        };
        let verifier_root = verifier.database_path.parent().unwrap();
        private_files::check_directory(verifier_root).unwrap();
        crate::signer_runtime::InitializeSignerVerifier {
            admission: config.admission.clone(),
            persistent_disk: config.persistent_disk.clone(),
            scratch_disk: config.scratch_disk.clone(),
            verifier: verifier.clone(),
            initial_certificates: vec![self.signing.signer.certificate().clone()],
        }
        .initialize_with_storage(self.storage.clone())
        .await
        .unwrap_or_else(|error| panic!("signer verifier fixture initialization failed: {error:?}"));
        config.signer_verifier = Some(verifier);
        config.serving_authorities = BTreeMap::from([("issuer".into(), self.authority(index))]);
        config.tenants[0].serving = TenantServingConfig::Independent {
            authority: "issuer".into(),
        };
    }
    pub async fn context(&self, target: bool) -> RequestContext {
        let auth = crate::auth::Authenticator::with_test_keys(
            self.auth.clone(),
            serde_json::from_value(self.credentials.jwks.clone()).unwrap(),
        )
        .await;
        auth.install_audit(self.issuer_audits[0].clone()).unwrap();
        auth.authenticate(&format!(
            "Bearer {}",
            if target {
                &self.target_token
            } else {
                &self.source_token
            }
        ))
        .await
        .unwrap()
    }
}

impl Fixture {
    fn admin(&self, endpoint: String, server: usize, credential: &str) -> AdminClientConfig {
        AdminClientConfig {
            endpoint,
            identity: self.files[0].clone(),
            server_ca: self.ca.clone(),
            server_certificate_pins: vec![hex::encode(
                self.files[server].load().unwrap().certificate_pin(),
            )],
            token_file: self.path(credential),
        }
    }
    async fn authenticator(&self, audit: Arc<SecurityAudit>) -> Arc<crate::auth::Authenticator> {
        let auth = crate::auth::Authenticator::with_test_keys(
            self.auth.clone(),
            serde_json::from_value(self.credentials.jwks.clone()).unwrap(),
        )
        .await;
        auth.install_audit(audit).unwrap();
        auth
    }
    pub fn install_targets(
        &mut self,
        configurations: &[RuntimeConfig],
        handles: &[Handles],
        controls: &[Arc<kasumi_engine::Database>],
        source: &Arc<kasumi_engine::Database>,
        checkpoint: FullBackupCheckpoint,
    ) -> impl std::future::Future<Output = ()> {
        Box::pin(async move {
            let control_leader = quorum_ready_leader(controls, "canonical Control dispatch").await;
            assert_eq!(controls.len(), 3);
            self.control_observers = controls.iter().map(Arc::downgrade).collect();
            self.source_observer = Arc::downgrade(source);
            let source_node = source.raft_group().raft().metrics().borrow().id;
            let source_index = usize::try_from(source_node - 1).unwrap();
            // This fixture shares one physical disk. All materializers use the
            // original source's real enrolled namespace and retained installed
            // verifier; another node's identity cannot reopen that namespace.
            self.source_destinations = crate::backup_destination_installation::open_destinations(
                &configurations[source_index].backup_destinations,
                handles[source_index]
                    .audit
                    .store()
                    .persistent_disk()
                    .clone(),
                None,
                handles[source_index].verifier.as_deref(),
            )
            .unwrap();
            self.control_dispatch_node = controls[control_leader]
                .raft_group()
                .raft()
                .metrics()
                .borrow()
                .id;
            let mut control_sockets = Vec::new();
            let mut control_endpoints = BTreeMap::new();
            for index in 0..controls.len() {
                let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
                control_endpoints.insert(
                    index as u64 + 1,
                    AuthorityEndpoint {
                        endpoint: format!(
                            "https://localhost:{}",
                            socket.local_addr().unwrap().port()
                        ),
                        certificate_pins: BTreeSet::from([hex::encode(
                            self.files[index].load().unwrap().certificate_pin(),
                        )]),
                    },
                );
                control_sockets.push(socket);
            }
            let mut sockets = Vec::new();
            for _ in 0..3 {
                sockets.push(TcpListener::bind("127.0.0.1:0").await.unwrap());
            }
            self.native_addresses = sockets
                .iter()
                .map(|socket| socket.local_addr().unwrap())
                .collect();
            let mut nodes = BTreeMap::new();
            for (index, base) in configurations.iter().enumerate() {
                let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).unwrap();
                let attestation = self.directory.join(format!("target-{}.pk8", index + 1));
                private_files::publish(&attestation, &key.serialize_der()).unwrap();
                let node = self.node(index);
                let reader_path = self.path(&format!("phase-reader-{}.jwt", node.node_id));
                let reader = self.credentials.token_with_scope(
                    &node.principal,
                    CONTROL_TENANT,
                    CredentialResource::Control {
                        incarnation: self.root.control_incarnation,
                    },
                    "kasumi:read",
                );
                private_files::publish(Path::new(&reader_path), reader.as_bytes()).unwrap();
                nodes.insert(
                    node.node_id,
                    LifecycleNode {
                        node_id: node.node_id,
                        verifier: node.verifier.clone(),
                        principal: node.principal.clone(),
                        certificate_sha256: node.certificate_sha256.clone(),
                        attestation_public_key: hex::encode(key.public_key_raw()),
                    },
                );
                let mut config = base.clone();
                config.backup_destinations =
                    configurations[source_index].backup_destinations.clone();
                let target_key = |name: &str| {
                    let mut key = base.tenants[0].keys.clone();
                    key.transit_mut().unwrap().key_name = format!("target-{}-{name}", index + 1);
                    key
                };
                config.target_recovery = Some(TargetRecoveryConfig {
                    control_root: self.root.clone(),
                    control_endpoints: control_endpoints.clone(),
                    writer_observation_bearer_file: None,
                    phase_observation_bearer_file: Some(reader_path),
                    control_tls: self.files[index].clone(),
                    control_ca: self.ca.clone(),
                    node,
                    attestation_key: attestation,
                    issuer_admin_bearer_file: BTreeMap::from([(
                        self.manifest.authority_id,
                        self.path("issuer-admin.jwt"),
                    )]),
                    journal_path: self
                        .directory
                        .join(format!("persistent/target-journal-{}.kv", index + 1)),
                    journal_keys: target_key("journal"),
                    generation_root: self
                        .directory
                        .join(format!("persistent/target-generations-{}", index + 1)),
                    tenants: BTreeMap::from([(
                        "acme".into(),
                        TargetTenantTemplate {
                            authority: "issuer".into(),
                            audit_placement: crate::audit_destination::TenantAuditPlacementConfig::LocalReplicaOnly,
                            application_keys: target_key("application"),
                            custody_keys: target_key("custody"),
                            source_backups: BTreeMap::from([(
                                self.source,
                                TargetBackupSource {
                                    read_key_binding: Some(crate::local_recovery::keys::RecoveryKeys::open_with(&base.tenants[0].keys, &[], Arc::new(crate::runtime::file_secret)).unwrap().digest().unwrap()),
                                    historical_keys: vec![],
                                    destination_alias: "primary".into(),
                                    keys: base.tenants[0].keys.clone(),
                                },
                            )]),
                        },
                    )]),
                    limits: TargetRunnerLimits {
                        journal: TargetJournalLimits {
                            max_metadata_bytes: 32 << 20,
                        },
                        max_live_generations: 4,
                        // Native durable target work and Control quorum reads
                        // share this host during the full recovery fixture.
                        operation_timeout_ms: 120_000,
                    },
                });
                crate::target_journal_installation::initialize_with_storage(
                    config.clone(),
                    self.storage.clone(),
                )
                .await
                .unwrap();
                self.target_configs.push(config);
            }
            let source_purpose = kasumi_types::staged_digest(
                source
                    .raft_group()
                    .storage_domains()
                    .application()
                    .storage_access()
                    .purpose(),
            )
            .unwrap()
            .0;
            let source_gate = source
                .raft_group()
                .storage_domains()
                .application()
                .storage_access()
                .serving_gate()
                .unwrap();
            source_gate.check().unwrap();
            let materialization = TargetMaterializationInput {
                destination_alias: "primary".into(),
                backup_id: checkpoint.backup_id,
                source_purpose_sha256: source_purpose.clone(),
                target_incarnation: self.target,
                voters: configurations[0]
                    .replication
                    .as_ref()
                    .unwrap()
                    .peers
                    .iter()
                    .map(|peer| {
                        (
                            peer.node_id,
                            TargetPeer {
                                endpoint: peer.endpoint.clone(),
                                failure_domain: peer.failure_domain.clone(),
                            },
                        )
                    })
                    .collect(),
            };
            let route = RecoveryRoute {
                tenant: "acme".into(),
                source_incarnation: self.source,
                source_purpose_sha256: source_purpose.clone(),
                authority: "issuer".into(),
                issuer_admin_bearer_file: self.path("issuer-admin.jwt"),
                targets: nodes
                    .iter()
                    .map(|(id, node)| {
                        (
                            *id,
                            RecoveryMember {
                                node: node.clone(),
                                replication: materialization.voters[id].clone(),
                                client: self.admin(
                                    format!(
                                        "https://localhost:{}",
                                        self.native_addresses[*id as usize - 1].port()
                                    ),
                                    *id as usize - 1,
                                    "control.jwt",
                                ),
                            },
                        )
                    })
                    .collect(),
                source: Some(crate::recovery_runtime::RecoverySource {
                    members: configurations
                        .iter()
                        .enumerate()
                        .map(|(index, config)| {
                            (
                                index as u64 + 1,
                                AuthorityEndpoint {
                                    endpoint: format!(
                                        "https://localhost:{}",
                                        config.admin.listen.port()
                                    ),
                                    certificate_pins: BTreeSet::from([hex::encode(
                                        self.files[index].load().unwrap().certificate_pin(),
                                    )]),
                                },
                            )
                        })
                        .collect(),
                    identity: self.files[0].clone(),
                    server_ca: self.ca.clone(),
                    token_file: self.path("source.jwt"),
                }),
                source_custody: Some(crate::recovery_runtime::RecoverySource {
                    members: configurations
                        .iter()
                        .enumerate()
                        .map(|(index, config)| {
                            (
                                index as u64 + 1,
                                AuthorityEndpoint {
                                    endpoint: format!(
                                        "https://localhost:{}",
                                        config.admin.listen.port()
                                    ),
                                    certificate_pins: BTreeSet::from([hex::encode(
                                        self.files[index].load().unwrap().certificate_pin(),
                                    )]),
                                },
                            )
                        })
                        .collect(),
                    identity: self.files[0].clone(),
                    server_ca: self.ca.clone(),
                    token_file: self.path("custody.jwt"),
                }),
            };
            self.request = Some(RecoveryStart {
                operation_id: Uuid::new_v4(),
                tenant: "acme".into(),
                source_incarnation: self.source,
                source_authority_epoch: source_gate.identity().authority_epoch,
                target_incarnation: self.target,
                checkpoint,
                source_purpose_sha256: source_purpose,
                source_mode: RecoverySourceMode::Planned {
                    retirement_id: "replicated-restore".into(),
                    source_backup_destination: "primary".into(),
                },
                installation_sha256: kasumi_serving::digest(&self.installation).unwrap(),
                expected_policy_epoch: controls[control_leader]
                    .engine()
                    .generation()
                    .unwrap()
                    .state
                    .policy_epoch,
                authority_policy_epoch: 1,
                authority_partition: self.manifest.control_partition(0).unwrap().key(),
                dispatch_configuration_sha256: route
                    .digest(&configurations[control_leader].serving_authorities["issuer"])
                    .unwrap(),
                target_nodes: nodes,
                materialization,
                phase_timeout_ms: 120_000,
            });
            for (index, socket) in control_sockets.into_iter().enumerate() {
                let mut config = configurations[index].clone();
                config
                    .hosted_control_mut()
                    .unwrap()
                    .lifecycle
                    .as_mut()
                    .unwrap()
                    .recovery = Some(RecoveryRuntimeConfig {
                    routes: BTreeMap::from([("planned".into(), route.clone())]),
                });
                self.start_control(
                    socket,
                    config,
                    controls[index].clone(),
                    &handles[index],
                    index,
                )
                .await;
            }
            self.open_targets(handles, sockets).await;
        })
    }
    async fn start_control(
        &mut self,
        socket: TcpListener,
        config: RuntimeConfig,
        control: Arc<kasumi_engine::Database>,
        handles: &Handles,
        certificate: usize,
    ) {
        let signer = config
            .hosted_control()
            .unwrap()
            .lifecycle
            .as_ref()
            .unwrap()
            .signer()
            .unwrap();
        let auth = self.authenticator(handles.audit.clone()).await;
        let lifecycle =
            crate::rpc::NativeLifecycleControl::new(control.clone(), signer.clone(), auth.clone())
                .unwrap();
        let coordinator =
            ControlRecoveryCoordinator::new(&config, control.clone(), signer, handles.trusts.clone())
                .unwrap();
        let _ = coordinator
            .after_target_call
            .set(self.after_target_call_probe(control.raft_group().node_id()));
        let writers:Arc<dyn kasumi_engine::TargetWriterNetwork>=coordinator.clone();
        control.install_target_writer_network(Arc::downgrade(&writers)).unwrap();
        let lifecycle = lifecycle.with_writer_callbacks(coordinator.clone());
        let router = tonic::service::Routes::new(lifecycle.service())
            .add_service(crate::rpc::NativeRecoveryControl::new(coordinator, auth).service())
            .into_axum_router();
        let (stop, stopped) = watch::channel(false);
        self.control_tasks.push(tokio::spawn(tls::serve_tls(
            socket,
            kasumi_transport::server_config(
                &self.files[certificate].load().unwrap(),
                ClientAuthentication::Required {
                    trusted_ca_pem: &std::fs::read(&self.ca).unwrap(),
                },
            )
            .unwrap(),
            router,
            ListenerLimits::default(),
            handles.audit.clone(),
            stopped,
        )));
        self.control_stops.push(stop);
    }
    async fn open_targets(&mut self, handles: &[Handles], sockets: Vec<TcpListener>) {
        for (index, socket) in sockets.into_iter().enumerate() {
            let target = self.open_target(handles, index, socket).await;
            self.targets.push(target);
            // This fixture accepts the target owner directly instead of through
            // NodeRuntime's publication ticket; perform the same handoff only
            // after retaining the complete owner in the fixture inventory.
            self.targets
                .last()
                .unwrap()
                .activate_cache_warming()
                .unwrap();
        }
    }
    pub fn target_recovery_stages(&self, tenant: &str) -> Vec<(u64, &'static str)> {
        self.targets
            .iter()
            .map(|target| (target.node_id(), target.test_serving_recovery_stage(tenant)))
            .collect()
    }
    async fn open_target(
        &mut self,
        handles: &[Handles],
        index: usize,
        socket: TcpListener,
    ) -> Arc<TargetRecoveryRuntime> {
        let config = &self.target_configs[index];
        let target = TargetRecoveryRuntime::open(
            config.clone(),
            handles[index].trusts.clone(),
            Arc::new(file_secret),
            handles[index].audit.admission().clone(),
            handles[index].audit.clone(),
            handles[index].cluster.clone(),
            self.source_destinations.clone(),
            handles[index].registry.clone(),
            &handles[index].original_recoveries,
        )
        .await
        .unwrap();
        let mut service = crate::rpc::NativeTargetRecovery::new(
            target.clone(),
            self.authenticator(handles[index].audit.clone()).await,
        );
        *self.probes.runtimes[index].lock().unwrap() = Arc::downgrade(&target);
        let sibling = (index + 1) % self.target_configs.len();
        service.before_execute = Some(self.target_call_probe(sibling));
        let router = tonic::service::Routes::new(service.service()).into_axum_router();
        let (stop, stopped) = watch::channel(false);
        self.target_tasks.push(tokio::spawn(tls::serve_tls(
            socket,
            kasumi_transport::server_config(
                &self.files[index].load().unwrap(),
                ClientAuthentication::Required {
                    trusted_ca_pem: &std::fs::read(&self.ca).unwrap(),
                },
            )
            .unwrap(),
            router,
            ListenerLimits::default(),
            handles[index].audit.clone(),
            stopped,
        )));
        self.target_stops.push(stop);
        target
    }
    /// Runs inside each target RPC to `sibling`'s predecessor, before the
    /// target executes it, while the Control call is outstanding.
    fn target_call_probe(&self, sibling: usize) -> crate::rpc::TargetCallProbe {
        let probes = self.probes.clone();
        let reader = self.phase_reader(sibling);
        let target = self.target;
        let last = self.target_configs.len() as u64;
        Arc::new(
            move |receiving: u64,
                  request: kasumi_types::TargetRuntimeRequest|
                  -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
                let probes = probes.clone();
                let mut reader = reader.clone();
                Box::pin(async move {
                    match &request.step {
                        TargetRuntimeStep::Activate { .. } => {
                            // A different, already-started voter must be able to
                            // read its intent while this Activate RPC is in flight.
                            if probes.activate[sibling].get().is_none()
                                && let Ok(intent) = reader
                                    .observe_intent(request.command_id, Duration::from_secs(5))
                                    .await
                            {
                                let _ = probes.activate[sibling]
                                    .set(intent.observation().intent.request.command_id);
                            }
                        }
                        // The last voter's start: both other voters already started
                        // under this intent and read it through this dispatch.
                        TargetRuntimeStep::StartActivation { .. } if receiving == last => {
                            if probes.elected.get().is_none()
                                && let Some(election) = probes.election.get()
                            {
                                let elected =
                                    election.run(sibling as u64 + 1, request.command_id).await;
                                let _ = probes.elected.set(elected);
                            }
                        }
                        TargetRuntimeStep::ConfirmActivation(signed) => {
                            let outer = request.command_id;
                            let embedded = signed.observation.activation.intent.request.command_id;
                            if embedded != outer {
                                let _ = probes.cross_intent.set((outer, embedded));
                            }
                            // A still-started sibling renews during this call;
                            // its next renewal is then held after the issuer
                            // answers and released once the call has closed.
                            // A voter that already activated or confirmed has
                            // handed over to ordinary serving and may own no
                            // recovery phase, so the last confirmation, when
                            // every sibling has, cannot carry this probe.
                            if probes.renewed.get().is_none() {
                                // Which voter activated depends on the fixture
                                // mode, so take the sibling that still owns its
                                // recovery phase: neither this call's receiver
                                // nor one that already activated or confirmed.
                                let mut still_started = sibling;
                                for candidate in std::iter::once(sibling).chain(
                                    (0..last as usize).filter(|candidate| {
                                        *candidate != sibling
                                            && *candidate as u64 + 1 != receiving
                                    }),
                                ) {
                                    if probes.sibling_phase(candidate, target, outer).await.is_ok() {
                                        still_started = candidate;
                                        break;
                                    }
                                }
                                let sibling = still_started;
                                let renewed = probes.sibling_renews(sibling, target, outer).await;
                                let live = renewed.is_ok();
                                let _ = probes.renewed.set(renewed);
                                if live && probes.fenced.get().is_none() {
                                    match probes.pause_sibling(sibling, target, outer).await {
                                        Ok(paused) => {
                                            *probes.paused.lock().unwrap() = Some(paused)
                                        }
                                        Err(error) => {
                                            let _ = probes.fenced.set(Err(error));
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                })
            },
        )
    }
    /// Runs on the dispatching Control member after a target call returned and
    /// before its outcome is recorded. The ledger still names the pending
    /// confirmation and its dispatch callback is open, but no call is live.
    fn after_target_call_probe(&self, member: u64) -> crate::rpc::TargetCallProbe {
        use kasumi_transport::credentials::{CredentialSource, FileCredentialSource};
        let probes = self.probes.clone();
        let root = self.root.clone();
        let readers = Arc::new(
            (0..self.target_configs.len())
                .map(|voter| {
                    let target = self.target_configs[voter].target_recovery.as_ref().unwrap();
                    let bearer = FileCredentialSource::new(
                        target.phase_observation_bearer_file.as_ref().unwrap(),
                    )
                    .unwrap()
                    .load()
                    .unwrap();
                    let connection = target.control_connections().unwrap()[&member].clone();
                    (voter as u64 + 1, connection, bearer)
                })
                .collect::<Vec<_>>(),
        );
        Arc::new(
            move |receiving: u64,
                  request: kasumi_types::TargetRuntimeRequest|
                  -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
                let probes = probes.clone();
                let root = root.clone();
                let readers = readers.clone();
                Box::pin(async move {
                    if !matches!(request.step, TargetRuntimeStep::ConfirmActivation(_)) {
                        return;
                    }
                    let paused = probes.paused.lock().unwrap().take();
                    let sibling = paused.as_ref().map_or_else(
                        || {
                            readers
                                .iter()
                                .map(|(node, ..)| *node)
                                .find(|node| *node != receiving)
                                .unwrap()
                        },
                        |paused| paused.sibling,
                    );
                    if let Some(paused) = paused {
                        // Its first read passed during the live call. Its second,
                        // after the issuer answered, must not find one now.
                        paused.pause.release.notify_one();
                        let resumed = tokio::time::timeout(Duration::from_secs(10), async {
                            loop {
                                if let Some(current) = paused.pause.resumed_read.get() {
                                    break *current;
                                }
                                tokio::time::sleep(Duration::from_millis(20)).await;
                            }
                        })
                        .await;
                        let live = paused.gate.remaining().is_ok();
                        let extended = paused.gate.remaining().is_ok_and(|remaining| {
                            std::time::Instant::now() + remaining
                                > paused.expiry + Duration::from_millis(500)
                        });
                        let refusal = paused.pause.resumed_error.get().cloned().unwrap_or_default();
                        let inactive = refusal.contains(kasumi_types::INACTIVE_TARGET_CALLBACK_REASON);
                        let verdict = match resumed {
                            Ok(false) if inactive && live && !extended => Ok(format!(
                                "sibling {} second read refused as an inactive callback after the call to {receiving} closed; its live gate kept the same lease",
                                paused.sibling
                            )),
                            Ok(current) => Err(format!(
                                "sibling {} second read current={current} inactive={inactive} live={live} extended={extended} after the call closed: {refusal}",
                                paused.sibling
                            )),
                            Err(_) => Err(format!(
                                "sibling {} held renewal ended before its second read",
                                paused.sibling
                            )),
                        };
                        let _ = probes.fenced.set(verdict);
                    }
                    if probes.after_call.get().is_none() {
                        let (_, connection, bearer) =
                            readers.iter().find(|(node, ..)| *node == sibling).unwrap();
                        let read = tokio::time::timeout(Duration::from_secs(10), async {
                            let mut client = kasumi_client::KasumiLifecycleClient::connect(
                                connection,
                                kasumi_serving::ControlTrust::install(root).unwrap(),
                            )
                            .await?;
                            client.observe_intent(bearer, request.command_id).await
                        })
                        .await;
                        let verdict = match read {
                            Ok(Err(error)) if error.is_inactive_target_callback() => Ok(format!(
                                "sibling {sibling} refused by member {member} after the call to {receiving}"
                            )),
                            Ok(Err(error)) => Err(format!("sibling {sibling}: {error:?}")),
                            Ok(Ok(_)) => Err(format!(
                                "sibling {sibling} read {} without a live call",
                                request.command_id
                            )),
                            Err(_) => Err(format!("sibling {sibling} read elapsed")),
                        };
                        let _ = probes.after_call.set(verdict);
                    }
                })
            },
        )
    }
    fn phase_reader(&self, voter: usize) -> kasumi_client::KasumiLifecyclePool {
        let target = self.target_configs[voter].target_recovery.as_ref().unwrap();
        let credential = kasumi_transport::credentials::FileCredentialSource::new(
            target.phase_observation_bearer_file.as_ref().unwrap(),
        )
        .unwrap();
        kasumi_client::KasumiLifecyclePool::new(
            target.control_connections().unwrap(),
            kasumi_serving::ControlTrust::install(self.root.clone()).unwrap(),
            Arc::new(credential),
        )
        .unwrap()
    }
    async fn client(&self) -> kasumi_client::KasumiRecoveryPool {
        self.client_with_credential(&self.control_token)
    }
    /// Commit a real Control Start and observe its initial durable phase before
    /// any target effect is dispatched. This positive point read does not claim
    /// that the target has initialized or the recovery has finished.
    pub async fn assert_protected_prepare_status(&self, configurations: &[RuntimeConfig]) {
        let request = self.request.as_ref().unwrap();
        let mut native = self.client().await;
        let expected = match native.start(request, Duration::from_secs(5)).await {
            Ok(record) => record,
            Err(_) => self.status(&mut native, "protected Start outcome").await,
        };
        assert_eq!(expected.request, *request);
        assert_eq!(expected.phase, RecoveryPhase::Prepare);
        assert!(expected.pending_phase.is_none());
        self.assert_protected_status_record(configurations, &expected)
            .await;
    }

    pub async fn assert_data_member_service_inventories(
        &self,
        leader: &kasumi_engine::Database,
        handles: &[Handles],
    ) {
        use kasumi_raft::member_catalog::{CatalogPurpose, CatalogStart, MemberCatalogRequest};
        let group = leader.raft_group();
        let metrics = group.metrics();
        let mut observed = BTreeSet::new();
        let mut streams = BTreeSet::new();
        for (&id, node) in metrics.membership_config.membership().nodes() {
            let physical = &handles[usize::try_from(id - 1).unwrap()];
            let verifier = physical
                .verifier
                .as_ref()
                .unwrap()
                .identity_for(physical.audit.store().persistent_disk())
                .unwrap();
            let mut request = MemberCatalogRequest {
                nonce: Uuid::new_v4(),
                leader: metrics.id,
                term: metrics.current_term,
                membership: *metrics.membership_config.log_id(),
                applied: metrics.last_applied.unwrap(),
                purpose: CatalogPurpose::DataSigner {
                    installation_id: verifier.installation_id,
                },
                start: CatalogStart::First,
                limit: 4,
            };
            let report = if id == metrics.id {
                let reply = leader.member_key_catalog(request.clone()).await.unwrap();
                leader
                    .check_member_catalog_release(&reply, &request)
                    .await
                    .unwrap();
                let kasumi_raft::RpcResponse::MemberSignerCatalog(report) = &*reply else {
                    panic!("local Data verifier returned an unrelated catalog");
                };
                (**report).clone()
            } else {
                let report = group
                    .read_member_signer_catalog(id, node, &request)
                    .await
                    .unwrap();
                request.purpose = CatalogPurpose::DataSigner {
                    installation_id: Uuid::new_v4(),
                };
                assert!(
                    group
                        .read_member_signer_catalog(id, node, &request)
                        .await
                        .is_err()
                );
                request.purpose = CatalogPurpose::ControlSigner;
                assert!(
                    group
                        .read_member_signer_catalog(id, node, &request)
                        .await
                        .is_err()
                );
                report
            };
            assert_eq!(report.verifier, verifier);
            assert!(!report.entries.is_empty());
            assert!(observed.insert(report.catalog));

            request.purpose = CatalogPurpose::DataServiceAudit {
                installation_id: verifier.installation_id,
            };
            let audit = if id == metrics.id {
                let reply = leader.member_key_catalog(request.clone()).await.unwrap();
                leader
                    .check_member_catalog_release(&reply, &request)
                    .await
                    .unwrap();
                let kasumi_raft::RpcResponse::MemberAuditCatalog(report) = &*reply else {
                    panic!("local Data audit returned an unrelated catalog");
                };
                (**report).clone()
            } else {
                let report = group
                    .read_member_audit_catalog(id, node, &request)
                    .await
                    .unwrap();
                request.purpose = CatalogPurpose::DataServiceAudit {
                    installation_id: Uuid::new_v4(),
                };
                assert!(
                    group
                        .read_member_audit_catalog(id, node, &request)
                        .await
                        .is_err()
                );
                request.purpose = CatalogPurpose::ServiceAudit;
                assert!(
                    group
                        .read_member_audit_catalog(id, node, &request)
                        .await
                        .is_err()
                );
                report
            };
            assert_eq!(
                audit.stream,
                physical.audit.status().unwrap().position.stream_id
            );
            physical
                .audit
                .store()
                .visit_wrapping_identities(|catalog, _, _, _| {
                    assert_eq!(audit.catalog, catalog);
                    Ok(())
                })
                .unwrap();
            assert!(audit.unreadable_objects.is_empty() && !audit.truncated);
            assert!(observed.insert(audit.catalog));
            assert!(streams.insert(audit.stream));
        }
        assert_eq!(observed.len(), 6);
        assert_eq!(streams.len(), 3);
    }

    pub async fn assert_authority_signer_inventory(&self, control: &kasumi_engine::Database, handles: &[Handles]) {
        use kasumi_types::{KeyCatalogDomain, KeyReference, KeyRetentionCoverage, KeyRetentionScope, MissingKeyDependency, ReadKeyRetentionRequest};
        let auth = self.authenticator(self.issuer_audits[0].clone()).await;
        let operator = auth.authenticate(&format!("Bearer {}", self.control_token)).await.unwrap();
        let request = ReadKeyRetentionRequest {scope: KeyRetentionScope::Signer {}, cursor: None, limit: 64};
        let missing = MissingKeyDependency::AuthorityPartitionUnreported {authority_id:self.manifest.authority_id, partition:0};
        let mut lookup = request.clone();
        let mut entries = std::collections::BTreeSet::new();
        loop {
            let page = control.read_key_retention(&operator, lookup.clone()).await.unwrap();
            assert!(matches!(&page.coverage, KeyRetentionCoverage::Complete { .. }), "incomplete signer coverage: {:?}", page.coverage);
            for entry in &page.entries { assert!(entries.insert(entry.clone()), "repeated signer entry"); }
            lookup.cursor = page.next_cursor.clone();
            if lookup.cursor.is_none() { break; }
        }
        for (i, signer) in self.issuer_signers.iter().enumerate() {
            let node = i as u64 + 1;
            let catalogs = entries.iter().filter_map(|entry| match entry.reference {
                KeyReference::Catalog {node_id, catalog_id, domain: KeyCatalogDomain::LiveSignerTrust} if node_id == node => Some(catalog_id),
                _ => None,
            }).collect::<std::collections::BTreeSet<_>>();
            assert_eq!(catalogs.len(), 2, "one Control and one independent issuer signer per installed node");
            signer.visit_wrapping_identities(|id, provider, key_ref, version| {
                assert!(entries.iter().any(|entry| entry.key.provider == provider && entry.key.key_ref == key_ref && entry.key.version == version &&
                    matches!(entry.reference, KeyReference::Catalog {node_id, catalog_id, domain: KeyCatalogDomain::LiveSignerTrust}
                        if node_id == i as u64 + 1 && catalog_id == id)));
                Ok(())
            }).unwrap();
        }
        let audit_request = ReadKeyRetentionRequest {
            scope: KeyRetentionScope::SecurityAudit {},
            limit: 1,
            cursor: None,
        };
        let mut audit_query = audit_request.clone();
        let mut audit_entries = std::collections::BTreeSet::new();
        let mut first_cursor = None;
        loop {
            let audit = control.read_key_retention(&operator, audit_query.clone()).await.unwrap();
            assert!(matches!(&audit.coverage, KeyRetentionCoverage::Complete { .. }),
                "physical Control audits and independent issuer coverage: {:?}", audit.coverage);
            audit_entries.extend(audit.entries.iter().cloned());
            audit_query.cursor = audit.next_cursor.clone();
            if first_cursor.is_none() { first_cursor = audit_query.cursor.clone(); }
            if audit_query.cursor.is_none() { break; }
        }
        for (index, audit) in handles.iter().map(|h| &h.audit).enumerate().chain(self.issuer_audits.iter().enumerate()) {
            audit.store().visit_wrapping_identities(|catalog, provider, key_ref, version| {
                assert!(audit_entries.iter().any(|entry| entry.key.provider == provider
                    && entry.key.key_ref == key_ref && entry.key.version == version
                    && matches!(entry.reference, KeyReference::Catalog {node_id, catalog_id,
                        domain: KeyCatalogDomain::SecurityAudit} if node_id == index as u64 + 1 && catalog_id == catalog)));
                Ok(())
            }).unwrap();
        }
        self.issuer_audits[1].store().rotate_data_key().await.unwrap();
        let stale_issuer = ReadKeyRetentionRequest { cursor: first_cursor, ..audit_request.clone() };
        assert!(matches!(control.read_key_retention(&operator, stale_issuer).await,
            Err(error) if error.code == kasumi_types::ErrorCode::CursorExpired));
        let fresh = control.read_key_retention(&operator, audit_request.clone()).await.unwrap();
        let peer = handles.iter().enumerate()
            .find(|(index, _)| *index as u64 + 1 != control.raft_group().node_id()).unwrap().1;
        peer.audit.store().rotate_data_key().await.unwrap();
        let stale_audit = ReadKeyRetentionRequest { cursor: Some(fresh.next_cursor.clone().unwrap()), ..audit_request.clone() };
        drop(fresh);
        assert!(matches!(control.read_key_retention(&operator, stale_audit).await,
            Err(error) if error.code == kasumi_types::ErrorCode::CursorExpired));
        let short = ReadKeyRetentionRequest {limit: 1, ..request.clone()};
        let page = control.read_key_retention(&operator, short.clone()).await.unwrap();
        let cursor = page.next_cursor.clone().unwrap();
        drop(page);
        self.issuer_signers[1].rotate_data_key().await.unwrap();
        let result = control.read_key_retention(&operator, ReadKeyRetentionRequest {cursor: Some(cursor), ..short}).await;
        assert!(matches!(result, Err(error) if error.code == kasumi_types::ErrorCode::CursorExpired));
        let path = self.directory.join("issuer-catalog.jwt");
        let original = Zeroizing::new(std::fs::read(&path).unwrap());
        private_files::replace(&path, self.control_token.as_bytes()).unwrap();
        let refused = control.read_key_retention(&operator, request).await;
        let refused_audit = control.read_key_retention(&operator, audit_request).await;
        private_files::replace(&path, &original).unwrap();
        let refused = refused.unwrap();
        assert!(matches!(&refused.coverage, KeyRetentionCoverage::Incomplete {missing: gaps, ..} if gaps.contains(&missing)));
        let refused_audit = refused_audit.unwrap();
        assert!(matches!(&refused_audit.coverage, KeyRetentionCoverage::Incomplete {missing: gaps, ..} if gaps.contains(&missing)));
    }
    // Keep the real Control callback open while direct wire probes check the
    // same marked attempt. The coordinator then consumes its own status reply.
    async fn probe_status_during_resume(
        &self,
        control: &mut kasumi_client::KasumiRecoveryPool,
        receiver: &TargetRecoveryRuntime,
        probes: impl std::future::Future<Output = ()>,
    ) {
        let (entered, release) = receiver.test_pause_next_status();
        let resume = self.step(control);
        tokio::pin!(resume);
        tokio::select! {
            result = &mut resume => panic!("coordinator ended before requesting target status: {result:?}"),
            result = entered => result.expect("target must receive the coordinator status request"),
        }
        tokio::select! {
            result = &mut resume => panic!("coordinator ended during the status probes: {result:?}"),
            () = probes => (),
        }
        release.send(()).expect("original status request must still be waiting");
        resume.await.expect("coordinator must resolve the retained status without re-execution");
    }

    async fn assert_phase_reader_closed(
        &self,
        voter: usize,
        identity: &TargetInitialDispatchIdentity,
        original_cap_ms: u64,
    ) {
        use kasumi_transport::credentials::{CredentialSource, FileCredentialSource};
        let target = self.target_configs[voter].target_recovery.as_ref().unwrap();
        let credential = FileCredentialSource::new(target.phase_observation_bearer_file.as_ref().unwrap()).unwrap();
        let connections = target.control_connections().unwrap();
        let request = RecoveryPhaseRequest { operation_id: identity.operation_id, phase_id: identity.phase_id };
        let response = tokio::time::timeout(Duration::from_secs(10), async {
            let mut client = kasumi_client::KasumiRecoveryClient::connect(&connections[&self.control_dispatch_node]).await.unwrap();
            client.read_phase(&credential.load().unwrap(), &request).await
        }).await.expect("the original Control member must answer its enrolled reader");
        let error = response.expect_err("resolved phase still admitted its reader");
        assert!(matches!(error, kasumi_client::ClientError::Transport(ref status)
            if status.code() == tonic::Code::Unavailable
                && error.is_inactive_target_callback()), "{error:?}");
        assert!(kasumi_clock::EpochClock::system().unwrap().now_ms().unwrap() < original_cap_ms,
            "closed callback must be observed before the original command expires");
    }

    // Only after inspecting a pending dispatch that is not a loss injection,
    // let its Resume also prepare the next phase. This saves a status probe
    // and a released head per pair without spending extra phase steps. The
    // next pending dispatch still goes through the fixture before execution.
    async fn advance_to_loss(
        &self,
        control: &mut kasumi_client::KasumiRecoveryPool,
        before: &RecoveryRecord,
        remaining: &mut u16,
    ) -> Option<RecoveryRecord> {
        let max_steps = if before.pending_phase.is_some() && *remaining >= 2 {
            2
        } else {
            1
        };
        *remaining -= max_steps;
        control
            .resume(
                &RecoveryResume {
                    operation_id: before.request.operation_id,
                    max_steps,
                },
                Duration::from_secs(60),
            )
            .await
            .ok()
            .and_then(|next| resumed_progress(before, next))
    }

    /// Drive installed Control/issuer/target services through Start and the
    /// distinct Initialize, discard each actual reply, and resolve their
    /// original accepted markers while retaining the same owned children.
    pub async fn assert_initial_start_lost_reply_status(&self) {
        let request = self.request.as_ref().unwrap();
        let mut control = self.client().await;
        if control
            .start(request, Duration::from_secs(5))
            .await
            .is_err()
        {
            self.status(&mut control, "initial Start operation readback")
                .await;
        }
        let (mut start_client, start_query, mut initialize_client, initialize_query) =
        tokio::time::timeout(Duration::from_secs(180), fixture_operation(|| async {
            let mut released = None;
            let mut remaining = 64;
            while remaining > 0 {
                let before = match released.take() {
                    Some(record) => record,
                    None => self.status(&mut control, "initial Start progress").await,
                };
                assert!(before.request == *request);
                // Start(Quorum) belongs only to the Initialize phase.
                if before.phase == RecoveryPhase::Initialize
                    && let Some(phase_id) = before.pending_phase
                {
                    let phase = self.inspection_phase(&mut control, phase_id).await;
                    if let RecoveryDispatch::Target { node_id, request: original } = &phase.input
                        && matches!(original.step, TargetRuntimeStep::Start(TargetReplicaInput::Quorum(_))) {
                        let receiver = self.targets.iter().find(|target| target.node_id() == *node_id).unwrap();
                        receiver.test_lose_next_initial_start_reply();
                        assert!(self.step(&mut control).await.is_err(), "fixture must lose the real first Start reply");
                        assert!(!receiver.test_initial_reply_loss_pending(),
                            "fixture must consume the successful Start reply, not merely observe an unrelated error");
                        let marked = self.inspection_phase(&mut control, phase_id).await;
                        assert!(marked.outcome.is_none());
                        let attempt = marked.effect_attempts.get(&RecoveryEffect::TargetCommand).unwrap();
                        let identity = TargetInitialDispatchIdentity {
                            operation_id: marked.operation_id, phase_id: marked.phase_id,
                            attempt_id: attempt.attempt_id, input_sha256: marked.input_sha256.clone(),
                        };
                        assert!(receiver.test_has_replica("acme", self.target).await,
                            "lost Start reply must retain the actual prebound Raft owner");
                        let original_child = receiver.test_replica_identity("acme", self.target).await.unwrap();
                        assert_eq!(receiver.test_initial_dispatch_status(&identity, original).unwrap(),
                            kasumi_engine::InitialDispatchStatus::AcceptedOnly);
                        assert_eq!(receiver.test_owned_custody_group("acme", self.target).await.unwrap(),
                            Some(Some(format!("acme/{}", self.target))));
                        let query = TargetInitialStartRequest {
                            target_incarnation: self.target, request: (**original).clone(), identity: identity.clone(),
                        };
                        let index = *node_id as usize - 1;
                        let connection = kasumi_client::KasumiClientConfig {
                            endpoint: format!("https://localhost:{}", self.native_addresses[index].port()),
                            identity: self.files[0].load().unwrap(),
                            trusted_ca_pem: read_bounded(&self.ca, 1 << 20).unwrap(),
                            server_certificate_pins: BTreeSet::from([self.files[index].load().unwrap().certificate_pin()]),
                        };
                        let mut target = kasumi_client::KasumiTargetClient::connect(&connection,
                            kasumi_serving::ControlTrust::install(self.root.clone()).unwrap(),
                            kasumi_serving::AuthorityTrust::install(self.manifest.clone()).unwrap(), *node_id,
                        ).await.unwrap();
                        self.probe_status_during_resume(&mut control, receiver, async {
                            let before_reads = receiver.test_marked_first_membership_reads();
                            let status = target.read_initial_start(&self.control_token, &query).await
                                .expect("lost Start reply must resolve over pinned mTLS while original child is live");
                            status.validate_for(&query, *node_id).unwrap();
                            assert!(receiver.test_marked_first_membership_reads() >= before_reads + 3,
                                "Start RPC must refresh Control at admission and both release fences");
                            let unauthorized_reads = receiver.test_marked_first_membership_reads();
                            assert!(target.read_initial_start(&self.source_token, &query).await.is_err());
                            assert_eq!(receiver.test_marked_first_membership_reads(), unauthorized_reads,
                                "source token must fail before Control reads");
                            let mut substituted = query.clone();
                            substituted.identity.attempt_id = Uuid::new_v4();
                            assert!(target.read_initial_start(&self.control_token, &substituted).await.is_err());
                            let history = TargetInitialMembershipHistoryRequest {
                                target_incarnation: self.target, request: (**original).clone(), identity: identity.clone(),
                            };
                            let missing = target.read_initial_membership_history(&self.control_token, &history)
                                .await.expect_err("owned Start is not committed/applied first membership");
                            assert_eq!(missing.code(), Some(kasumi_types::ErrorCode::Unavailable));
                            let authenticator = self.authenticator(self.issuer_audits[0].clone()).await;
                            let context = authenticator.authenticate(&format!("Bearer {}", self.control_token)).await.unwrap();
                            let retry = fixture_operation(|| receiver.execute(context, zeroize::Zeroizing::new(self.control_token.clone()),
                                TargetExecuteRequest { request: (**original).clone(), initial_dispatch: Some(identity.clone()) },
                            )).await;
                            let error = retry.err().expect("replayed Execute must not issue another child");
                            assert!(format!("{error:#}").contains("status-only"), "{error:#}");
                            error.with_original(|original| {
                                let operation = original.expect("original replay rejection")
                                    .operation_error().expect("typed status-only rejection");
                                assert_eq!(operation.code, kasumi_types::ErrorCode::Conflict);
                            });
                            assert!(!error.unresolved_custody(), "status-only rejection owns no native failure");
                            drop(error);
                        }).await;
                        let resolved = self.inspection_phase(&mut control, phase_id).await;
                        assert_eq!(resolved.effect_attempts, marked.effect_attempts);
                        assert!(matches!(resolved.outcome, Some(RecoveryDispatchOutcome::Target(ref response))
                            if matches!(response.outcome, TargetRuntimeOutcome::Started { .. })));
                        assert!(resolved.resolved_revision.is_some());
                        self.assert_phase_reader_closed(index, &identity, original.not_after_ms).await;
                        assert!(receiver.test_has_replica("acme", self.target).await);
                        assert!(original_child.ptr_eq(&receiver.test_replica_identity("acme", self.target).await.unwrap()),
                            "Start status continuation must keep the same actual child");
                        for other in self.targets.iter().filter(|other| other.node_id() != *node_id) {
                            assert!(!other.test_has_replica("acme", self.target).await,
                                "status continuation must not construct another target child");
                        }
                        // Each phase owns a separate future; do not embed the
                        // full Initialize state machine in Start's poll frame.
                        let (initialize_client, initialize_query) =
                            fixture_operation(|| self.assert_initialize_lost_reply_status(&mut control)).await;
                        return (target, query, initialize_client, initialize_query);
                    }
                }
                released = self.advance_to_loss(&mut control, &before, &mut remaining).await;
            }
            panic!("initial Start was not reached in 64 exact phases");
        })).await.expect("installed lost-Start fixture exceeded its deadline");
        // Exercise the original pinned targets again after both real
        // continuations finished. Each must withhold status before expiry.
        let (start, initialize) = tokio::join!(
            start_client.read_initial_start(&self.control_token, &start_query),
            initialize_client.read_initial_membership_history(&self.control_token, &initialize_query),
        );
        let error = start.expect_err("resolved Control phase cannot authorize another Start");
        assert_eq!(error.code(), Some(kasumi_types::ErrorCode::Unavailable), "{error:?}");
        let error = initialize.expect_err("resolved Initialize phase is not new authority");
        assert_eq!(error.code(), Some(kasumi_types::ErrorCode::Unavailable), "{error:?}");
        let now = kasumi_clock::EpochClock::system().unwrap().now_ms().unwrap();
        assert!(now < start_query.request.not_after_ms && now < initialize_query.request.not_after_ms,
            "closed reads must finish before the original dispatch caps");
    }
    // Exercise real renewal under the unresolved Initialize marker. This
    // callback is the last point at which the original siblings can renew.
    // No grant is replaced by the fixture or held open through resolution.
    async fn assert_initialization_renewal(&self) {
        let renew = async |target: &Arc<TargetRecoveryRuntime>| {
            let node = target.node_id();
            let phase = target
                .test_owned_phase("acme", self.target)
                .await
                .unwrap_or_else(|| panic!("original voter {node} absent before renewal"));
            let gate = phase.scope().invocation().gate();
            let attempt = || gate.current().unwrap().signed().claims.request.attempt_id;
            let original = attempt();
            let remaining = gate.remaining().unwrap();
            phase.test_wake_renewal();
            tokio::time::timeout(remaining, async {
                while attempt() == original {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("original voter {node} did not renew in its own lease"));
            assert!(phase.is_reusable(), "voter {node} renewal lost its storage grant");
            assert!(
                target.test_owned_phase("acme", self.target).await
                    .is_some_and(|current| Arc::ptr_eq(&phase, &current)),
                "voter {node} replaced its phase during renewal"
            );
        };
        let [first, second, third] = self.targets.as_slice() else {
            panic!("Initialize must renew the three original voters");
        };
        tokio::join!(
            fixture_operation(|| renew(first)),
            fixture_operation(|| renew(second)),
            fixture_operation(|| renew(third)),
        );
    }
    async fn report_initialization_grants(&self, stage: &str) {
        for target in &self.targets {
            let grants = target
                .test_owned_phase("acme", self.target)
                .await
                .map(|phase| phase.test_grant_remaining());
            eprintln!(
                "initialization status node={} stage={stage} remaining_lifecycle_and_storage={grants:?}",
                target.node_id(),
            );
        }
    }
    async fn assert_initialization_snapshot_retention(
        &self,
        expected: &kasumi_raft::CommittedInitializationAssociation,
    ) {
        let verify = async |target: &Arc<TargetRecoveryRuntime>| {
            let database = target
                .test_owned_database("acme", self.target)
                .await
                .unwrap_or_else(|| {
                    panic!("original voter {} absent at snapshot", target.node_id())
                });
            let raft = database.raft_group().raft();
            let report = |stage| {
                let metrics = raft.metrics();
                let metrics = metrics.borrow();
                let running = metrics.running_state.clone().map_or_else(
                    |error| kasumi_raft::raft_failure_class(&error.into()).unwrap_or("unknown"),
                    |()| "running",
                );
                eprintln!(
                    "initialization retention node={} stage={stage} expected={} applied={:?} snapshot={:?} purged={:?} raft={running} application_key_lease={:?} custody_key_lease={:?}",
                    target.node_id(),
                    expected.position.index,
                    metrics.last_applied,
                    metrics.snapshot,
                    metrics.purged,
                    database.stores().application().key_lease_failure_class(),
                    database.stores().custody().store().key_lease_failure_class(),
                );
            };
            tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if kasumi_raft::read_initialization_association(database.stores())
                        .unwrap()
                        .as_ref()
                        == Some(expected)
                    {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .inspect_err(|_| report("association"))
            .expect("original association did not apply on installed target");
            raft.trigger()
                .snapshot()
                .await
                .inspect_err(|_| report("snapshot trigger"))
                .unwrap();
            raft.wait(Some(Duration::from_secs(15)))
                .metrics(
                    |metrics| {
                        metrics
                            .snapshot
                            .is_some_and(|id| id.index >= expected.position.index)
                    },
                    "initial cause snapshot coverage",
                )
                .await
                .inspect_err(|_| report("snapshot coverage"))
                .unwrap();
            raft.trigger()
                .purge_log(expected.position.index)
                .await
                .inspect_err(|_| report("purge trigger"))
                .unwrap();
            raft.wait(Some(Duration::from_secs(15)))
                .metrics(
                    |metrics| {
                        metrics
                            .purged
                            .is_some_and(|id| id.index >= expected.position.index)
                    },
                    "initial cause purge coverage",
                )
                .await
                .inspect_err(|_| report("purge coverage"))
                .unwrap();
            assert_eq!(
                kasumi_raft::read_initialization_association(database.stores())
                    .unwrap()
                    .as_ref(),
                Some(expected)
            );
            assert!(
                database
                    .stores()
                    .custody()
                    .store()
                    .get_bounded(
                        "raft.headers",
                        &expected.position.index.to_be_bytes(),
                        256 << 10
                    )
                    .unwrap()
                    .is_none()
            );
        };
        let [first, second, third] = self.targets.as_slice() else {
            panic!("initialization requires three original target voters");
        };
        tokio::join!(
            fixture_operation(|| verify(first)),
            fixture_operation(|| verify(second)),
            fixture_operation(|| verify(third)),
        );
        eprintln!(
            "all three actual target snapshots retain exact committed cause after its Raft log headers are purged"
        );
    }
    async fn assert_initialize_lost_reply_status(
        &self,
        control: &mut kasumi_client::KasumiRecoveryPool,
    ) -> (kasumi_client::KasumiTargetClient, TargetInitialMembershipHistoryRequest) {
        let operation = self.request.as_ref().unwrap().operation_id;
        let mut released = None;
        let mut remaining = 16;
        while remaining > 0 {
            let before = match released.take() {
                Some(record) => record,
                None => self.status(control, "Initialize progress").await,
            };
            assert!(&before.request == self.request.as_ref().unwrap());
            if before.phase == RecoveryPhase::Initialize
                && let Some(phase_id) = before.pending_phase
            {
                let phase = self.inspection_phase(control, phase_id).await;
                if let RecoveryDispatch::Target { node_id, request } = &phase.input
                    && matches!(request.step, TargetRuntimeStep::Initialize(_))
                {
                    let receiver = self
                        .targets
                        .iter()
                        .find(|target| target.node_id() == *node_id)
                        .unwrap();
                    let original_start = receiver
                        .test_owned_start_identity("acme", self.target)
                        .await
                        .unwrap();
                    let mut original_children = Vec::new();
                    for target in &self.targets {
                        assert!(
                            target.test_has_replica("acme", self.target).await,
                            "all original voters must be owned before Initialize"
                        );
                        original_children.push(
                            target
                                .test_replica_identity("acme", self.target)
                                .await
                                .unwrap(),
                        );
                    }
                    receiver.test_lose_next_initialize_reply();
                    assert!(
                        self.step(control).await.is_err(),
                        "fixture must discard actual Initialize reply"
                    );
                    assert!(
                        !receiver.test_initial_reply_loss_pending(),
                        "fixture must consume the successful Initialize reply, not merely observe an unrelated error"
                    );
                    let marked = self.inspection_phase(control, phase_id).await;
                    assert!(marked.outcome.is_none());
                    let attempt = marked
                        .effect_attempts
                        .get(&RecoveryEffect::TargetCommand)
                        .unwrap();
                    let identity = TargetInitialDispatchIdentity {
                        operation_id: operation,
                        phase_id,
                        attempt_id: attempt.attempt_id,
                        input_sha256: marked.input_sha256.clone(),
                    };
                    assert_eq!(identity.operation_id, original_start.operation_id);
                    assert_ne!(identity.phase_id, original_start.phase_id);
                    assert_ne!(identity.attempt_id, original_start.attempt_id);
                    assert_eq!(
                        receiver
                            .test_owned_start_identity("acme", self.target)
                            .await
                            .unwrap(),
                        original_start,
                        "Initialize must preserve original Start prebind"
                    );
                    let database = receiver
                        .test_owned_database("acme", self.target)
                        .await
                        .unwrap();
                    kasumi_raft::verify_initialization_association_storage_negatives(
                        database.stores(),
                    )
                    .unwrap();
                    let cause = kasumi_raft::read_initialization_association(database.stores())
                        .unwrap()
                        .unwrap();
                    assert_eq!(cause.signed.association.initialize, marked);
                    assert_eq!(
                        TargetInitialMembershipStatusInput::dispatch_identity(
                            &cause.signed.association.start
                        )
                        .unwrap(),
                        original_start
                    );
                    eprintln!(
                        "committed initialization metadata rejects five storage corruptions and missing/downgraded/uncovered snapshot causes"
                    );
                    drop(database);
                    let index = *node_id as usize - 1;
                    let connection = kasumi_client::KasumiClientConfig {
                        endpoint: format!(
                            "https://localhost:{}",
                            self.native_addresses[index].port()
                        ),
                        identity: self.files[0].load().unwrap(),
                        trusted_ca_pem: read_bounded(&self.ca, 1 << 20).unwrap(),
                        server_certificate_pins: BTreeSet::from([self.files[index]
                            .load()
                            .unwrap()
                            .certificate_pin()]),
                    };
                    let mut target = kasumi_client::KasumiTargetClient::connect(
                        &connection,
                        kasumi_serving::ControlTrust::install(self.root.clone()).unwrap(),
                        kasumi_serving::AuthorityTrust::install(self.manifest.clone()).unwrap(),
                        *node_id,
                    )
                    .await
                    .unwrap();
                    let query = TargetInitialMembershipHistoryRequest {
                        target_incarnation: self.target,
                        request: (**request).clone(),
                        identity: identity.clone(),
                    };
                    self.probe_status_during_resume(control, receiver, async {
                        // The unresolved callback lets every original voter renew.
                        // Once resolved, idle owners may drain. Require both this
                        // read and Control's continuation to work after log purge.
                        self.report_initialization_grants("callback entered").await;
                        // Renew the original grants while snapshotting. Each grant
                        // retains the original credential cap, so leaving renewal
                        // until after the probes can race the idle drain reserve.
                        tokio::join!(
                            fixture_operation(|| self.assert_initialization_renewal()),
                            fixture_operation(|| self.assert_initialization_snapshot_retention(&cause)),
                        );
                        let reads = receiver.test_marked_first_membership_reads();
                        let status = target
                            .read_initial_membership_history(&self.control_token, &query)
                            .await
                            .expect(
                                "lost Initialize reply must prove real committed/applied membership",
                            );
                        status.validate_for(&query).unwrap();
                        assert!(receiver.test_marked_first_membership_reads() >= reads + 3);
                        assert!(
                            target
                                .read_initial_membership_history(&self.source_token, &query)
                                .await
                                .is_err()
                        );
                        let mut substituted = query.clone();
                        substituted.identity.attempt_id = Uuid::new_v4();
                        let substituted_error = target
                            .read_initial_membership_history(&self.control_token, &substituted)
                            .await
                            .expect_err("substituted membership attempt must be unavailable");
                        assert_eq!(
                            substituted_error.code(),
                            Some(kasumi_types::ErrorCode::Unavailable)
                        );
                        let start_query = TargetInitialStartRequest {
                            target_incarnation: self.target,
                            request: (**request).clone(),
                            identity: identity.clone(),
                        };
                        assert!(
                            target
                                .read_initial_start(&self.control_token, &start_query)
                                .await
                                .is_err()
                        );
                        let authenticator = self.authenticator(self.issuer_audits[0].clone()).await;
                        let context = authenticator
                            .authenticate(&format!("Bearer {}", self.control_token))
                            .await
                            .unwrap();
                        let retry = fixture_operation(|| {
                            receiver.execute(
                                context,
                                zeroize::Zeroizing::new(self.control_token.clone()),
                                TargetExecuteRequest {
                                    request: (**request).clone(),
                                    initial_dispatch: Some(identity.clone()),
                                },
                            )
                        })
                        .await;
                        let error = retry
                            .err()
                            .expect("accepted Initialize Execute must remain one use");
                        assert!(format!("{error:#}").contains("status-only"), "{error:#}");
                        error.with_original(|original| {
                            let operation = original
                                .expect("original replay rejection")
                                .operation_error()
                                .expect("typed status-only rejection");
                            assert_eq!(operation.code, kasumi_types::ErrorCode::Conflict);
                        });
                        assert!(
                            !error.unresolved_custody(),
                            "status-only rejection owns no native failure"
                        );
                        drop(error);
                        self.report_initialization_grants("callback release").await;
                    }).await;
                    let resolved = self.inspection_phase(control, phase_id).await;
                    assert_eq!(resolved.effect_attempts, marked.effect_attempts);
                    assert!(
                        matches!(resolved.outcome, Some(RecoveryDispatchOutcome::Target(ref response))
                        if matches!(response.outcome, TargetRuntimeOutcome::Initialized { .. }))
                    );
                    assert!(resolved.resolved_revision.is_some());
                    self.assert_phase_reader_closed(index, &identity, request.not_after_ms)
                        .await;
                    for (receiver, original) in self.targets.iter().zip(&original_children) {
                        assert!(
                            original.ptr_eq(
                                &receiver
                                    .test_replica_identity("acme", self.target)
                                    .await
                                    .unwrap_or_else(|| panic!(
                                        "original voter {} absent after status",
                                        receiver.node_id()
                                    ))
                            ),
                            "Initialize and status continuation must keep all original children"
                        );
                    }
                    return (target, query);
                }
            }
            released = self.advance_to_loss(control, &before, &mut remaining).await;
        }
        panic!("Initialize was not reached in 16 exact phases");
    }
    /// Query the actual NodeRuntime protected listener after the same operation
    /// has reached a durable terminal phase through the native coordinator.
    pub async fn assert_protected_status(&self, configurations: &[RuntimeConfig]) {
        let mut native = self.client().await;
        let expected = self.status(&mut native, "protected terminal phase").await;
        assert_eq!(expected.phase, RecoveryPhase::Finished);
        self.assert_protected_status_record(configurations, &expected)
            .await;
    }
    async fn assert_protected_status_record(
        &self,
        configurations: &[RuntimeConfig],
        expected: &RecoveryRecord,
    ) {
        let operation_id = self.request.as_ref().unwrap().operation_id;
        let controls = self
            .control_observers
            .iter()
            .map(|owner| owner.upgrade().expect("live installed Control owner"))
            .collect::<Vec<_>>();
        assert_eq!(controls.len(), configurations.len());
        // The recovery fixture deliberately fails over Control after Start.
        // The saved dispatch node is not necessarily the current read leader.
        let index = quorum_ready_leader(&controls, "protected recovery status").await;
        assert_eq!(
            controls[index].raft_group().raft().metrics().borrow().id as usize,
            index + 1
        );
        drop(controls);
        let endpoint = format!(
            "https://localhost:{}/recovery/{operation_id}",
            configurations[index].admin.listen.port()
        );
        let absent = format!(
            "https://localhost:{}/recovery/{}",
            configurations[index].admin.listen.port(),
            Uuid::new_v4()
        );
        let client = crate::tls::fixture_client(
            &read_bounded(&self.ca, 1 << 20).unwrap(),
            Some(&self.files[0].load().unwrap()),
        )
        .timeout(Duration::from_secs(25))
        .build()
        .unwrap();
        let response = client
            .get(&endpoint)
            .bearer_auth(&self.control_token)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(response.headers()["cache-control"], "no-store");
        crate::observability::test_evidence::native_observation(
            "recovery-status",
            serde_json::json!({
                "operation_id":operation_id, "phase":expected.phase, "updated_revision":expected.updated_revision,
                "phase_pending":expected.pending_phase.is_some(), "terminal":expected.phase.terminal()
            }),
        );
        let value: serde_json::Value = serde_json::from_slice(
            &crate::observability::test_evidence::observed_reply("recovery-status", response).await,
        )
        .unwrap();
        assert_eq!(value.as_object().unwrap().len(), 5);
        assert_eq!(value["operation_id"], operation_id.to_string());
        assert_eq!(
            value["phase"],
            serde_json::to_value(expected.phase).unwrap()
        );
        assert_eq!(value["updated_revision"], expected.updated_revision);
        assert_eq!(value["phase_pending"], expected.pending_phase.is_some());
        assert_eq!(value["terminal"], expected.phase.terminal());
        let missing = client
            .get(&absent)
            .bearer_auth(&self.control_token)
            .send()
            .await
            .unwrap();
        assert_eq!(missing.status().as_u16(), 404);
        assert_eq!(missing.headers()["cache-control"], "no-store");
        assert_eq!(
            missing.json::<serde_json::Value>().await.unwrap()["reason"],
            "not_found"
        );
    }
    fn client_with_credential(&self, token: &str) -> kasumi_client::KasumiRecoveryPool {
        let installed = self.target_configs[0].target_recovery.as_ref().unwrap();
        let token = zeroize::Zeroizing::new(token.to_owned());
        kasumi_client::KasumiRecoveryPool::new(
            installed.control_connections().unwrap(),
            Arc::new(move || Ok(token.clone())),
        )
        .unwrap()
    }
    fn control_failure_context(&self) -> String {
        let controls = self
            .control_observers
            .iter()
            .take(3)
            .map(recovery_database_progress)
            .collect::<Vec<_>>();
        format!(
            "dispatch_node={} controls={controls:?} source={}",
            self.control_dispatch_node,
            recovery_database_progress(&self.source_observer)
        )
    }
    async fn start_and_observe(
        &self,
        client: &mut kasumi_client::KasumiRecoveryPool,
        request: &RecoveryStart,
    ) -> RecoveryRecord {
        match client.start(request, Duration::from_secs(5)).await {
            Ok(record) => record,
            Err(error)
                if error.grpc_code() == tonic::Code::DeadlineExceeded
                    || error.code() == Some(ErrorCode::UnknownOutcome) =>
            {
                let context = format!("resolving original Start: {}", recovery_step_error(&error));
                eprintln!("{context}");
                self.status(client, &context).await
            }
            Err(error) => panic!(
                "Control Start failed: {}; {}",
                recovery_step_error(&error),
                self.control_failure_context()
            ),
        }
    }
    async fn status(
        &self,
        client: &mut kasumi_client::KasumiRecoveryPool,
        context: &str,
    ) -> RecoveryRecord {
        client
            .status(
                &RecoveryStatusRequest {
                    operation_id: self.request.as_ref().unwrap().operation_id,
                },
                // A leader change can consume several installed-pool retries
                // while native storage is synchronizing the recovery journal.
                Duration::from_secs(20),
            )
            .await
            .unwrap_or_else(|error| {
                panic!(
                    "Control recovery status read failed: {}; {context}; {}",
                    recovery_step_error(&error),
                    self.control_failure_context()
                )
            })
    }
    async fn inspection_phase(
        &self,
        client: &mut kasumi_client::KasumiRecoveryPool,
        phase_id: Uuid,
    ) -> RecoveryPhaseRecord {
        client
            .read_phase(
                &RecoveryPhaseRequest {
                    operation_id: self.request.as_ref().unwrap().operation_id,
                    phase_id,
                },
                // Match the installed-pool read budget used by status. This
                // immutable observation can cross leader changes; it grants no
                // additional execution time or permission to repeat an effect.
                Duration::from_secs(20),
            )
            .await
            .unwrap_or_else(|error| {
                panic!(
                    "Control recovery phase read failed: {}; phase={phase_id}; {}",
                    recovery_step_error(&error),
                    self.control_failure_context()
                )
            })
    }
    async fn step(
        &self,
        client: &mut kasumi_client::KasumiRecoveryPool,
    ) -> std::result::Result<RecoveryRecord, kasumi_client::ClientError> {
        client
            .resume(
                &RecoveryResume {
                    operation_id: self.request.as_ref().unwrap().operation_id,
                    max_steps: 1,
                },
                Duration::from_secs(60),
            )
            .await
    }
    async fn assert_control_member_failover(
        &self,
        client: &mut kasumi_client::KasumiRecoveryPool,
        networks: &[Arc<ClusterNetwork>],
    ) {
        let controls = self
            .control_observers
            .iter()
            .map(|weak| weak.upgrade().expect("live Control owner"))
            .collect::<Vec<_>>();
        assert_eq!(controls.len(), 3);
        let leader =
            quorum_ready_leader(&controls, "Control before installed-member failover").await;
        let group = format!("__kasumi_control/{}", self.root.control_incarnation);
        let isolated = IsolatedGroup::new(&networks[leader], &group);
        // OpenRaft waits for the old leader lease and its randomized election
        // timeout. Require an actual, linearizable replacement among the two
        // survivors before starting the original five-second client deadline.
        let survivors = controls
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != leader)
            .map(|(_, database)| Arc::clone(database))
            .collect::<Vec<_>>();
        let replacement =
            quorum_ready_leader(&survivors, "Control after installed-member isolation").await;
        let replacement_node = survivors[replacement]
            .raft_group()
            .raft()
            .metrics()
            .borrow()
            .id;
        let original = self.request.as_ref().unwrap();
        let observed = client
            .status(
                &RecoveryStatusRequest {
                    operation_id: original.operation_id,
                },
                Duration::from_secs(20),
            )
            .await;
        drop(isolated);
        let observed = observed.unwrap_or_else(|error| {
            panic!(
                "installed Control quorum must remain readable after replacement election: {}; replacement node={replacement_node}; {}",
                recovery_step_error(&error),
                self.control_failure_context()
            )
        });
        assert_eq!(observed.request, *original);
        // Physical owners remain with the fixture. Release these observations before target draining.
        drop(survivors);
        drop(controls);
    }
    async fn assert_source_backup_leader(&self) {
        let request = self.request.as_ref().unwrap();
        let RecoverySourceMode::Planned {
            source_backup_destination,
            ..
        } = &request.source_mode else {
            panic!("expected planned source retirement");
        };
        let binding = self.source_destinations[source_backup_destination]
            .verified_namespace_binding()
            .await
            .unwrap();
        let BackupNamespaceBinding::Filesystem { origin_node_id, .. } = binding else {
            panic!("expected enrolled filesystem backup destination");
        };
        let source = self.source_observer.upgrade().unwrap();
        assert_eq!(origin_node_id, source.raft_group().node_id());
        quorum_ready_leader(
            std::slice::from_ref(&source),
            "source backup owner before retirement",
        )
        .await;
    }
    pub async fn recover(
        &self,
        networks: &[Arc<ClusterNetwork>],
        resumed_initial_inspection: bool,
    ) {
        let request = self.request.as_ref().unwrap();
        let mut client = self.client().await;
        // Independently bound source and target credentials cannot administer Control.
        assert!(
            self.client_with_credential(&self.source_token)
                .start(request, Duration::from_secs(5))
                .await
                .is_err()
        );
        assert!(
            self.client_with_credential(&self.target_token)
                .start(request, Duration::from_secs(5))
                .await
                .is_err()
        );
        let started = self.start_and_observe(&mut client, request).await;
        assert_eq!(started.request, *request);
        if resumed_initial_inspection {
            assert_eq!(started.phase, RecoveryPhase::Complete);
            let retained = self
                .inspection_phase(
                    &mut client,
                    started
                        .initialization
                        .expect("positive initial inspection required"),
                )
                .await;
            assert!(
                matches!(retained.outcome, Some(RecoveryDispatchOutcome::Target(response))
                if matches!(response.outcome, TargetRuntimeOutcome::InitialMembershipStatus(_))),
                "continuation must begin from the typed inspection result"
            );
        } else {
            assert!(started.initialization.is_none());
        }
        assert_eq!(
            self.start_and_observe(&mut client, request).await.request,
            *request
        );
        self.assert_control_member_failover(&mut client, networks)
            .await;
        let mut observed_one_materialization = false;
        let mut isolated = false;
        let mut restored = false;
        let mut progress = std::collections::VecDeque::with_capacity(8);
        let mut dispatches = std::collections::VecDeque::with_capacity(8);
        let mut last_pending = None;
        let mut last_step = String::from("not dispatched");
        let mut retirement_prepared = false;
        let mut steps = 0_u64;
        let mut stalled = false;
        let recovering = std::time::Instant::now();
        // Optional renewed Confirm intent: commit each Confirm intent with a
        // short operator credential until the local activation commits under
        // one, then let that credential expire before any voter confirms.
        let renew_confirm = native_timing("KASUMI_TEST_RECOVERY_RENEW_CONFIRM_INTENT_SECS");
        let elect_during_confirm =
            native_timing("KASUMI_TEST_RECOVERY_ELECT_DURING_CONFIRM").is_some_and(|on| on != 0);
        if elect_during_confirm {
            use kasumi_transport::credentials::{CredentialSource, FileCredentialSource};
            let readers = self
                .target_configs
                .iter()
                .enumerate()
                .map(|(voter, config)| {
                    let target = config.target_recovery.as_ref().unwrap();
                    let bearer = FileCredentialSource::new(
                        target.phase_observation_bearer_file.as_ref().unwrap(),
                    )
                    .unwrap()
                    .load()
                    .unwrap();
                    (
                        voter as u64 + 1,
                        (bearer, target.control_connections().unwrap()),
                    )
                })
                .collect();
            let _ = self.probes.election.set(ElectionProbe {
                controls: self.control_observers.clone(),
                networks: networks.to_vec(),
                group: format!("__kasumi_control/{}", self.root.control_incarnation),
                root: self.root.clone(),
                readers,
            });
        }
        let mut confirm_client: Option<(kasumi_client::KasumiRecoveryPool, std::time::Instant)> =
            None;
        let mut confirm_renewed = false;
        // This fixture completes several bounded target phases, including a
        // real backup restore. Allow the native storage path to finish them
        // while retaining a finite success deadline.
        // Some continuations must wait for a signed dispatch to expire before
        // they can resolve it. Keep the same overall allowance in phase windows
        // when the restart fixture uses a longer original dispatch lifetime.
        let recovery_budget = Duration::from_millis(request.phase_timeout_ms) * 5;
        let completed = tokio::time::timeout(recovery_budget, async {
            // Keep independent Status reads after failover and throughout the
            // restart, credential-rotation and forced-election variants.
            let ordinary = !resumed_initial_inspection
                && renew_confirm.is_none()
                && !elect_during_confirm;
            let mut released = None;
            loop {
                let before = match released.take() {
                    Some(record) => record,
                    None => {
                        let context = format!("stage=progress materialized_one={observed_one_materialization} isolated={isolated} restored={restored} steps={steps}; last_step={last_step}; last_eight_heads={progress:?}");
                        self.status(&mut client, &context).await
                    }
                };
                assert!(before.request == *request);
                last_pending = before.pending_phase;
                let observation = recovery_progress(&before);
                if progress.back() != Some(&observation) {
                    if progress.len() == 8 { progress.pop_front(); }
                    progress.push_back(observation);
                }
                let prepared_count = before
                    .voters
                    .values()
                    .filter(|voter| voter.materialization.is_some())
                    .count();
                if prepared_count == 1 {
                    observed_one_materialization = true;
                    assert_eq!(before.phase, RecoveryPhase::Materialize);
                    assert!(
                        before.initialization.is_none(),
                        "a single prepared target cannot initialize the group"
                    );
                }
                if before.initialization.is_some() {
                    assert_eq!(prepared_count, 3);
                }
                if before.phase == RecoveryPhase::Complete && !isolated {
                    let expected_voters = request.target_nodes.keys().copied().collect::<BTreeSet<_>>();
                    assert_eq!(expected_voters.len(), 3);
                    assert_eq!(before.voters.keys().copied().collect::<BTreeSet<_>>(), expected_voters);
                    let mut owned = Vec::new();
                    for (index, target) in self.targets.iter().enumerate() {
                        if let Some(database) =
                            target.test_owned_database("acme", self.target).await
                        {
                            owned.push((index, database));
                        }
                    }
                    // Fresh inspection reopens only a majority of the original
                    // voters. The remaining target may still be cold when the
                    // coordinator advances to Complete.
                    if owned.len() > expected_voters.len() / 2 {
                        let (target_indices, databases): (Vec<_>, Vec<_>) = owned.into_iter().unzip();
                        for (index, database) in target_indices.iter().zip(&databases) {
                            let metrics = database.raft_group().raft().metrics().borrow().clone();
                            assert_eq!(metrics.id, *index as u64 + 1);
                            assert_eq!(metrics.membership_config.voter_ids().collect::<BTreeSet<_>>(), expected_voters);
                        }
                        let leader = quorum_ready_leader(
                            &databases,
                            "canonical target before completion isolation",
                        )
                        .await;
                        let pending = databases
                            .iter()
                            .map(|db| {
                                db.engine()
                                    .generation()
                                    .unwrap()
                                    .state
                                    .pending_restore
                                    .clone()
                            })
                            .collect::<Vec<_>>();
                        assert!(pending.iter().all(Option::is_some));
                        let mut drained = Vec::new();
                        for index in &target_indices {
                            let target = &self.targets[*index];
                            drained.push(target.test_restore_drain_observer("acme", self.target)
                                .await.expect("existing target drain observer"));
                        }
                        let group = format!("acme/{}", self.target);
                        // Prove the transport fault against the live target group,
                        // then heal it before dispatching a completion mutation.
                        // A fully partitioned original write might never commit;
                        // absence cannot resolve its one-shot identity.
                        for network in networks {
                            network.set_test_group_isolated(&group, true).unwrap();
                        }
                        let error = databases[leader]
                            .raft_group()
                            .raft()
                            .ensure_linearizable()
                            .await
                            .unwrap_err();
                        assert!(
                            error.api_error().is_some(),
                            "isolation became a fatal storage error: {error:?}"
                        );
                        for network in networks {
                            network.set_test_group_isolated(&group, false).unwrap();
                        }
                        quorum_ready_leader(&databases, "target after completion isolation")
                            .await;
                        // Phase transitions drain their actual owners. The test
                        // must release these borrowed Arcs before dispatching one.
                        drop(databases);
                        for ((index, expected), drained) in target_indices.iter().zip(&pending).zip(&drained) {
                            let target = &self.targets[*index];
                            let observed = if let Some(database) = target.test_owned_database("acme", self.target).await {
                                if let Err(error) = database.engine().generation() {
                                    assert_eq!(error.code, kasumi_types::ErrorCode::Sealed);
                                }
                                database.engine().fixture_pending_restore()
                                    .or_else(|_| database.engine().fixture_pending_restore_at_seal())
                                    .expect("actual owned target marker")
                            } else {
                                // The target can remove its fully drained generation.
                                // This observer retains only metadata captured under
                                // the actual engine seal fence, never physical owners.
                                drained.marker().expect("actual removed target seal marker")
                            };
                            assert_eq!(serde_json::to_value(&observed).unwrap(),
                                serde_json::to_value(expected).unwrap());
                        }
                        isolated = true;
                    }
                }
                if before.phase == RecoveryPhase::Activate && !stalled {
                    stalled = true;
                    if let Some(seconds) =
                        native_timing("KASUMI_TEST_RECOVERY_STALL_BEFORE_ACTIVATE_SECS")
                    {
                        // A slow issuer activation outlives every grant the
                        // earlier target phases held. Confirm must restart them.
                        tokio::time::sleep(Duration::from_secs(seconds)).await;
                    }
                }
                if before.phase == RecoveryPhase::Finished {
                    eprintln!(
                        "recovery fixture reached Finished: revision={} steps={steps} elapsed_ms={}",
                        before.updated_revision,
                        recovering.elapsed().as_millis()
                    );
                    assert!(before.retirement.is_some());
                    assert!(before.source_fence.is_some());
                    assert!(before.activation.is_some());
                    assert!(before.route_publication.is_some());
                    assert!(before.voters.values().all(|v| v.confirmation.is_some()));
                    restored = true;
                    break;
                }
                if let Some(lifetime) = renew_confirm
                    && before.phase == RecoveryPhase::Confirm
                    && !confirm_renewed
                {
                    if before.voters.values().all(|voter| voter.confirmation.is_none()) {
                        if confirm_client.as_ref().is_none_or(|(_, expires)| {
                            *expires <= std::time::Instant::now() + Duration::from_secs(2)
                        }) {
                            let token = self.credentials.token_expiring(
                                OPERATOR,
                                CONTROL_TENANT,
                                CredentialResource::Control {
                                    incarnation: self.root.control_incarnation,
                                },
                                "kasumi:admin kasumi:read kasumi:write kasumi:audit",
                                lifetime,
                            );
                            confirm_client = Some((
                                self.client_with_credential(&token),
                                std::time::Instant::now() + Duration::from_secs(lifetime),
                            ));
                        }
                    } else if let Some((_, expires)) = confirm_client.take() {
                        eprintln!(
                            "recovery fixture: local activation committed; letting its Confirm intent expire"
                        );
                        tokio::time::sleep_until((expires + Duration::from_secs(1)).into()).await;
                        confirm_renewed = true;
                    }
                }
                steps = steps.saturating_add(1);
                last_step = "dispatch pending".into();
                let stepping = match confirm_client.as_mut() {
                    Some((short, _)) => short,
                    None => &mut client,
                };
                // Each source owns a different filesystem archive. The sole
                // RetireSource RPC must verify the checkpoint on its producer.
                if before.phase == RecoveryPhase::RetireSource
                    && before.pending_phase.is_some() && !retirement_prepared
                {
                    retirement_prepared = true;
                    self.assert_source_backup_leader().await;
                }
                last_step = match self.step(stepping).await {
                    Ok(record) => {
                        let detail = recovery_progress(&record);
                        if ordinary {
                            released = resumed_progress(&before, record);
                        }
                        detail
                    }
                    Err(error) => recovery_step_error(&error),
                };
                if dispatches.len() == 8 {
                    dispatches.pop_front();
                }
                dispatches.push_back(last_step.clone());
            }
        })
        .await;
        if let Err(error) = completed {
            // The recovery deadline has already failed.
            // A bounded immutable point read diagnoses that failed attempt;
            // its result can never change failure into success.
            let pending = if let Some(phase_id) = last_pending {
                match tokio::time::timeout(
                    Duration::from_secs(5),
                    client.read_phase(
                        &RecoveryPhaseRequest {
                            operation_id: request.operation_id,
                            phase_id,
                        },
                        Duration::from_secs(5),
                    ),
                )
                .await
                {
                    Ok(Ok(phase)) => match &phase.input {
                        RecoveryDispatch::Target { node_id, request } => format!(
                            "phase={phase_id} sequence={} node={node_id} step={} original_deadline={} outcome={}",
                            phase.sequence,
                            recovery_target_step(&request.step),
                            request.not_after_ms,
                            phase.outcome.is_some()
                        ),
                        _ => format!(
                            "phase={phase_id} sequence={} control_phase={:?} non_target=true outcome={}",
                            phase.sequence,
                            phase.phase,
                            phase.outcome.is_some()
                        ),
                    },
                    Ok(Err(error)) => recovery_step_error(&error),
                    Err(_) => "pending phase diagnostic read elapsed".into(),
                }
            } else {
                "no pending phase in last observed head".into()
            };
            panic!(
                "recovery success deadline {recovery_budget:?} elapsed: {error:?}; materialized_one={observed_one_materialization} isolated={isolated} restored={restored} steps={steps}; last_step={last_step}; pending={pending}; last_eight_heads={progress:?}; last_eight_dispatches={dispatches:?}; {}",
                self.control_failure_context()
            );
        }
        let (voter, command) = self
            .probes
            .activate
            .iter()
            .enumerate()
            .find_map(|(voter, observed)| observed.get().map(|command| (voter, *command)))
            .expect(
                "the signed Activate intent must reach a read-only sibling during the original RPC",
            );
        for (name, probe) in [
            (
                "sibling renewal during a confirmation RPC",
                &self.probes.renewed,
            ),
            (
                "sibling read after a confirmation call",
                &self.probes.after_call,
            ),
            (
                "held sibling renewal after its confirmation call closed",
                &self.probes.fenced,
            ),
        ] {
            match probe.get() {
                Some(Ok(observed)) => eprintln!("recovery fixture {name}: {observed}"),
                other => panic!("{name}: {other:?}"),
            }
        }
        if native_timing("KASUMI_TEST_RECOVERY_ELECT_DURING_CONFIRM").is_some_and(|on| on != 0) {
            match self.probes.elected.get() {
                Some(Ok(observed)) => {
                    eprintln!("recovery fixture election during Confirm: {observed}")
                }
                other => panic!("sibling read across a Control election: {other:?}"),
            }
        }
        if native_timing("KASUMI_TEST_RECOVERY_RENEW_CONFIRM_INTENT_SECS").is_some() {
            let (outer, embedded) = self.probes.cross_intent.get().expect(
                "a confirmation must carry the activation retained under an expired intent",
            );
            eprintln!(
                "recovery fixture confirmed under intent {outer} with the activation of intent {embedded}"
            );
        }
        use kasumi_transport::credentials::{CredentialSource, FileCredentialSource};
        let target = self.target_configs[voter].target_recovery.as_ref().unwrap();
        let bearer = FileCredentialSource::new(target.phase_observation_bearer_file.as_ref().unwrap())
            .unwrap()
            .load()
            .unwrap();
        // Query the original Control member directly. Pool failover or an
        // elapsed client deadline cannot establish that the callback closed.
        let connections = target.control_connections().unwrap();
        let refusal = tokio::time::timeout(Duration::from_secs(10), async {
            let mut client = kasumi_client::KasumiLifecycleClient::connect(
                &connections[&self.control_dispatch_node],
                kasumi_serving::ControlTrust::install(self.root.clone()).unwrap(),
            )
            .await
            .expect("connect to the original Control member");
            client.observe_intent(&bearer, command).await
        })
        .await
        .expect("Control must answer the post-recovery observation")
        .expect_err("Finished recovery still admitted its sibling");
        assert_eq!(refusal.code(), Some(ErrorCode::Unavailable));
        assert!(matches!(refusal, kasumi_client::ClientError::Transport(ref status)
            if status.message() == "no matching target request on this Control member"), "{refusal:?}");
        assert!(
            (resumed_initial_inspection || observed_one_materialization) && isolated && restored
        );
    }
    pub async fn assert_target_checkpoint_inventory(
        &self,
        controls: &[Arc<kasumi_engine::Database>],
        configurations: &[RuntimeConfig],
        checkpoint: &FullBackupCheckpoint,
    ) {
        let leader = quorum_ready_leader(controls, "target checkpoint inventory").await;
        let control = &controls[leader];
        let member = self
            .targets
            .iter()
            .find(|target| target.node_id() == control.raft_group().node_id())
            .unwrap();
        member.install_key_inventory(control).unwrap();
        let auth = self.authenticator(self.issuer_audits[0].clone()).await;
        let operator = auth
            .authenticate(&format!("Bearer {}", self.control_token))
            .await
            .unwrap();
        let request = ReadKeyRetentionRequest {
            scope: KeyRetentionScope::TargetJournal {},
            cursor: None,
            limit: 64,
        };
        // A read barrier proves leadership only at that instant. Peer journal
        // installation and checkpoint routing can span a new Control term.
        async fn on_inventory_leader<T, F, Fut>(
            controls: &[Arc<kasumi_engine::Database>],
            phase: &str,
            mut operation: F,
        ) -> (usize, kasumi_types::Result<T>)
        where
            F: FnMut(usize) -> Fut,
            Fut: std::future::Future<Output = kasumi_types::Result<T>>,
        {
            on_quorum_leader(controls, phase, |index| {
                let response = operation(index);
                async move {
                    match response.await {
                        Err(error) if error.code == ErrorCode::Unavailable
                            && error.message == "read quorum unavailable"
                            && !error.has_physical_source()
                            && controls[index].raft_group().metrics().current_leader
                                .is_some_and(|id| id != controls[index].raft_group().node_id()) =>
                        {
                            Err(error)
                        }
                        result => Ok(result),
                    }
                }
            }).await
        }
        let (_, before) = on_inventory_leader(controls, "unreported journals", |i| {
            controls[i].read_key_retention(&operator, request.clone())
        }).await;
        let before = before.unwrap();
        let KeyRetentionCoverage::Incomplete { missing, .. } = &before.coverage else {
            panic!("absent peer journals returned complete coverage")
        };
        for remote in controls
            .iter()
            .filter(|db| db.raft_group().node_id() != control.raft_group().node_id())
        {
            let id = remote.raft_group().node_id();
            assert!(missing.contains(&MissingKeyDependency::MemberUnreported { node_id: id }));
            self.targets
                .iter()
                .find(|target| target.node_id() == id)
                .unwrap()
                .install_key_inventory(remote)
                .unwrap();
        }
        drop(before);
        async fn pages(
            controls: &[Arc<kasumi_engine::Database>],
            operator: &RequestContext,
            initial: &ReadKeyRetentionRequest,
            phase: &str,
        ) -> kasumi_types::Result<(BTreeSet<KeyRetentionEntry>, KeyRetentionCoverage, Option<kasumi_types::KeyRetentionCursor>)> {
            use tracing::instrument::WithSubscriber;
            use tracing_subscriber::layer::SubscriberExt;
            // Scope peer read diagnostics to this enumeration, including
            // partial observations that legitimately expire a cursor.
            let diagnostics = tracing::Dispatch::new(tracing_subscriber::registry()
                .with(tracing_subscriber::filter::Targets::new().with_target(
                    "kasumi_engine::service::key_retention::member", tracing::Level::DEBUG))
                .with(tracing_subscriber::fmt::layer().with_test_writer()));
            // All pages must belong to one physical inventory. This live
            // cluster may finish recovery or catch up a peer between pages.
            // Discard every row of an expired cursor and retain its evidence.
            for attempt in 1..=4 {
                let mut next = initial.clone();
                next.limit = 2;
                let mut entries = BTreeSet::new();
                let mut first_continuation = None;
                loop {
                    let (_, response) = on_inventory_leader(controls, phase, |i| {
                        controls[i].read_key_retention(operator, next.clone())
                    }).with_subscriber(diagnostics.clone()).await;
                    let page = match response {
                        Ok(page) => page,
                        Err(error) if error.code == kasumi_types::ErrorCode::CursorExpired
                            && next.cursor.is_some() => {
                            eprintln!("journal inventory expired phase={phase} attempt={attempt} cursor={:?} observed={entries:?} error={error:?}",next.cursor);
                            if attempt == 4 { return Err(error); }
                            break;
                        }
                        Err(error) => return Err(error),
                    };
                    page.validate(&next)?;
                    eprintln!("journal inventory page phase={phase} attempt={attempt} requested={:?} returned={:?} coverage={:?} entries={:?}",
                        next.cursor,page.next_cursor,page.coverage,page.entries);
                    for row in &page.entries {
                        assert!(entries.last().is_none_or(|previous| previous < row),
                            "journal inventory repeated or regressed");
                        entries.insert(row.clone());
                    }
                    if next.cursor.is_none() {
                        first_continuation = page.next_cursor.clone();
                    }
                    next.cursor = page.next_cursor.clone();
                    if next.cursor.is_none() {
                        return Ok((entries, page.coverage.clone(), first_continuation));
                    }
                }
            }
            unreachable!("fourth expired enumeration returned its original error")
        }
        for db in controls {
            let runtime = self.targets.iter().find(|target| target.node_id() == db.raft_group().node_id()).unwrap();
            runtime.check_checkpoint_route_under_generation_lock(db, self.target, checkpoint).await.unwrap();
        }
        let (entries, coverage, held_cursor) = pages(controls, &operator, &request, "installed").await.unwrap();
        let held_cursor = held_cursor.expect("three installed journals need a second two-row page");
        assert!(
            matches!(coverage, KeyRetentionCoverage::Complete { .. }),
            "incomplete physical journal coverage {coverage:?}"
        );
        let catalogs = entries
            .iter()
            .filter_map(|row| match row.reference {
                KeyReference::Catalog {
                    node_id,
                    catalog_id,
                    domain: KeyCatalogDomain::TargetJournal,
                } => Some((node_id, catalog_id)),
                _ => None,
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(catalogs.len(), 3);
        assert_eq!(catalogs.values().collect::<BTreeSet<_>>().len(), 3);
        for db in controls {
            let id = db.raft_group().node_id();
            assert!(entries.iter().any(|row|matches!(row.reference,KeyReference::TargetJournal{node_id,incarnation} if node_id==id && incarnation==self.target)));
        }
        let has_checkpoint = |entries: &BTreeSet<KeyRetentionEntry>| {
            entries.iter().any(|row|matches!(row.reference,KeyReference::CompletedBackup{backup_id,..} if backup_id==checkpoint.backup_id))
        };
        assert!(has_checkpoint(&entries), "target backup graph absent");
        let source = self.source_observer.upgrade().unwrap();
        let source_index = usize::try_from(source.raft_group().node_id() - 1).unwrap();
        let crate::administration::DestinationConfig::Filesystem { directory, .. } =
            &configurations[source_index].backup_destinations["primary"]
        else {
            panic!("expected filesystem target recovery fixture")
        };
        let id = checkpoint.backup_id;
        let manifest = directory.join(format!("sessions/{id}/objects/{id}.kasumi"));
        let disk = source.stores().application().persistent_disk();
        let config = &configurations[source_index].persistent_disk;
        let withheld = manifest.with_file_name("withheld-target-checkpoint");
        let (root, name) = config.binding(&manifest).unwrap();
        let (held_root, held_name) = config.binding(&withheld).unwrap();
        let original = disk.open_file(root, name).unwrap();
        let identity = original.identity().unwrap();
        let held = disk.publish_file(original, held_root, held_name).unwrap();
        let held_request = ReadKeyRetentionRequest {cursor:Some(held_cursor.clone()),limit:2,..request.clone()};
        let (_, rejected) = on_inventory_leader(controls, "withheld checkpoint cursor", |i| {
            controls[i].read_key_retention(&operator, held_request.clone())
        }).await;
        let unavailable = pages(controls, &operator, &request, "withheld").await;
        let restored = disk.publish_file(held, root, name).unwrap();
        assert_eq!(restored.identity().unwrap(), identity);
        drop(restored);
        assert!(matches!(rejected,Err(ref error) if error.code==kasumi_types::ErrorCode::CursorExpired),
            "withheld checkpoint did not expire the original complete journal cursor {held_cursor:?}");
        let unavailable = unavailable.unwrap();
        assert!(!has_checkpoint(&unavailable.0));
        assert!(
            matches!(&unavailable.1,KeyRetentionCoverage::Incomplete{missing,..} if missing.contains(&MissingKeyDependency::RecordUnreadable{record_kind:KeyReferenceKind::TargetJournal,id:self.target.to_string()}))
        );
        let restored = pages(controls, &operator, &request, "restored").await.unwrap();
        assert!(
            matches!(restored.1, KeyRetentionCoverage::Complete { .. })
                && has_checkpoint(&restored.0)
        );
        let KeyRetentionCoverage::Complete {
            coverage_sha256, ..
        } = &restored.1
        else {
            unreachable!()
        };
        let retirement = kasumi_types::RetireKeyVersionsRequest {
            retirement_id: "1".into(),
            scope: KeyRetentionScope::TargetJournal {},
            identity: kasumi_types::KeyIdentityRef {
                provider: "unused-inventory-provider".into(),
                key_ref: "unused-inventory-key".into(),
            },
            retire_below_version: 2,
            expected_coverage_sha256: coverage_sha256.clone(),
        };
        let writer_token = self.path("control.jwt");
        let withheld = self.directory.join("withheld-writer-credential");
        std::fs::rename(&writer_token, &withheld).unwrap();
        let (_, failed) = on_inventory_leader(controls, "withheld writer credential", |i| {
            controls[i].retire_key_versions(&operator, retirement.clone())
        }).await;
        std::fs::rename(&withheld, &writer_token).unwrap();
        assert!(
            matches!(failed,Err(ref error) if error.code==kasumi_types::ErrorCode::Unavailable && error.has_physical_source()),
            "withholding the writer credential did not return the original physical failure: {failed:?}"
        );
        let (_, held) = on_inventory_leader(controls, "read retirement fence", |i| {
            controls[i].key_retirement_status(&operator, kasumi_types::KeyRetirementStatusRequest {
                scope: request.scope.clone(),
                retirement_id: "1".into(),
            })
        }).await;
        let held = held.unwrap();
        assert!(
            matches!(held.status.as_ref(),Some(kasumi_types::KeyRetirementStatus::Fenced{fence}) if fence.request==retirement)
        );
        let (writer, completed) = on_inventory_leader(controls, "complete retirement", |i| {
            controls[i].retire_key_versions(&operator, retirement.clone())
        }).await;
        let completed = completed.unwrap();
        assert!(
            matches!(completed.as_ref(),kasumi_types::KeyRetirementStatus::Completed{record} if record.fence.request==retirement)
        );
        let generation = controls[writer].engine().generation().unwrap();
        assert_eq!(
            generation
                .state
                .target_journal_writers
                .iter()
                .map(|writer| (writer.verifier.node_id, writer.catalog))
                .collect::<BTreeMap<_, _>>(),
            catalogs
        );
        drop(generation);
        let (_, replay) = on_inventory_leader(controls, "replay retirement", |i| {
            controls[i].retire_key_versions(&operator, retirement.clone())
        }).await;
        let replay = replay.unwrap();
        assert_eq!(replay.as_ref(), completed.as_ref());
        assert!(matches!(
            pages(controls, &operator, &request, "retired").await.unwrap().1,
            KeyRetentionCoverage::Complete { .. }
        ));
    }
    pub async fn databases(&self) -> Vec<Arc<kasumi_engine::Database>> {
        let mut databases = Vec::new();
        for target in &self.targets {
            databases.push(
                target
                    .test_owned_database("acme", self.target)
                    .await
                    .unwrap(),
            );
        }
        databases
    }
    async fn shutdown_target_owners(
        &self,
        managers: Option<&[Arc<crate::administration::Administration>]>,
    ) -> Vec<(usize, kasumi_types::drain::DrainFailure)> {
        // Once listeners close, all voters can start draining their Raft owners.
        // Waiting for one voter first leaves its siblings running without peers.
        let mut drains = JoinSet::new();
        for (index, target) in self.targets.iter().enumerate() {
            let manager = managers.map(|managers| {
                let manager = &managers[index];
                assert_eq!(
                    manager.config.replication.as_ref().unwrap().node_id,
                    target.node_id()
                );
                Arc::clone(manager)
            });
            let target = Arc::clone(target);
            drains.spawn(async move {
                let result = crate::target_runtime::shutdown_target(
                    &mut Some(target),
                    manager.as_ref().map(|manager| &manager.readiness.probe),
                )
                .await;
                (index, result)
            });
        }
        let mut failures = Vec::new();
        for (index, outcome) in drains.join_all().await {
            if let Err(failure) = outcome {
                trace_target_drain_custody(&self.targets[index]);
                failures.push((index, failure));
            }
        }
        failures.sort_unstable_by_key(|(index, _)| *index);
        failures
    }
    async fn stop_target_listeners(&mut self) {
        for stop in &self.target_stops {
            stop.send_replace(true);
        }
        for task in self.target_tasks.drain(..) {
            tokio::time::timeout(Duration::from_secs(15), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        }
        self.target_stops.clear();
    }
    pub async fn drain_serving_targets(
        &mut self,
        managers: &[Arc<crate::administration::Administration>],
        stops: &[watch::Sender<bool>],
    ) -> Vec<(usize, kasumi_types::drain::DrainFailure)> {
        assert_eq!(managers.len(), self.targets.len());
        assert_eq!(stops.len(), managers.len());
        self.stop_target_listeners().await;
        // These targets publish into the nodes' real registries. As in
        // NodeServing::close, fence management and join readiness before
        // retiring the target's physical generation against its probe slot.
        let pauses: Vec<_> = managers
            .iter()
            .map(|manager| {
                crate::startup_preparation::PausePoint::ServingTasksJoined(
                    manager.config.database_id,
                )
                .pause()
            })
            .collect();
        for stop in stops {
            stop.send_replace(true);
        }
        tokio::time::timeout(fixture_node_drain_timeout(), async {
            for pause in &pauses {
                pause.entered().await;
            }
        })
        .await
        .expect("serving tasks must join before target retirement");
        self.drain_targets(Some(managers)).await
    }
    /// Return exact shutdown diagnostics after attempting every target. A
    /// retained target stays owned so a caller cannot mistake it for a drain.
    async fn drain_targets(
        &mut self,
        managers: Option<&[Arc<crate::administration::Administration>]>,
    ) -> Vec<(usize, kasumi_types::drain::DrainFailure)> {
        let failures = self.shutdown_target_owners(managers).await;
        if failures.iter().any(|(_, failure)| {
            failure.completion() == kasumi_types::drain::DrainCompletion::Retained
        }) {
            return failures;
        }
        self.targets.clear();
        for stop in self.control_stops.drain(..) {
            stop.send_replace(true);
        }
        for task in self.control_tasks.drain(..) {
            tokio::time::timeout(Duration::from_secs(15), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        }
        failures
    }
    pub async fn close_targets(&mut self) {
        self.stop_target_listeners().await;
        let failures = self.drain_targets(None).await;
        assert!(failures.is_empty(), "target drains failed: {failures:?}");
    }
    pub async fn reopen_targets(&mut self, handles: &[Handles]) {
        // Activated ordinary serving uses the retained journal projection and a
        // fresh issuer boot. Reopening never creates another target activation.
        let mut sockets = Vec::new();
        for address in &self.native_addresses {
            sockets.push(TcpListener::bind(address).await.unwrap());
        }
        self.open_targets(handles, sockets).await;
    }
    pub async fn shutdown_issuer(&mut self) {
        self.close_targets().await;
        for stop in &self.issuer_stops {
            stop.send_replace(true);
        }
        for task in self.issuer_tasks.drain(..) {
            tokio::time::timeout(Duration::from_secs(15), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        }
        for network in &self.issuer_networks {
            network.unregister_group("runtime-issuer").unwrap();
        }
        for issuer in &self.issuers {
            issuer.shutdown().await.unwrap();
        }
        self.issuers.clear();
        self.issuer_networks.clear();
        for signer in self.issuer_signers.drain(..) {
            signer.shutdown().await.unwrap();
        }
        for audit in &self.issuer_audits {
            audit.admission().drain_snapshot_startups().await.unwrap();
        }
        for stores in self.issuer_stores.drain(..) {
            stores.shutdown().await.unwrap();
        }
        for audit in self.issuer_audits.drain(..) {
            audit.shutdown().await.unwrap();
        }
        for node in self.issuer_nodes.drain(..) {
            node.shutdown().await.unwrap();
        }
    }
}

impl Fixture {
    async fn drive_to_original_initialize(
        &self,
        control: &mut kasumi_client::KasumiRecoveryPool,
    ) -> (Uuid, u64) {
        let mut head = self
            .start_and_observe(control, self.request.as_ref().unwrap())
            .await;
        // Preparation spans separate durable phases. Bound a stalled phase
        // while allowing each newly committed dispatch its own setup time.
        let stall_budget = Duration::from_secs(180);
        let mut deadline = tokio::time::Instant::now() + stall_budget;
        let mut last_error = None;
        for _ in 0..80 {
            if head.phase == RecoveryPhase::Initialize
                && let Some(id) = head.pending_phase
            {
                let phase = self.inspection_phase(control, id).await;
                if let RecoveryDispatch::Target { node_id, request } = &phase.input
                    && matches!(request.step, TargetRuntimeStep::Initialize(_))
                {
                    return (id, *node_id);
                }
            }
            let progress = (head.next_phase_sequence, head.pending_phase);
            // Resume carries the committed head. Read it again only when the
            // reply is ambiguous and retain the cause for a stalled dispatch.
            head = tokio::time::timeout_at(deadline, async {
                match self.step(control).await {
                    Ok(head) => head,
                    Err(error) => {
                        let detail = recovery_step_error(&error);
                        let head = self.status(control, &detail).await;
                        last_error = Some(detail);
                        head
                    }
                }
            })
            .await
            .unwrap_or_else(|_| {
                panic!("original Initialize setup stalled at {progress:?}: {last_error:?}")
            });
            if (head.next_phase_sequence, head.pending_phase) != progress {
                deadline = tokio::time::Instant::now() + stall_budget;
                last_error = None;
            }
        }
        panic!(
            "original Initialize setup exhausted its steps at {:?}: {last_error:?}",
            head.pending_phase
        );
    }

    /// Actual owner shutdown and reopen, followed by real original dispatch
    /// expiry. This is restart evidence, not an operating-system crash test.
    pub async fn assert_expired_initialize_after_target_restart(
        &mut self,
        handles: &[Handles],
        observer_node: u64,
    ) {
        let original_unavailable = observer_node != 1;
        // The first Start child must stay authorized through the other two
        // Starts, Initialize, and snapshot retention. The fixture drives these
        // in separate one-minute Resume calls, then waits for actual expiry.
        self.request.as_mut().unwrap().phase_timeout_ms = 240_000;
        let mut control = self.client().await;
        let (phase_id, node_id) =
            fixture_operation(|| self.drive_to_original_initialize(&mut control)).await;
        let (marked, original_prebinds, old_children, original_history, original_association) =
            fixture_operation(|| async {
                let mut prebinds = Vec::new();
                let mut children = Vec::new();
                for target in &self.targets {
                    let db = target
                        .test_owned_database("acme", self.target)
                        .await
                        .unwrap();
                    let bytes = db
                        .stores()
                        .custody()
                        .store()
                        .get_bounded(
                            kasumi_raft::TARGET_PREBIND_NAMESPACE,
                            kasumi_raft::TARGET_PREBIND_KEY,
                            256 << 10,
                        )
                        .unwrap()
                        .unwrap();
                    prebinds.push(
                        serde_json::from_slice::<kasumi_raft::TargetFirstMembershipPrebind>(&bytes)
                            .unwrap(),
                    );
                    children.push(Arc::downgrade(&db));
                }
                let receiver = &self.targets[node_id as usize - 1];
                receiver.test_lose_next_initialize_reply();
                assert!(self.step(&mut control).await.is_err());
                assert!(
                    !receiver.test_initial_reply_loss_pending(),
                    "must discard actual successful Initialize reply"
                );
                let marked = self.inspection_phase(&mut control, phase_id).await;
                let db = receiver
                    .test_owned_database("acme", self.target)
                    .await
                    .unwrap();
                let history = kasumi_raft::read_target_first_membership_history(
                    db.stores(),
                    &prebinds[node_id as usize - 1],
                )
                .unwrap();
                let fact = (
                    history.first_fact_sha256().to_owned(),
                    history.first_log_id().index,
                );
                assert!(marked.outcome.is_none());
                let committed = kasumi_raft::read_initialization_association(db.stores())
                    .unwrap()
                    .unwrap();
                assert_eq!(committed.signed.association.initialize, marked);
                fixture_operation(|| self.assert_initialization_snapshot_retention(&committed))
                    .await;
                (marked, prebinds, children, fact, committed)
            })
            .await;
        let RecoveryDispatch::Target {
            node_id,
            request: original,
        } = &marked.input
        else {
            unreachable!()
        };
        let node_id = *node_id;
        let identity = TargetInitialMembershipStatusInput::dispatch_identity(&marked).unwrap();
        let original_query = TargetInitialMembershipHistoryRequest {
            target_incarnation: self.target,
            request: (**original).clone(),
            identity: identity.clone(),
        };
        let before = self.status(&mut control, "retained Initialize cause").await;
        assert_eq!(before.initialization_attempt, Some(marked.phase_id));
        assert_eq!(before.initialization_starts.len(), 3);
        let original_starts = before.initialization_starts.clone();

        for stop in self.target_stops.drain(..) {
            stop.send_replace(true);
        }
        for task in self.target_tasks.drain(..) {
            tokio::time::timeout(Duration::from_secs(15), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        }
        {
            let phase = self.targets[node_id as usize - 1]
                .test_owned_phase("acme", self.target)
                .await
                .expect("original Initialize retains its actual phase");
            let access = phase.access().unwrap();
            assert!(phase.is_reusable());
            // Begin the already requested shutdown without revoking the
            // capabilities its original Raft owner still needs to drain.
            phase.seal_admission();
            phase.scope().invocation().check().unwrap();
            access.serving_gate().unwrap().check().unwrap();
            assert!(
                !phase.is_reusable(),
                "sealed admission cannot reuse a phase whose capabilities remain live"
            );
        }
        let failures = self.shutdown_target_owners(None).await;
        assert!(
            failures.is_empty(),
            "original target drains failed: {failures:?}"
        );
        let closed_targets = std::mem::take(&mut self.targets);
        assert!(
            old_children.iter().all(|child| child.upgrade().is_none()),
            "all original Start owners must actually be gone before reopening"
        );
        for (index, closed) in closed_targets.into_iter().enumerate() {
            if original_unavailable && index == 0 {
                // Preserve only the already shut-down runtime object in the
                // fixture index. It has no listener, child, task or Raft owner.
                self.targets.push(closed);
            } else {
                let socket = TcpListener::bind(self.native_addresses[index])
                    .await
                    .unwrap();
                let target = self.open_target(handles, index, socket).await;
                self.targets.push(target);
                self.targets
                    .last()
                    .unwrap()
                    .activate_cache_warming()
                    .unwrap();
            }
        }
        if original_unavailable {
            assert!(
                tokio::net::TcpStream::connect(self.native_addresses[0])
                    .await
                    .is_err()
            );
        }
        for target in &self.targets {
            assert!(
                !target.test_has_replica("acme", self.target).await,
                "journal reopening alone must not recreate a pending child"
            );
        }
        let index = node_id as usize - 1;
        let connection = kasumi_client::KasumiClientConfig {
            endpoint: format!("https://localhost:{}", self.native_addresses[index].port()),
            identity: self.files[0].load().unwrap(),
            trusted_ca_pem: read_bounded(&self.ca, 1 << 20).unwrap(),
            server_certificate_pins: BTreeSet::from([self.files[index]
                .load()
                .unwrap()
                .certificate_pin()]),
        };
        let mut client = if original_unavailable {
            None
        } else {
            Some(
                kasumi_client::KasumiTargetClient::connect(
                    &connection,
                    kasumi_serving::ControlTrust::install(self.root.clone()).unwrap(),
                    kasumi_serving::AuthorityTrust::install(self.manifest.clone()).unwrap(),
                    node_id,
                )
                .await
                .unwrap(),
            )
        };
        if let Some(client) = &mut client {
            assert!(
                client
                    .read_initial_membership_history(&self.control_token, &original_query)
                    .await
                    .is_err(),
                "replacement runtime cannot claim original live Start owner"
            );
        }
        let clock = kasumi_clock::EpochClock::system().unwrap();
        let now = clock.now_ms().unwrap();
        if now < original.not_after_ms {
            eprintln!(
                "waiting for original immutable Initialize cap: {} ms",
                original.not_after_ms - now
            );
            tokio::time::sleep(Duration::from_millis(original.not_after_ms - now + 1)).await;
        }
        assert!(clock.now_ms().unwrap() >= original.not_after_ms);
        let credential = Zeroizing::new(self.control_token.clone());
        let mut lifecycle = kasumi_client::KasumiLifecyclePool::new(
            self.target_configs[0]
                .target_recovery
                .as_ref()
                .unwrap()
                .control_connections()
                .unwrap(),
            kasumi_serving::ControlTrust::install(self.root.clone()).unwrap(),
            Arc::new(move || Ok(credential.clone())),
        )
        .unwrap();
        assert!(
            lifecycle
                .observe_intent(original.command_id, Duration::from_secs(5))
                .await
                .is_err(),
            "expired original lifecycle must remain unavailable as current signed authority"
        );
        let mut inspection_routes: BTreeMap<Uuid, (TargetRuntimeRequest, BTreeSet<u64>)> =
            BTreeMap::new();
        let resolved = tokio::time::timeout(
            Duration::from_secs(180),
            fixture_operation(|| async {
                for _ in 0..100 {
                    let record = self.status(&mut control, "fresh initial inspection").await;
                    if record.initialization.is_some() {
                        return record;
                    }
                    if let Some(phase_id) = record.pending_phase {
                        let phase = self.inspection_phase(&mut control, phase_id).await;
                        if let RecoveryDispatch::Target {
                            node_id: route,
                            request,
                        } = &phase.input
                            && matches!(
                                request.step,
                                TargetRuntimeStep::InspectInitialMembership(_)
                            )
                        {
                            let (original_request, routes) = inspection_routes
                                .entry(request.command_id)
                                .or_insert_with(|| ((**request).clone(), BTreeSet::new()));
                            assert_eq!(
                                original_request,
                                request.as_ref(),
                                "leader routing cannot change the exact inspection packet or cap"
                            );
                            routes.insert(*route);
                        }
                        if matches!(&phase.input, RecoveryDispatch::Target { request, .. }
                        if matches!(request.step, TargetRuntimeStep::InspectInitialMembership(_)))
                        {
                            // Elect an actual installed child under fresh read-only
                            // authority. For other-leader acceptance node1 stays down.
                            let observer = self.targets[observer_node as usize - 1]
                                .test_owned_database("acme", self.target)
                                .await;
                            if original_unavailable {
                                assert!(
                                    tokio::net::TcpStream::connect(self.native_addresses[0])
                                        .await
                                        .is_err()
                                );
                                assert!(
                                    !self.targets[0].test_has_replica("acme", self.target).await
                                );
                            }
                            if let Some(observer) = observer {
                            let mut last_barrier = "not attempted".to_owned();
                            let ready = tokio::time::timeout(Duration::from_secs(20), async {
                                let mut next_election = std::time::Instant::now();
                                loop {
                                    let metrics = observer.raft_group().raft().metrics().borrow().clone();
                                    match metrics.running_state {
                                        // An expired inspection can retire this exact owner.
                                        // Release the borrowed Arc so the outer dispatcher can
                                        // open a fresh one; this is no positive observation.
                                        Err(kasumi_raft::RaftFatal::Stopped) => return,
                                        Err(error) => panic!("inspection observer failed: {error:?}"),
                                        Ok(()) => {}
                                    }
                                    if observer
                                        .raft_group()
                                        .raft()
                                        .metrics()
                                        .borrow()
                                        .current_leader
                                        != Some(observer_node)
                                        && std::time::Instant::now() >= next_election
                                    {
                                        match observer
                                            .raft_group()
                                            .raft()
                                            .trigger()
                                            .elect()
                                            .await
                                        {
                                            Ok(()) => {}
                                            Err(kasumi_raft::RaftFatal::Stopped) => return,
                                            Err(error) => panic!("inspection observer election failed: {error:?}"),
                                        }
                                        next_election =
                                            std::time::Instant::now() + Duration::from_secs(2);
                                    }
                                    let barrier = observer.raft_group().linearizable_barrier().await;
                                    last_barrier = format!("{barrier:?}");
                                    if barrier.is_ok()
                                        && observer
                                            .raft_group()
                                            .raft()
                                            .metrics()
                                            .borrow()
                                            .current_leader
                                            == Some(observer_node)
                                    {
                                        break;
                                    }
                                    tokio::time::sleep(Duration::from_millis(100)).await;
                                }
                            })
                            .await;
                            ready.unwrap_or_else(|_| {
                                panic!(
                                    "installed inspection observer did not become current leader; observer={observer_node}; last_barrier={last_barrier}; metrics={:?}",
                                    observer.raft_group().raft().metrics().borrow().clone()
                                );
                            });
                            }
                        }
                    }
                    if let Err(error) = self.step(&mut control).await {
                        eprintln!(
                            "initial inspection pending: {}",
                            recovery_step_error(&error)
                        );
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
                panic!("fresh initial membership inspection did not resolve");
            }),
        )
        .await
        .expect("fresh initial membership inspection deadline elapsed");
        assert_eq!(resolved.initialization_attempt, Some(marked.phase_id));
        assert_eq!(resolved.initialization_starts, original_starts);
        let original_after = self.inspection_phase(&mut control, marked.phase_id).await;
        assert_eq!(original_after.effect_attempts, marked.effect_attempts);
        assert_eq!(original_after.input, marked.input);
        assert_eq!(
            TargetInitialMembershipStatusInput::accepted_phase(&original_after).unwrap(),
            marked
        );
        let inspection_phase = resolved.initialization.unwrap();
        assert!(
            matches!(original_after.outcome, Some(RecoveryDispatchOutcome::InitialMembershipObserved { inspection_phase: actual })
            if actual == inspection_phase)
        );
        let observed = self.inspection_phase(&mut control, inspection_phase).await;
        if let RecoveryDispatch::Target {
            node_id: route,
            request,
        } = &observed.input
        {
            let (original_request, routes) = inspection_routes
                .entry(request.command_id)
                .or_insert_with(|| ((**request).clone(), BTreeSet::new()));
            assert_eq!(
                original_request,
                request.as_ref(),
                "resolved inspection must preserve its exact routed packet and cap"
            );
            routes.insert(*route);
        }
        let Some(RecoveryDispatchOutcome::Target(response)) = &observed.outcome else {
            panic!("typed initial inspection outcome absent")
        };
        let TargetRuntimeOutcome::InitialMembershipStatus(signed) = &response.outcome else {
            panic!("inspection fabricated Initialize outcome")
        };
        kasumi_serving::verify_target_initial_membership_status(&signed.observation.input, signed)
            .unwrap();
        assert_eq!(signed.observation.input.identity().unwrap(), identity);
        assert_eq!(signed.observation.observer_node_id, observer_node);
        eprintln!(
            "initial membership inspection observed by node {observer_node}; original association node {node_id}"
        );
        assert_eq!(signed.observation.association, original_association.signed);
        assert_eq!(
            signed.observation.association_position,
            original_association.position
        );
        assert_eq!(
            signed
                .observation
                .association
                .association
                .node_id()
                .unwrap(),
            node_id
        );
        assert_eq!(
            signed.observation.association.association.initialize,
            marked
        );
        if observer_node != node_id {
            let (packet, routes) = inspection_routes
                .get(&signed.observation.status_intent.request.command_id)
                .expect("retained exact inspection routing evidence");
            assert!(
                routes.contains(&observer_node),
                "inspection must reach current leader while original target is unavailable"
            );
            // A surviving follower may be tried during an election. Every
            // route must preserve the exact read-only packet (checked above),
            // and none may use the unavailable original or an uninstalled node.
            assert!(routes.iter().all(|route| {
                *route != node_id
                    && self
                        .request
                        .as_ref()
                        .unwrap()
                        .target_nodes
                        .contains_key(route)
            }));
            assert_eq!(
                packet.command_id,
                signed.observation.status_intent.request.command_id
            );
            assert_ne!(
                signed.observation.observer_node_id, node_id,
                "the positive inspection must come from a different legitimate leader"
            );
        }
        assert!(
            clock.now_ms().unwrap()
                >= signed
                    .observation
                    .input
                    .original_intent
                    .original_credential_expires_at_ms,
            "the original lifecycle authorization must actually be expired"
        );
        assert_eq!(
            (
                &signed.observation.first_fact_sha256,
                signed.observation.first_log_index
            ),
            (&original_history.0, original_history.1)
        );
        for ((target, prior), old_child) in self
            .targets
            .iter()
            .zip(&original_prebinds)
            .zip(&old_children)
        {
            let Some(db) = target.test_owned_database("acme", self.target).await else {
                assert!(old_child.upgrade().is_none());
                continue;
            };
            assert!(!old_child.ptr_eq(&Arc::downgrade(&db)));
            assert!(old_child.upgrade().is_none());
            kasumi_raft::read_target_first_membership_prebind(db.stores(), prior).unwrap();
            assert!(
                !target
                    .test_replica_has_initial_start_owner("acme", self.target)
                    .await,
                "new inspection child must not acquire the original Start owner"
            );
            assert!(
                db.stores()
                    .application()
                    .storage_access()
                    .check_consensus_proposal()
                    .is_err(),
                "inspection cannot propose a fresh membership or application mutation"
            );
        }
        if let Some(client) = &mut client {
            assert!(
                client
                    .read_initial_membership_history(&self.control_token, &original_query)
                    .await
                    .is_err()
            );
            assert_eq!(
                self.targets[index]
                    .test_initial_dispatch_status(&identity, original)
                    .unwrap(),
                kasumi_engine::InitialDispatchStatus::AcceptedOnly
            );
        }
        if original_unavailable {
            assert!(
                tokio::net::TcpStream::connect(self.native_addresses[0])
                    .await
                    .is_err()
            );
            assert!(!self.targets[0].test_has_replica("acme", self.target).await);
            eprintln!(
                "positive original-cause inspection completed with node1 actually shut down and unchanged 2/3 quorum"
            );
            // Subsequent full recovery is a separate boundary. Restore node1
            // only after the positive observation and all absence assertions.
            let socket = TcpListener::bind(self.native_addresses[0]).await.unwrap();
            self.targets[0] = self.open_target(handles, 0, socket).await;
            self.targets[0].activate_cache_warming().unwrap();
        }
        assert_eq!(resolved.phase, RecoveryPhase::Complete);
    }
}
