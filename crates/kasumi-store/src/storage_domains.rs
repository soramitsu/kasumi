//! Installed encryption domains for one application incarnation. Control access
//! never unwraps the application catalog and is not a data authorization bypass.
use super::*;
use std::collections::BTreeSet;

mod binding_install_plan;
mod catalog_initialization;
pub(crate) use binding_install_plan::{AdmittedBindingBytes, AdmittedBindingPut};
mod existing_catalogs;
mod prepared_point_read;
mod prepared_read_view;
pub use prepared_point_read::{
    PreparedTenantPointBounds, PreparedTenantPointReads, PreparedTenantPointWorkspace,
};
pub use prepared_read_view::PreparedTenantStorageReadView;

/// The paired native commit returned successfully. Its final access check alone
/// prevented acknowledgment; the original fixed Store error owns no native work.
/// No constructor or generic error conversion can mint this disposition.
pub struct CommittedAccessDenied {
    original: anyhow::Error,
}
impl CommittedAccessDenied {
    pub fn into_error(self) -> anyhow::Error {
        self.original
    }
}

/// Actual paired publication outcome. Access denial remains a failed operation
/// to callers and never authorizes a response or use of sealed domain handles.
pub enum DomainPublicationOutcome {
    Acknowledged,
    CommittedAccessDenied(CommittedAccessDenied),
}
impl DomainPublicationOutcome {
    pub fn into_result(self) -> Result<()> {
        match self {
            Self::Acknowledged => Ok(()),
            Self::CommittedAccessDenied(denied) => Err(denied.into_error()),
        }
    }
}

enum PublicationMode {
    Initialize,
    Ordinary,
}

const BINDING_NS: &str = "kasumi.storage-domains";
const BINDING_KEY: &[u8] = b"binding";
const CUSTODY_PREFIX: &str = "kasumi.custody/";
const DEPLOYMENT_NS: &str = "engine.deployment";
const DEPLOYMENT_KEY: &[u8] = b"mode";
// The current writer prefixes a 36-byte UUID key ID with four length bytes;
// encryption adds 24 nonce and 16 tag bytes to the 12-byte record framing.
const MAX_DEPLOYMENT_ENVELOPE_BYTES: usize =
    MAX_DEPLOYMENT_BINDING_BYTES + DEPLOYMENT_NS.len() + DEPLOYMENT_KEY.len() + 4 + 36 + 12 + 40;

/// The plaintext remains charged to the installed memory provider until the
/// caller finishes validating and drops the exact admitted binding.
pub struct AdmittedDeploymentBinding {
    bytes: Vec<u8>,
    _charge: DiskMemoryLease,
}
impl AdmittedDeploymentBinding {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl TenantStore {
    /// Read the physical catalog under its installed access lease. Callers
    /// receive wrapping identifiers and a digest of the whole catalog.
    pub fn visit_wrapping_identities(
        &self,
        mut visit: impl FnMut(Uuid, &str, &str, u64) -> Result<()>,
    ) -> Result<[u8; 32]> {
        self.check_access()?;
        let fingerprint = {
            let catalog = self.catalog.read();
            let mut digest = sha2::Sha256::new();
            serde_json::to_writer(&mut digest, &*catalog)?;
            for key in catalog.keys.values() {
                visit(catalog.catalog_id, &key.provider, &key.key_ref, key.version)?;
            }
            digest.finalize().into()
        };
        self.check_access()?;
        Ok(fingerprint)
    }

    fn deployment_at_registered(
        &self,
        reader: &RegisteredNodeRead,
        state: &KeyState,
    ) -> Result<Option<AdmittedDeploymentBinding>> {
        self.require_access(state)?;
        let disk_key = record_key(
            &self.tenant,
            DEPLOYMENT_NS,
            DEPLOYMENT_KEY,
            state.keys.get(INDEX_KEY).context("index key missing")?,
        );
        let Some(encrypted) =
            reader.record_bytes(disk_key.as_slice(), MAX_DEPLOYMENT_ENVELOPE_BYTES)?
        else {
            return Ok(None);
        };
        self.deployment_from_envelope(&disk_key, encrypted.as_bytes(), state)
            .map(Some)
    }

    fn deployment_at_view(
        &self,
        transaction: &read_view::ViewTransaction,
        state: &KeyState,
    ) -> Result<Option<AdmittedDeploymentBinding>> {
        match transaction {
            read_view::ViewTransaction::Registered(reader) => self
                .deployment_at_registered(reader, state)
                .map_err(|error| transaction.preserve_report(error)),
            #[cfg(any(test, feature = "test-utils"))]
            read_view::ViewTransaction::Fixture(tx) => self.deployment_at_fixture(tx, state),
        }
    }

    #[cfg(any(test, feature = "test-utils"))]
    fn deployment_at_fixture(
        &self,
        tx: &kasumi_kv::ReadTransaction,
        state: &KeyState,
    ) -> Result<Option<AdmittedDeploymentBinding>> {
        self.require_access(state)?;
        let disk_key = record_key(
            &self.tenant,
            DEPLOYMENT_NS,
            DEPLOYMENT_KEY,
            state.keys.get(INDEX_KEY).context("index key missing")?,
        );
        let table = tx.open_table(RECORDS)?;
        let Some(encrypted) = table.get(disk_key.as_slice())? else {
            return Ok(None);
        };
        self.deployment_from_envelope(&disk_key, encrypted.value(), state)
            .map(Some)
    }

