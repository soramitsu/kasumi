//! Restore persistence owns its original gate, stores and request lifetime.
use super::*;
use crate::backup_verify::{VerificationDeadline, VerificationPhase};
use kasumi_query::QueryCancellation;

pub(super) struct Publication {
    pub stores: Arc<TenantStorageSet>,
    pub audit: Arc<SecurityAudit>,
    pub contexts: Vec<RequestContext>,
    pub cancellation: QueryCancellation,
    pub deadline: VerificationDeadline,
}
impl Publication {
    fn check(&self) -> anyhow::Result<()> {
        self.deadline.check()?;
        self.cancellation.check()?;
        self.stores.check_access()?;
        self.audit.store().check_access()?;
        anyhow::ensure!(
            !self.contexts.is_empty() && self.contexts.len() <= 2,
            "restore publication requires bounded exact authorizations"
        );
        for context in &self.contexts {
            context.authorization.check_live()?;
            anyhow::ensure!(
                context.tenant == self.stores.application().tenant()
                    && context.scopes.contains(&Action::Admin),
                "restore publication authorization differs"
            );
        }
        Ok(())
    }
    pub async fn persist(
        self,
        restored: backup_restore::PreparedState,
        reader: backup_restore::PublicationReader<'_>,
        gate: tokio::sync::MutexGuard<'static, ()>,
        binding: Vec<u8>,
        identity: [WriteOp; 2],
    ) -> anyhow::Result<(
        backup_restore::PreparedState,
        tokio::sync::MutexGuard<'static, ()>,
    )> {
        let workspace = restored.publication_workspace();
        let registration = restored.publication_registration();
        let phase = VerificationPhase::start("restore.publication_wait", Some(self.deadline));
        let publication = self.deadline.blocking(workspace, registration, move || {
            // Declare the serial guard first so error cleanup destroys stores
            // and prepared state before releasing bootstrap serialization.
            let serial = gate;
            let mut prepared = restored;
            let publication = self;
            publication.check()?;
            let phase =
                VerificationPhase::start("restore.deployment_binding", Some(publication.deadline));
            bind_deployment(&publication.stores, &binding)?;
            phase.complete();
            publication.check()?;
            let phase = VerificationPhase::start(
                "restore.bootstrap_persistence",
                Some(publication.deadline),
            );
            persist_new_checked(&publication.stores, &prepared.bytes, identity, || {
                publication.check()
            })?;
            publication.check()?;
            if prepared.bytes.is_composite() {
                // The final selected store must own all subsequent reads.
                let store = publication.stores.application();
                let manifest = read_current_manifest(store)?
                    .ok_or_else(|| anyhow::anyhow!("published bootstrap missing"))?;
                anyhow::ensure!(
                    manifest.digest == prepared.sha256 && manifest.bytes == prepared.bytes.len(),
                    "published image differs from restored generation"
                );
                let expected = serde_json::to_vec(&manifest.digest)?;
                anyhow::ensure!(
                    publication
                        .stores
                        .custody()
                        .store()
                        .get_bounded("raft.meta", b"application_bootstrap_sha256", 256)?
                        .as_deref()
                        == Some(expected.as_slice()),
                    "published bootstrap custody differs"
                );
                prepared.bytes = pin_local(store, &manifest, &|| publication.check())?;
            }
            phase.complete();
            Ok::<_, anyhow::Error>((prepared, serial))
        });
        let result = reader.drive(publication).await?;
        phase.complete();
        Ok(result)
    }
}
