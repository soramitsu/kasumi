//! Checked identity and clock preparation before local or replicated Database startup.
//! This owns construction inputs; retained startup children remain owned by
//! SnapshotBufferOwner. It is not a replacement for the runtime startup census.
use super::{Database, DatabaseClocks, SecurityAudit, TenantEngine};
use crate::admission::NodeAdmission;
use kasumi_raft::{RaftGroup, RaftGroupConfig, RaftTransport};
use kasumi_store::TenantStorageSet;
use std::sync::Arc;

pub(crate) struct DatabaseConstruction {
    stores: Arc<TenantStorageSet>,
    audit: Arc<SecurityAudit>,
    clocks: DatabaseClocks,
    local_buffers: Option<Arc<kasumi_raft::SnapshotBufferOwner>>,
}

impl DatabaseConstruction {
    pub(crate) fn new(
        stores: Arc<TenantStorageSet>,
        audit: Arc<SecurityAudit>,
    ) -> anyhow::Result<Self> {
        let memory = audit.admission().memory();
        memory.require_store_memory(audit.store())?;
        memory.require_store_memory(stores.application())?;
        memory.require_store_memory(stores.custody().store())?;
        #[cfg(any(test, feature = "test-utils"))]
        if stores.application().node_store().measures_awake_time() {
            // Fixture storage: cursors, snapshot leases and command deadlines
            // measure awake time, like the fixture's key leases, so a host
            // suspend cannot expire them mid-test.
            let clock = kasumi_store::test_utils::awake_epoch_clock()?;
            return Ok(Self {
                stores,
                audit,
                local_buffers: None,
                clocks: DatabaseClocks {
                    elapsed: clock.elapsed_clock(),
                    command: Arc::new(super::FixtureCommandClock(clock)),
                },
            });
        }
        Ok(Self {
            stores,
            audit,
            clocks: DatabaseClocks::default(),
            local_buffers: None,
        })
    }

    #[cfg(any(test, feature = "test-utils"))]
    pub(crate) fn with_fixture_clock(
        stores: Arc<TenantStorageSet>,
        audit: Arc<SecurityAudit>,
        clock: Arc<kasumi_clock::EpochClock>,
    ) -> anyhow::Result<Self> {
        let mut construction = Self::new(stores, audit)?;
        anyhow::ensure!(
            matches!(
                construction.stores.application().storage_access().purpose(),
                kasumi_store::StoragePurpose::LocalFixture
            ),
            "fixture clock requires the exact fixture application store"
        );
        clock.now_ms()?;
        construction.clocks = DatabaseClocks {
            elapsed: clock.elapsed_clock(),
            command: Arc::new(super::FixtureCommandClock(clock)),
        };
        Ok(construction)
    }

    /// Only the explicit replicated control fixture may pair command time with
    /// its finite credential observations. Production constructors never call it.
    #[cfg(any(test, feature = "test-utils"))]
    pub(crate) fn with_fixture_control_clock(
        stores: Arc<TenantStorageSet>,
        audit: Arc<SecurityAudit>,
        clock: Arc<kasumi_clock::EpochClock>,
    ) -> anyhow::Result<Self> {
        let mut construction = Self::new(stores, audit)?;
        anyhow::ensure!(
            construction.stores.application().tenant() == "__kasumi_control"
                && matches!(
                    construction.stores.application().storage_access().purpose(),
                    kasumi_store::StoragePurpose::NodeControl
                ),
            "fixture control clock requires the exact node control store"
        );
        clock.now_ms()?;
        construction.clocks = DatabaseClocks {
            elapsed: clock.elapsed_clock(),
            command: Arc::new(super::FixtureCommandClock(clock)),
        };
        Ok(construction)
    }

    pub(crate) fn with_local_buffers(
        mut self,
        buffers: Arc<kasumi_raft::SnapshotBufferOwner>,
    ) -> Self {
        self.local_buffers = Some(buffers);
        self
    }

    pub(crate) fn stores(&self) -> &Arc<TenantStorageSet> {
        &self.stores
    }

    pub(crate) fn admission(&self) -> &Arc<NodeAdmission> {
        self.audit.admission()
    }