    fn deployment_from_envelope(
        &self,
        disk_key: &[u8],
        envelope: &[u8],
        state: &KeyState,
    ) -> Result<AdmittedDeploymentBinding> {
        ensure!(
            envelope.len() <= MAX_DEPLOYMENT_ENVELOPE_BYTES,
            "encrypted deployment envelope exceeds read budget"
        );
        check_encrypted_record_budget(
            envelope,
            DEPLOYMENT_NS.len(),
            DEPLOYMENT_KEY.len(),
            MAX_DEPLOYMENT_BINDING_BYTES,
        )?;
        // Native KV retains the encrypted guard's physical resident lease.
        // Fund the plaintext decrypt buffer and owned value before decryption.
        let workspace = u64::try_from(envelope.len())?
            .checked_mul(2)
            .and_then(|bytes| bytes.checked_add(8192))
            .context("deployment plaintext workspace overflow")?;
        let charge = self
            .scratch_disk()
            .memory()
            .clone()
            .reserve_installed(workspace)
            .context("deployment plaintext admission denied")?;
        let mut record = self.decode_record(disk_key, envelope, state)?;
        ensure!(
            record.namespace == DEPLOYMENT_NS
                && record.key == DEPLOYMENT_KEY
                && record.value.len() <= MAX_DEPLOYMENT_BINDING_BYTES,
            "deployment binding identity or size differs"
        );
        self.require_access(state)?;
        Ok(AdmittedDeploymentBinding {
            bytes: std::mem::take(&mut record.value),
            _charge: charge,
        })
    }
}

fn validate_application_tenant(tenant: &str) -> Result<()> {
    ensure!(
        !tenant.is_empty()
            && tenant.len() <= 1024 - CUSTODY_PREFIX.len()
            && !tenant.starts_with(CUSTODY_PREFIX),
        "invalid or reserved application storage identity"
    );
    Ok(())
}

/// Persisted identity, not a serving or retirement proof. The private fields are
/// derived from actual installed catalogs and checked on every domain open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageBinding {
    application_tenant: String,
    application_catalog: Uuid,
    application_purpose: StoragePurpose,
    custody_catalog: Uuid,
    application_wrapping_policies: BTreeSet<String>,
    custody_wrapping_policies: BTreeSet<String>,
}

impl StorageBinding {
    pub fn tenant(&self) -> &str {
        &self.application_tenant
    }
    pub fn application_catalog(&self) -> Uuid {
        self.application_catalog
    }
    pub fn custody_catalog(&self) -> Uuid {
        self.custody_catalog
    }
    pub fn digest(&self) -> Result<String> {
        Ok(hex::encode(Sha256::digest(serde_json::to_vec(self)?)))
    }
}

/// A missing-binding installation keeps the exact registered native writer,
/// its charged input, and any post-commit access failure or panic inspectable.
/// A settled capacity denial is returned as `StorageCapacityDenied` instead.
pub struct BindingInstallWriteFailure {
    writer: RegisteredBindingPut,
}
impl BindingInstallWriteFailure {
    pub fn writer(&self) -> &RegisteredBindingPut {
        &self.writer
    }
    pub fn into_writer(self) -> RegisteredBindingPut {
        self.writer
    }
}
impl std::fmt::Debug for BindingInstallWriteFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BindingInstallWriteFailure")
            .field("writer_id", &self.writer.id())
            .field("phase", &self.writer.report().phase())
            .finish()
    }
}
impl std::fmt::Display for BindingInstallWriteFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "registered binding installation {:?} has an unproved result",
            self.writer.id()
        )
    }
}
impl std::error::Error for BindingInstallWriteFailure {}

pub struct BindingInstallWriteRetirement {
    provider: Arc<dyn NodeDiskMemoryAdmission>,
    id: StorageOwnerId,
    disposition: StorageCensusDisposition,
}
impl BindingInstallWriteRetirement {
    pub fn id(&self) -> StorageOwnerId {
        self.id
    }
    pub fn disposition(&self) -> StorageCensusDisposition {
        self.disposition
    }
    pub fn retry_retirement(&self) -> StorageCensusDisposition {
        if let Some(writer) = RegisteredBindingPut::retained(self.provider.clone(), self.id) {
            writer.retire()
        } else {
            self.provider.storage_census().drain_owner(self.id)
        }
    }
}
impl std::fmt::Debug for BindingInstallWriteRetirement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BindingInstallWriteRetirement")
            .field("id", &self.id)
            .field("disposition", &self.disposition)
            .finish()
    }
}
impl std::fmt::Display for BindingInstallWriteRetirement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "registered binding writer {:?} retirement {:?}",
            self.id, self.disposition
        )
    }
}
impl std::error::Error for BindingInstallWriteRetirement {}

/// Independently keyed source control storage. Opening this handle reads only
/// wrapped application metadata; it does not construct an application provider,
/// unwrap application keys, or read application records.
pub struct CustodyStore {
    store: Arc<TenantStore>,
    binding: StorageBinding,
}

impl CustodyStore {
    /// Wrapped-catalog probe only. No key provider is constructed or contacted.
    pub fn catalog_installed(node: &NodeStore, application_tenant: &str) -> Result<bool> {
        validate_application_tenant(application_tenant)?;
        Ok(node
            .catalog(&Self::catalog_name(application_tenant))?
            .is_some())
    }
    pub fn catalog_name(application_tenant: &str) -> String {
        format!("{CUSTODY_PREFIX}{application_tenant}")
    }

    /// Opens an already installed control domain. Missing binding fails closed;
    /// creating the application/control relationship requires both live stores.
    pub async fn open(
        node: NodeStore,
        application_tenant: String,
        provider: Arc<dyn KeyProvider>,
    ) -> Result<Arc<Self>> {
        match existing_catalogs::open(node, application_tenant, provider, None).await? {
            existing_catalogs::Opened::Custody(store) => Ok(store),
            existing_catalogs::Opened::Pair(_) => {
                unreachable!("custody request cannot return an application pair")
            }
        }
    }

    pub fn binding(&self) -> &StorageBinding {
        &self.binding
    }

    /// Read the immutable custody deployment without an application provider.
    /// The current paired writer's byte ceiling is enforced before decrypting,
    /// and the plaintext remains charged while the returned owner is retained.
    pub fn deployment_binding(&self) -> Result<Option<AdmittedDeploymentBinding>> {
        let _access = AccessGuard(&self.store);
        self.store.check_access()?;
        let state = self.store.state.read();
        self.store.require_access(&state)?;
        #[cfg(any(test, feature = "test-utils"))]
        if self.store.node.body().db.has_fixture_direct_database() {
            let tx = self.store.node.body().db.begin_read()?;
            return self.store.deployment_at_fixture(&tx, &state);
        }
        self.store
            .node
            .with_registered_read(|reader| self.store.deployment_at_registered(reader, &state))
    }

    pub fn store(&self) -> &Arc<TenantStore> {
        &self.store
    }
}

