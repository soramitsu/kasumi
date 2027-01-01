//! The actual verified full-backup path under a closed target phase. No source
//! data credential is synthesized and no source data quorum is consulted here.
use super::*;
use crate::TargetOperation;

/// Explicit target materialization configuration. Raft configuration belongs to
/// the later owned startup phase, never this backup publication operation.
pub struct TargetMaterializationConfig {
    pub node_id: u64,
    pub incarnation: uuid::Uuid,
    pub voters: BTreeMap<u64, ReplicaPlacement>,
    pub admission: Arc<crate::admission::NodeAdmission>,
}
pub struct MaterializedTargetReplica {
    pub stores: Arc<TenantStorageSet>,
    pub bootstrap: ReplicatedBootstrap,
    pub proof: VerifiedTargetMaterialization,
}
/// Private construction follows actual complete backup verification, durable
/// publication and readback under the same original registered invocation.
pub struct VerifiedTargetMaterialization {
    stores: Arc<TenantStorageSet>,
    fact: TargetMaterializationFact,
    admission: Arc<crate::admission::NodeAdmission>,
    release: crate::target_invocation::TargetReleaseFence,
    phase: LifecyclePhase,
}
impl VerifiedTargetMaterialization {
    pub fn fact(&self) -> &TargetMaterializationFact {
        &self.fact
    }
    pub async fn release(&self, operation: &TargetOperation) -> anyhow::Result<()> {
        self.release.check(operation)?;
        operation
            .invocation()
            .check_target(self.stores.application(), self.phase)?;
        let stores = self.stores.clone();
        let expected = self.fact.bootstrap_sha256.clone();
        let authorization = TargetPublication::new(operation);
        let reservation = Arc::new(self.admission.reserve(
            (CHUNK * 3 + 64 * 1024) as u64,
            Some(operation.token.clone()),
        )?);
        operation
            .run(async {
                operation
                    .deadline
                    .blocking(reservation, Some(operation.work.clone()), move || {
                        verify_persisted_digest(&stores, &expected, || authorization.check())
                    })
                    .await
            })
            .await?;
        self.release.check(operation)
    }
}
pub(super) fn verify_persisted_digest(
    stores: &TenantStorageSet,
    expected: &str,
    mut check: impl FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    check()?;
    stores.check_access()?;
    let manifest = read_current_manifest(stores.application())?
        .ok_or_else(|| anyhow::anyhow!("target bootstrap absent"))?;
    anyhow::ensure!(
        manifest.digest == expected,
        "target bootstrap manifest differs"
    );
    let mut digest = Sha256::new();
    let mut read = 0;
    for index in 0..manifest.chunks {
        check()?;
        let bytes = stores
            .application()
            .get_bounded(NS, &index.to_be_bytes(), CHUNK)?
            .ok_or_else(|| anyhow::anyhow!("target bootstrap chunk absent"))?;
        anyhow::ensure!(
            bytes.len() as u64 == (manifest.bytes - read).min(CHUNK as u64),
            "target bootstrap chunk length differs"
        );
        read += bytes.len() as u64;
        digest.update(&bytes);
        stores.check_access()?;
    }
    check()?;
    anyhow::ensure!(
        read == manifest.bytes && hex::encode(digest.finalize()) == expected,
        "target durable bootstrap digest differs"
    );
    anyhow::ensure!(
        stores
            .custody()
            .store()
            .get_bounded("raft.meta", b"application_bootstrap_sha256", 256)?
            .as_deref()
            == Some(serde_json::to_vec(expected)?.as_slice()),
        "target custody bootstrap binding differs"
    );
    stores.check_access()?;
    check()
}
#[allow(clippy::too_many_arguments)]
pub async fn materialize_target_replica(
    operation: &TargetOperation,
    source: &RestoreSource,
    targets: Arc<TenantStorageSet>,
    input: TargetMaterializationInput,
    replica: TargetMaterializationConfig,
    security_audit: Arc<SecurityAudit>,
) -> std::result::Result<MaterializedTargetReplica, crate::SnapshotFailure> {
    operation.check()?;
    let lease = operation.invocation().gate().current()?;
    input.validate(&lease.commitment().intent)?;
    let origin = TargetOrigin {
        authority_manifest_sha256: lease
            .signed()
            .claims
            .request
            .authority_manifest_sha256
            .clone(),
        materialization: lease.commitment().intent.clone(),
        input,
    };
    materialize_origin(
        operation,
        source,
        targets,
        origin,
        LifecyclePhase::Materialize,
        replica,
        security_audit,
    )
    .await
}

