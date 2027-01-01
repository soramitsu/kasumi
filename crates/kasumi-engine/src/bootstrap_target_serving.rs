//! Existing activated target startup. The independent projection and fresh
//! issuer lease precede application keys; actual replayed local facts gate data.
use super::*;
use crate::{TargetReplicaConfig, VerifiedTargetServingProjection};
use anyhow::Context;

pub struct TargetServingReplica {
    database: Arc<Database>,
    projection: Arc<VerifiedTargetServingProjection>,
    bootstrap: ReplicatedBootstrap,
    shutdown_runtime: tokio::runtime::Handle,
    closed: bool,
}
impl TargetServingReplica {
    /// Only actual validated local state can enter the ordinary native registry.
    pub fn database(&self) -> anyhow::Result<Arc<Database>> {
        self.check()?;
        Ok(self.database.clone())
    }
    pub fn bootstrap(&self) -> &ReplicatedBootstrap {
        &self.bootstrap
    }
    pub fn check(&self) -> anyhow::Result<()> {
        let store = self.database.store();
        let gate = store
            .storage_access()
            .serving_gate()
            .context("serving gate absent")?;
        self.projection.check(gate)?;
        self.database.check_serving()?;
        let generation = self.database.engine().generation()?;
        anyhow::ensure!(
            generation.state.incarnation == self.projection.target_incarnation().to_string()
                && generation.state.tenant == self.projection.tenant()
                && generation
                    .state
                    .target_lifecycle
                    .get(&generation.state.incarnation)
                    == Some(&self.projection.execution()?)
                && !generation.state.retired,
            "actual local activated target differs from independent projection"
        );
        let execution = self.projection.execution()?;
        // Activation checked its actual original quorum when this immutable
        // fact committed. Replay must retain that exact fact and independently
        // persisted application coverage. The latest applied membership and
        // suspension are operational state, not the activation's identity.
        self.database.raft_group().confirm_local_application(
            &execution
                .activation
                .as_ref()
                .context("activation missing")?
                .position,
        )?;
        self.projection.check(gate)
    }
    pub async fn close(&mut self) -> kasumi_types::drain::DrainResult {
        let outcome = self.database.shutdown().await;
        if !outcome.as_ref().is_err_and(|failure| {
            failure.completion() == kasumi_types::drain::DrainCompletion::Retained
        }) {
            self.closed = true;
        }
        outcome
    }
}
impl Drop for TargetServingReplica {
    fn drop(&mut self) {
        if !self.closed {
            let database = self.database.clone();
            self.shutdown_runtime.spawn(async move {
                if let Err(failure) = database.shutdown().await {
                    tracing::error!(
                        components = %crate::drain_components(&failure),
                        "abandoned target serving replica drain failed"
                    );
                }
            });
        }
    }
}
/// Load the published image of a materialized target under its own recovery
/// admission. When detached copies do not fit beside the live tables the image
/// stays pinned in place, so every later refusal must settle it.
pub(super) fn load_target(
    stores: &TenantStorageSet,
    workspace: &OriginalRecoveryWorkspace,
    check: &dyn Fn() -> anyhow::Result<()>,
) -> std::result::Result<SnapshotImage, crate::SnapshotFailure> {
    let store = stores.application();
    let image = load_checked(store, check)?.context("published target bootstrap missing")?;
    let admitted = workspace
        .check_bootstrap(store, &image)
        .and_then(|()| validate_bootstrap_control(stores, &image));
    match admitted {
        Ok(()) => Ok(image),
        Err(error) => Err(close_refused(image, error.into())),
    }
}

/// Settle a target image after its engine is gone. A failed native read keeps
/// its original error behind Read's io::Error; as in `failed_local_start`,
/// never replace a typed refusal or creation failure with it.
pub(super) fn close_refused(
    image: SnapshotImage,
    failure: crate::SnapshotFailure,
) -> crate::SnapshotFailure {
    if let Err(original) = image.close()
        && matches!(failure, crate::SnapshotFailure::Source(_))
    {
        return original.into();
    }
    failure
}