/// The normal serving path owns both domains. No same-key default or optional
/// custody provider exists. Native configuration must explicitly install both.
pub struct TenantStorageSet {
    application: Arc<TenantStore>,
    custody: Arc<CustodyStore>,
    shutdown_report: AsyncMutex<DrainReport>,
    // Deferred batches another write committed ahead of their publication.
    #[cfg(any(test, feature = "test-utils"))]
    pub(crate) deferred_flushes: std::sync::atomic::AtomicU64,
}

/// One immutable native generation for the installed deployment descriptor,
/// application bootstrap image and custody commitment.
pub struct TenantStorageReadView {
    application: Arc<TenantStore>,
    custody: Arc<TenantStore>,
    transaction: Option<read_view::ViewTransaction>,
}

impl crate::ordered_pages::PageSource for TenantStorageReadView {
    fn check_access(&self) -> Result<()> {
        self.application.check_access()?;
        self.custody.check_access()
    }
    fn read_row(
        &self,
        space: &str,
        key: &[u8],
        max: usize,
    ) -> Result<Option<crate::ordered_pages::PageRow>> {
        Ok(self
            .application_get(space, key, max)?
            .map(crate::ordered_pages::PageRow::Stored))
    }
    fn memory(&self) -> Arc<dyn NodeDiskMemoryAdmission> {
        self.application.plaintext_memory_owner().clone()
    }
    fn domain(&self) -> &str {
        self.application.tenant()
    }
}

impl TenantStorageReadView {
    /// Require the exact installed domain objects selected by a prospective
    /// producer; equal tenant names, UUIDs or admission providers are insufficient.
    pub fn require_domains(
        &self,
        application: &Arc<TenantStore>,
        custody: &Arc<TenantStore>,
    ) -> Result<()> {
        ensure!(
            Arc::ptr_eq(&self.application, application) && Arc::ptr_eq(&self.custody, custody),
            "selected view belongs to another storage pair"
        );
        Ok(())
    }

    /// Require the actual installed persistent and scratch admission owners for
    /// both encrypted domains. No caller-supplied names/UUIDs attest a provider.
    pub fn require_memory(&self, expected: &Arc<dyn NodeDiskMemoryAdmission>) -> Result<()> {
        for store in [&self.application, &self.custody] {
            ensure!(
                Arc::ptr_eq(expected, store.node.memory())
                    && Arc::ptr_eq(expected, store.scratch_disk().memory()),
                "selected view and workspace memory owners differ"
            );
        }
        Ok(())
    }

    /// Plaintext-only quote bound to the actual selected application catalog.
    pub fn application_get_workspace_bytes(
        &self,
        namespace_bytes: usize,
        key_bytes: usize,
        max_value_bytes: usize,
    ) -> std::io::Result<u64> {
        crate::plaintext_get_workspace_bytes(
            self.application.tenant().len(),
            namespace_bytes,
            key_bytes,
            max_value_bytes,
        )
    }

    /// Plaintext-only quote includes the actual custody catalog tenant prefix.
    pub fn custody_get_workspace_bytes(
        &self,
        namespace_bytes: usize,
        key_bytes: usize,
        max_value_bytes: usize,
    ) -> std::io::Result<u64> {
        crate::plaintext_get_workspace_bytes(
            self.custody.tenant().len(),
            namespace_bytes,
            key_bytes,
            max_value_bytes,
        )
    }

    pub fn close(mut self) -> Result<()> {
        self.transaction
            .take()
            .expect("live paired view transaction")
            .close(&self.application.node)
    }

    /// Fork one native selected snapshot for both original encrypted domains.
    /// Independent child close/failure state never renews key authorization.
    pub fn fork(&self) -> Result<Self> {
        let _app_access = AccessGuard(&self.application);
        let _custody_access = AccessGuard(&self.custody);
        self.application.check_access()?;
        self.custody.check_access()?;
        let transaction = self
            .transaction
            .as_ref()
            .expect("live paired view transaction")
            .fork(&self.application.node)?;
        if let Err(error) = self
            .application
            .check_access()
            .and_then(|_| self.custody.check_access())
        {
            return match transaction {
                read_view::ViewTransaction::Registered(reader) => self
                    .application
                    .node
                    .settle_registered_read(reader, Err(error)),
                #[cfg(any(test, feature = "test-utils"))]
                read_view::ViewTransaction::Fixture(_) => Err(error),
            };
        }
        Ok(Self {
            application: self.application.clone(),
            custody: self.custody.clone(),
            transaction: Some(transaction),
        })
    }

    pub fn registered_reader_id(&self) -> Option<StorageOwnerId> {
        self.transaction
            .as_ref()
            .expect("live paired view transaction")
            .reader_id()
    }

    pub fn deployment_binding(&self) -> Result<Option<AdmittedDeploymentBinding>> {
        self.application.check_access()?;
        self.custody.check_access()?;
        let app_state = self.application.state.read();
        let custody_state = self.custody.state.read();
        let transaction = self
            .transaction
            .as_ref()
            .expect("live paired view transaction");
        let app = self
            .application
            .deployment_at_view(transaction, &app_state)?;
        let peer = self
            .custody
            .deployment_at_view(transaction, &custody_state)?;
        self.application.require_access(&app_state)?;
        self.custody.require_access(&custody_state)?;
        match (app, peer) {
            (None, None) => Ok(None),
            (Some(app), Some(peer)) => {
                ensure!(
                    app.as_bytes() == peer.as_bytes(),
                    "deployment binding differs across domains"
                );
                Ok(Some(app))
            }
            _ => bail!("required deployment binding is absent from one domain"),
        }
    }