    #[cfg(test)]
    pub(crate) async fn start_local(
        self,
        engine: Arc<TenantEngine>,
        image: &kasumi_store::SnapshotImage,
        node_id: u64,
        name: String,
    ) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
        self.start_local_with_image(engine, std::borrow::Cow::Borrowed(image), node_id, name)
            .await
    }

    pub(crate) async fn start_local_with_image(
        mut self,
        engine: Arc<TenantEngine>,
        image: std::borrow::Cow<'_, kasumi_store::SnapshotImage>,
        node_id: u64,
        name: String,
    ) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
        let prepared = (|| -> anyhow::Result<_> {
            let buffers = match self.local_buffers.take() {
                Some(buffers) => buffers,
                None => self.admission().local_snapshot_buffer_owner()?,
            };
            let (sources, binding) = crate::application_sources::SourceRoots::new(
                self.stores.clone(),
                self.admission().clone(),
                kasumi_raft::RaftLimits::default(),
            )?;
            sources.bind_lifecycle(&buffers, binding)?;
            engine.install_application_sources(sources, &image)?;
            Ok(buffers)
        })();
        let buffers = match prepared {
            Ok(buffers) => buffers,
            Err(error) => {
                return Err(crate::bootstrap::failed_local_start(
                    engine,
                    image,
                    error.into(),
                ));
            }
        };
        // The selected boundary owns its own root. Settle standalone startup's
        // last admitted plaintext and native pin before Raft acquires ownership.
        // A fresh restore still owns its borrowed, detached preparation image.
        if let std::borrow::Cow::Owned(image) = image {
            image.close()?;
        }
        let group =
            RaftGroup::local(node_id, name, self.stores.clone(), engine.clone(), buffers).await?;
        // No fallible operation or suspension follows the successful transfer
        // of the retained local startup outcome into this Database owner.
        Ok(self.finish(engine, group, true))
    }

    pub(crate) async fn start_replicated(
        self,
        engine: Arc<TenantEngine>,
        image: &kasumi_store::SnapshotImage,
        node_id: u64,
        name: String,
        transport: Arc<dyn RaftTransport>,
        config: RaftGroupConfig,
    ) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
        self.start_replicated_with_image(
            engine,
            std::borrow::Cow::Borrowed(image),
            node_id,
            name,
            transport,
            config,
        )
        .await
    }

    /// Bind the application sources to the exact bootstrap image, then settle
    /// an owned one. As in `start_local_with_image`, its last plaintext and
    /// native pin must retire before Raft acquires ownership, and a refusal
    /// retires the unpublished engine before the pin it may still borrow.
    fn install_replicated_sources(
        &self,
        engine: Arc<TenantEngine>,
        image: std::borrow::Cow<'_, kasumi_store::SnapshotImage>,
        limits: kasumi_raft::RaftLimits,
    ) -> std::result::Result<
        (Arc<TenantEngine>, Arc<kasumi_raft::SnapshotBufferOwner>),
        crate::SnapshotFailure,
    > {
        let prepared = (|| -> std::result::Result<_, crate::SnapshotFailure> {
            let buffers = self.admission().snapshot_buffer_owner()?;
            let (sources, binding) = crate::application_sources::SourceRoots::new(
                self.stores.clone(),
                self.admission().clone(),
                limits,
            )?;
            sources.bind_lifecycle(&buffers, binding)?;
            engine.install_application_sources(sources, &image)?;
            Ok(buffers)
        })();
        let buffers = match prepared {
            Ok(buffers) => buffers,
            Err(failure) => {
                return Err(crate::bootstrap::failed_local_start(engine, image, failure));
            }
        };
        if let std::borrow::Cow::Owned(image) = image {
            image.close()?;
        }
        Ok((engine, buffers))
    }

    pub(crate) async fn start_replicated_with_image(
        self,
        engine: Arc<TenantEngine>,
        image: std::borrow::Cow<'_, kasumi_store::SnapshotImage>,
        node_id: u64,
        name: String,
        transport: Arc<dyn RaftTransport>,
        config: RaftGroupConfig,
    ) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
        let (engine, buffers) =
            self.install_replicated_sources(engine, image, config.limits.clone())?;
        let group = RaftGroup::open(
            node_id,
            name,
            self.stores.clone(),
            engine.clone(),
            transport,
            config,
            buffers,
        )
        .await?;
        Ok(self.finish(engine, group, false))
    }

    pub(crate) async fn start_target_prebound(
        self,
        engine: Arc<TenantEngine>,
        image: std::borrow::Cow<'_, kasumi_store::SnapshotImage>,
        transport: Arc<dyn RaftTransport>,
        config: RaftGroupConfig,
        expected: kasumi_raft::TargetFirstMembershipPrebind,
    ) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
        let (engine, buffers) =
            self.install_replicated_sources(engine, image, config.limits.clone())?;
        let group = RaftGroup::open_target_prebound(
            expected.node.node_id,
            expected.group.clone(),
            self.stores.clone(),
            engine.clone(),
            transport,
            config,
            buffers,
            expected,
        )
        .await?;
        Ok(self.finish(engine, group, false))
    }

    fn finish(self, engine: Arc<TenantEngine>, group: RaftGroup, embedded: bool) -> Arc<Database> {
        Database::finish_construction(
            engine,
            group,
            self.stores,
            self.audit,
            self.clocks,
            embedded,
        )
    }
}

#[cfg(test)]
#[path = "database_construction_tests.rs"]
mod tests;