/// Opens only an already materialized exact target. This never creates a new
/// bootstrap, changes membership, or reads a source backup/key on recovery.
/// The detached owner retains actual startup work through caller cancellation.
pub async fn open_serving_target(
    projection: Arc<VerifiedTargetServingProjection>,
    stores: Arc<TenantStorageSet>,
    config: TargetReplicaConfig,
    transport: Arc<dyn RaftTransport>,
    audit: Arc<SecurityAudit>,
) -> std::result::Result<TargetServingReplica, crate::SnapshotFailure> {
    audit.require_admission(&config.admission)?;
    let construction = DatabaseConstruction::new(stores.clone(), audit.clone())?;
    let gate = stores
        .application()
        .storage_access()
        .serving_gate()
        .context("fresh serving lease missing")?
        .clone();
    projection.check(&gate)?;
    crate::SnapshotFailure::ordinary(|| {
        anyhow::ensure!(
            stores
                .application()
                .storage_access()
                .lifecycle_gate()
                .is_none()
                && config.node_id == gate.identity().node.node_id,
            "ordinary startup cannot reuse phase storage or another node"
        );
        Ok(())
    })?;
    let task = tokio::spawn(async move {
        let _serial = BOOTSTRAP_GATE.lock().await;
        projection.check(&gate)?;
        let material = stores.clone();
        let proof = projection.clone();
        let live = gate.clone();
        let admission = config.admission.clone();
        let (engine, bootstrap, image, workspace) = tokio::task::spawn_blocking(
            move || -> std::result::Result<_, crate::SnapshotFailure> {
                let check = || proof.check(&live);
                check()?;
                let workspace = OriginalRecoveryWorkspace::reserve_checked(
                    &material, &admission, None, &check,
                )?;
                let image = load_target(&material, &workspace, &check)?;
                // Every refusal below first retires the unpublished engine, which
                // can still borrow the image, and then settles the image itself.
                let prepared = (|| -> std::result::Result<_, crate::SnapshotFailure> {
                    let engine = Arc::new(workspace.decode_bootstrap(
                        material.application(),
                        &image,
                        &check,
                    )?);
                    workspace.install(&engine, material.application())?;
                    let expected = proof.execution()?;
                    let state = engine.generation()?;
                    crate::SnapshotFailure::ordinary(|| {
                        anyhow::ensure!(
                            state
                                .state
                                .target_lifecycle
                                .get(&state.state.incarnation)
                                .is_some_and(|entry| entry.origin == expected.origin)
                                && image.sha256()
                                    == expected
                                        .completion
                                        .as_ref()
                                        .context("completion missing")?
                                        .bootstrap_sha256,
                            "existing physical bootstrap differs from committed target"
                        );
                        Ok(())
                    })?;
                    let bootstrap = decode_current_target_deployment(&material)?;
                    crate::SnapshotFailure::ordinary(|| {
                        anyhow::ensure!(
                            bootstrap.incarnation == proof.target_incarnation().to_string()
                                && bootstrap.voters.len() == expected.origin.input.voters.len()
                                && bootstrap.voters.iter().all(|(id, peer)| expected
                                    .origin
                                    .input
                                    .voters
                                    .get(id)
                                    .is_some_and(|original| peer.address == original.endpoint
                                        && peer.failure_domain == original.failure_domain)),
                            "target deployment identity differs"
                        );
                        Ok(())
                    })?;
                    drop(state);
                    engine.install_storage_access(material.application())?;
                    engine.verify_target_dependencies(&admission, check)?;
                    check()?;
                    Ok((engine, bootstrap))
                })();
                match prepared {
                    Ok((engine, bootstrap)) => Ok((engine, bootstrap, image, workspace)),
                    Err(failure) => Err(close_refused(image, failure)),
                }
            },
        )
        .await??;
        let ready = projection
            .check(&gate)
            .and_then(|()| Ok(engine.install_audit_maintenance(&config.admission)?));
        if let Err(error) = ready {
            return Err(failed_local_start(engine, Cow::Owned(image), error.into()));
        }
        let database = construction
            .start_replicated_with_image(
                engine,
                Cow::Owned(image),
                config.node_id,
                format!("{}/{}", projection.tenant(), bootstrap.incarnation),
                transport,
                kasumi_raft::RaftGroupConfig {
                    raft: config.raft,
                    limits: kasumi_raft::RaftLimits::default(),
                },
            )
            .await?;
        // Raft open restores the selected snapshot under this same admission.
        drop(workspace);
        let owner = TargetServingReplica {
            database,
            projection,
            bootstrap,
            shutdown_runtime: tokio::runtime::Handle::current(),
            closed: false,
        };
        // Raft open replays its persisted committed prefix. An uncommitted or
        // missing local activation cannot be promoted by a foreign signed DTO.
        owner.check()?;
        Ok::<_, crate::SnapshotFailure>(owner)
    });
    task.await?
}