    /// Visit custody on this exact paired root with caller-owned plaintext
    /// admission before each decode. The byte quote covers the actual encrypted
    /// extent; it is neither authenticated content nor a source-capacity proof.
    /// Native output ownership remains on this reader. Both domains are checked
    /// around admission and every callback, including empty scans.
    pub fn custody_visit_with_workspace<W>(
        &self,
        namespace: &str,
        max_value_bytes: usize,
        workspace: &mut W,
        mut prepare: impl FnMut(&mut W, u64) -> Result<()>,
        mut visitor: impl FnMut(&mut W, &[u8], &[u8]) -> Result<()>,
    ) -> Result<()> {
        let _app_access = AccessGuard(&self.application);
        let _custody_access = AccessGuard(&self.custody);
        self.application.check_access()?;
        self.custody.check_access()?;
        read_view::visit_at(
            &self.custody,
            self.transaction
                .as_ref()
                .expect("live paired view transaction"),
            namespace,
            max_value_bytes,
            workspace,
            |workspace, envelope| {
                self.application.check_access()?;
                self.custody.check_access()?;
                // An extent bounds allocation only. Decryption and record
                // identity/partition validation remain in the shared iterator.
                let mut ciphertext = envelope;
                take_bytes(&mut ciphertext)?;
                ensure!(ciphertext.len() >= 40, "truncated encrypted record");
                let bound = max_value_bytes.min(ciphertext.len() - 40);
                let bytes = crate::plaintext_get_workspace_bytes(
                    self.custody.tenant().len(),
                    namespace.len(),
                    4096,
                    bound,
                )?;
                prepare(workspace, bytes)?;
                self.application.check_access()?;
                self.custody.check_access()
            },
            |workspace, key, value| {
                self.application.check_access()?;
                self.custody.check_access()?;
                visitor(workspace, key, value)?;
                self.application.check_access()?;
                self.custody.check_access()
            },
        )?;
        self.application.check_access()?;
        self.custody.check_access()
    }

    pub fn application_get(
        &self,
        namespace: &str,
        key: &[u8],
        max_value_bytes: usize,
    ) -> Result<Option<PlaintextValue>> {
        read_view::get_at(
            &self.application,
            self.transaction
                .as_ref()
                .expect("live paired view transaction"),
            namespace,
            key,
            max_value_bytes,
        )
    }

    pub fn custody_get(
        &self,
        namespace: &str,
        key: &[u8],
        max_value_bytes: usize,
    ) -> Result<Option<PlaintextValue>> {
        read_view::get_at(
            &self.custody,
            self.transaction
                .as_ref()
                .expect("live paired view transaction"),
            namespace,
            key,
            max_value_bytes,
        )
    }
}

impl Drop for TenantStorageReadView {
    fn drop(&mut self) {
        if let Some(transaction) = self.transaction.take() {
            transaction.close_on_drop(&self.application.node);
        }
    }
}

impl TenantStorageSet {
    pub fn read_view(&self) -> Result<TenantStorageReadView> {
        self.check_access()?;
        let transaction = read_view::ViewTransaction::begin(&self.application.node)?;
        if let Err(error) = self.check_access() {
            return match transaction {
                read_view::ViewTransaction::Registered(reader) => self
                    .application
                    .node
                    .settle_registered_read(reader, Err(error)),
                #[cfg(any(test, feature = "test-utils"))]
                read_view::ViewTransaction::Fixture(_) => Err(error),
            };
        }
        Ok(TenantStorageReadView {
            application: self.application.clone(),
            custody: self.custody.store.clone(),
            transaction: Some(transaction),
        })
    }

    /// Read both independently encrypted deployment copies from one immutable
    /// native KV generation. A concurrent paired publication cannot split them.
    pub fn deployment_binding(&self) -> Result<Option<AdmittedDeploymentBinding>> {
        let application = &self.application;
        let custody = &self.custody.store;
        let _app_access = AccessGuard(application);
        let _custody_access = AccessGuard(custody);
        self.check_access()?;
        let app_state = application.state.read();
        let custody_state = custody.state.read();
        application.require_access(&app_state)?;
        custody.require_access(&custody_state)?;
        #[cfg(any(test, feature = "test-utils"))]
        if application.node.body().db.has_fixture_direct_database() {
            let tx = application.node.body().db.begin_read()?;
            let app = application.deployment_at_fixture(&tx, &app_state)?;
            let peer = custody.deployment_at_fixture(&tx, &custody_state)?;
            return Self::matching_deployment_bindings(
                app,
                peer,
                application,
                custody,
                &app_state,
                &custody_state,
            );
        }
        application.node.with_registered_read(|reader| {
            let app = application.deployment_at_registered(reader, &app_state)?;
            let peer = custody.deployment_at_registered(reader, &custody_state)?;
            Self::matching_deployment_bindings(
                app,
                peer,
                application,
                custody,
                &app_state,
                &custody_state,
            )
        })
    }

    fn matching_deployment_bindings(
        app: Option<AdmittedDeploymentBinding>,
        peer: Option<AdmittedDeploymentBinding>,
        application: &TenantStore,
        custody: &TenantStore,
        app_state: &KeyState,
        custody_state: &KeyState,
    ) -> Result<Option<AdmittedDeploymentBinding>> {
        application.require_access(app_state)?;
        custody.require_access(custody_state)?;
        match (app, peer) {
            (None, None) => Ok(None),
            (Some(app), Some(peer)) => {
                ensure!(
                    app.as_bytes() == peer.as_bytes(),
                    "deployment binding differs across domains"
                );
                Ok(Some(app))
            }
            _ => bail!("required deployment binding is absent from one domain"),
        }
    }

    /// Classify an unprovisioned tenant without constructing either key provider.
    /// A single catalog is an interrupted or corrupt installation, not a stage.
    pub fn catalogs_installed(node: &NodeStore, tenant: &str) -> Result<bool> {
        validate_application_tenant(tenant)?;
        let application = node.catalog(tenant)?.is_some();
        let custody = node.catalog(&CustodyStore::catalog_name(tenant))?.is_some();
        ensure!(
            application == custody,
            "application and custody catalogs are only partially installed"
        );
        Ok(application)
    }

    /// Open both existing catalogs and their authenticated immutable binding.
    /// Missing catalogs or binding are errors; this path never installs either.
    pub async fn open_existing(
        node: NodeStore,
        tenant: String,
        application_provider: Arc<dyn KeyProvider>,
        custody_provider: Arc<dyn KeyProvider>,
        application_access: StorageAccess,
    ) -> Result<Arc<Self>> {
        match existing_catalogs::open(
            node,
            tenant,
            custody_provider,
            Some((application_provider, application_access)),
        )
        .await?
        {
            existing_catalogs::Opened::Pair(stores) => Ok(stores),
            existing_catalogs::Opened::Custody(_) => {
                unreachable!("pair request cannot return custody alone")
            }
        }
    }