/// Fresh admission is committed separately and retains the exact original
/// origin. The original bootstrap and original intent deadline never change.
pub async fn resume_target_materialization(
    operation: &TargetOperation,
    source: &RestoreSource,
    targets: Arc<TenantStorageSet>,
    origin: TargetOrigin,
    replica: TargetMaterializationConfig,
    security_audit: Arc<SecurityAudit>,
) -> std::result::Result<MaterializedTargetReplica, crate::SnapshotFailure> {
    operation.check()?;
    let lease = operation.invocation().gate().current()?;
    let current = &lease.commitment().intent;
    current.request.validate()?;
    origin.accepts_phase(current, LifecyclePhase::ResumeMaterialize)?;
    crate::SnapshotFailure::ordinary(|| {
        anyhow::ensure!(
            current.request.resume_origin.as_deref() == Some(&origin)
                && current.request.phase_input_sha256 == origin.resume_digest()?
                && lease.signed().claims.request.authority_manifest_sha256
                    == origin.authority_manifest_sha256,
            "fresh materialization admission differs from the retained original origin"
        );
        Ok(())
    })?;
    materialize_origin(
        operation,
        source,
        targets,
        origin,
        LifecyclePhase::ResumeMaterialize,
        replica,
        security_audit,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn materialize_origin(
    operation: &TargetOperation,
    source: &RestoreSource,
    targets: Arc<TenantStorageSet>,
    origin: TargetOrigin,
    phase: LifecyclePhase,
    replica: TargetMaterializationConfig,
    security_audit: Arc<SecurityAudit>,
) -> std::result::Result<MaterializedTargetReplica, crate::SnapshotFailure> {
    security_audit.require_admission(&replica.admission)?;
    operation.check()?;
    let target = targets.application().clone();
    operation.invocation().check_target(&target, phase)?;
    let lease = operation.invocation().gate().current()?;
    let input = &origin.input;
    crate::SnapshotFailure::ordinary(|| {
        anyhow::ensure!(
            operation.timeout_ms <= source.timeout_ms
                && source.destination_alias == input.destination_alias
                && replica.incarnation == input.target_incarnation
                && replica.node_id == lease.signed().claims.request.target_node.node_id,
            "installed materialization route or original timeout differs"
        );
        Ok(())
    })?;
    let voters: BTreeMap<_, _> = input
        .voters
        .iter()
        .map(|(id, p)| {
            (
                *id,
                ReplicaPlacement {
                    address: p.endpoint.clone(),
                    failure_domain: p.failure_domain.clone(),
                },
            )
        })
        .collect();
    crate::SnapshotFailure::ordinary(|| {
        anyhow::ensure!(
            serde_json::to_vec(&replica.voters)? == serde_json::to_vec(&voters)?,
            "installed target peer placement differs"
        );
        Ok(())
    })?;
    let _gate = operation
        .run(async { Ok::<_, crate::SnapshotFailure>(BOOTSTRAP_GATE.lock().await) })
        .await?;
    operation.check()?;
    // Complete graph verification runs even on an uncertain first publication;
    // exact deterministic genesis bytes must match any retained manifest.
    let verified = operation
        .run(async {
            backup_restore::load_authorized(
                source,
                input.backup_id,
                &target,
                backup_restore::RestoreAuthorization::Lifecycle(operation.invocation()),
                &security_audit,
                &replica.admission,
                operation.deadline,
                Some(operation.work.clone()),
                Some(operation.token.clone()),
            )
            .await
        })
        .await?;
    crate::SnapshotFailure::ordinary(|| {
        anyhow::ensure!(
            kasumi_types::staged_digest(&verified.source_purpose)?.0 == input.source_purpose_sha256,
            "materialization source purpose differs from the authenticated backup root"
        );
        Ok(())
    })?;
    let bootstrap = ReplicatedBootstrap {
        genesis: crate::ReplicatedGenesis::Application,
        incarnation: replica.incarnation.to_string(),
        initial_policy: Policy::clone(&verified.state.metadata().policy),
        initial_limits: verified.state.metadata().limits.clone(),
        voters,
    };
    bootstrap.validate()?;
    // These immutable rows identify the materialized image; they grant no
    // authority to start Raft. The accepted Start must bind its own prebind.
    let identity = kasumi_raft::initial_storage_identity(
        replica.node_id,
        &format!("{}/{}", target.tenant(), bootstrap.incarnation),
    )?;
    let (restored, reader) = operation
        .run(verified.into_genesis(
            operation.deadline,
            operation.token.clone(),
            replica.admission.clone(),
            target.tenant().into(),
            bootstrap.incarnation.clone(),
            Some(origin.clone()),
        ))
        .await?;
    operation.check()?;
    let stores = targets.clone();
    let binding = serde_json::to_vec(&("replicated", &bootstrap))?;
    let publication_workspace = restored.publication_workspace();
    let bytes = restored.bytes;
    let expected = restored.sha256.clone();
    let authorization = TargetPublication::new(operation);
    operation
        .run(reader.drive(operation.deadline.blocking(
            publication_workspace,
            Some(operation.work.clone()),
            move || {
                authorization.check()?;
                bind_deployment(&stores, &binding)?;
                authorization.check()?;
                if stores
                    .application()
                    .get_bounded(NS, b"manifest", MAX_BOOTSTRAP_MANIFEST_BYTES)?
                    .is_some()
                {
                    verify_persisted_digest(&stores, &expected, || authorization.check())?;
                } else {
                    persist_target(&stores, &bytes, &identity, &authorization)?;
                }
                authorization.check()
            },
        )))
        .await?;
    let installed = kasumi_raft::ControlLog::installed(targets.custody().clone())?
        .ok_or_else(|| anyhow::anyhow!("target consensus identity is missing"))?;
    crate::SnapshotFailure::ordinary(|| {
        anyhow::ensure!(
            installed.node_id() == replica.node_id
                && installed.group() == format!("{}/{}", target.tenant(), bootstrap.incarnation),
            "target consensus identity differs from its materialization"
        );
        Ok(())
    })?;
    let proof = VerifiedTargetMaterialization {
        stores: targets.clone(),
        fact: TargetMaterializationFact {
            origin,
            node_id: replica.node_id,
            bootstrap_sha256: restored.sha256,
            revision_base: restored.engine.generation()?.state.revision_base,
        },
        admission: replica.admission.clone(),
        release: operation.release_fence(),
        phase,
    };
    proof.release(operation).await?;
    operation.check()?;
    // Materialization starts no Raft tasks or membership. A later distinct
    // Initialize phase consumes the three durable native attestations.
    Ok(MaterializedTargetReplica {
        stores: targets,
        bootstrap,
        proof,
    })
}
struct TargetPublication {
    work: Arc<crate::backup_verify::VerificationWork>,
    deadline: crate::backup_verify::VerificationDeadline,
}
impl TargetPublication {
    fn new(operation: &TargetOperation) -> Self {
        Self {
            work: operation.work.clone(),
            deadline: operation.deadline,
        }
    }
    fn check(&self) -> anyhow::Result<()> {
        self.deadline.check()?;
        self.work.check()?;
        Ok(())
    }
}
fn persist_target(
    stores: &TenantStorageSet,
    bytes: &SnapshotImage,
    identity: &[WriteOp; 2],
    authorization: &TargetPublication,
) -> anyhow::Result<()> {
    authorization.check()?;
    anyhow::ensure!(
        stores
            .application()
            .get_bounded(NS, b"manifest", MAX_BOOTSTRAP_MANIFEST_BYTES)?
            .is_none()
            && stores
                .custody()
                .store()
                .get("raft.meta", b"node_id")?
                .is_none(),
        "target publication would replace an initialized generation"
    );
    let chunks = bytes.len().div_ceil(CHUNK as u64);
    let mut reader = bytes.reader();
    for i in 0..chunks {
        let mut chunk = vec![0; (bytes.len() - i * CHUNK as u64).min(CHUNK as u64) as usize];
        reader.read_exact(&mut chunk)?;
        authorization.check()?;
        stores
            .application()
            .write_batch(&[WriteOp::put(NS, i.to_be_bytes(), chunk)])?;
    }
    let manifest = ApplicationBootstrapManifest {
        format: 2,
        bytes: bytes.len(),
        chunks,
        digest: bytes.sha256().to_owned(),
    };
    authorization.check()?;
    let custody_ops = [
        WriteOp::put(
            "raft.meta",
            b"application_bootstrap_sha256",
            serde_json::to_vec(&manifest.digest)?,
        ),
        identity[0].clone(),
        identity[1].clone(),
    ];
    stores.write_batch(
        &[WriteOp::put(
            NS,
            b"manifest",
            serde_json::to_vec(&manifest)?,
        )],
        &custody_ops,
    )?;
    authorization.check()
}