    #[cfg(any(test, feature = "test-utils"))]
    pub async fn open_existing_fixture(
        node: NodeStore,
        tenant: String,
        application_provider: Arc<dyn KeyProvider>,
        custody_provider: Arc<dyn KeyProvider>,
    ) -> Result<Arc<Self>> {
        let access = StorageAccess::fixture_for(&tenant);
        Self::open_existing(node, tenant, application_provider, custody_provider, access).await
    }

    #[cfg(any(test, feature = "test-utils"))]
    pub async fn initialize_catalogs_fixture(
        node: NodeStore,
        tenant: String,
        application_provider: Arc<dyn KeyProvider>,
        custody_provider: Arc<dyn KeyProvider>,
    ) -> Result<Arc<Self>> {
        let access = StorageAccess::fixture_for(&tenant);
        Self::initialize_catalogs(node, tenant, application_provider, custody_provider, access)
            .await
    }

    /// Trusted installation boundary, useful for explicitly clocked embeddings.
    /// Existing bindings are immutable; these are not caller-selected namespaces.
    pub(crate) fn install(
        application: Arc<TenantStore>,
        custody: Arc<TenantStore>,
    ) -> Result<Arc<Self>> {
        validate_application_tenant(&application.tenant)?;
        ensure!(
            NodeStore::ptr_eq(&application.node, &custody.node),
            "storage domains use different nodes"
        );
        ensure!(
            custody.tenant == CustodyStore::catalog_name(&application.tenant),
            "custody catalog is not bound to this application tenant"
        );
        let _app_access = AccessGuard(&application);
        let _custody_access = AccessGuard(&custody);
        application.check_access()?;
        custody.check_access()?;
        // Every coordinator acquires application then custody. A standalone
        // domain mutation holds only one lock and never acquires its peer.
        let _app_mutation = application.mutations.lock();
        let _custody_mutation = custody.mutations.lock();
        let _binding_fence = custody.cached_rows.fence([BINDING_NS]);
        let saved = custody.get(BINDING_NS, BINDING_KEY)?;
        let (binding, pending) = {
            let app_state = application.state.read();
            let custody_state = custody.state.read();
            application.require_access(&app_state)?;
            custody.require_access(&custody_state)?;
            let app_catalog = application.catalog.read();
            let custody_catalog = custody.catalog.read();
            validate_distinct_keys(&app_state, &custody_state)?;
            let binding = derive_binding(&app_catalog, &custody_catalog)?;
            let pending = if let Some(saved) = saved {
                let bytes = serde_json::to_vec(&binding)?;
                ensure!(
                    saved == bytes,
                    "installed storage domain binding bytes differ"
                );
                None
            } else {
                #[cfg(any(test, feature = "test-utils"))]
                let fixture_direct = application.node.body().db.has_fixture_direct_database();
                #[cfg(not(any(test, feature = "test-utils")))]
                let fixture_direct = false;
                if fixture_direct {
                    #[cfg(any(test, feature = "test-utils"))]
                    {
                        let bytes = serde_json::to_vec(&binding)?;
                        let tx = application.node.body().db.begin_write()?;
                        write_domain(
                            &tx,
                            &custody,
                            &custody_state,
                            &custody_catalog,
                            &[WriteOp::put(BINDING_NS, BINDING_KEY, bytes)],
                        )?;
                        application.require_access(&app_state)?;
                        custody.require_access(&custody_state)?;
                        tx.commit()
                            .context("storage domain installation outcome may be unknown")?;
                        application.require_access(&app_state)?;
                        custody.require_access(&custody_state)?;
                    }
                    None
                } else {
                    let provider = application.node.memory().clone();
                    let admitted = AdmittedBindingBytes::prepare(&binding, provider)?;
                    let plan = admitted.encrypt(&custody, &custody_state, &custody_catalog)?;
                    application.require_access(&app_state)?;
                    custody.require_access(&custody_state)?;
                    Some(plan)
                }
            };
            (binding, pending)
        };
        if let Some(plan) = pending {
            let provider = application.node.memory().clone();
            let payload_bytes = u64::try_from(plan.envelope().len())?;
            let writer = application.node.body().db.queue_registered_binding_put(
                plan,
                application.clone(),
                custody.clone(),
            )?;
            let _ = writer.run();
            let (confirmed, denied) = {
                let report = writer.report();
                (
                    report.confirmed(),
                    StorageCapacityDenied::settled(
                        CapacityDeniedWrite::DomainBinding,
                        payload_bytes,
                        report.is_capacity_denied(),
                        report.terminal(),
                    ),
                )
            };
            if !confirmed && denied.is_none() {
                return Err(BindingInstallWriteFailure { writer }.into());
            }
            // A denial published nothing: the binding stays absent and this
            // same installation may be retried once space is freed.
            let id = writer.id();
            let disposition = writer.retire();
            let retirement = (disposition != StorageCensusDisposition::Retired).then_some(
                BindingInstallWriteRetirement {
                    provider,
                    id,
                    disposition,
                },
            );
            match (denied, retirement) {
                (None, None) => {}
                (None, Some(retirement)) => return Err(retirement.into()),
                (Some(denied), None) => return Err(denied.into()),
                (Some(denied), Some(retirement)) => {
                    return Err(anyhow::Error::new(denied).context(retirement));
                }
            }
        }
        drop(_custody_mutation);
        drop(_app_mutation);
        let result = Arc::new(Self {
            shutdown_report: AsyncMutex::new(DrainReport::default()),
            #[cfg(any(test, feature = "test-utils"))]
            deferred_flushes: Default::default(),
            application: application.clone(),
            custody: Arc::new(CustodyStore {
                store: custody.clone(),
                binding,
            }),
        });
        Ok(result)
    }

    pub fn application(&self) -> &Arc<TenantStore> {
        &self.application
    }
    /// Whether this encrypted application catalog was first created under the
    /// Control session-claim protocol. Opening or rewrapping an existing
    /// catalog preserves its origin.
    pub fn sessions_bound_from_creation(&self) -> Result<bool> {
        self.check_access()?;
        Ok(self.application.catalog.read().format == 2)
    }

    /// Observe both currently installed key catalogs at one local position.
    /// The callback receives wrapping identities only. Catalog ciphertext and
    /// unwrapped keys never leave their owners. Rotation may proceed after the
    /// visit; the digest binds a continuation to this exact observed pair.
    pub fn visit_key_retention_catalogs(
        &self,
        mut visit: impl FnMut(bool, Uuid, &str, &str, u64) -> Result<()>,
    ) -> Result<[u8; 32]> {
        self.check_access()?;
        let fingerprint = {
            let app = self.application.catalog.read();
            let custody = self.custody.store().catalog.read();
            let mut digest = sha2::Sha256::new();
            digest.update(b"kasumi.retained-catalog-pair.v1");
            for (is_custody, catalog) in [(false, &*app), (true, &*custody)] {
                serde_json::to_writer(&mut digest, catalog)?;
                for wrapped in catalog.keys.values() {
                    visit(
                        is_custody,
                        catalog.catalog_id,
                        &wrapped.provider,
                        &wrapped.key_ref,
                        wrapped.version,
                    )?;
                }
            }
            digest.finalize().into()
        };
        self.check_access()?;
        Ok(fingerprint)
    }
    pub fn custody(&self) -> &Arc<CustodyStore> {
        &self.custody
    }
    /// Close both owned domains and retain every terminal outcome through a
    /// cancelled waiter. Borrowed provisional owners must use their own census.
    pub async fn shutdown(&self) -> DrainResult {
        let mut report = self.shutdown_report.lock().await;
        let mut retained = None;
        for store in [&self.application, &self.custody.store] {
            if let Err(failure) = store.shutdown().await {
                report.merge(&failure);
                if failure.completion() == kasumi_types::drain::DrainCompletion::Retained {
                    retained = Some(failure);
                }
            }
        }
        report.outcome(retained)
    }
    pub fn check_access(&self) -> Result<()> {
        self.application.check_access()?;
        self.custody.store.check_access()
    }

    /// Check both leases immediately before returning buffered plaintext.
    /// A key rotation holds the write lock through its catalog commit. On
    /// contention (`None`), wait via `check_access` on a blocking worker,
    /// then repeat this check. A refusal is final even if a later probe
    /// succeeds. Run `check_access` off the runtime for normal sealing too.
    pub fn try_snapshot_release(&self) -> Option<Result<()>> {
        for store in [&self.application, &self.custody.store] {
            let state = store.state.try_read()?;
            if let Err(error) = store.require_access(&state) {
                return Some(Err(error));
            }
        }
        Some(Ok(()))
    }

    /// Atomically seals/publishes a bounded write in both independent domains.
    /// Both leases are held through actual fsync, including on caller cancellation.
    /// The synchronous call must be owned by the caller's tracked blocking worker.
    pub fn write_batch(&self, application_ops: &[WriteOp], custody_ops: &[WriteOp]) -> Result<()> {
        self.write_batch_outcome(application_ops, custody_ops)?
            .into_result()
    }

    /// Preserve the exact post-commit access-denied disposition for the owning
    /// publication coordinator. All precommit and commit errors remain opaque.
    pub fn write_batch_outcome(
        &self,
        application_ops: &[WriteOp],
        custody_ops: &[WriteOp],
    ) -> Result<DomainPublicationOutcome> {
        self.publish_inner(
            None,
            application_ops,
            custody_ops,
            PublicationMode::Ordinary,
        )
    }

    /// Publish first application state only into a pristine installed domain
    /// pair. The complete physical tenant prefixes are checked under the same
    /// mutation owners and transaction as publication, including unknown record
    /// namespaces. Custody may contain only its exact storage-domain binding.
    /// The caller owns authorization and the blocking operation through fsync.
    pub fn initialize_state(
        &self,
        application_ops: &[WriteOp],
        custody_ops: &[WriteOp],
    ) -> Result<()> {
        ensure!(
            !application_ops.is_empty() && !custody_ops.is_empty(),
            "initial publication requires state in both domains"
        );
        ensure!(
            application_ops
                .iter()
                .chain(custody_ops)
                .all(|operation| matches!(operation, WriteOp::Put { .. })),
            "initial publication accepts only inserted state"
        );
        for operation in custody_ops {
            let namespace = match operation {
                WriteOp::Put { namespace, .. } | WriteOp::Delete { namespace, .. } => namespace,
            };
            ensure!(
                namespace != BINDING_NS,
                "initial state cannot replace its domain binding"
            );
        }
        self.publish_inner(
            None,
            application_ops,
            custody_ops,
            PublicationMode::Initialize,
        )?
        .into_result()
    }

    pub(crate) fn publish_carrying(
        &self,
        carried: Option<&crate::CarriedBatch>,
        application_ops: &[WriteOp],
        custody_ops: &[WriteOp],
    ) -> Result<DomainPublicationOutcome> {
        self.publish_inner(
            carried,
            application_ops,
            custody_ops,
            PublicationMode::Ordinary,
        )
    }

    // `carried` commits in the same transaction, ahead of the operations in
    // each domain. Its records were validated when they were deferred.
    fn publish_inner(
        &self,
        carried: Option<&crate::CarriedBatch>,
        application_ops: &[WriteOp],
        custody_ops: &[WriteOp],
        mode: PublicationMode,
    ) -> Result<DomainPublicationOutcome> {
        crate::deferred_batch::before_write(&self.application.node)?;
        let initialize = matches!(mode, PublicationMode::Initialize);
        let carried_application = carried.map_or(&[][..], crate::CarriedBatch::application);
        let carried_custody = carried.map_or(&[][..], crate::CarriedBatch::custody);
        validate_batch(&[
            carried_application,
            application_ops,
            carried_custody,
            custody_ops,
        ])?;
        validate_paired_initial_identity(application_ops, custody_ops)?;
        let application = &self.application;
        let custody = &self.custody.store;
        let _app_access = AccessGuard(application);
        let _custody_access = AccessGuard(custody);
        self.check_access()?;
        let _app_mutation = application.mutations.lock();
        let _custody_mutation = custody.mutations.lock();
        let _app_fence = application.cached_rows.fence_operations(application_ops);
        let _custody_fence = custody.cached_rows.fence_operations(custody_ops);
        let _carried_fences = carried.map(|_| {
            (
                application
                    .cached_rows
                    .fence_operations(carried_application),
                custody.cached_rows.fence_operations(carried_custody),
            )
        });
        {
            let app_state = application.state.read();
            let custody_state = custody.state.read();
            application.require_access(&app_state)?;
            custody.require_access(&custody_state)?;
            let app_catalog = application.catalog.read();
            let custody_catalog = custody.catalog.read();
            ensure!(
                derive_binding(&app_catalog, &custody_catalog)? == self.custody.binding,
                "storage key purpose changed"
            );
            validate_distinct_keys(&app_state, &custody_state)?;
        }
        application.node.with_registered_write(
            |tx| {
                check_paired_initial_identity_state(
                    tx, application, custody, application_ops, custody_ops,
                )?;
                if initialize {
                    require_pristine_domain(tx, application, None)?;
                    let binding = serde_json::to_vec(&self.custody.binding)?;
                    require_pristine_domain(tx, custody, Some(&binding))?;
                }
                {
                    let state = application.state.read();
                    application.require_access(&state)?;
                    let catalog = application.catalog.read();
                    write_domain(tx, application, &state, &catalog, carried_application)?;
                    write_domain(tx, application, &state, &catalog, application_ops)?;
                }
                {
                    let state = custody.state.read();
                    custody.require_access(&state)?;
                    let catalog = custody.catalog.read();
                    write_domain(tx, custody, &state, &catalog, carried_custody)?;
                    write_domain(tx, custody, &state, &catalog, custody_ops)?;
                }
                self.check_access()
            },
            || {
                match self.check_access().context(
                    "domain transaction committed; access expired before acknowledgment; outcome unknown",
                ) {
                    Ok(()) => Ok(DomainPublicationOutcome::Acknowledged),
                    Err(original) => Ok(DomainPublicationOutcome::CommittedAccessDenied(
                        CommittedAccessDenied { original },
                    )),
                }
            },
        )
    }
}

fn initial_identity_put<'a>(
    operations: &'a [WriteOp],
    namespace: &str,
    key: &[u8],
) -> Result<Option<&'a [u8]>> {
    let mut result = None;
    for operation in operations {
        match operation {
            WriteOp::Put {
                namespace: actual,
                key: actual_key,
                value,
            } if actual == namespace && actual_key == key => {
                ensure!(
                    result.is_none(),
                    "duplicate initial bootstrap identity write"
                );
                result = Some(value.as_slice());
            }
            WriteOp::Delete {
                namespace: actual,
                key: actual_key,
            } if actual == namespace && actual_key == key => {
                bail!("initial bootstrap identity is write-once");
            }
            _ => {}
        }
    }
    Ok(result)
}

fn validate_paired_initial_identity(application: &[WriteOp], custody: &[WriteOp]) -> Result<()> {
    let app_deployment = initial_identity_put(application, DEPLOYMENT_NS, DEPLOYMENT_KEY)?;
    let custody_deployment = initial_identity_put(custody, DEPLOYMENT_NS, DEPLOYMENT_KEY)?;
    ensure!(
        app_deployment == custody_deployment,
        "initial deployment requires an equal paired write"
    );
    let manifest = initial_identity_put(application, "engine.bootstrap", b"manifest")?;
    let digest = initial_identity_put(custody, "raft.meta", b"application_bootstrap_sha256")?;
    let node_id = initial_identity_put(custody, "raft.meta", b"node_id")?;
    let group = initial_identity_put(custody, "raft.meta", b"group")?;
    let enrollment = initial_identity_put(custody, "raft.meta", LOCAL_ENROLLMENT_GENESIS_KEY)?;
    ensure!(
        enrollment.is_none_or(|bytes| bytes.len() == 32 && manifest.is_some()),
        "standalone enrollment receipt requires its initial bootstrap publication"
    );
    ensure!(
        manifest.is_some() == digest.is_some(),
        "initial bootstrap manifest requires a paired custody digest"
    );
    ensure!(
        node_id.is_some() == group.is_some(),
        "initial raft node and group require one paired custody publication"
    );
    ensure!(
        manifest.is_none() || node_id.is_some(),
        "initial bootstrap manifest requires its raft node and group"
    );
    ensure!(
        initial_identity_put(custody, "engine.bootstrap", b"manifest")?.is_none()
            && initial_identity_put(application, "raft.meta", b"application_bootstrap_sha256")?
                .is_none()
            && initial_identity_put(application, "raft.meta", b"node_id")?.is_none()
            && initial_identity_put(application, "raft.meta", b"group")?.is_none()
            && initial_identity_put(application, "raft.meta", LOCAL_ENROLLMENT_GENESIS_KEY)?
                .is_none(),
        "initial bootstrap identity uses the wrong storage domain"
    );
    Ok(())
}

fn initial_identity_present(
    tx: &kasumi_kv::WriteTransaction,
    store: &TenantStore,
    namespace: &str,
    key: &[u8],
    max_value_bytes: usize,
) -> Result<bool> {
    let state = store.state.read();
    store.require_access(&state)?;
    let disk_key = record_key(
        &store.tenant,
        namespace,
        key,
        state.keys.get(INDEX_KEY).context("index key missing")?,
    );
    let table = tx.open_table(RECORDS)?;
    let Some(value) = table.get(disk_key.as_slice())? else {
        return Ok(false);
    };
    check_encrypted_record_budget(value.value(), namespace.len(), key.len(), max_value_bytes)?;
    let workspace = u64::try_from(value.value().len())?
        .checked_mul(2)
        .and_then(|bytes| bytes.checked_add(8192))
        .context("initial identity decode workspace overflow")?;
    let _plaintext = store
        .scratch_disk()
        .memory()
        .clone()
        .reserve_installed(workspace)
        .context("initial identity decode admission denied")?;
    let record = store.decode_record(&disk_key, value.value(), &state)?;
    ensure!(
        record.namespace == namespace && record.key == key && record.value.len() <= max_value_bytes,
        "initial identity row differs from its expected storage key or bound"
    );
    store.require_access(&state)?;
    Ok(true)
}

fn check_paired_initial_identity_state(
    tx: &kasumi_kv::WriteTransaction,
    application: &TenantStore,
    custody: &TenantStore,
    application_ops: &[WriteOp],
    custody_ops: &[WriteOp],
) -> Result<()> {
    if initial_identity_put(application_ops, DEPLOYMENT_NS, DEPLOYMENT_KEY)?.is_some() {
        let app = initial_identity_present(
            tx,
            application,
            DEPLOYMENT_NS,
            DEPLOYMENT_KEY,
            MAX_DEPLOYMENT_BINDING_BYTES,
        )?;
        let peer = initial_identity_present(
            tx,
            custody,
            DEPLOYMENT_NS,
            DEPLOYMENT_KEY,
            MAX_DEPLOYMENT_BINDING_BYTES,
        )?;
        ensure!(
            app == peer,
            "initial deployment pair is only partially installed"
        );
    }
    let manifest_write =
        initial_identity_put(application_ops, "engine.bootstrap", b"manifest")?.is_some();
    let node_write = initial_identity_put(custody_ops, "raft.meta", b"node_id")?.is_some();
    let group_write = initial_identity_put(custody_ops, "raft.meta", b"group")?.is_some();
    if manifest_write || node_write || group_write {
        let app = initial_identity_present(tx, application, "engine.bootstrap", b"manifest", 256)?;
        let peer = initial_identity_present(
            tx,
            custody,
            "raft.meta",
            b"application_bootstrap_sha256",
            256,
        )?;
        let node = initial_identity_present(tx, custody, "raft.meta", b"node_id", 32)?;
        let group = initial_identity_present(tx, custody, "raft.meta", b"group", 4096)?;
        if manifest_write {
            let original_receipt = initial_identity_present(
                tx,
                custody,
                "raft.meta",
                LOCAL_ENROLLMENT_GENESIS_KEY,
                32,
            )?;
            let receipt_write =
                initial_identity_put(custody_ops, "raft.meta", LOCAL_ENROLLMENT_GENESIS_KEY)?
                    .is_some();
            ensure!(
                (!original_receipt || app) && (!app || original_receipt == receipt_write),
                "standalone enrollment receipt cannot be attached or omitted after genesis"
            );
            ensure!(
                !receipt_write
                    || matches!(
                        application.storage_access().purpose(),
                        StoragePurpose::Standalone { .. }
                    ),
                "standalone enrollment receipt requires an installed standalone pair"
            );
        }
        ensure!(
            app == peer && node == group && (!app || node),
            "initial bootstrap and raft identity is only partially installed"
        );
    }
    Ok(())
}

fn require_pristine_domain(
    tx: &kasumi_kv::WriteTransaction,
    store: &TenantStore,
    binding: Option<&[u8]>,
) -> Result<()> {
    let state = store.state.read();
    store.require_access(&state)?;
    let prefix = tenant_hash(&store.tenant);
    let table = tx.open_table(RECORDS)?;
    let mut records = table.range(prefix.as_slice()..)?;
    let first = records.next().transpose()?;
    let first = first.filter(|(key, _)| key.value().starts_with(&prefix));
    if let Some(expected) = binding {
        let (key, value) = first.context("initial custody domain binding absent")?;
        let index = state.keys.get(INDEX_KEY).context("index key missing")?;
        let expected_key = record_key(&store.tenant, BINDING_NS, BINDING_KEY, index);
        ensure!(
            key.value() == expected_key,
            "initial custody domain is not pristine"
        );
        check_encrypted_record_budget(
            value.value(),
            BINDING_NS.len(),
            BINDING_KEY.len(),
            expected.len(),
        )?;
        let record = store.decode_record(key.value(), value.value(), &state)?;
        ensure!(
            record.namespace == BINDING_NS && record.key == BINDING_KEY && record.value == expected,
            "initial custody domain binding differs"
        );
        if let Some((key, _)) = records.next().transpose()? {
            ensure!(
                !key.value().starts_with(&prefix),
                "initial custody domain is not pristine"
            );
        }
    } else {
        ensure!(
            first.is_none(),
            "initial application domain is not pristine"
        );
    }
    store.require_access(&state)
}

fn wrapping_policies(catalog: &KeyCatalog) -> Result<BTreeSet<String>> {
    catalog
        .keys
        .values()
        .map(|key| {
            ensure!(
                !key.provider.is_empty() && !key.key_ref.is_empty(),
                "missing wrapping policy identity"
            );
            // Context and version do not make a separate KMS permission boundary.
            Ok(hex::encode(Sha256::digest(serde_json::to_vec(&(
                &key.provider,
                &key.key_ref,
            ))?)))
        })
        .collect()
}

fn derive_binding(application: &KeyCatalog, custody: &KeyCatalog) -> Result<StorageBinding> {
    application.validate(&application.tenant)?;
    custody.validate(&CustodyStore::catalog_name(&application.tenant))?;
    ensure!(
        application.catalog_id != custody.catalog_id,
        "storage domains share a catalog identity"
    );
    let application_wrapping_policies = wrapping_policies(application)?;
    let custody_wrapping_policies = wrapping_policies(custody)?;
    ensure!(
        application_wrapping_policies.is_disjoint(&custody_wrapping_policies),
        "application and custody require independent wrapping policies"
    );
    Ok(StorageBinding {
        application_tenant: application.tenant.clone(),
        application_catalog: application.catalog_id,
        application_purpose: application.purpose.clone(),
        custody_catalog: custody.catalog_id,
        application_wrapping_policies,
        custody_wrapping_policies,
    })
}

fn validate_distinct_keys(application: &KeyState, custody: &KeyState) -> Result<()> {
    for app_key in application.keys.values() {
        for control_key in custody.keys.values() {
            ensure!(
                !same_key(app_key, control_key),
                "storage domains share plaintext key material"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "storage_domains_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "storage_domains/binding_install_tests.rs"]
mod binding_install_tests;

#[cfg(test)]
#[path = "storage_domains/capacity_denial_tests.rs"]
mod capacity_denial_tests;

#[cfg(test)]
#[path = "storage_existing_tests.rs"]
mod existing_tests;
