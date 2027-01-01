//! Operator-controlled startup and shutdown. Configuration contains credential
//! references, never plaintext tokens. A mode is explicit and durably bound by
//! the engine; a partition never changes its voter count.

use crate::{
    api::DatabaseRegistry,
    auth::{AuthConfig, Authenticator},
    cluster::{ClusterNetwork, PeerConfig, PeerLimits},
    mcp::McpConfig,
    rpc::{NativeAdmin, native_data_service},
    tls::{self, ListenerLimits},
};
use anyhow::{Context, Result, ensure};
use kasumi_engine::{Database, ReplicaPlacement, ReplicatedBootstrap};
use kasumi_store::{NodeStore, TenantStorageSet, TenantStore, TransitConfig, TransitKeyProvider};
use kasumi_transport::{CertificatePin, ClientAuthentication, TlsIdentity};
#[cfg(test)]
use kasumi_types::Precondition;
use kasumi_types::{Action, Grant, Limits, Policy, RequestContext};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::sync::Mutex;
use std::{
    collections::{BTreeMap, BTreeSet},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{net::TcpListener, sync::watch, task::JoinSet};
use uuid::Uuid;
use zeroize::Zeroizing;

pub(crate) use crate::retired_source_failure::RetiredSourceFailure;
pub use kasumi_engine::{
    SECURITY_TENANT, SecurityAudit, SecurityEvent, SecurityEventKind, SecurityOutcome,
    TransportAuditMetadata,
};
pub const CONTROL_TENANT: &str = "__kasumi_control";
pub(crate) const MAX_CONFIG_BYTES: usize = 2 << 20;
const MAX_PEM_BYTES: usize = 1 << 20;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentMode {
    Standalone,
    Replicated,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsFiles {
    pub certificate: PathBuf,
    pub private_key: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpEndpoint {
    pub listen: SocketAddr,
    pub tls: TlsFiles,
    pub protocol: McpConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MutualTlsEndpoint {
    pub listen: SocketAddr,
    pub tls: TlsFiles,
    pub client_ca: PathBuf,
    /// The client certificates this listener admits beyond `client_ca`
    /// (`crate::client_pins`). Absent: the CA alone decides. The replication
    /// listener admits its peers by membership and never names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_certificate_pins: Option<PathBuf>,
}

/// Separate named wrapping key for each tenant and for service-security records.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransitSettings {
    pub endpoint: String,
    pub mount: String,
    pub key_name: String,
    pub token_file: String,
    #[serde(default)]
    pub namespace: Option<String>,
    pub ca_certificate: PathBuf,
    #[serde(default)]
    pub derived: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum KeyProviderSettings {
    Transit(TransitSettings),
    File { path: PathBuf },
}
impl KeyProviderSettings {
    pub(crate) fn validate(&self) -> Result<String> {
        match self {
            Self::Transit(settings) => settings.validate(),
            Self::File { path } => {
                ensure!(path.is_absolute(), "file keyring path must be absolute");
                Ok(format!("file:{}", path.display()))
            }
        }
    }
    pub(crate) fn provider(
        &self,
        source: crate::serving_runtime::CredentialSource,
    ) -> Result<Arc<dyn kasumi_store::KeyProvider>> {
        match self {
            Self::Transit(settings) => Ok(settings.provider_with_source(source)?),
            Self::File { path } => Ok(Arc::new(kasumi_store::FileKeyProvider::open(path)?)),
        }
    }
    pub fn transit_mut(&mut self) -> Result<&mut TransitSettings> {
        match self {
            Self::Transit(settings) => Ok(settings),
            _ => anyhow::bail!("key provider is not Transit"),
        }
    }
    pub(crate) fn identity_descriptor(&self) -> Result<serde_json::Value> {
        Ok(match self {
            Self::File { path } => {
                serde_json::json!({"kind":"file", "identity":kasumi_store::FileKeyProvider::open(path)?.key_ref()})
            }
            Self::Transit(settings) => {
                serde_json::json!({"kind":"transit", "endpoint":settings.endpoint,"mount":settings.mount,"key_name":settings.key_name,"namespace":settings.namespace,"derived":settings.derived})
            }
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TenantConfig {
    pub tenant: String,
    pub serving: crate::serving_runtime::TenantServingConfig,
    pub keys: KeyProviderSettings,
    pub custody_keys: KeyProviderSettings,
    pub initial_policy: Policy,
    #[serde(default)]
    pub initial_limits: Limits,
    /// Installed identities are explicit; only constructed LocalFixture state
    /// may omit one. Serialized configuration cannot omit or null this field.
    #[serde(deserialize_with = "required_installed_incarnation")]
    pub incarnation: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlConfig {
    /// Protected, read-only catalog sources for dedicated Data groups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_sources: Option<crate::data_member_catalog::DataCatalogSources>,
    /// Protected callbacks for enrolled, dedicated data groups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_sources: Option<crate::remote_backup::BackupSources>,
    /// For a dedicated Control voter, the approved placement of remote data
    /// groups. Its replication listener and peers remain the Control group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_data: Option<kasumi_engine::control::ControlTopology>,
    /// Explicit installed closed lifecycle protocol; absence disables this service.
    #[serde(deserialize_with = "kasumi_types::require_explicit_option")]
    pub lifecycle: Option<crate::lifecycle_runtime::LifecycleRuntimeConfig>,
    /// Select an already-authorized operator independently of the immutable genesis policy.
    #[serde(default)]
    pub startup_principal: Option<String>,
    pub keys: KeyProviderSettings,
    pub custody_keys: KeyProviderSettings,
    pub initial_policy: Policy,
    #[serde(default)]
    pub initial_limits: Limits,
    #[serde(deserialize_with = "required_installed_incarnation")]
    pub incarnation: Option<String>,
}

// Option remains solely for explicitly constructed fixture state. Installed
// configuration always supplies a string, without Serde's missing/null Option
// behavior or an automatically generated identity.
fn required_installed_incarnation<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    String::deserialize(deserializer).map(Some)
}

fn validate_installed_incarnation(incarnation: Option<&str>, fixture: bool) -> Result<()> {
    match incarnation {
        Some(incarnation) => ensure!(
            !Uuid::parse_str(incarnation)
                .context("invalid installed incarnation")?
                .is_nil(),
            "installed incarnation cannot be nil"
        ),
        None => ensure!(fixture, "installed incarnation is required"),
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecurityAuditConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub historical_keys: Vec<KeyProviderSettings>,
    pub keys: KeyProviderSettings,
    pub retention: kasumi_types::AuditRetentionBudget,
    #[serde(default)]
    pub archive: Option<crate::audit_destination::AuditDestinationConfig>,
    /// `kasumid audit prune` refuses to prune any record younger than this
    /// many days; 0 disables the floor. Changing it needs a restart.
    #[serde(default)]
    pub prune_minimum_age_days: u32,
}

impl SecurityAuditConfig {
    pub(crate) fn validate(&self) -> Result<()> {
        self.retention.validate()?;
        ensure!(
            self.historical_keys.len() < kasumi_store::HistoricalKeyResolver::MAX_SOURCES,
            "too many historical security audit keys"
        );
        let mut resources = BTreeSet::from([self.keys.validate()?]);
        for key in &self.historical_keys {
            ensure!(
                resources.insert(key.validate()?),
                "duplicate security audit wrapping resource"
            );
        }
        if let Some(archive) = &self.archive {
            archive.validate()?;
        }
        Ok(())
    }

    fn destination(
        &self,
        store: &kasumi_store::TenantStore,
    ) -> Result<Arc<dyn kasumi_store::AuditArchiveDestination>> {
        self.validate()?;
        Ok(match &self.archive {
            None => Arc::new(kasumi_store::FilesystemAuditArchive::open(
                store.durable_directory()?.join("audit-archives"),
                store.persistent_disk().clone(),
            )?) as Arc<dyn kasumi_store::AuditArchiveDestination>,
            Some(config) => config.open(store.persistent_disk().clone())?,
        })
    }

    pub(crate) fn initialize(
        &self,
        store: Arc<kasumi_store::TenantStore>,
        admission: Arc<kasumi_engine::admission::NodeAdmission>,
    ) -> Result<Arc<SecurityAudit>> {
        self.install_archive_keys(&store, Arc::new(file_secret))?;
        let archive = self.destination(&store)?;
        SecurityAudit::initialize_with_archive(store, self.retention.clone(), archive, admission)
    }

    pub(crate) fn open(
        &self,
        store: Arc<kasumi_store::TenantStore>,
        admission: Arc<kasumi_engine::admission::NodeAdmission>,
    ) -> Result<Arc<SecurityAudit>> {
        self.open_with(store, admission, Arc::new(file_secret))
    }

    fn install_archive_keys(
        &self,
        store: &kasumi_store::TenantStore,
        credential: crate::serving_runtime::CredentialSource,
    ) -> Result<()> {
        let resolver = if self.historical_keys.is_empty() {
            None
        } else {
            Some(
                crate::local_recovery::keys::RecoveryKeys::open_with(
                    &self.keys,
                    &self.historical_keys,
                    credential,
                )?
                .into_resolver(),
            )
        };
        store.install_archive_read_keys(resolver)
    }

    fn open_with(
        &self,
        store: Arc<kasumi_store::TenantStore>,
        admission: Arc<kasumi_engine::admission::NodeAdmission>,
        credential: crate::serving_runtime::CredentialSource,
    ) -> Result<Arc<SecurityAudit>> {
        self.install_archive_keys(&store, credential)?;
        let archive = self.destination(&store)?;
        SecurityAudit::open_with_archive(store, self.retention.clone(), archive, admission)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplicaConfig {
    pub node_id: u64,
    pub endpoint: String,
    pub certificate_pins: Vec<String>,
    pub failure_domain: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplicationConfig {
    /// Explicit original voter identities, retained when the peer pool grows.
    pub initial_voters: BTreeSet<u64>,
    pub node_id: u64,
    pub listener: MutualTlsEndpoint,
    pub peers: Vec<ReplicaConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeConfig {
    /// Additional read-only wrapping resources for retained tenant objects.
    /// Every configured roster binds to its encrypted application store.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tenant_historical_keys: BTreeMap<String, Vec<KeyProviderSettings>>,
    /// Required explicit placement for exactly Control and configured tenants.
    #[serde(deserialize_with = "crate::audit_destination::deserialize_tenant_audit_placements")]
    pub tenant_audit_placements:
        BTreeMap<String, crate::audit_destination::TenantAuditPlacementConfig>,
    /// Installed directory of the private tenant audit archive cache of
    /// Control and every tenant stored in `database_path`'s node, beneath a
    /// persistent root that may be on another filesystem. Absent, the cache
    /// is `tenant-audit-archives` beside the node file. An existing cache moves
    /// only with `kasumid maintenance move-tenant-audit-cache`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tenant_audit_cache: Option<PathBuf>,
    #[serde(deserialize_with = "kasumi_types::require_explicit_option")]
    pub target_recovery: Option<crate::target_runtime_config::TargetRecoveryConfig>,
    pub serving_authorities: BTreeMap<String, crate::serving_runtime::ServingAuthorityConfig>,
    #[serde(deserialize_with = "kasumi_types::require_explicit_option")]
    pub signer_verifier: Option<crate::signer_runtime::SignerVerifierConfig>,
    pub admission: kasumi_engine::admission::AdmissionConfig,
    #[serde(default)]
    pub backup_destinations: BTreeMap<String, crate::administration::DestinationConfig>,
    pub format: u32,
    pub mode: DeploymentMode,
    pub database_path: PathBuf,
    pub database_id: Uuid,
    pub persistent_disk: kasumi_store::NodeDiskConfig,
    pub scratch_disk: kasumi_store::ScratchDiskConfig,
    pub auth: AuthConfig,
    pub mcp: McpEndpoint,
    pub native: MutualTlsEndpoint,
    pub admin: MutualTlsEndpoint,
    /// The locally hosted Control group. A data-only node omits it and names
    /// its dedicated Control quorum in `remote_control`; exactly one is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<ControlConfig>,
    pub security_audit: SecurityAuditConfig,
    pub tenants: Vec<TenantConfig>,
    #[serde(default)]
    pub replication: Option<ReplicationConfig>,
    /// A data-only node's authenticated routes to its dedicated Control
    /// quorum. The node hosts no Control replica, store or genesis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_control: Option<crate::remote_control::RemoteControlConfig>,
}

/// Both callers run under the installed tenant's original recovery seat.
/// Hosted Control also retains its own group's initial scratch failures. A
/// data-only node recovers its actual local custody log under the tenant seat.
pub(crate) fn recover_original_retirement(
    hosted: Option<&Database>,
    log: &kasumi_raft::ControlLog,
    custody: &Arc<kasumi_store::CustodyStore>,
) -> std::result::Result<bool, kasumi_store::ScratchOperationFailure> {
    match hosted {
        Some(database) => database.raft_group().recover_retired_custody(custody),
        None => log.recover_retired(),
    }
}

impl RuntimeConfig {
    pub(crate) fn hosts_data_or_recovery_target(&self) -> bool {
        !self.tenants.is_empty() || self.target_recovery.is_some()
    }

    /// Explicit first HA node enrollment. All local catalogs and immutable
    /// genesis are installed under the original captured serving grants.
    pub async fn provision_node(&self) -> Result<()> {
        crate::data_node_enrollment::initialize(self.clone()).await
    }

    /// The locally hosted Control installation. A data-only node has none:
    /// every caller that needs local Control state fails closed there.
    pub fn hosted_control(&self) -> Result<&ControlConfig> {
        self.control.as_ref().context(
            "this data-only node reaches its dedicated Control remotely and hosts no Control group",
        )
    }

    /// Mutable hosted Control installation for explicit configuration edits.
    pub fn hosted_control_mut(&mut self) -> Result<&mut ControlConfig> {
        self.control.as_mut().context(
            "this data-only node reaches its dedicated Control remotely and hosts no Control group",
        )
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let bytes = read_bounded(path.as_ref(), MAX_CONFIG_BYTES)?;
        let config: Self =
            serde_json::from_slice(&bytes).context("invalid runtime configuration JSON")?;
        config.validate()?;
        // Refuse a roster the configuration cannot host before anything opens.
        crate::standalone_capacity::check(&config)?;
        Ok(config)
    }

    /// Structural/security validation performs no filesystem writes, KMS calls,
    /// environment-secret reads, or network requests.
    pub fn validate(&self) -> Result<()> {
        ensure!(self.format == 1, "unsupported runtime configuration format");
        absolute(&self.database_path)?;
        ensure!(
            !self.database_id.is_nil(),
            "installed node database identity is nil"
        );
        self.admission.validate()?;
        self.scratch_disk.validate()?;
        self.validate_persistent_disk()?;
        if let Some(target) = &self.target_recovery {
            target.validate(self)?;
        }
        ensure!(
            self.serving_authorities.is_empty() == self.signer_verifier.is_none(),
            "serving authorities require explicit local durable verifier state"
        );
        if let Some(verifier) = &self.signer_verifier {
            verifier.validate()?;
            ensure!(
                Some(verifier.identity.node_id) == self.replication.as_ref().map(|r| r.node_id)
                    && verifier.database_path != self.database_path,
                "serving verifier physical identity differs"
            );
        }
        for (name, authority) in &self.serving_authorities {
            kasumi_types::validate_name(name)?;
            authority.validate()?;
        }
        for (name, destination) in &self.backup_destinations {
            kasumi_types::validate_name(name)?;
            destination.validate()?;
        }
        Authenticator::new(self.auth.clone())?;
        ensure!(
            !matches!(self.auth.source, crate::auth::AuthKeySource::Local { .. })
                || self.mode == DeploymentMode::Standalone,
            "local credential storage requires standalone mode"
        );
        let mut addresses = BTreeSet::new();
        for address in [self.mcp.listen, self.native.listen, self.admin.listen] {
            ensure!(
                address.port() > 0 && addresses.insert(address),
                "listeners need distinct explicit ports/addresses"
            );
        }
        self.mcp.tls.validate()?;
        self.native.validate()?;
        self.admin.validate()?;
        crate::mcp::validate(
            self.mcp.protocol.clone(),
            Authenticator::mcp(self.auth.clone())?,
        )?;
        ensure!(
            self.control.is_some() != self.remote_control.is_some(),
            "configure exactly one of a hosted `control` group or `remote_control` access"
        );
        let dedicated_control = self
            .control
            .as_ref()
            .is_some_and(|control| control.remote_data.is_some());
        ensure!(
            (self.hosts_data_or_recovery_target() || dedicated_control)
                && self.tenants.len() <= 10_000,
            "configure at most 10000 tenants and an explicit role for a node with no tenants"
        );
        if let Some(config) = &self.control
            && let Some(backup) = &config.backup_sources
        {
            ensure!(
                config.lifecycle.is_some(),
                "dedicated backup callbacks require the installed Control lifecycle"
            );
            backup.validate(
                config
                    .remote_data
                    .as_ref()
                    .context("backup callbacks require dedicated Control placement")?,
            )?;
        }
        if let Some(control) = &self.control
            && let Some(sources) = &control.catalog_sources
        {
            sources.validate(
                control
                    .remote_data
                    .as_ref()
                    .context("catalog reader requires dedicated Control placement")?,
                control.backup_sources.as_ref(),
            )?;
        }
        if let Some(remote) = self.control.as_ref().and_then(|c| c.remote_data.as_ref()) {
            crate::control_genesis::dedicated_topology(self, remote)?;
        }
        if let Some(remote) = &self.remote_control {
            crate::remote_control::validate_data_only(self, remote)?;
        }
        self.security_audit.validate()?;
        let mut key_refs = BTreeSet::new();
        for transit in std::iter::once(&self.security_audit.keys)
            .chain(&self.security_audit.historical_keys)
            .chain(
                self.control
                    .iter()
                    .flat_map(|control| [&control.keys, &control.custody_keys]),
            )
            .chain(self.signer_verifier.iter().map(|verifier| &verifier.keys))
            .chain(
                self.tenants
                    .iter()
                    .flat_map(|tenant| [&tenant.keys, &tenant.custody_keys]),
            )
        {
            ensure!(
                key_refs.insert(transit.validate()?),
                "application, custody, control, security, and signer trust domains require distinct wrapping keys"
            );
        }
        for (tenant, roster) in &self.tenant_historical_keys {
            ensure!(
                self.tenant_audit_placements.contains_key(tenant)
                    && !roster.is_empty()
                    && roster.len() < kasumi_store::HistoricalKeyResolver::MAX_SOURCES,
                "historical read keys require a configured tenant and a bounded nonempty roster"
            );
            for key in roster {
                ensure!(
                    key_refs.insert(key.validate()?),
                    "historical key duplicates a configured wrapping resource"
                );
            }
        }
        if let Some(control) = &self.control {
            validate_initial_policy(&control.initial_policy)?;
            configured_control_context(control)?;
            #[cfg(any(test, feature = "test-utils"))]
            let fixture_control = self.mode == DeploymentMode::Standalone
                && !self.tenants.is_empty()
                && self.tenants.iter().all(|tenant| {
                    matches!(
                        tenant.serving,
                        crate::serving_runtime::TenantServingConfig::LocalFixture
                    )
                });
            #[cfg(not(any(test, feature = "test-utils")))]
            let fixture_control = false;
            validate_installed_incarnation(control.incarnation.as_deref(), fixture_control)?;
            if let Some(lifecycle) = &control.lifecycle {
                lifecycle.validate(self.mode, control.incarnation.as_deref())?;
                if let Some(recovery) = &lifecycle.recovery {
                    recovery.validate(self)?;
                }
            }
        }
        let mut tenants = BTreeSet::new();
        let mut standalone_installation = None;
        for tenant in &self.tenants {
            #[cfg(any(test, feature = "test-utils"))]
            let fixture_tenant = matches!(
                tenant.serving,
                crate::serving_runtime::TenantServingConfig::LocalFixture
            );
            #[cfg(not(any(test, feature = "test-utils")))]
            let fixture_tenant = false;
            validate_installed_incarnation(tenant.incarnation.as_deref(), fixture_tenant)?;
            match &tenant.serving {
                crate::serving_runtime::TenantServingConfig::Standalone { installation_id } => {
                    ensure!(
                        self.mode == DeploymentMode::Standalone && !installation_id.is_nil(),
                        "standalone serving requires explicit installation identity and standalone mode"
                    );
                    ensure!(
                        standalone_installation.is_none_or(|id| id == *installation_id),
                        "standalone tenants belong to different installations"
                    );
                    standalone_installation = Some(*installation_id);
                    ensure!(
                        !uuid::Uuid::parse_str(
                            tenant
                                .incarnation
                                .as_deref()
                                .context("standalone incarnation missing")?
                        )?
                        .is_nil(),
                        "standalone incarnation cannot be nil"
                    );
                }
                crate::serving_runtime::TenantServingConfig::Independent { authority } => {
                    ensure!(
                        self.mode == DeploymentMode::Replicated
                            && self.serving_authorities.contains_key(authority),
                        "tenant requires an installed independent authority and replicated data storage"
                    );
                }
                #[cfg(any(test, feature = "test-utils"))]
                crate::serving_runtime::TenantServingConfig::LocalFixture => {}
            }
            kasumi_types::validate_name(&tenant.tenant)?;
            ensure!(
                !tenant.tenant.starts_with("__kasumi_")
                    && !tenant.tenant.starts_with("kasumi.custody/")
                    && tenants.insert(&tenant.tenant),
                "duplicate or reserved tenant name"
            );
            validate_initial_policy(&tenant.initial_policy)?;
            // Reuse the engine's actual policy/quota validation.
            kasumi_engine::validate_genesis_inputs(
                &tenant.tenant,
                &uuid::Uuid::nil().to_string(),
                &tenant.initial_policy,
                &tenant.initial_limits,
            )?;
        }
        self.validate_tenant_audit_placements()?;
        if let Some(control) = &self.control {
            kasumi_engine::validate_genesis_inputs(
                CONTROL_TENANT,
                &uuid::Uuid::nil().to_string(),
                &control.initial_policy,
                &control.initial_limits,
            )?;
        }
        match self.mode {
            DeploymentMode::Standalone => {
                ensure!(
                    self.replication.is_none(),
                    "local mode cannot contain replicated bootstrap configuration"
                );
                let control = self.hosted_control()?;
                for incarnation in std::iter::once(&control.incarnation)
                    .chain(self.tenants.iter().map(|t| &t.incarnation))
                    .flatten()
                {
                    ensure!(
                        !uuid::Uuid::parse_str(incarnation)?.is_nil(),
                        "nil local incarnation"
                    );
                }
            }
            DeploymentMode::Replicated => {
                let replication = self
                    .replication
                    .as_ref()
                    .context("replicated mode requires explicit peer configuration")?;
                replication.validate()?;
                ensure!(
                    addresses.insert(replication.listener.listen),
                    "cluster listener must be separate from data/admin listeners"
                );
                if let Some(control) = &self.control {
                    self.bootstrap(
                        &control.initial_policy,
                        &control.initial_limits,
                        control.incarnation.as_deref(),
                    )?
                    .context("replicated bootstrap missing")?
                    .validate()?;
                }
                for tenant in &self.tenants {
                    self.bootstrap(
                        &tenant.initial_policy,
                        &tenant.initial_limits,
                        tenant.incarnation.as_deref(),
                    )?
                    .context("replicated bootstrap missing")?
                    .validate()?;
                    kasumi_types::validate_name(&format!(
                        "{}/{}",
                        tenant.tenant,
                        tenant.incarnation.as_deref().unwrap()
                    ))?;
                }
            }
        }
        Ok(())
    }

    /// Compare actual provider identities only for domains selected by explicit
    /// creation or the authenticated installed-tenant ledger. Staged templates
    /// must not load file keyrings during general configuration validation.
    pub(crate) fn validate_selected_key_domains(&self, tenants: &[&TenantConfig]) -> Result<()> {
        let mut identities = BTreeSet::new();
        for settings in std::iter::once(&self.security_audit.keys)
            .chain(&self.security_audit.historical_keys)
            .chain(
                self.control
                    .iter()
                    .flat_map(|control| [&control.keys, &control.custody_keys]),
            )
            .chain(self.signer_verifier.iter().map(|verifier| &verifier.keys))
            .chain(
                tenants
                    .iter()
                    .flat_map(|tenant| [&tenant.keys, &tenant.custody_keys]),
            )
        {
            ensure!(
                identities.insert(serde_json::to_string(&settings.identity_descriptor()?)?),
                "installed key domains share a wrapping identity"
            );
        }
        for tenant in self
            .control
            .iter()
            .map(|_| CONTROL_TENANT)
            .chain(tenants.iter().map(|t| t.tenant.as_str()))
        {
            if let Some(history) = self.tenant_historical_keys.get(tenant) {
                for key in history {
                    ensure!(
                        identities.insert(serde_json::to_string(&key.identity_descriptor()?)?),
                        "installed historical key overlaps another wrapping resource"
                    );
                }
            }
        }
        Ok(())
    }

    pub(crate) fn bootstrap(
        &self,
        policy: &Policy,
        limits: &Limits,
        incarnation: Option<&str>,
    ) -> Result<Option<ReplicatedBootstrap>> {
        if self.mode == DeploymentMode::Standalone {
            return Ok(None);
        }
        let replication = self
            .replication
            .as_ref()
            .context("replication configuration missing")?;
        Ok(Some(ReplicatedBootstrap {
            genesis: kasumi_engine::ReplicatedGenesis::Application,
            incarnation: incarnation
                .context("replicated tenant/control incarnation missing")?
                .into(),
            initial_policy: policy.clone(),
            initial_limits: limits.clone(),
            voters: replication
                .peers
                .iter()
                .filter(|peer| {
                    replication
                        .voters()
                        .expect("validated voters")
                        .contains(&peer.node_id)
                })
                .map(|peer| {
                    (
                        peer.node_id,
                        ReplicaPlacement {
                            address: peer.endpoint.clone(),
                            failure_domain: peer.failure_domain.clone(),
                        },
                    )
                })
                .collect(),
        }))
    }
}

fn validate_initial_policy(policy: &Policy) -> Result<()> {
    ensure!(
        policy
            .grants
            .iter()
            .any(|grant| grant.collection.is_none() && grant.actions.contains(&Action::Admin)),
        "initial policy needs an explicitly named tenant administrator"
    );
    Ok(())
}

impl TlsFiles {
    pub(crate) fn validate(&self) -> Result<()> {
        absolute(&self.certificate)?;
        absolute(&self.private_key)?;
        Ok(())
    }
    pub(crate) fn load(&self) -> Result<TlsIdentity> {
        self.validate()?;
        let cert = read_bounded(&self.certificate, MAX_PEM_BYTES)?;
        let key = read_private_file(&self.private_key, MAX_PEM_BYTES)?;
        TlsIdentity::from_pem(&cert, &key)
    }
}
impl MutualTlsEndpoint {
    pub(crate) fn validate(&self) -> Result<()> {
        self.tls.validate()?;
        absolute(&self.client_ca)?;
        if let Some(pins) = &self.client_certificate_pins {
            absolute(pins)?;
        }
        ensure!(
            self.listen.port() > 0,
            "listener needs an explicit nonzero port"
        );
        Ok(())
    }
    pub(crate) fn load(&self) -> Result<Arc<rustls::ServerConfig>> {
        Ok(self.load_with_pin()?.1)
    }
    /// The listener's own certificate pin and a server configuration that
    /// admits clients by `client_ca` and, when named, the pin allowlist. A
    /// missing or malformed named allowlist is an error, never CA-only.
    pub(crate) fn load_with_pin(
        &self,
    ) -> Result<(kasumi_transport::CertificatePin, Arc<rustls::ServerConfig>)> {
        self.validate()?;
        let identity = self.tls.load()?;
        let ca = read_bounded(&self.client_ca, MAX_PEM_BYTES)?;
        let config = match &self.client_certificate_pins {
            None => kasumi_transport::server_config(
                &identity,
                ClientAuthentication::Required {
                    trusted_ca_pem: &ca,
                },
            )?,
            Some(path) => kasumi_transport::server_config(
                &identity,
                ClientAuthentication::Admitted {
                    trusted_ca_pem: &ca,
                    admitted: &crate::client_pins::ClientPins::load(path)?.admitted()?,
                },
            )?,
        };
        Ok((identity.certificate_pin(), config))
    }
}
impl TransitSettings {
    pub(crate) fn validate(&self) -> Result<String> {
        let url = origin(&self.endpoint)?;
        credential_path(&self.token_file)?;
        ensure!(
            valid_transit_path(&self.mount)
                && valid_transit_path(&self.key_name)
                && !self.key_name.contains('/'),
            "invalid Transit mount or key name"
        );
        if let Some(namespace) = &self.namespace {
            ensure!(valid_transit_path(namespace), "invalid Transit namespace");
        }
        absolute(&self.ca_certificate)?;
        Ok(format!(
            "{}|{}|{}|{}",
            url,
            self.namespace.as_deref().unwrap_or(""),
            self.mount,
            self.key_name
        ))
    }
    pub(crate) fn provider_with_source(
        &self,
        source: crate::serving_runtime::CredentialSource,
    ) -> Result<Arc<TransitKeyProvider>> {
        self.validate()?;
        let path = self.token_file.clone();
        Ok(Arc::new(TransitKeyProvider::new(TransitConfig {
            endpoint: self.endpoint.clone(),
            mount: self.mount.clone(),
            key_name: self.key_name.clone(),
            credential: Arc::new(move || source(&path)),
            namespace: self.namespace.clone(),
            derived: self.derived,
            // TransitConfig requires the pinned bundle for every provider.
            ca_pem: read_bounded(&self.ca_certificate, MAX_PEM_BYTES)?,
        })?))
    }
}
impl ReplicationConfig {
    pub(crate) fn control_nodes(
        &self,
    ) -> Result<BTreeMap<u64, kasumi_engine::control::ControlNode>> {
        self.peers
            .iter()
            .map(|peer| {
                Ok((
                    peer.node_id,
                    kasumi_engine::control::ControlNode {
                        endpoint: origin(&peer.endpoint)?.origin().ascii_serialization(),
                        failure_domain: peer.failure_domain.clone(),
                        certificate_pins: peer
                            .certificate_pins
                            .iter()
                            .map(|pin| pin.to_ascii_lowercase())
                            .collect(),
                    },
                ))
            })
            .collect()
    }

    pub(crate) fn voters(&self) -> Result<BTreeSet<u64>> {
        ensure!(
            self.initial_voters.len() == 3
                && self
                    .initial_voters
                    .iter()
                    .all(|id| self.peers.iter().any(|p| p.node_id == *id)),
            "initial_voters must explicitly name exactly three configured original voters"
        );
        Ok(self.initial_voters.clone())
    }
    pub(crate) fn validate(&self) -> Result<()> {
        self.listener.validate()?;
        ensure!(
            self.listener.client_certificate_pins.is_none(),
            "the replication listener admits peers by membership, not client certificate pins"
        );
        ensure!(
            self.node_id > 0 && (3..=64).contains(&self.peers.len()),
            "replicated runtime requires 3 to 64 explicitly configured peers"
        );
        let mut ids = BTreeSet::new();
        let voters = self.voters()?;
        let mut domains = BTreeSet::new();
        let mut pins = BTreeSet::new();
        let mut endpoints = BTreeSet::new();
        for peer in &self.peers {
            ensure!(
                peer.node_id > 0 && ids.insert(peer.node_id),
                "duplicate or invalid replica node ID"
            );
            kasumi_types::validate_name(&peer.failure_domain)?;
            ensure!(
                !voters.contains(&peer.node_id) || domains.insert(&peer.failure_domain),
                "replicas require independent failure domains"
            );
            ensure!(
                endpoints.insert(origin(&peer.endpoint)?.to_string()),
                "replicas require distinct endpoints"
            );
            ensure!(
                !peer.certificate_pins.is_empty(),
                "replica certificate pins missing"
            );
            for pin in &peer.certificate_pins {
                ensure!(
                    pins.insert(parse_certificate_pin(pin)?),
                    "certificate cannot identify multiple replicas"
                );
            }
        }
        ensure!(
            ids.contains(&self.node_id),
            "local replica is absent from configured voters"
        );
        Ok(())
    }
}

fn absolute(path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "configuration paths must be absolute");
    Ok(())
}
pub(crate) fn valid_transit_path(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        })
}
pub(crate) fn origin(value: &str) -> Result<url::Url> {
    let url = url::Url::parse(value)?;
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/",
        "endpoint must be an HTTPS origin without credentials, path, query, or fragment"
    );
    Ok(url)
}
pub(crate) fn credential_path(value: &str) -> Result<()> {
    ensure!(
        Path::new(value).is_absolute(),
        "credential file path must be absolute"
    );
    Ok(())
}
/// Whether the database and scratch directories share one filesystem; `None`
/// when either cannot be inspected.
fn same_filesystem(database: &Path, scratch: &Path) -> Option<bool> {
    use std::os::unix::fs::MetadataExt;
    let device = |path: &Path| std::fs::metadata(path).ok().map(|metadata| metadata.dev());
    Some(device(database.parent()?)? == device(scratch)?)
}

pub(crate) fn file_secret(path: &str) -> Result<Zeroizing<String>> {
    // This concrete reader owns only file bytes and ordinary I/O/validation
    // errors. Keep its retryable failure typed before entering key/storage
    // recovery; arbitrary CredentialSource callbacks are not normalized here.
    let read = || {
        kasumi_transport::credentials::token(
            &kasumi_transport::credentials::FileCredentialSource::new(path)?,
        )
    };
    read().map_err(|_| {
        kasumi_types::Error::new(
            kasumi_types::ErrorCode::Unavailable,
            "installed credential is unavailable",
        )
        .into()
    })
}
/// A configuration, certificate or operator request file, refused if another
/// user owns it or it is writable by anyone but its owner.
pub(crate) fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    kasumi_store::private_files::read_trusted(path, limit)
        .with_context(|| format!("opening {}", path.display()))
}
pub(crate) fn read_private_file(path: &Path, limit: usize) -> Result<Zeroizing<Vec<u8>>> {
    kasumi_store::private_files::read(path, limit)
        .with_context(|| format!("opening private key {}", path.display()))
}

pub fn parse_certificate_pin(value: &str) -> Result<CertificatePin> {
    ensure!(
        value.len() == 64,
        "certificate pin must be a 64-digit SHA-256 hex digest"
    );
    let mut bytes = [0; 32];
    for (i, pair) in value.as_bytes().chunks_exact(2).enumerate() {
        let digit = |byte: u8| {
            (byte as char)
                .to_digit(16)
                .map(|digit| digit as u8)
                .context("invalid certificate pin hex")
        };
        bytes[i] = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    Ok(bytes)
}

#[async_trait::async_trait]
impl tls::TlsHandshakeAudit for SecurityAudit {
    async fn record(&self, event: &tls::TlsHandshakeEvent) -> Result<()> {
        let success = matches!(event.outcome, tls::TlsHandshakeOutcome::Accepted);
        let entry = SecurityEvent {
            kind: if success {
                SecurityEventKind::TransportAuthenticated
            } else {
                SecurityEventKind::TransportDenied
            },
            principal: None,
            tenant: None,
            request_id: event.connection_id.clone(),
            outcome: if success {
                SecurityOutcome::Succeeded
            } else {
                SecurityOutcome::Denied
            },
        };
        let transport = TransportAuditMetadata {
            peer_address: event.peer_address,
            certificate_pin: event.certificate_pin.as_ref().map(format_certificate_pin),
            observed_at_ms: event.timestamp_ms,
        };
        // A client certificate identifies the client: its accept is recorded
        // before the connection is served. A failed handshake, or an accept
        // on a listener that takes no client certificate (MCP), identifies
        // nobody, so repeats from one address are counted.
        if success && transport.certificate_pin.is_some() {
            self.record_transport(entry, Some(transport)).await
        } else {
            self.record_unauthenticated(entry, Some(transport)).await
        }
    }
}

#[async_trait::async_trait]
impl crate::auth::RequestAuditSink for SecurityAudit {
    async fn record(&self, event: crate::auth::RequestAuditEvent) -> kasumi_types::Result<()> {
        use crate::auth::RequestAuditKind as Kind;
        let (kind, outcome) = match event.kind {
            Kind::AuthenticationSucceeded => (
                SecurityEventKind::AuthenticationSucceeded,
                SecurityOutcome::Succeeded,
            ),
            Kind::AuthenticationRepeated { requests } => (
                SecurityEventKind::AuthenticationRepeated { requests },
                SecurityOutcome::Succeeded,
            ),
            Kind::AuthenticationDenied => (
                SecurityEventKind::AuthenticationDenied,
                SecurityOutcome::Denied,
            ),
            Kind::AccessDenied => (SecurityEventKind::AccessDenied, SecurityOutcome::Denied),
            Kind::TenantSealed => (SecurityEventKind::TenantSealed, SecurityOutcome::Denied),
            // Credential issuance outside the bearer's lifetime is key
            // administration, as the stopped-installation recovery is.
            Kind::CredentialRecovery { outcome } => (SecurityEventKind::KeyAdministration, outcome),
        };
        let entry = SecurityEvent {
            kind,
            principal: event.principal,
            tenant: event.tenant,
            request_id: event.request_id,
            outcome,
        };
        // A refusal before any identity was verified names no principal or
        // tenant. Its repeats are counted, so a flood of them cannot fill the
        // audit; every other event is recorded on its own.
        let recorded = if entry.principal.is_none()
            && entry.tenant.is_none()
            && matches!(
                entry.kind,
                SecurityEventKind::AuthenticationDenied | SecurityEventKind::AccessDenied
            ) {
            self.record_unauthenticated(entry, None).await
        } else {
            SecurityAudit::record(self, entry).await
        };
        recorded.map_err(|_| {
            kasumi_types::Error::new(
                kasumi_types::ErrorCode::AuditUnavailable,
                "durable service audit unavailable",
            )
        })
    }
}

fn format_certificate_pin(pin: &CertificatePin) -> String {
    pin.iter().map(|byte| format!("{byte:02x}")).collect()
}

struct OpenedTenant {
    database: Arc<Database>,
    store: Arc<TenantStore>,
    bootstrap: Option<ReplicatedBootstrap>,
}
struct OpenedCustody {
    tenant: String,
    incarnation: String,
    source: kasumi_engine::InstalledRetirementSource,
    store: Arc<kasumi_store::CustodyStore>,
}
struct BoundListener {
    listener: TcpListener,
    tls: kasumi_transport::ReloadableServerConfig,
    router: axum::Router,
}

/// Retain every installed listener's nested inventory separately from its task.
/// Cooperative shutdown and abnormal listener exit both join connections and
/// Hyper stream tasks before releasing the runtime's physical ownership.
pub(crate) struct ServingTasks {
    pub(crate) listeners: JoinSet<Result<()>>,
    maintenance: JoinSet<Result<()>>,
    data_stop: watch::Sender<bool>,
    pub(crate) cluster_stop: watch::Sender<bool>,
    report: kasumi_types::drain::DrainReport,
    failed_tasks: BTreeMap<tokio::task::Id, usize>,
    listener_inventories: Vec<Arc<tls::ListenerInventory>>,
}

impl ServingTasks {
    pub(crate) fn new() -> Self {
        Self {
            listeners: JoinSet::new(),
            maintenance: JoinSet::new(),
            data_stop: watch::channel(false).0,
            cluster_stop: watch::channel(false).0,
            report: Default::default(),
            failed_tasks: BTreeMap::new(),
            listener_inventories: Vec::new(),
        }
    }

    pub(crate) fn spawn_listener(&mut self, listener: tls::ServingListener) {
        // Retain nested connection/HTTP2 inventories before dispatch. Aborting
        // or panicking this listener handle cannot drop those actual owners.
        self.listener_inventories.push(listener.inventory());
        self.listeners.spawn(listener);
    }

    /// Initialization can wait indefinitely for other voters. Keep observing
    /// its required listener while waiting, so a failed listener enters the
    /// same retained cleanup path as a failure after startup. Only pass work
    /// whose cancellation already leaves its owners in the runtime inventory.
    async fn wait_for_startup<T, S>(
        &mut self,
        operation: impl std::future::Future<Output = Result<T>>,
        shutdown: impl std::future::Future<Output = S>,
    ) -> Result<Option<T>> {
        tokio::select! {
            biased;
            _ = shutdown => Ok(None),
            result = self.listeners.join_next(), if !self.listeners.is_empty() => {
                match result {
                    Some(Ok(Err(error))) => Err(error),
                    Some(Err(error)) => Err(error.into()),
                    _ => Err(anyhow::anyhow!("required listener stopped during startup")),
                }
            },
            result = operation => result.map(Some),
        }
    }

    pub(crate) async fn shutdown(&mut self) -> kasumi_types::drain::DrainResult {
        self.data_stop.send_replace(true);
        self.cluster_stop.send_replace(true);
        // Reconciliation may be rebuilding an admitted tenant and own Raft or
        // storage workers. Signal its loop and join the current operation before
        // taking the final generation inventory; cancellation could detach work.
        for (component, tasks) in [
            ("serving maintenance", &mut self.maintenance),
            ("serving listener", &mut self.listeners),
        ] {
            while let Some(result) = tasks.join_next_with_id().await {
                let failed = match result {
                    Ok((_, Ok(()))) => None,
                    Ok((id, Err(error))) => Some((id, error)),
                    Err(error) => Some((error.id(), error.into())),
                };
                if let Some((id, error)) = failed {
                    // Each installed task contributes at most one slot. Keep
                    // the actual outcome before awaiting another task, so a
                    // cancelled drain cannot forget a completed failure.
                    let next = self.failed_tasks.len();
                    let slot = *self.failed_tasks.entry(id).or_insert(next);
                    self.report.record(component, slot, error);
                }
            }
        }
        for inventory in &self.listener_inventories {
            if let Err(failure) = inventory.drain().await {
                self.report.merge(&failure);
            }
        }
        self.report.complete()
    }
}

// Tasks precede the runtime: its exclusive installation lock outlives every
// listener and maintenance owner even if the composite is unexpectedly dropped.
struct NodeServing {
    tasks: ServingTasks,
    report: kasumi_types::drain::DrainReport,
    runtime: NodeRuntime,
}
impl crate::serving_owner::Owner for NodeServing {
    fn run<'a>(
        &'a mut self,
        shutdown: &'a mut crate::serving_owner::Shutdown,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(self.runtime.serve_owned(&mut self.tasks, shutdown))
    }
    fn close(
        &mut self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = kasumi_types::drain::DrainResult> + Send + '_>,
    > {
        Box::pin(async move {
            // A queued reconciliation must not start rebuilding a tenant while
            // shutdown joins maintenance. Already admitted recovery still owns
            // its management guard and is joined to its terminal outcome.
            self.runtime.seal_database_admission();
            self.runtime
                .telemetry
                .set_lifecycle(crate::observability::Lifecycle::Draining);
            #[cfg(test)]
            crate::startup_preparation::failure_checkpoint(self.runtime.config.database_id).await;
            let mut retained = None;
            crate::runtime_drain::observe(
                &mut self.report,
                &mut retained,
                self.tasks.shutdown().await,
            );
            // The runtime owns the physical databases. Listener tasks must
            // actually drain before those databases may release their files.
            if retained.is_none() {
                #[cfg(test)]
                crate::startup_preparation::PausePoint::ServingTasksJoined(
                    self.runtime.config.database_id,
                )
                .checkpoint()
                .await;
                crate::runtime_drain::observe(
                    &mut self.report,
                    &mut retained,
                    self.runtime.shutdown().await,
                );
            }
            self.report.outcome(retained)
        })
    }
}

#[cfg(test)]
#[path = "serving_task_drain_tests.rs"]
mod serving_task_drain_tests;

pub struct NodeRuntime {
    serving_registration: Option<crate::serving_owner::Registration>,
    startup_drain: kasumi_types::drain::DrainReport,
    telemetry: Arc<crate::observability::Telemetry>,
    config: RuntimeConfig,
    signer_verifier: Option<Arc<crate::signer_runtime::InstalledSignerVerifier>>,
    authority_trusts: BTreeMap<String, kasumi_serving::AuthorityTrust>,
    serving_leases: Vec<Arc<crate::serving_runtime::RuntimeLease>>,
    registry: DatabaseRegistry,
    tenants: Vec<OpenedTenant>,
    custody_sources: Vec<OpenedCustody>,
    unavailable_sources: BTreeMap<String, String>,
    // The hosted Control group; a data-only node has none and reaches its
    // dedicated Control through `remote_control` instead.
    control: Option<OpenedTenant>,
    remote_control: Option<Arc<crate::remote_control::RemoteControl>>,
    audit: Arc<SecurityAudit>,
    data_listeners: Vec<BoundListener>,
    cluster_listener: Option<BoundListener>,
    cluster: Option<Arc<ClusterNetwork>>,
    local_certificate_pin: CertificatePin,
    closed: bool,
    stopping_audit_started: bool,
    stopping_audit_observed: bool,
    // Complete closure reports of superseded databases that the node census
    // repeated. They stay recognized when shutdown is cancelled and retried
    // after a caller dropped that database; the census keeps the same issues.
    census_reported: Vec<kasumi_types::drain::DrainFailure>,
    administration: Option<Arc<crate::administration::Administration>>,
    original_recoveries:
        Option<crate::administration::original_serving_runtime::OriginalRecoveries>,
    target_recovery: Option<Arc<crate::target_runtime::TargetRecoveryRuntime>>,
    shutdown_runtime: tokio::runtime::Handle,
    tls_reload: Option<crate::tls_reload::RuntimeTlsReload>,
    // Scope-owned cached stores observed during startup, including custody probes.
    startup_stores: Vec<Arc<TenantStore>>,
    owned_nodes: Vec<NodeStore>,
    #[cfg(test)]
    audit_release_gate: Arc<tokio::sync::Mutex<Option<crate::rpc::AuditReleaseGate>>>,
    // The installation lock outlives every retained resource-bearing field.
    _standalone_owner: Option<Arc<crate::standalone::InstalledStandaloneOwner>>,
}

impl NodeRuntime {
    pub fn tls_reload_handle(&self) -> Result<crate::tls_reload::RuntimeTlsReload> {
        self.tls_reload
            .clone()
            .context("listener TLS reload is not initialized")
    }

    pub async fn open(config: RuntimeConfig) -> Result<Self> {
        Self::open_using(config, file_secret).await
    }

    /// Explicit per-process scheduling opt-in. The ordinary open keeps the
    /// installed default. No RuntimeConfig or persisted schema is extended.
    pub async fn open_with_storage_maintenance(
        config: RuntimeConfig,
        policy: kasumi_store::MaintenancePolicy,
    ) -> Result<Self> {
        policy.validate()?;
        config.validate()?;
        let storage = crate::runtime_memory::RuntimeStorage::installed(&config.admission)?;
        Self::open_using_storage_policy(config, file_secret, storage, Some(policy)).await
    }

    async fn open_using(
        config: RuntimeConfig,
        credential: impl Fn(&str) -> Result<Zeroizing<String>> + Send + Sync + 'static,
    ) -> Result<Self> {
        config.validate()?;
        let storage = crate::runtime_memory::RuntimeStorage::installed(&config.admission)?;
        Self::open_using_storage(config, credential, storage).await
    }

    pub(crate) async fn open_using_storage(
        config: RuntimeConfig,
        credential: impl Fn(&str) -> Result<Zeroizing<String>> + Send + Sync + 'static,
        storage: crate::runtime_memory::RuntimeStorage,
    ) -> Result<Self> {
        Self::open_using_storage_policy(config, credential, storage, None).await
    }

    async fn open_using_storage_policy(
        config: RuntimeConfig,
        credential: impl Fn(&str) -> Result<Zeroizing<String>> + Send + Sync + 'static,
        storage: crate::runtime_memory::RuntimeStorage,
        maintenance: Option<kasumi_store::MaintenancePolicy>,
    ) -> Result<Self> {
        if let Some(policy) = maintenance {
            policy.validate()?;
        }
        storage.require_policy(&config.admission)?;
        crate::startup_owner::open(
            crate::startup_owner::Kind::Data,
            Self::open_owned(
                config,
                Arc::new(credential),
                storage,
                maintenance,
                #[cfg(test)]
                None,
            ),
        )
        .await
    }

    /// Supply one fixture-owned native clock to credential issuance and every
    /// authenticated elapsed proof. Production construction always uses the
    /// process-wide system clock; no global override or wall-time sleeps apply.
    #[cfg(test)]
    pub(crate) async fn open_using_storage_with_auth_clock(
        config: RuntimeConfig,
        credential: impl Fn(&str) -> Result<Zeroizing<String>> + Send + Sync + 'static,
        storage: crate::runtime_memory::RuntimeStorage,
        clock: Arc<kasumi_clock::EpochClock>,
    ) -> Result<Self> {
        storage.require_policy(&config.admission)?;
        crate::startup_owner::open(
            crate::startup_owner::Kind::Data,
            Self::open_owned(config, Arc::new(credential), storage, None, Some(clock)),
        )
        .await
    }

    /// Join cancelled/incomplete opens after stopping new startup admission.
    /// Runtimes already handed to their callers retain their ordinary ownership.
    /// A binary's exit joins this registry with every other one through
    /// `process_drain::finish`.
    pub async fn drain_startups() -> Result<()> {
        crate::startup_owner::drain(crate::startup_owner::Kind::Data).await
    }

    #[allow(
        clippy::result_large_err,
        reason = "the native constructor returns whole inline custody into the same preadmitted inventory before any foreign marker; boxing the error would allocate outside that boundary"
    )]
    async fn open_owned(
        config: RuntimeConfig,
        credential: crate::serving_runtime::CredentialSource,
        storage: crate::runtime_memory::RuntimeStorage,
        maintenance: Option<kasumi_store::MaintenancePolicy>,
        #[cfg(test)] auth_clock: Option<Arc<kasumi_clock::EpochClock>>,
    ) -> Result<Self> {
        let mut pending = crate::startup_resources::Resources::default();
        let mut retained_runtime: Option<Self> = None;
        let outcome = crate::startup_preparation::capture("data runtime", async {
        config.validate()?;
        let admission = storage.facade(&config.admission)?;
        crate::startup_progress::effective_admission(
            &admission.snapshot(),
            config.admission.high_water_bytes.is_some(),
        );
        pending.owned_admissions.push(admission.clone());
        pending.original_recoveries = Some(crate::administration::original_serving_runtime::OriginalRecoveries::new(&admission, crate::administration::OriginalRecoveryParticipants::configured(&config))?);
        pending.signer_original_recoveries = config.signer_verifier.as_ref()
            .map(|verifier| verifier.node_start_inventory(&admission)).transpose()?;
        crate::startup_progress::phase("counting persistent files", "");
        let persistent_disk = crate::persistent_disk::open(&config.persistent_disk, &storage)?;
        pending.standalone_owner = crate::standalone::claim(&config, &persistent_disk)?;
        let scratch_disk = storage.open_scratch(&config.scratch_disk)?;
        crate::startup_progress::storage_placement(
            &config.persistent_disk,
            &persistent_disk.snapshot(),
            &scratch_disk.snapshot(),
            same_filesystem(&config.database_path, &config.scratch_disk.directory),
        );
        let signer_verifier = if let Some(verifier) = &config.signer_verifier {
            let mut domains = BTreeMap::new();
            for authority in config.serving_authorities.values() {
                for partition in authority.manifest.partitions.keys() {
                    let domain = authority.manifest.signing_domain(*partition)?;
                    domains.insert(domain.digest()?, domain);
                }
            }
            Some(
                verifier
                    .open(domains, credential.clone(), persistent_disk.clone(), scratch_disk.clone(), admission.clone(), pending.signer_original_recoveries.as_ref().expect("same preinstalled signer original inventory"))
                    .await?,
            )
        } else {
            None
        };
        if let Some(verifier) = &signer_verifier { pending.verifiers.push(verifier.clone()); }
        let authority_trusts = config
            .serving_authorities
            .iter()
            .map(|(alias, configured)| {
                Ok((
                    alias.clone(),
                    signer_verifier
                        .as_ref()
                        .context("local signer verifier absent")?
                        .trust(configured.manifest.clone())?,
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let lifecycle_signer = config
            .control
            .as_ref()
            .and_then(|control| control.lifecycle.as_ref())
            .map(|settings| settings.signer())
            .transpose()?;
        #[cfg(test)]
        let auth = match &auth_clock {
            Some(clock) => Authenticator::with_test_clock(config.auth.clone(), clock.clone()),
            None => Authenticator::new(config.auth.clone()),
        }?;
        #[cfg(not(test))]
        let auth = Authenticator::new(config.auth.clone())?;
        // MCP verifies its own audience, never a native token's.
        #[cfg(test)]
        let mcp_auth = match &auth_clock {
            Some(clock) => Authenticator::mcp_with_test_clock(config.auth.clone(), clock.clone()),
            None => Authenticator::mcp(config.auth.clone()),
        }?;
        #[cfg(not(test))]
        let mcp_auth = Authenticator::mcp(config.auth.clone())?;
        let auth = auth.on_node(&admission)?;
        let mcp_auth = mcp_auth.on_node(&admission)?;
        let registry = DatabaseRegistry::default();
        registry.set_approved_nodes(
            config
                .replication
                .as_ref()
                .map(|r| r.peers.iter().map(|p| p.node_id).collect())
                .unwrap_or_else(|| BTreeSet::from([1])),
        )?;
        let destinations = crate::backup_destination_installation::open_destinations(
            &config.backup_destinations,
            persistent_disk.clone(),
            pending.standalone_owner.as_deref(),
            signer_verifier.as_deref(),
        )?;
        // Validate all TLS/credential material and bind all sockets before a
        // durable bootstrap can be created. No listener serves until `serve`.
        let mcp_identity = config.mcp.tls.load()?;
        let local_certificate_pin = mcp_identity.certificate_pin();
        let mcp_tls = kasumi_transport::ReloadableServerConfig::new(
            kasumi_transport::server_config(&mcp_identity, ClientAuthentication::OAuth)?,
        );
        let native_tls = kasumi_transport::ReloadableServerConfig::new(config.native.load()?);
        let admin_tls = kasumi_transport::ReloadableServerConfig::new(config.admin.load()?);
        let control_providers = config
            .control
            .as_ref()
            .map(|control| {
                Ok::<_, anyhow::Error>((
                    control.keys.provider(credential.clone())?,
                    control.custody_keys.provider(credential.clone())?,
                ))
            })
            .transpose()?;
        // Installed routes only; the first observation waits for serving.
        let remote_control = config
            .remote_control
            .as_ref()
            .map(|remote| crate::remote_control::RemoteControl::open(remote, admission.clone()))
            .transpose()?;
        let security_provider = config.security_audit.keys.provider(credential.clone())?;
        let mcp_socket = TcpListener::bind(config.mcp.listen).await?;
        let native_socket = TcpListener::bind(config.native.listen).await?;
        let admin_socket = TcpListener::bind(config.admin.listen).await?;
        let (cluster, cluster_listener) = if let Some(replication) = &config.replication {
            let identity = replication.listener.tls.load()?;
            let ca = read_bounded(&replication.listener.client_ca, MAX_PEM_BYTES)?;
            let peers = replication
                .peers
                .iter()
                .map(|peer| {
                    Ok(PeerConfig {
                        node_id: peer.node_id,
                        endpoint: peer.endpoint.clone(),
                        certificate_pins: peer
                            .certificate_pins
                            .iter()
                            .map(|pin| parse_certificate_pin(pin))
                            .collect::<Result<_>>()?,
                    })
                })
                .collect::<Result<_>>()?;
            let network = ClusterNetwork::new(
                replication.node_id,
                &identity,
                &ca,
                peers,
                PeerLimits::default(),
            )?;
            let listener = BoundListener {
                listener: TcpListener::bind(replication.listener.listen).await?,
                tls: network.server_tls().into(),
                router: network.router(),
            };
            (Some(network), Some(listener))
        } else {
            (None, None)
        };
        crate::startup_progress::phase("opening the node database", "");
        let node = {
            let mut constructor = pending.original_recoveries.as_ref()
                .expect("same installed original startup inventory").claim(0).await;
            constructor.begin_node().map_err(|observed| observed.foreign_error())?.run_node(|| NodeStore::open_existing(
                &config.database_path, config.database_id,
                persistent_disk.clone(), scratch_disk.clone(), persistent_disk.native_storage_config().shared_node(),
            )).map_err(|observed| observed.foreign_error())?
        };
        pending.owned_nodes.push(node.clone());
        // Before any client can hold a selection: snapshot leases and cursors
        // never take the pins writes, applies, the audit, Control and
        // activation need. Set before the maintenance policy, whose status
        // publication then reports it.
        let reserve = crate::standalone_capacity::configured_pin_reserve(&config);
        let ruled = crate::standalone_capacity::ruled_pin_reserve(&config);
        if ruled > reserve {
            crate::logging::snapshot_pin_reserve_capped(config.tenants.len(), ruled, reserve);
        }
        node.reserve_snapshot_pins(reserve)?;
        if let Some(policy) = maintenance { node.configure_storage_maintenance(policy)?; }
        node.prepare_cache_warming().await?;
        let security_store = TenantStore::open_existing(
            node.clone(),
            SECURITY_TENANT.into(),
            security_provider,
            kasumi_store::StorageAccess::security_audit(),
        )
        .await?;
        pending.stores.push(security_store.clone());
        #[cfg(test)]
        crate::startup_preparation::checkpoint(config.database_id, "data-security");
        if config.mode == DeploymentMode::Standalone
            && let Err(error) = crate::local_recovery::require_runtime_ready(&security_store)
        {
            return Err(error);
        }
        if crate::node_enrollment::required(&config) {
            crate::node_enrollment::require_complete(
                &security_store,
                config.database_id,
                crate::node_enrollment::Kind::Data,
            )?;
            crate::node_enrollment::require_control_placement(&security_store, &config)?;
        }
        let enrollment_required = crate::node_enrollment::required(&config);
        let selected_tenants = config.tenants.iter().map(|tenant| {
            let installed = if enrollment_required {
                crate::node_enrollment::tenant_record(&security_store, &tenant.tenant)?.is_some_and(|record| record.stage == crate::node_enrollment::Stage::Prepared)
            } else {
                TenantStorageSet::catalogs_installed(&node, &tenant.tenant)?
            };
            Ok(installed.then_some(tenant))
        }).collect::<Result<Vec<_>>>()?.into_iter().flatten().collect::<Vec<_>>();
        config.validate_selected_key_domains(&selected_tenants)?;
        let audit = config
            .security_audit
            .open_with(security_store, admission.clone(), credential.clone())?;
        pending.audits.push(audit.clone());
        auth.install_audit(audit.clone())?;
        mcp_auth.install_audit(audit.clone())?;
        if let crate::auth::AuthKeySource::Local { signer_file } = &config.auth.source {
            #[cfg(test)]
            let credentials = match &auth_clock {
                Some(clock) => crate::local_auth::LocalCredentials::with_test_clock(
                    audit.store().clone(),
                    signer_file.clone(),
                    config.auth.issuer.clone(),
                    config.auth.audience.clone(),
                    clock.clone(),
                ),
                None => crate::local_auth::LocalCredentials::open(
                    audit.store().clone(),
                    signer_file.clone(),
                    config.auth.issuer.clone(),
                    config.auth.audience.clone(),
                ),
            }?;
            #[cfg(not(test))]
            let credentials = crate::local_auth::LocalCredentials::open(
                audit.store().clone(),
                signer_file.clone(),
                config.auth.issuer.clone(),
                config.auth.audience.clone(),
            )?;
            let credentials = credentials.with_mcp_audience(config.auth.mcp_audience.clone())?;
            auth.install_local_credentials(credentials.clone())?;
            mcp_auth.install_local_credentials(credentials)?;
        }
        let signer_catalog = signer_verifier.as_ref().map(|verifier| verifier.key_inventory(&authority_trusts)).transpose()?;
        if let Some(cluster) = &cluster {
            cluster.install_audit(audit.clone())?;
            if let Some(catalog) = &signer_catalog {
                cluster.install_signer_catalog(catalog.clone())?;
            }
        }
        let control = match control_providers {
            None => None,
            Some((control_provider, control_custody_provider)) => {
                crate::startup_progress::phase("opening the control group", "");
                let hosted = config.hosted_control()?;
                let control_stores = TenantStorageSet::open_existing(
                    node.clone(),
                    CONTROL_TENANT.into(),
                    control_provider,
                    control_custody_provider,
                    kasumi_store::StorageAccess::node_control(),
                )
                .await?;
                pending.stores.push(control_stores.application().clone());
                pending.stores.push(control_stores.custody().store().clone());
                let expected_fingerprint = if config.mode == DeploymentMode::Replicated {
                    let enrolled = crate::node_enrollment::tenant_record(audit.store(), CONTROL_TENANT)?
                        .context("Control enrollment receipt is missing")?;
                    Some(enrolled.bootstrap_sha256.context("Control enrollment fingerprint is missing")?)
                } else {
                    None
                };
                let mut constructor_seat = pending.original_recoveries.as_ref().expect("installed original inventory").claim(0).await;
                Some(
                    Self::open_database(
                        &config,
                        credential.clone(),
                        control_stores,
                        hosted.initial_policy.clone(),
                        hosted.initial_limits.clone(),
                        hosted.incarnation.as_deref(),
                        expected_fingerprint.as_deref(),
                        cluster.as_ref(),
                        audit.clone(),
                        &mut pending.databases,
                        &mut constructor_seat,
                    )
                    .await?,
                )
            }
        };
        if let (Some(control), Some(catalog)) = (&control, &signer_catalog) {
            control.database.install_member_signer_key_inventory(catalog)?;
        }
        if let Some(owner) = &control
            && config.control.as_ref().is_some_and(|hosted| hosted.remote_data.is_some()
                && hosted.catalog_sources.as_ref().is_some_and(|sources| sources.target_journals))
            && config.target_recovery.is_none()
        {
            owner.database.install_target_journal_exclusion(
                crate::node_enrollment::target_journal_exclusion(config.database_id, &admission),
            )?;
        }
        let serving_registration = crate::serving_owner::Registration::reserve(config.database_id, audit.admission())?;
        retained_runtime = Some(Self {
            serving_registration: Some(serving_registration),
            telemetry: crate::observability::Telemetry::new(),
            _standalone_owner: None,
            owned_nodes: pending.owned_nodes.clone(),
            startup_stores: pending.stores.iter().filter(|store| store.tenant() != SECURITY_TENANT).cloned().collect(),
            config: config.clone(),
            signer_verifier,
            authority_trusts,
            serving_leases: Vec::new(),
            registry: registry.clone(),
            tenants: Vec::new(),
            custody_sources: Vec::new(),
            unavailable_sources: BTreeMap::new(),
            control,
            remote_control: remote_control.clone(),
            audit,
            data_listeners: Vec::new(),
            cluster_listener,
            cluster,
            local_certificate_pin,
            closed: false,
            stopping_audit_started: false,
            stopping_audit_observed: false,
            census_reported: Vec::new(),
            startup_drain: Default::default(),
            #[cfg(test)]
            audit_release_gate: Arc::new(tokio::sync::Mutex::new(None)),
            administration: None,
            original_recoveries: pending.original_recoveries.take(),
            target_recovery: None,
            shutdown_runtime: tokio::runtime::Handle::current(),
            tls_reload: None,
        });
        let runtime = retained_runtime.as_mut().expect("runtime owner just retained");
        #[cfg(test)]
        crate::startup_preparation::checkpoint(config.database_id, "data-runtime");
        let result = async {
            let mut active_recoveries = BTreeMap::new();
            let mut managed = runtime.control.iter().map(|control| crate::administration::ManagedTenant {
                database: control.database.clone(),
                store: control.store.clone(),
                bootstrap: control.bootstrap.clone(),
                lease: None,
            }).collect::<Vec<_>>();
            for (tenant_index, configured_tenant) in config.tenants.iter().enumerate() {
                if !selected_tenants.iter().any(|tenant| tenant.tenant == configured_tenant.tenant) {
                    // A remote route is checked when its topology is verified;
                    // reconciliation never installs a tenant without an owner.
                    if let Some(control) = &runtime.control {
                        let selection = kasumi_engine::control::ControlPlane::select_local(&control.database)?;
                        if let Some(current) = selection.decode_topology()? {
                            ensure!(!current.topology.tenants.contains_key(&configured_tenant.tenant), "routed tenant has no completed local catalog or enrollment");
                        }
                    }
                    // Configuration may stage a tenant, but cannot make an
                    // absent installation eligible for provider or grant work.
                    continue;
                }
                crate::startup_progress::phase(
                    "opening tenant",
                    &format!("{} ({}/{})", configured_tenant.tenant, tenant_index + 1, config.tenants.len()),
                );
                if enrollment_required {
                    let enrolled = crate::node_enrollment::tenant_record(runtime.audit.store(), &configured_tenant.tenant)?.context("completed tenant enrollment disappeared during startup")?;
                    ensure!(enrolled.stage == crate::node_enrollment::Stage::Prepared, "completed tenant enrollment changed during startup");
                    ensure!(configured_tenant.incarnation.as_deref().map(uuid::Uuid::parse_str).transpose()? == Some(enrolled.incarnation), "configured enrolled tenant incarnation differs");
                }
                let active = if config.mode == DeploymentMode::Standalone {
                    crate::local_recovery::active_generation(&config, runtime.audit.store(), &configured_tenant.tenant)?
                } else { None };
                let mut tenant = configured_tenant.clone();
                let tenant_node = match &active {
                    Some(active) => {
                        tenant.incarnation = Some(active.incarnation.to_string());
                        let native_id = active.database_id(&config, &tenant.tenant)?;
                        let mut constructor = runtime.original_recoveries.as_ref()
                            .expect("same installed original startup inventory").claim(tenant_index + 1).await;
                        constructor.begin_node().map_err(|observed| observed.foreign_error())?.run_node(|| NodeStore::open_existing(
                            active.directory.join("node.kv"), native_id,
                            persistent_disk.clone(), scratch_disk.clone(), persistent_disk.native_storage_config(),
                        )).map_err(|observed| observed.foreign_error())?
                    }
                    None => node.clone(),
                };
                if active.is_some() {
                    pending.owned_nodes.push(tenant_node.clone());
                    runtime.owned_nodes.push(tenant_node.clone());
                    if let Some(policy) = maintenance { tenant_node.configure_storage_maintenance(policy)?; }
                    tenant_node.prepare_cache_warming().await?;
                    #[cfg(test)]
                    crate::startup_preparation::checkpoint(config.database_id, "data-active-node");
                }
                let custody_provider = tenant.custody_keys.provider(credential.clone())?;
                if kasumi_store::CustodyStore::catalog_installed(&tenant_node, &tenant.tenant)? {
                    let custody_store = kasumi_store::CustodyStore::open(tenant_node.clone(), tenant.tenant.clone(), custody_provider.clone()).await?;
                    runtime.startup_stores.push(custody_store.store().clone());
                    if let Some(control) = kasumi_raft::ControlLog::installed(custody_store.clone())? {
                        let incarnation = control.group().strip_prefix(&format!("{}/", tenant.tenant)).context("installed source group differs")?.to_owned();
                        if let Some(expected) = &tenant.incarnation { ensure!(*expected == incarnation, "configured source incarnation differs"); }
                        let recovery_owner = runtime.control.as_ref().map(|control| control.database.clone());
                        let mut recovery_seat = runtime.original_recoveries.as_ref().expect("installed original recovery inventory").claim(tenant_index + 1).await;
                        let recovery_custody = custody_store.clone();
                        let recovered = recovery_seat.run_snapshot(async move {
                            tokio::task::spawn_blocking(move || {
                                recover_original_retirement(recovery_owner.as_deref(), &control, &recovery_custody)
                            }).await?.map_err(kasumi_engine::SnapshotFailure::from)
                        }).await;
                        if !matches!(recovered, Ok(false)) {
                            let source = if recovered.is_ok() {
                                match recovery_seat.run_retired(open_retired_source(&config, custody_store.clone(), runtime.cluster.as_ref(), runtime.audit.clone(), admission.clone())).await {
                                    Ok(custody) => kasumi_engine::InstalledRetirementSource::RetiredCustody(custody),
                                    Err(_) => kasumi_engine::InstalledRetirementSource::RecoveringControl { tenant: tenant.tenant.clone(), source_incarnation: incarnation.clone() },
                                }
                            } else { kasumi_engine::InstalledRetirementSource::RecoveringControl { tenant: tenant.tenant.clone(), source_incarnation: incarnation.clone() } };
                            runtime.custody_sources.push(OpenedCustody { tenant: tenant.tenant.clone(), incarnation, source: source.clone(), store: custody_store });
                            registry.install_retirement_source(source)?;
                            continue;
                        }
                    }
                }
                let incarnation = match &tenant.serving {
                    crate::serving_runtime::TenantServingConfig::Standalone { .. } => uuid::Uuid::parse_str(tenant.incarnation.as_deref().context("installed standalone incarnation is required")?)?,
                    crate::serving_runtime::TenantServingConfig::Independent { .. } => uuid::Uuid::parse_str(tenant.incarnation.as_deref().context("installed incarnation is required")?)?,
                    #[cfg(any(test, feature = "test-utils"))]
                    crate::serving_runtime::TenantServingConfig::LocalFixture => tenant.incarnation.as_deref().map(uuid::Uuid::parse_str).transpose()?.unwrap_or_else(uuid::Uuid::new_v4),
                };
                let access = crate::serving_runtime::acquire_tenant_access(&config, &runtime.authority_trusts, credential.clone(), &tenant.tenant, incarnation, kasumi_serving::LeasePurpose::Serving).await;
                let (storage_access, lease) = match access {
                    Ok(access) => access,
                    Err(_) => {
                        registry.install_retirement_source(kasumi_engine::InstalledRetirementSource::RecoveringControl { tenant: tenant.tenant.clone(), source_incarnation: incarnation.to_string() })?;
                        runtime.unavailable_sources.insert(tenant.tenant.clone(), incarnation.to_string());
                        continue;
                    }
                };
                if let Some(lease) = &lease {
                    // Retain even a partially opened tenant's worker until the
                    // runtime's error/shutdown path drains its actual owner.
                    runtime.serving_leases.push(lease.clone());
                }
                // The application provider is constructed only after the closed
                // control route is excluded and an issuer capability is live.
                let provider = tenant.keys.provider(credential.clone())?;
                let stores = TenantStorageSet::open_existing(tenant_node.clone(), tenant.tenant.clone(),
                    provider.clone(), custody_provider.clone(), storage_access).await?;
                runtime.startup_stores.push(stores.application().clone());
                runtime.startup_stores.push(stores.custody().store().clone());
                let expected_fingerprint = if crate::node_enrollment::required(&config) && active.is_none() {
                    let enrolled = crate::node_enrollment::tenant_record(runtime.audit.store(), &tenant.tenant)?.context("enrollment disappeared during startup")?;
                    if config.mode == DeploymentMode::Replicated {
                        Some(enrolled.bootstrap_sha256.context("enrollment fingerprint is missing")?)
                    } else {
                        ensure!(enrolled.bootstrap_sha256.as_ref() == Some(&persisted_bootstrap_fingerprint(stores.application())?),
                            "installed bootstrap differs from its enrollment receipt");
                        None
                    }
                } else {
                    None
                };
                let mut constructor_seat = runtime.original_recoveries.as_ref().expect("same installed original inventory").claim(tenant_index + 1).await;
                let opened = Self::open_database(
                    &config,
                    credential.clone(),
                    stores,
                    tenant.initial_policy.clone(),
                    tenant.initial_limits.clone(),
                    tenant.incarnation.as_deref(),
                    expected_fingerprint.as_deref(),
                    runtime.cluster.as_ref(),
                    runtime.audit.clone(),
                    &mut pending.databases,
                    &mut constructor_seat,
                )
                .await?;
                if let Some(active) = active {
                    let generation = opened.database.engine().generation()?;
                    if generation.restored_from().as_ref() != Some(&active.checkpoint) || generation.pending_restore().is_some() {
                        anyhow::bail!("active standalone generation is incomplete or differs from its committed checkpoint");
                    }
                    ensure!(active_recoveries.insert(active.operation_id, Arc::downgrade(opened.database.stores())).is_none(),
                        "standalone recovery operation owns more than one active generation");
                }
                managed.push(crate::administration::ManagedTenant {
                    database: opened.database.clone(),
                    store: opened.store.clone(),
                    bootstrap: opened.bootstrap.clone(),
                    lease,
                });
                // Strict read auditing turns every read into a durable Raft
                // entry, which sets the snapshot cadence; show it per tenant.
                let detail = match opened.database.engine().generation() {
                    Ok(generation) => format!(
                        "{} ({} documents, strict read audit {})",
                        tenant.tenant,
                        generation.document_count(),
                        if generation.policy().strict_read_audit { "on" } else { "off" }
                    ),
                    Err(_) => tenant.tenant.clone(),
                };
                crate::startup_progress::phase("opened tenant", &detail);
                runtime.tenants.push(opened);
            }
            if let (Some(owner), Some(control)) = (&pending.standalone_owner, &runtime.control) {
                let applications = runtime.tenants.iter().map(|tenant| (tenant.store.tenant().to_owned(), Arc::downgrade(&tenant.database))).collect();
                crate::local_recovery::inventory::install(&config, owner, &runtime.audit, &control.database, applications, active_recoveries)?;
            }
            if config.target_recovery.is_some() {
                runtime.target_recovery=Some(crate::target_runtime::TargetRecoveryRuntime::open(config.clone(),runtime.authority_trusts.clone(),credential.clone(),admission.clone(),runtime.audit.clone(),runtime.cluster.clone().context("target requires installed cluster")?,destinations.clone(),registry.clone(),runtime.original_recoveries.as_ref().expect("same installed original inventory")).await?);
            }
            if let (Some(remote), Some(target), Some(cluster)) =
                (&config.remote_control, &runtime.target_recovery, &runtime.cluster)
                && let Some(grant) = &remote.catalog_reader
                && grant.target_journals
            {
                cluster.install_data_journals(crate::data_member_catalog::DataTargetJournals {
                    root: remote.root.clone(),
                    grant: grant.clone(),
                    runtime: Arc::downgrade(target),
                })?;
            }
            if let (Some(control), Some(target)) = (&runtime.control, &runtime.target_recovery) {
                target.install_key_inventory(&control.database)?;
            }
            let administration = crate::administration::Administration::new(
                config.clone(),
                runtime.authority_trusts.clone(),
                node.clone(),
                registry.clone(),
                match (&runtime.control, &runtime.remote_control) {
                    (Some(control), _) => crate::administration::ControlAccess::Local(control.database.clone()),
                    (None, Some(remote)) => crate::administration::ControlAccess::Remote(remote.clone()),
                    (None, None) => anyhow::bail!("node has no Control placement"),
                },
                runtime.audit.clone(),
                runtime.cluster.clone(),
                managed,
                destinations,
                admission.clone(),
                credential.clone(),
                runtime.original_recoveries.as_ref().expect("same installed original recovery inventory").clone(),
            )?;
            runtime.administration = Some(administration.clone());
            if let Some(network) = &runtime.cluster {
                let provider: Arc<dyn crate::cluster::EnrollmentReadinessProvider> =
                    administration.clone();
                network.install_enrollment_readiness(Arc::downgrade(&provider))?;
            }
            let mcp = crate::mcp::router(
                config.mcp.protocol.clone(),
                registry.clone(),
                mcp_auth.clone(),
                admission.clone(),
            )?;
            // Native bearers are verified, and bodies admitted, before decoding.
            let request_admission = axum::middleware::from_fn_with_state(
                crate::request_admission::RequestAdmission::native(admission.clone(), auth.clone()),
                crate::request_admission::admit,
            );
            let native = tonic::service::Routes::new(
                native_data_service(registry.clone(), auth.clone()),
            )
            .into_axum_router()
            .layer(request_admission.clone());
            let mut native_admin = NativeAdmin::new(registry.clone(), auth.clone(), runtime.original_recoveries.take().expect("same prepaid RPC inventory")).with_management(administration.clone()).with_telemetry(runtime.telemetry.clone());
            // Control signer maintenance publishes into a hosted Control group.
            if let (Some(verifier), Some(control)) = (&runtime.signer_verifier, &runtime.control) {
                let signer = crate::control_signer_runtime::ControlSignerRuntime::new(
                    config.replication.as_ref().context("remote signer requires installed replication")?.node_id,
                    control.database.clone(), verifier.clone(), config.serving_authorities.clone(),
                    runtime.authority_trusts.clone(), config.admin.tls.clone(), credential.clone(),
                )?;
                let reader: Arc<dyn kasumi_engine::AuthoritySignerKeyInventory> = signer.clone();
                control.database.install_authority_signer_key_inventory(Arc::downgrade(&reader))?;
                native_admin = native_admin.with_control_signer(signer);
            }
            #[cfg(test)]
            { runtime.audit_release_gate = native_admin.audit_release_gate(); }
            let mut admin = tonic::service::Routes::new(native_admin.service());
            if let Some(signer) = lifecycle_signer {
                // Only a hosted Control installs a lifecycle signer.
                let control = runtime.control.as_ref().context("lifecycle signer requires a hosted Control group")?.database.clone();
                let mut lifecycle_rpc = crate::rpc::NativeLifecycleControl::new(control.clone(), signer.clone(), auth.clone())?;
                if config.hosted_control()?.lifecycle.as_ref().is_some_and(|lifecycle| lifecycle.recovery.is_some()) {
                    let coordinator = crate::recovery_runtime::ControlRecoveryCoordinator::new(&config, control.clone(), signer.clone(), runtime.authority_trusts.clone())?;
                    let writer_network:Arc<dyn kasumi_engine::TargetWriterNetwork>=coordinator.clone();
                    control.install_target_writer_network(Arc::downgrade(&writer_network))?;
                    lifecycle_rpc = lifecycle_rpc.with_writer_callbacks(coordinator.clone());
                    admin = admin.add_service(crate::rpc::NativeRecoveryControl::new(coordinator, auth.clone()).service());
                }
                admin = admin.add_service(lifecycle_rpc.service());
            }
            if let Some(target)=&runtime.target_recovery {admin=admin.add_service(crate::rpc::NativeTargetRecovery::new(target.clone(),auth.clone()).service());}
            let admin = admin.into_axum_router().layer(request_admission).merge(crate::observability::router(auth.clone(), administration, runtime.telemetry.clone()));
            runtime.tls_reload = Some(crate::tls_reload::RuntimeTlsReload::new(
                vec![
                    (crate::tls_reload::ListenerSource::OAuth(config.mcp.tls.clone()), mcp_tls.clone()),
                    (crate::tls_reload::ListenerSource::Mutual(config.native.clone()), native_tls.clone()),
                    (crate::tls_reload::ListenerSource::Mutual(config.admin.clone()), admin_tls.clone()),
                ],
                match (&config.replication, &runtime.control) {
                    (None, Some(control)) => Some((control.database.clone(), configured_control_context(config.hosted_control()?)?)),
                    _ => None,
                },
                runtime.audit.clone(),
            ));
            runtime.data_listeners = vec![
                BoundListener {
                    listener: mcp_socket,
                    tls: mcp_tls,
                    router: mcp,
                },
                BoundListener {
                    listener: native_socket,
                    tls: native_tls,
                    router: native,
                },
                BoundListener {
                    listener: admin_socket,
                    tls: admin_tls,
                    router: admin,
                },
            ];
            Ok::<_, anyhow::Error>(())
        }
        .await;
        result?;
        Ok(())
        }).await;
        match outcome {
            Ok(()) => {
                let mut runtime = retained_runtime
                    .take()
                    .expect("successful preparation retained its runtime");
                runtime._standalone_owner = pending.standalone_owner.take();
                Ok(runtime)
            }
            Err(mut error) => {
                crate::startup_preparation::record_failure(
                    "data_runtime_prepare",
                    "returned_error",
                    &error,
                );
                #[cfg(test)]
                crate::startup_preparation::failure_checkpoint(config.database_id).await;
                if let Some(runtime) = retained_runtime.as_mut()
                    && let Err(cleanup) = crate::startup_owner::finish(runtime).await
                {
                    error = error.context(cleanup);
                }
                if let Err(cleanup) = crate::startup_owner::finish(&mut pending).await {
                    error = error.context(cleanup);
                }
                Err(error)
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn enrollment_for_test(
        &self,
        tenant: &str,
    ) -> Result<Option<(Uuid, crate::node_enrollment::Stage)>> {
        Ok(
            crate::node_enrollment::tenant_record(self.audit.store(), tenant)?
                .map(|record| (record.incarnation, record.stage)),
        )
    }
    #[cfg(test)]
    pub(crate) fn administration_for_enrollment_test(
        &self,
    ) -> Arc<crate::administration::Administration> {
        self.administration
            .as_ref()
            .expect("installed test Administration")
            .clone()
    }
    #[allow(clippy::too_many_arguments)]
    async fn open_database(
        config: &RuntimeConfig,
        credential: crate::serving_runtime::CredentialSource,
        stores: Arc<TenantStorageSet>,
        policy: Policy,
        limits: Limits,
        installed_incarnation: Option<&str>,
        expected_replicated_fingerprint: Option<&str>,
        cluster: Option<&Arc<ClusterNetwork>>,
        audit: Arc<SecurityAudit>,
        pending_databases: &mut Vec<Arc<Database>>,
        constructor_seat: &mut crate::administration::original_serving_runtime::OriginalRecoveryGuard<'_>,
    ) -> Result<OpenedTenant> {
        let result = constructor_seat
            .run_snapshot_operation(async {
                macro_rules! ensure_result {
                    ($condition:expr, $message:expr) => {
                        if !$condition {
                            return Err(kasumi_engine::SnapshotFailure::from(anyhow::anyhow!(
                                $message
                            )));
                        }
                    };
                }
                let store = stores.application().clone();
                config.install_tenant_archives_with(&store, None, credential)?;
                #[cfg(test)]
                lifecycle_tests::refuse_database_open_for_test(
                    config.database_id,
                    store.tenant(),
                    audit.admission(),
                )?;
                let mut bootstrap = None;
                let database = if config.mode == DeploymentMode::Replicated {
                    let replication = config
                        .replication
                        .as_ref()
                        .context("replication configuration missing")?;
                    let network = cluster.context("cluster transport missing")?;
                    let opened = kasumi_engine::open_existing_replicated(
                        replication.node_id,
                        stores.clone(),
                        uuid::Uuid::parse_str(
                            installed_incarnation
                                .context("installed replicated incarnation is missing")?,
                        )
                        .map_err(anyhow::Error::from)?,
                        network.clone(),
                        kasumi_raft::server_config(),
                        audit,
                    )
                    .await?;
                    pending_databases.push(opened.database.clone());
                    let fingerprint =
                        opened_replicated_bootstrap_fingerprint(store.tenant(), &opened)?;
                    if let Some(expected) = expected_replicated_fingerprint {
                        ensure_result!(
                            fingerprint == expected,
                            "installed bootstrap differs from its enrollment receipt"
                        );
                    }
                    #[cfg(test)]
                    crate::startup_preparation::checkpoint(config.database_id, "data-database");
                    let group = format!("{}/{}", store.tenant(), opened.bootstrap.incarnation);
                    let bootstrap_store = store.clone();
                    network.register_database_group(
                        group,
                        &opened.database,
                        replication.peers.iter().map(|peer| peer.node_id).collect(),
                        fingerprint,
                        Arc::new(move || bootstrap_store.check_access()),
                    )?;
                    bootstrap = Some(opened.bootstrap);
                    opened.database
                } else if crate::standalone::requires_provisioned(config) {
                    kasumi_engine::open_existing_local(
                        stores,
                        audit,
                        uuid::Uuid::parse_str(
                            installed_incarnation
                                .context("installed local incarnation is missing")?,
                        )
                        .map_err(anyhow::Error::from)?,
                    )
                    .await?
                } else {
                    match installed_incarnation {
                        Some(incarnation) => {
                            kasumi_engine::open_local_with_incarnation(
                                stores,
                                policy,
                                limits,
                                audit,
                                uuid::Uuid::parse_str(incarnation).map_err(anyhow::Error::from)?,
                            )
                            .await?
                        }
                        None => kasumi_engine::open_local(stores, policy, limits, audit).await?,
                    }
                };
                if config.mode != DeploymentMode::Replicated {
                    pending_databases.push(database.clone());
                    #[cfg(test)]
                    crate::startup_preparation::checkpoint(config.database_id, "data-database");
                }
                Ok::<_, kasumi_engine::SnapshotFailure>(OpenedTenant {
                    database,
                    store,
                    bootstrap,
                })
            })
            .await;
        if let Err(observed) = &result {
            constructor_seat.with_failure(|failure| {
                let class = match failure.original() {
                    kasumi_engine::SnapshotFailure::AdmissionRefused(_) => "admission_refused",
                    kasumi_engine::SnapshotFailure::Creation(_) => "native_creation",
                    kasumi_engine::SnapshotFailure::Operation(_) => "operation",
                    kasumi_engine::SnapshotFailure::Source(_) => "source",
                };
                crate::startup_preparation::record_failure(
                    observed.stage,
                    class,
                    failure.original(),
                );
            });
        }
        Ok(result.map_err(crate::administration::original_serving_runtime::OriginalRecoveryObservation::foreign_error)??)
    }

    pub fn registry(&self) -> &DatabaseRegistry {
        &self.registry
    }
    /// The hosted Control group's database; a data-only node has none.
    pub fn control_database(&self) -> Option<&Arc<Database>> {
        self.control.as_ref().map(|control| &control.database)
    }
    pub fn security_audit(&self) -> &Arc<SecurityAudit> {
        &self.audit
    }

    async fn initialize_original(&self, tenant: &OpenedTenant) -> Result<()> {
        let Some(bootstrap) = &tenant.bootstrap else {
            return Ok(());
        };
        let network = self
            .cluster
            .as_ref()
            .context("cluster transport unavailable")?;
        let local = self
            .config
            .replication
            .as_ref()
            .context("replication missing")?
            .node_id;
        // Prospective learners must be explicitly caught up by an operator.
        if !bootstrap.voters.contains_key(&local) {
            return Ok(());
        }
        if tenant.database.raft_group().is_initialized().await? {
            return Ok(());
        }
        let group = format!("{}/{}", tenant.store.tenant(), bootstrap.incarnation);
        let expected = network.bootstrap_fingerprint(local, &group).await?;
        loop {
            tenant.store.check_access()?;
            let mut ready = true;
            for voter in bootstrap.voters.keys() {
                match network.bootstrap_fingerprint(*voter, &group).await {
                    Ok(actual) => ensure!(
                        actual == expected,
                        "replicated bootstrap mismatch for {group} on voter {voter}"
                    ),
                    Err(_) => {
                        ready = false;
                        break;
                    }
                }
            }
            if ready {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        if Some(&local) == bootstrap.voters.keys().next() {
            kasumi_engine::initialize_replicated(&tenant.database, bootstrap).await?;
        }
        Ok(())
    }

    /// TLS listeners start together. Raft groups remain unavailable until their
    /// configured quorum is elected; initial membership never shrinks on failure.
    pub fn serve(
        mut self,
        shutdown: watch::Receiver<bool>,
    ) -> impl std::future::Future<Output = Result<()>> + Send + 'static {
        let registration = self
            .serving_registration
            .take()
            .expect("opened runtime has one serving registration");
        crate::serving_owner::serve(
            crate::serving_owner::Kind::Data,
            registration,
            NodeServing {
                tasks: ServingTasks::new(),
                report: Default::default(),
                runtime: self,
            },
            shutdown,
        )
    }

    async fn serve_owned(
        &mut self,
        tasks: &mut ServingTasks,
        shutdown: &mut crate::serving_owner::Shutdown,
    ) -> Result<()> {
        #[cfg(test)]
        crate::startup_preparation::checkpoint(self.config.database_id, "data-serving");
        if shutdown.requested() {
            return Ok(());
        }
        if let Some(listener) = self.cluster_listener.take() {
            tasks.spawn_listener(tls::serve_tls(
                listener.listener,
                listener.tls,
                listener.router,
                ListenerLimits::default(),
                self.audit.clone(),
                tasks.cluster_stop.subscribe(),
            ));
        }
        let startup = async {
            let routed: BTreeSet<String> = match (&self.control, &self.remote_control) {
                (Some(control), _) => {
                    crate::startup_progress::phase("starting the control group", "");
                    if tasks
                        .wait_for_startup(self.initialize_original(control), shutdown.changed())
                        .await?
                        .is_none()
                    {
                        return Ok(false);
                    }
                    if !tasks
                        .wait_for_startup(self.publish_control(), shutdown.changed())
                        .await?
                        .unwrap_or(false)
                    {
                        return Ok(false);
                    }
                    kasumi_engine::control::ControlPlane::local_topology(&control.database)?
                        .topology
                        .tenants
                        .keys()
                        .cloned()
                        .collect()
                }
                (None, Some(remote)) => {
                    // A data-only node starts its groups and installs routes
                    // only from a topology its dedicated Control signed.
                    crate::startup_progress::phase("waiting for the remote Control topology", "");
                    let Some(topology) = tasks
                        .wait_for_startup(remote.wait_verified(), shutdown.changed())
                        .await?
                    else {
                        return Ok(false);
                    };
                    topology.topology.tenants.keys().cloned().collect()
                }
                (None, None) => anyhow::bail!("node has no Control placement"),
            };
            if let Some(manager) = &self.administration {
                for tenant in &self.tenants {
                    // Configuration may contain staged tenants. Only a durable
                    // route authorizes starting its original group automatically.
                    if routed.contains(tenant.store.tenant())
                        && {
                            crate::startup_progress::phase(
                                "starting tenant",
                                tenant.store.tenant(),
                            );
                            true
                        }
                        && tasks
                            .wait_for_startup(self.initialize_original(tenant), shutdown.changed())
                            .await?
                            .is_none()
                    {
                        return Ok(false);
                    }
                }
                crate::startup_progress::phase("reconciling administration", "");
                manager.reconcile().await?;
            }
            self.audit
                .record(lifecycle(SecurityEventKind::NodeStarted))
                .await?;
            Ok::<_, anyhow::Error>(true)
        }
        .await;
        if !startup? {
            return Ok(());
        }
        self.telemetry
            .set_lifecycle(crate::observability::Lifecycle::Serving);
        for listener in self.data_listeners.drain(..) {
            tasks.spawn_listener(tls::serve_tls(
                listener.listener,
                listener.tls,
                listener.router,
                ListenerLimits::default(),
                self.audit.clone(),
                tasks.data_stop.subscribe(),
            ));
        }
        if let Some(remote) = self.remote_control.clone() {
            tasks
                .maintenance
                .spawn(remote.refresh_while_serving(tasks.data_stop.subscribe()));
        }
        if let Some(manager) = self.administration.clone() {
            tasks
                .maintenance
                .spawn(manager.clone().probe_readiness(tasks.data_stop.subscribe()));
            tasks
                .maintenance
                .spawn(manager.reconcile_while_serving(tasks.data_stop.subscribe()));
        }
        crate::startup_progress::serving();
        if shutdown.requested() {
            crate::startup_progress::stopping();
            Ok(())
        } else {
            tokio::select! {
                _=shutdown.changed()=>{ crate::startup_progress::stopping(); Ok(()) },
                result=tasks.listeners.join_next()=> match result { Some(Ok(Err(error)))=>Err(error),Some(Err(error))=>Err(error.into()),_=>Err(anyhow::anyhow!("required listener stopped unexpectedly")) },
                result=tasks.maintenance.join_next(), if !tasks.maintenance.is_empty()=> match result { Some(Ok(Err(error)))=>Err(error),Some(Err(error))=>Err(error.into()),_=>Err(anyhow::anyhow!("required reconciliation stopped unexpectedly")) },
            }
        }
    }

    fn expected_topology(&self) -> Result<kasumi_engine::control::ControlTopology> {
        use kasumi_engine::control::{
            ControlNode, ControlTopology, DeploymentMode as Mode, TenantRoute,
        };
        if let Some(remote) = &self.config.hosted_control()?.remote_data {
            return crate::control_genesis::dedicated_topology(&self.config, remote);
        }
        let (nodes, voters, mode) = if let Some(replication) = &self.config.replication {
            (
                replication.control_nodes()?,
                replication.voters()?,
                Mode::Replicated,
            )
        } else {
            let url = url::Url::parse(&self.config.mcp.protocol.public_url)?;
            (
                BTreeMap::from([(
                    1,
                    ControlNode {
                        endpoint: url.origin().ascii_serialization(),
                        failure_domain: "local".into(),
                        certificate_pins: BTreeSet::from([format_certificate_pin(
                            &self.local_certificate_pin,
                        )]),
                    },
                )]),
                BTreeSet::from([1]),
                Mode::Local,
            )
        };
        let tenants = self
            .tenants
            .iter()
            .map(|tenant| {
                Ok((
                    tenant.store.tenant().into(),
                    TenantRoute {
                        incarnation: tenant
                            .database
                            .engine()
                            .generation()?
                            .incarnation()
                            .to_owned(),
                        mode: mode.clone(),
                        voters: voters.clone(),
                    },
                ))
            })
            .collect::<Result<_>>()?;
        let mut tenants: BTreeMap<String, TenantRoute> = tenants;
        for source in &self.custody_sources {
            tenants.insert(
                source.tenant.clone(),
                TenantRoute {
                    incarnation: source.incarnation.clone(),
                    mode: mode.clone(),
                    voters: voters.clone(),
                },
            );
        }
        for (tenant, incarnation) in &self.unavailable_sources {
            tenants.insert(
                tenant.clone(),
                TenantRoute {
                    incarnation: incarnation.clone(),
                    mode: mode.clone(),
                    voters: voters.clone(),
                },
            );
        }
        let topology = ControlTopology { nodes, tenants };
        topology.validate()?;
        Ok(topology)
    }

    async fn publish_control(&self) -> Result<bool> {
        use kasumi_engine::control::ControlPlane;
        let control = self
            .control
            .as_ref()
            .context("Control publication requires a hosted Control group")?;
        let hosted = self.config.hosted_control()?;
        let plane = ControlPlane::new(control.database.clone())?;
        let context = configured_control_context(hosted)?;
        let expected = self.expected_topology()?;
        loop {
            control.store.check_access()?;
            control
                .database
                .engine()
                .authorize(&context, None, Action::Admin)?;
            let metrics = control.database.raft_group().metrics();
            if metrics.current_leader == Some(metrics.id) {
                let result = async {
                    plane.require_initialized(&context).await?;
                    let current = plane
                        .topology(&context)
                        .await?
                        .context("installed Control topology is missing")?;
                    validate_configured_topology(&current.topology, &expected)?;
                    crate::lifecycle_runtime::require_applied(
                        control
                            .database
                            .engine()
                            .generation()?
                            .lifecycle_installation(),
                        hosted.lifecycle.as_ref(),
                    )?;
                    Ok::<_, anyhow::Error>(())
                }
                .await;
                match result {
                    Ok(()) => return Ok(true),
                    Err(error)
                        if error
                            .downcast_ref::<kasumi_types::Error>()
                            .is_some_and(|error| {
                                matches!(
                                    error.code,
                                    kasumi_types::ErrorCode::Unavailable
                                        | kasumi_types::ErrorCode::AuditUnavailable
                                        | kasumi_types::ErrorCode::UnknownOutcome
                                        | kasumi_types::ErrorCode::Conflict
                                )
                            }) => {}
                    Err(error) => return Err(error),
                }
            } else if metrics.current_leader.is_some() && metrics.last_applied.is_some() {
                // Genesis alone does not establish readiness. A follower must
                // observe an actual leader and applied Raft state, then validate
                // its own current Control state. This is not a quorum read.
                let selection = ControlPlane::select_local(&control.database)?;
                let current = selection.require_installed_topology()?;
                validate_configured_topology(&current.topology, &expected)?;
                crate::lifecycle_runtime::require_applied(
                    selection.lifecycle_installation(),
                    hosted.lifecycle.as_ref(),
                )?;
                selection.check_access()?;
                return Ok(true);
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    // Seal client work at the front door. The serving grant also guards the
    // Store's post-commit access check, so its renewal must remain live while
    // the local Raft state machine finishes entries already sent to apply.
    fn seal_database_admission(&self) {
        for tenant in self.control.iter().chain(self.tenants.iter()) {
            tenant.database.seal_admission();
        }
        // Refuse new Control observations and cancel the one in flight; the
        // serving inventory then joins its refresh loop.
        if let Some(remote) = &self.remote_control {
            remote.close();
        }
        if let Some(manager) = &self.administration {
            manager.close_management_admission();
        }
    }

    pub async fn shutdown(&mut self) -> kasumi_types::drain::DrainResult {
        use crate::runtime_drain::observe;
        if self.closed {
            return self.startup_drain.complete();
        }
        self.seal_database_admission();
        self.telemetry
            .set_lifecycle(crate::observability::Lifecycle::Draining);
        let mut retained = None;
        if let Some(inventory) = &self.original_recoveries
            && inventory.retained().await
        {
            let issue = self.startup_drain.record(
                "original recovery inventory",
                0,
                anyhow::anyhow!("original recovery custody remains retained"),
            );
            retained = Some(kasumi_types::drain::DrainFailure::retained(issue));
        }
        observe(
            &mut self.startup_drain,
            &mut retained,
            crate::target_runtime::shutdown_target(
                &mut self.target_recovery,
                self.administration
                    .as_ref()
                    .map(|manager| &manager.readiness.probe),
            )
            .await,
        );
        if !self.stopping_audit_started {
            self.stopping_audit_started = true;
            let audit = self
                .audit
                .record(lifecycle(SecurityEventKind::NodeStopping))
                .await;
            self.stopping_audit_observed = true;
            if let Err(error) = audit {
                self.startup_drain.record("stopping audit", 0, error);
            }
        } else if !self.stopping_audit_observed {
            self.stopping_audit_observed = true;
            self.startup_drain.record(
                "stopping audit",
                0,
                anyhow::anyhow!(
                    "stopping audit outcome was not observed before shutdown cancellation"
                ),
            );
        }
        // A closed original owner that fresh admission already drained repeats
        // its sticky complete report here. That report was observed and logged
        // when the closure was recovered; only a retained owner is new evidence.
        let superseded = |outcome: kasumi_types::drain::DrainResult, reported: bool| match outcome {
            Err(failure)
                if reported
                    && failure.completion() == kasumi_types::drain::DrainCompletion::Complete =>
            {
                Ok(())
            }
            outcome => outcome,
        };
        if let Some(manager) = &self.administration {
            observe(
                &mut self.startup_drain,
                &mut retained,
                manager.shutdown().await,
            );
        }
        // Join every registered Control observation and drop the installed
        // routes before any group or store this node owns starts closing.
        if let Some(remote) = &self.remote_control {
            remote.drain().await;
        }
        for (index, tenant) in self.control.iter().chain(self.tenants.iter()).enumerate() {
            if let Err(error) = self.registry.remove(tenant.store.tenant()) {
                retained = Some(kasumi_types::drain::DrainFailure::retained(
                    self.startup_drain
                        .record("serving route removal", index, error.into()),
                ));
            }
            if let (Some(cluster), Some(bootstrap)) = (&self.cluster, &tenant.bootstrap)
                && let Err(error) = cluster.unregister_group(&format!(
                    "{}/{}",
                    tenant.store.tenant(),
                    bootstrap.incarnation
                ))
            {
                retained = Some(kasumi_types::drain::DrainFailure::retained(
                    self.startup_drain
                        .record("serving group removal", index, error),
                ));
            }
            let reported = self
                .administration
                .as_ref()
                .is_some_and(|manager| manager.superseded_database(&tenant.database));
            observe(
                &mut self.startup_drain,
                &mut retained,
                superseded(tenant.database.shutdown().await, reported),
            );
        }
        // Startup can also retain a lease before its database was published.
        // A retained database drain must keep authorization for its retry.
        if retained.is_none() {
            for lease in &self.serving_leases {
                let reported = self
                    .administration
                    .as_ref()
                    .is_some_and(|manager| manager.superseded_lease(lease));
                observe(
                    &mut self.startup_drain,
                    &mut retained,
                    superseded(lease.shutdown().await, reported),
                );
            }
        }
        for (index, source) in self.custody_sources.iter().enumerate() {
            if let Some(cluster) = &self.cluster
                && let Err(error) =
                    cluster.unregister_group(&format!("{}/{}", source.tenant, source.incarnation))
            {
                retained = Some(kasumi_types::drain::DrainFailure::retained(
                    self.startup_drain
                        .record("custody group removal", index, error),
                ));
            }
            if let kasumi_engine::InstalledRetirementSource::RetiredCustody(custody) =
                &source.source
            {
                observe(
                    &mut self.startup_drain,
                    &mut retained,
                    custody.shutdown().await,
                );
            } else {
                observe(
                    &mut self.startup_drain,
                    &mut retained,
                    source.store.store().shutdown().await,
                );
            }
        }
        // The snapshot startup census can revisit a superseded original
        // database that some caller still holds. Fresh admission already
        // observed and logged that owner's complete closure drain; repeating
        // exactly those issues is no new failure, while any other issue keeps
        // the whole outcome. The reports stay remembered across a cancelled
        // and retried shutdown: a caller may drop that database in between,
        // while the census still holds the same issues.
        if let Some(manager) = &self.administration {
            for report in manager.superseded_database_reports().await {
                crate::runtime_drain::remember_reported(&mut self.census_reported, report);
            }
        }
        observe(
            &mut self.startup_drain,
            &mut retained,
            crate::runtime_drain::unless_reported(
                self.audit.admission().drain_snapshot_startups().await,
                &self.census_reported,
            ),
        );
        // A readiness timeout/stop retains its actual SDK query independently
        // of the maintenance waiter. Only positively drained tenant/Control
        // cores may release a query or caught-panic reservation.
        if retained.is_none()
            && let Some(manager) = &self.administration
        {
            observe(
                &mut self.startup_drain,
                &mut retained,
                manager.readiness.probe.drain_after_group_shutdown().await,
            );
        }
        // An expired or cancelled verification, restore or backup caller left
        // its blocking child with the node's memory core. Each child kept its
        // own database open through its work registration; join them all and
        // keep their outcomes before any node-level store closes.
        observe(
            &mut self.startup_drain,
            &mut retained,
            self.audit.admission().drain_blocking_children().await,
        );
        // Likewise for the archive and backup children of each installed disk:
        // an abandoned publication may still record into the audit store.
        for node in &self.owned_nodes {
            observe(
                &mut self.startup_drain,
                &mut retained,
                node.drain_filesystem_children().await,
            );
        }
        if retained.is_some() {
            // An unfinished tenant may still use its startup stores, the audit
            // sink and the issuer verifier. Their owners survive cancellation.
            return self.startup_drain.outcome(retained);
        }
        for store in &self.startup_stores {
            observe(
                &mut self.startup_drain,
                &mut retained,
                store.shutdown().await,
            );
        }
        observe(
            &mut self.startup_drain,
            &mut retained,
            self.audit.shutdown().await,
        );
        if let Some(verifier) = &self.signer_verifier {
            observe(
                &mut self.startup_drain,
                &mut retained,
                verifier.shutdown().await,
            );
        }
        if retained.is_none() {
            for node in &self.owned_nodes {
                observe(
                    &mut self.startup_drain,
                    &mut retained,
                    node.shutdown().await,
                );
            }
        }
        if retained.is_none() {
            self.closed = true;
            self.telemetry
                .set_lifecycle(crate::observability::Lifecycle::Closed);
        }
        self.startup_drain.outcome(retained)
    }
}
/// Read the exact durable manifest digest for enrollment and transport.
/// Startup may call this before engine open; transport registration waits for
/// open to verify the immutable chunks and paired deployment binding.
pub(crate) fn persisted_bootstrap_fingerprint(store: &TenantStore) -> Result<String> {
    let tenant = store.tenant();
    let binding = store
        .get("engine.deployment", b"mode")?
        .context("immutable deployment binding missing")?;
    let digest = kasumi_engine::persisted_bootstrap_digest(store)?;
    initial_bootstrap_fingerprint(tenant, &binding, &digest)
}

/// Replicated enrollment hashes the same admitted two-domain binding that the
/// engine opens. A one-sided or divergent installation cannot receive a
/// bootstrap fingerprint from a single application row.
pub(crate) fn persisted_replicated_bootstrap_fingerprint(
    stores: &TenantStorageSet,
) -> Result<String> {
    let view = stores.read_view()?;
    let binding = view
        .deployment_binding()?
        .context("immutable replicated deployment binding missing")?;
    let store = stores.application();
    let digest = kasumi_engine::persisted_bootstrap_digest_at(&view)?;
    initial_bootstrap_fingerprint(store.tenant(), binding.as_bytes(), &digest)
}

/// Hash only the identity that engine actually verified while its pinned view
/// was live; callers use this value for receipt comparison and registration.
pub(crate) fn opened_replicated_bootstrap_fingerprint(
    tenant: &str,
    opened: &kasumi_engine::OpenedReplica,
) -> Result<String> {
    initial_bootstrap_fingerprint(
        tenant,
        opened.verified_binding(),
        opened.verified_snapshot_sha256(),
    )
}

/// A retired source no longer has an application provider. The custody commit
/// retains the exact initial application digest beside the deployment binding.
fn decode_retired_custody_bootstrap_digest(bytes: &[u8]) -> Result<String> {
    let digest: String = serde_json::from_slice(bytes)?;
    ensure!(
        serde_json::to_vec(&digest)? == bytes,
        "noncanonical retired custody bootstrap digest"
    );
    Ok(digest)
}

fn retired_custody_bootstrap_fingerprint(
    custody: &kasumi_store::CustodyStore,
    binding: &[u8],
) -> Result<String> {
    let store = custody.store();
    store.check_access()?;
    let digest = decode_retired_custody_bootstrap_digest(
        &store
            .get_bounded("raft.meta", b"application_bootstrap_sha256", 256)?
            .context("retired custody bootstrap digest missing")?,
    )?;
    initial_bootstrap_fingerprint(custody.binding().tenant(), binding, &digest)
}

fn initial_bootstrap_fingerprint(tenant: &str, binding: &[u8], digest: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    ensure!(
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "invalid bootstrap digest"
    );
    let mut hash = Sha256::new();
    hash.update(b"kasumi-initial-bootstrap-v1\0");
    hash.update((tenant.len() as u64).to_be_bytes());
    hash.update(tenant.as_bytes());
    hash.update((binding.len() as u64).to_be_bytes());
    hash.update(binding);
    hash.update(digest.as_bytes());
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Approved durable nodes/routes must remain supported. Extra configuration is
/// only a staging pool; it never grants a route or rewrites existing placement.
fn validate_configured_topology(
    durable: &kasumi_engine::control::ControlTopology,
    configured: &kasumi_engine::control::ControlTopology,
) -> Result<()> {
    ensure!(
        durable
            .nodes
            .iter()
            .all(|(id, node)| configured.nodes.get(id) == Some(node)),
        "configured node identity differs from approved control metadata"
    );
    ensure!(
        durable
            .tenants
            .keys()
            .all(|name| configured.tenants.contains_key(name)),
        "durably routed tenant is missing from configuration"
    );
    Ok(())
}

impl Drop for NodeRuntime {
    fn drop(&mut self) {
        if !self.closed {
            // Application and audit admission close immediately. A retained
            // target may still have a Raft writer in its own generation store.
            for tenant in self.control.iter().chain(self.tenants.iter()) {
                tenant.database.seal_admission();
                tenant.database.engine().seal();
                tenant.store.seal();
            }
            self.audit.seal();
            if let Some(target) = self.target_recovery.take() {
                target.seal_admission();
                self.shutdown_runtime.spawn(async move {
                    let mut reported_retention = false;
                    loop {
                        match target.shutdown().await {
                            Ok(()) => break,
                            Err(failure)
                                if failure.completion()
                                    == kasumi_types::drain::DrainCompletion::Retained =>
                            {
                                if !reported_retention {
                                    crate::logging::drain_failed(
                                        "abandoned_target_runtime_drain_retained",
                                        &failure,
                                        Some(1),
                                    );
                                    reported_retention = true;
                                }
                                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            }
                            Err(failure) => {
                                crate::logging::drain_failed(
                                    "abandoned_target_runtime_drain_failed",
                                    &failure,
                                    None,
                                );
                                break;
                            }
                        }
                    }
                });
            }
        }
    }
}
fn lifecycle(kind: SecurityEventKind) -> SecurityEvent {
    SecurityEvent {
        kind,
        principal: None,
        tenant: None,
        request_id: uuid::Uuid::new_v4().to_string(),
        outcome: SecurityOutcome::Succeeded,
    }
}

pub(crate) fn configured_control_context(config: &ControlConfig) -> Result<RequestContext> {
    let mut context = control_context(&config.initial_policy)?;
    if let Some(principal) = &config.startup_principal {
        kasumi_types::validate_name(principal)?;
        context.principal = principal.clone();
    }
    Ok(context)
}

pub(crate) fn control_context(policy: &Policy) -> Result<RequestContext> {
    let grant=policy.grants.iter().find(|grant|grant.collection.is_none() && [Action::Admin,Action::Read,Action::Write].iter().all(|action|grant.actions.contains(action)))
        .context("control bootstrap needs one explicitly named operator with read/write/admin permissions")?;
    Ok(RequestContext {
        authorization: kasumi_types::RequestAuthorization::service_identity(),
        principal: grant.principal.clone(),
        tenant: CONTROL_TENANT.into(),
        scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin, Action::Audit]),
        request_id: uuid::Uuid::new_v4().to_string(),
    })
}

/// Bytes a newly generated profile leaves free at idle for request work,
/// retained sources and the native cache.
pub(crate) const GENERATED_PAYLOAD_BYTES: u64 = 2 << 30;

/// Admission written into a new installation or example. Its total is the
/// payload plus what a runtime holds while idle, so none of that is paid from
/// the payload: the installed metadata of both disks, each lease with its
/// allocation fee, and five audit maintenance units (node audit maintenance's
/// escrow and protected floor, two units each, and the service security
/// audit's retained workspace). A device shared by both disks is charged once
/// in production; counting it twice keeps isolated fixtures exact.
pub(crate) fn generated_admission(
    persistent: &kasumi_store::NodeDiskConfig,
    scratch: &kasumi_store::ScratchDiskConfig,
) -> Result<kasumi_engine::admission::AdmissionConfig> {
    let mut total = kasumi_types::AuditRetentionBudget::MAINTENANCE_BYTES
        .checked_mul(5)
        .and_then(|audit| audit.checked_add(GENERATED_PAYLOAD_BYTES));
    for required in [
        kasumi_store::NodeDisk::memory_requirements(persistent)?,
        kasumi_store::ScratchDisk::memory_requirements(scratch)?,
    ] {
        for component in [
            required.owner_bytes,
            required.registry_bytes,
            required.device_bytes,
            required.registration_bytes,
        ] {
            let charged =
                kasumi_engine::admission::MemoryCore::required_installed_reservation_bytes(
                    component,
                )?;
            total = total.and_then(|total| total.checked_add(charged));
        }
    }
    Ok(kasumi_engine::admission::AdmissionConfig {
        max_inflight_bytes: Some(total.context("generated admission total overflow")?),
        cache_work_reserve_bytes: Some(64 << 20),
        cache_work_reserve_slots: Some(64),
        ..Default::default()
    })
}

/// Credential-free operator example, also emitted by `kasumid example-config`.
pub fn example_config(
    directory_policy: kasumi_store::DirectoryPolicy,
    file_allocation_policy: kasumi_store::FileAllocationPolicy,
) -> Result<RuntimeConfig> {
    directory_policy.validate()?;
    file_allocation_policy.validate()?;
    let persistent_disk = crate::persistent_disk::initial_config(
        BTreeMap::from([
            ("data".into(), "/var/lib/kasumi/data".into()),
            ("verifier".into(), "/var/lib/kasumi/verifier".into()),
            ("targets".into(), "/var/lib/kasumi/targets".into()),
            ("archives".into(), "/var/lib/kasumi/archives".into()),
            ("backups".into(), "/var/lib/kasumi/backups".into()),
        ]),
        directory_policy,
        file_allocation_policy,
    )?;
    let scratch_disk = kasumi_store::ScratchDiskConfig {
        directory: "/var/lib/kasumi/scratch".into(),
        max_bytes: 64 << 30,
        min_free_bytes: 256 << 20,
        file_allocation_policy,
        native_cache_bytes: 512 << 20,
    };
    let admission = generated_admission(&persistent_disk, &scratch_disk)?;
    let tls = || TlsFiles {
        certificate: "/etc/kasumi/server.pem".into(),
        private_key: "/etc/kasumi/server-key.pem".into(),
    };
    let mutual = |port| MutualTlsEndpoint {
        listen: format!("127.0.0.1:{port}").parse().unwrap(),
        tls: tls(),
        client_ca: "/etc/kasumi/operator-ca.pem".into(),
        client_certificate_pins: None,
    };
    let transit = |key: &str, variable: &str| {
        KeyProviderSettings::Transit(TransitSettings {
            endpoint: "https://openbao.example".into(),
            mount: "transit".into(),
            key_name: key.into(),
            token_file: format!("/etc/kasumi/credentials/{variable}"),
            namespace: None,
            ca_certificate: "/etc/kasumi/openbao-ca.pem".into(),
            derived: false,
        })
    };
    let policy = |principal: &str| Policy {
        grants: vec![Grant {
            principal: principal.into(),
            collection: None,
            actions: BTreeSet::from([Action::Read, Action::Write, Action::Admin, Action::Audit]),
        }],
        strict_read_audit: false,
    };
    Ok(RuntimeConfig {
        persistent_disk,
        scratch_disk,
        tenant_historical_keys: BTreeMap::new(),
        tenant_audit_placements: BTreeMap::from([
            (
                CONTROL_TENANT.into(),
                crate::audit_destination::TenantAuditPlacementConfig::LocalReplicaOnly,
            ),
            (
                "acme".into(),
                crate::audit_destination::TenantAuditPlacementConfig::LocalReplicaOnly,
            ),
        ]),
        tenant_audit_cache: None,
        signer_verifier: Some(crate::signer_runtime::SignerVerifierConfig {
            max_background_workers: 64,
            identity: kasumi_serving::TrustVerifierIdentity {
                installation_id: uuid::Uuid::from_u128(7),
                node_id: 1,
            },
            database_path: PathBuf::from("/var/lib/kasumi/verifier/trust.kv"),
            keys: transit("signer-trust", "SIGNER_TRUST_TOKEN"),
        }),
        target_recovery: None,
        serving_authorities: BTreeMap::from([(
            "storage-fence".into(),
            crate::serving_runtime::ServingAuthorityConfig {
                manifest: kasumi_serving::AuthorityManifest {
                    lifecycle_controls: std::collections::BTreeMap::new(),
                    authority_id: uuid::Uuid::from_u128(1),
                    max_lease_ms: 10_000,
                    clock_rate_error_ppm: 1000,
                    partitions: BTreeMap::from([(
                        0,
                        kasumi_serving::AuthorityPartition {
                            group: "storage-authority-0".into(),
                            public_key: "01".repeat(32),
                        },
                    )]),
                },
                endpoints: BTreeMap::from([(
                    0,
                    BTreeMap::from([(
                        1,
                        crate::serving_runtime::AuthorityEndpoint {
                            endpoint: "https://authority.example:9544".into(),
                            certificate_pins: BTreeSet::from(["02".repeat(32)]),
                        },
                    )]),
                )]),
                tls: TlsFiles {
                    certificate: "/etc/kasumi/node-authority.pem".into(),
                    private_key: "/etc/kasumi/node-authority-key.pem".into(),
                },
                server_ca: "/etc/kasumi/authority-ca.pem".into(),
                catalog_bearer_files: BTreeMap::new(),
                bearer_files: BTreeMap::from([(
                    0,
                    "/etc/kasumi/credentials/authority-0-token".into(),
                )]),
                principal: "storage-node-1".into(),
            },
        )]),
        format: 1,
        admission,
        backup_destinations: BTreeMap::new(),
        mode: DeploymentMode::Replicated,
        database_path: "/var/lib/kasumi/data/node.kv".into(),
        database_id: Uuid::new_v4(),
        auth: AuthConfig {
            issuer: "https://identity.example".into(),
            audience: "https://kasumi.example/mcp".into(),
            source: crate::auth::AuthKeySource::ExternalOAuth {
                jwks_uri: "https://identity.example/.well-known/jwks.json".into(),
                trusted_ca_pem: None,
            },
            algorithms: vec![jsonwebtoken::Algorithm::EdDSA],
            access_token_types: BTreeSet::from(["at+jwt".into()]),
            mcp_audience: None,
            require_certificate_binding: false,
        },
        mcp: McpEndpoint {
            listen: "127.0.0.1:9443".parse().unwrap(),
            tls: tls(),
            protocol: McpConfig::new("https://kasumi.example/mcp".into()).unwrap(),
        },
        native: mutual(9444),
        admin: mutual(9445),
        control: Some(ControlConfig {
            backup_sources: None,
            catalog_sources: None,
            remote_data: None,
            lifecycle: None,
            startup_principal: None,
            keys: transit("kasumi-control", "KASUMI_CONTROL_TRANSIT_TOKEN"),
            custody_keys: transit(
                "kasumi-control-custody",
                "KASUMI_CONTROL_CUSTODY_TRANSIT_TOKEN",
            ),
            initial_policy: policy("operator"),
            initial_limits: Limits::default(),
            incarnation: Some(uuid::Uuid::from_u128(2).to_string()),
        }),
        security_audit: SecurityAuditConfig {
            historical_keys: Vec::new(),
            keys: transit("kasumi-node-security", "KASUMI_SECURITY_TRANSIT_TOKEN"),
            retention: kasumi_types::AuditRetentionBudget::default(),
            archive: None,
            prune_minimum_age_days: 0,
        },
        tenants: vec![TenantConfig {
            tenant: "acme".into(),
            serving: crate::serving_runtime::TenantServingConfig::Independent {
                authority: "storage-fence".into(),
            },
            keys: transit("acme-wrapping-key", "KASUMI_ACME_TRANSIT_TOKEN"),
            custody_keys: transit("acme-custody-key", "KASUMI_ACME_CUSTODY_TRANSIT_TOKEN"),
            initial_policy: policy("acme-admin"),
            initial_limits: Limits::default(),
            incarnation: Some(uuid::Uuid::from_u128(3).to_string()),
        }],
        replication: Some(ReplicationConfig {
            initial_voters: BTreeSet::from([1, 2, 3]),
            node_id: 1,
            listener: mutual(9446),
            peers: (1..=3)
                .map(|id| ReplicaConfig {
                    node_id: id,
                    endpoint: format!("https://node-{id}.example:9446"),
                    certificate_pins: vec![format!("{id:064x}")],
                    failure_domain: format!("zone-{id}"),
                })
                .collect(),
        }),
        remote_control: None,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminClientConfig {
    pub endpoint: String,
    pub identity: TlsFiles,
    pub server_ca: PathBuf,
    pub server_certificate_pins: Vec<String>,
    pub token_file: String,
}
impl AdminClientConfig {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let config: Self = serde_json::from_slice(&read_bounded(path.as_ref(), MAX_CONFIG_BYTES)?)?;
        config.validate()?;
        Ok(config)
    }
    pub fn validate(&self) -> Result<()> {
        origin(&self.endpoint)?;
        self.identity.validate()?;
        absolute(&self.server_ca)?;
        credential_path(&self.token_file)?;
        ensure!(
            !self.server_certificate_pins.is_empty(),
            "admin server certificate pins missing"
        );
        for pin in &self.server_certificate_pins {
            parse_certificate_pin(pin)?;
        }
        Ok(())
    }
    /// The administrative endpoint of an installed client profile, which must
    /// name exactly one member: that member's origin and pins, and the
    /// profile's client certificate, server CA and bearer file.
    pub fn from_profile(profile: &kasumi_client::ClientProfile) -> Result<Self> {
        profile.validate()?;
        let member = profile.administrative_member()?;
        let config = Self {
            endpoint: member.endpoint.clone(),
            identity: profile.identity.clone().into(),
            server_ca: profile.server_ca.clone(),
            server_certificate_pins: member.certificate_pins.iter().cloned().collect(),
            token_file: profile
                .bearer_file
                .to_str()
                .context("profile bearer file path is not UTF-8")?
                .to_owned(),
        };
        config.validate()?;
        Ok(config)
    }

    pub async fn connect(
        &self,
    ) -> Result<(
        crate::rpc::proto::kasumi_admin_client::KasumiAdminClient<tonic::transport::Channel>,
        tonic::metadata::MetadataValue<tonic::metadata::Ascii>,
    )> {
        self.validate()?;
        let identity = self.identity.load()?;
        let ca = read_bounded(&self.server_ca, MAX_PEM_BYTES)?;
        let pins = self
            .server_certificate_pins
            .iter()
            .map(|pin| parse_certificate_pin(pin))
            .collect::<Result<_>>()?;
        let secret = file_secret(&self.token_file)?;
        ensure!(
            !secret.contains(char::is_whitespace),
            "admin token must not contain whitespace"
        );
        let authorization = Zeroizing::new(format!("Bearer {}", secret.as_str()));
        let mut authorization: tonic::metadata::MetadataValue<tonic::metadata::Ascii> =
            authorization.parse()?;
        authorization.set_sensitive(true);
        let channel = kasumi_transport::grpc_channel(&self.endpoint, &identity, &ca, pins).await?;
        Ok((
            crate::rpc::proto::kasumi_admin_client::KasumiAdminClient::new(channel),
            authorization,
        ))
    }

    /// GET one protected observation route (`/health`, `/ready`, `/metrics`)
    /// with this profile's client certificate, pinned server and bearer token.
    /// Returns the HTTP status and the body (at most 1 MiB, as the server bounds it).
    pub async fn observe(&self, route: &str) -> Result<(u16, String)> {
        ensure!(
            matches!(route, "/health" | "/ready" | "/metrics"),
            "unknown observation route"
        );
        self.protected_http(reqwest::Method::GET, route).await
    }

    /// Read the protected projection of one committed Control recovery.
    pub async fn observe_recovery(&self, operation: uuid::Uuid) -> Result<(u16, String)> {
        ensure!(!operation.is_nil(), "nil recovery operation");
        self.protected_http(reqwest::Method::GET, &format!("/recovery/{operation}"))
            .await
    }

    /// Ask the node to start a storage compaction cycle on every database it
    /// owns at the next maintenance step (`POST /maintenance/compaction`).
    pub async fn request_compaction(&self) -> Result<(u16, String)> {
        self.protected_http(reqwest::Method::POST, "/maintenance/compaction")
            .await
    }

    async fn protected_http(&self, method: reqwest::Method, route: &str) -> Result<(u16, String)> {
        self.validate()?;
        let identity = self.identity.load()?;
        let ca = read_bounded(&self.server_ca, MAX_PEM_BYTES)?;
        let pins = self
            .server_certificate_pins
            .iter()
            .map(|pin| parse_certificate_pin(pin))
            .collect::<Result<_>>()?;
        let secret = file_secret(&self.token_file)?;
        ensure!(
            !secret.contains(char::is_whitespace),
            "admin token must not contain whitespace"
        );
        let tls = kasumi_transport::peer_client_config(&identity, &ca, pins)?;
        let client = reqwest::Client::builder()
            .use_preconfigured_tls(tls)
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .http2_prior_knowledge()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        let mut response = client
            .request(
                method,
                format!("{}{route}", self.endpoint.trim_end_matches('/')),
            )
            .bearer_auth(secret.as_str())
            .send()
            .await
            .with_context(|| format!("{route} request failed"))?;
        let status = response.status().as_u16();
        const LIMIT: usize = 1 << 20;
        ensure!(
            response.content_length().is_none_or(|n| n <= LIMIT as u64),
            "observation response exceeds 1 MiB"
        );
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                chunk.len() <= LIMIT - body.len(),
                "observation response exceeds 1 MiB"
            );
            body.try_reserve_exact(chunk.len())?;
            body.extend_from_slice(&chunk);
        }
        Ok((
            status,
            String::from_utf8(body).context("invalid UTF-8 in observation response")?,
        ))
    }
}

#[cfg(test)]
fn fixture_config() -> RuntimeConfig {
    let mut config = example_config(
        kasumi_store::DirectoryPolicy::fixture(),
        kasumi_store::FileAllocationPolicy::fixture(),
    )
    .unwrap();
    // Keep the original fixture policy; the new-install generator's explicit
    // 2 GiB total is not a test workload budget increase.
    config.admission = kasumi_engine::admission::AdmissionConfig::default();
    config.mode = DeploymentMode::Standalone;
    config.replication = None;
    config.hosted_control_mut().unwrap().incarnation = None;
    config.serving_authorities.clear();
    config.signer_verifier = None;
    for tenant in &mut config.tenants {
        tenant.serving = crate::serving_runtime::TenantServingConfig::LocalFixture;
        tenant.incarnation = None;
    }
    config
}

#[cfg(test)]
// A fixture must explicitly enroll its node file once. Runtime restarts only
// open the retained configured identity and never create missing files.
#[allow(
    clippy::result_large_err,
    reason = "native startup failures remain inline in the original prepaid custody"
)]
async fn create_fixture_node(
    config: &RuntimeConfig,
    storage: &crate::runtime_memory::RuntimeStorage,
) {
    let admission = storage.facade(&config.admission).unwrap();
    let originals = crate::administration::OriginalRecoveries::new(
        &admission,
        crate::administration::OriginalRecoveryParticipants::configured(config),
    )
    .unwrap();
    let node = {
        let native_path = &config.database_path;
        let native_id = config.database_id;
        let native_disk = storage.open_persistent(&config.persistent_disk).unwrap();
        let native_scratch_disk = storage.open_scratch(&config.scratch_disk).unwrap();
        let mut constructor = originals.claim(0).await;
        constructor
            .begin_node()
            .unwrap_or_else(|_| panic!("initial fixture native admission"))
            .run_node(|| {
                NodeStore::create_new(
                    native_path,
                    native_id,
                    native_disk.clone(),
                    native_scratch_disk.clone(),
                    native_disk.native_storage_config(),
                )
            })
    }
    .unwrap_or_else(|_| panic!("fixture native original remains in paid custody"));
    let credential: crate::serving_runtime::CredentialSource =
        Arc::new(|_| Ok(Zeroizing::new("test-runtime-token".into())));
    let provider = config
        .security_audit
        .keys
        .provider(credential.clone())
        .unwrap();
    let store = TenantStore::initialize_catalog(
        node.clone(),
        SECURITY_TENANT.into(),
        provider,
        kasumi_store::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    let audit = config
        .security_audit
        .initialize(store.clone(), admission.clone())
        .unwrap();
    let provisioned = if config.mode == DeploymentMode::Replicated {
        crate::data_node_enrollment::provision(
            config,
            node.clone(),
            audit.clone(),
            credential,
            &originals,
        )
        .await
    } else {
        provision_local_fixture_domains(config, node.clone(), audit.clone(), credential, &originals)
            .await
    };
    admission.drain_snapshot_startups().await.unwrap();
    audit.shutdown().await.unwrap();
    store.shutdown().await.unwrap();
    drop(audit);
    drop(store);
    node.shutdown().await.unwrap();
    drop(node);
    provisioned.unwrap();
}

#[cfg(test)]
async fn provision_local_fixture_domains(
    config: &RuntimeConfig,
    node: NodeStore,
    audit: Arc<SecurityAudit>,
    credential: crate::serving_runtime::CredentialSource,
    original_recoveries: &crate::administration::OriginalRecoveries,
) -> Result<()> {
    let mut pending = crate::startup_resources::Resources::default();
    pending.original_recoveries = Some(original_recoveries.clone());
    pending.borrowed_nodes.push(node.clone());
    let mut control = None;
    let mut routes = BTreeMap::new();
    let outcome = crate::startup_preparation::capture("local fixture enrollment", async {
        let entries = std::iter::once((
            CONTROL_TENANT,
            &config.hosted_control().unwrap().initial_policy,
            &config.hosted_control().unwrap().initial_limits,
            &config.hosted_control().unwrap().keys,
            &config.hosted_control().unwrap().custody_keys,
            config.hosted_control().unwrap().incarnation.as_deref(),
            kasumi_store::StorageAccess::node_control(),
        ))
        .chain(config.tenants.iter().map(|tenant| {
            (
                tenant.tenant.as_str(),
                &tenant.initial_policy,
                &tenant.initial_limits,
                &tenant.keys,
                &tenant.custody_keys,
                tenant.incarnation.as_deref(),
                kasumi_store::StorageAccess::fixture(),
            )
        }));
        for (tenant, policy, limits, application, custody, incarnation, access) in entries {
            let stores = TenantStorageSet::initialize_catalogs(
                node.clone(),
                tenant.into(),
                application.provider(credential.clone())?,
                custody.provider(credential.clone())?,
                access,
            )
            .await?;
            pending.stores.push(stores.application().clone());
            pending.stores.push(stores.custody().store().clone());
            // Replay requires the configured placement, as in production enrollment.
            config.install_tenant_audit_archive(stores.application(), None)?;
            let index = crate::administration::original_serving_runtime::OriginalRecoveries::configured_index(config, tenant)?;
            let mut constructor_seat = pending.original_recoveries.as_ref().expect("installed fixture inventory").claim(index).await;
            let opened = constructor_seat.run_snapshot(async {
                match incarnation {
                Some(incarnation) => {
                    kasumi_engine::open_local_with_incarnation(
                        stores.clone(),
                        policy.clone(),
                        limits.clone(),
                        audit.clone(),
                        uuid::Uuid::parse_str(incarnation).map_err(anyhow::Error::from)?,
                    )
                    .await
                }
                None => {
                    kasumi_engine::open_local(
                        stores.clone(),
                        policy.clone(),
                        limits.clone(),
                        audit.clone(),
                    )
                    .await
                }
                }
            }).await;
            let database = opened.map_err(crate::administration::original_serving_runtime::OriginalRecoveryObservation::foreign_error)?;
            pending.databases.push(database.clone());
            if tenant == CONTROL_TENANT {
                control = Some(database);
            } else {
                routes.insert(
                    tenant.to_owned(),
                    kasumi_engine::control::TenantRoute {
                        incarnation: database.engine().generation()?.incarnation().to_owned(),
                        mode: kasumi_engine::control::DeploymentMode::Local,
                        voters: BTreeSet::from([1]),
                    },
                );
            }
        }
        let plane =
            kasumi_engine::control::ControlPlane::new(control.context("fixture Control missing")?)?;
        let context = configured_control_context(config.hosted_control().unwrap())?;
        plane.initialize(context.clone()).await?;
        plane
            .replace_topology(
                context,
                kasumi_engine::control::ControlTopology {
                    nodes: BTreeMap::from([(
                        1,
                        kasumi_engine::control::ControlNode {
                            endpoint: url::Url::parse(&config.mcp.protocol.public_url)?
                                .origin()
                                .ascii_serialization(),
                            failure_domain: "local".into(),
                            certificate_pins: BTreeSet::from([format_certificate_pin(
                                &config.mcp.tls.load()?.certificate_pin(),
                            )]),
                        },
                    )]),
                    tenants: routes,
                },
                Precondition::Absent,
                "fixture-installation-topology".into(),
            )
            .await?;
        Ok::<_, anyhow::Error>(())
    })
    .await;
    let drained = crate::startup_owner::finish(&mut pending).await;
    match (outcome, drained) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) => Err(error),
        (Ok(()), Err(drain)) => Err(drain.into()),
        (Err(error), Err(drain)) => Err(error.context(drain)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasumi_store::test_utils::{LocalKeyProvider, ManualClock};

    #[test]
    fn retired_custody_bootstrap_digest_requires_current_writer_bytes() -> Result<()> {
        let digest = "a".repeat(64);
        let canonical = serde_json::to_vec(&digest)?;
        assert_eq!(decode_retired_custody_bootstrap_digest(&canonical)?, digest);
        let mut alternate = vec![b' '];
        alternate.extend_from_slice(&canonical);
        assert_eq!(
            serde_json::from_slice::<String>(&alternate)?,
            serde_json::from_slice::<String>(&canonical)?
        );
        assert!(decode_retired_custody_bootstrap_digest(&alternate).is_err());
        assert_eq!(decode_retired_custody_bootstrap_digest(&canonical)?, digest);
        Ok(())
    }

    #[tokio::test]
    #[allow(
        clippy::result_large_err,
        reason = "native startup failures remain inline in the original prepaid custody"
    )]
    async fn paired_replicated_fingerprint_preserves_installed_custody_binding() -> Result<()> {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let physical =
            crate::runtime_storage_fixtures::physical(directory.path(), Default::default())?;
        let originals = crate::administration::OriginalRecoveries::new(
            &physical.admission,
            crate::administration::OriginalRecoveryParticipants::one("acme"),
        )?;
        let node = {
            let mut constructor = originals.claim(0).await;
            constructor
                .begin_node()
                .map_err(|observed| observed.foreign_error())?
                .run_node(|| {
                    physical.create_new(
                        directory.path().join("persistent/node.kv"),
                        kasumi_store::test_utils::NODE_STORE_ID,
                    )
                })
                .map_err(|observed| observed.foreign_error())?
        };
        let stores = TenantStorageSet::initialize_catalogs_fixture(
            node.clone(),
            "acme".into(),
            Arc::new(LocalKeyProvider::new([34; 32])),
            Arc::new(LocalKeyProvider::new([35; 32])),
        )
        .await?;
        let config = example_config(
            kasumi_store::DirectoryPolicy::fixture(),
            kasumi_store::FileAllocationPolicy::fixture(),
        )?;
        let tenant = &config.tenants[0];
        let bootstrap = config
            .bootstrap(
                &tenant.initial_policy,
                &tenant.initial_limits,
                tenant.incarnation.as_deref(),
            )?
            .context("replicated fixture bootstrap missing")?;
        let binding = serde_json::to_vec(&("replicated", &bootstrap))?;
        let digest = "a".repeat(64);
        let manifest =
            format!(r#"{{"format":2,"bytes":1,"chunks":1,"digest":"{digest}"}}"#).into_bytes();
        let [node_id, group] =
            kasumi_raft::initial_storage_identity(1, &format!("acme/{}", bootstrap.incarnation))?;
        stores.write_batch(
            &[
                kasumi_store::WriteOp::put("engine.deployment", b"mode", binding.as_slice()),
                kasumi_store::WriteOp::put("engine.bootstrap", b"manifest", manifest.as_slice()),
            ],
            &[
                kasumi_store::WriteOp::put("engine.deployment", b"mode", binding.as_slice()),
                kasumi_store::WriteOp::put(
                    "raft.meta",
                    b"application_bootstrap_sha256",
                    serde_json::to_vec(&digest)?,
                ),
                node_id,
                group,
            ],
        )?;
        let expected = initial_bootstrap_fingerprint("acme", &binding, &digest)?;
        assert_eq!(
            persisted_replicated_bootstrap_fingerprint(&stores)?,
            expected
        );

        assert!(
            stores
                .custody()
                .store()
                .write_batch(&[kasumi_store::WriteOp::delete("engine.deployment", b"mode")])
                .is_err()
        );

        let mut substituted = bootstrap;
        substituted.incarnation = Uuid::new_v4().to_string();
        let different_binding = serde_json::to_vec(&("replicated", &substituted))?;
        assert!(
            stores
                .custody()
                .store()
                .write_batch(&[kasumi_store::WriteOp::put(
                    "engine.deployment",
                    b"mode",
                    different_binding,
                )])
                .is_err()
        );
        assert_eq!(
            persisted_replicated_bootstrap_fingerprint(&stores)?,
            expected
        );
        assert_eq!(
            persisted_bootstrap_fingerprint(stores.application())?,
            expected
        );
        assert_eq!(
            stores
                .application()
                .get("engine.deployment", b"mode")?
                .as_deref(),
            Some(binding.as_slice())
        );
        assert_eq!(
            stores
                .application()
                .get("engine.bootstrap", b"manifest")?
                .as_deref(),
            Some(manifest.as_slice())
        );
        stores.shutdown().await?;
        node.drain_initializers()
            .await
            .map_err(|failure| failure.observation())?;
        node.shutdown().await?;
        Ok(())
    }

    #[tokio::test]
    #[allow(
        clippy::result_large_err,
        reason = "native startup failures remain inline in the original prepaid custody"
    )]
    async fn persisted_bootstrap_fingerprint_requires_current_bounded_manifest() -> Result<()> {
        let digest = "a".repeat(64);
        let canonical =
            format!(r#"{{"format":2,"bytes":1,"chunks":1,"digest":"{digest}"}}"#).into_bytes();
        let expected = initial_bootstrap_fingerprint("acme", b"local-v1", &digest)?;
        let mut alternate = vec![b' '];
        alternate.extend_from_slice(&canonical);
        assert!(serde_json::from_slice::<serde_json::Value>(&alternate).is_ok());
        let oversized = vec![b' '; 257];
        for (manifest, valid) in [(canonical, true), (alternate, false), (oversized, false)] {
            // Each case is an initial publication. A malformed authenticated
            // first manifest tests the reader without replacing a bound row.
            let directory = kasumi_store::test_utils::private_tempdir()?;
            let physical =
                crate::runtime_storage_fixtures::physical(directory.path(), Default::default())?;
            let originals = crate::administration::OriginalRecoveries::new(
                &physical.admission,
                crate::administration::OriginalRecoveryParticipants::one("acme"),
            )?;
            let node = {
                let mut constructor = originals.claim(0).await;
                constructor
                    .begin_node()
                    .map_err(|observed| observed.foreign_error())?
                    .run_node(|| {
                        physical.create_new(
                            directory.path().join("persistent/node.kv"),
                            kasumi_store::test_utils::NODE_STORE_ID,
                        )
                    })
                    .map_err(|observed| observed.foreign_error())?
            };
            let stores = TenantStorageSet::initialize_catalogs_fixture(
                node.clone(),
                "acme".into(),
                Arc::new(LocalKeyProvider::new([34; 32])),
                Arc::new(LocalKeyProvider::new([35; 32])),
            )
            .await?;
            let [node_id, group] =
                kasumi_raft::initial_storage_identity(1, "acme/fingerprint-fixture")?;
            stores.write_batch(
                &[
                    kasumi_store::WriteOp::put("engine.deployment", b"mode", b"local-v1"),
                    kasumi_store::WriteOp::put(
                        "engine.bootstrap",
                        b"manifest",
                        manifest.as_slice(),
                    ),
                ],
                &[
                    kasumi_store::WriteOp::put("engine.deployment", b"mode", b"local-v1"),
                    kasumi_store::WriteOp::put(
                        "raft.meta",
                        b"application_bootstrap_sha256",
                        serde_json::to_vec(&digest)?,
                    ),
                    node_id,
                    group,
                ],
            )?;
            let fingerprint = persisted_bootstrap_fingerprint(stores.application());
            if valid {
                assert_eq!(fingerprint?, expected);
            } else if manifest.len() > 256 {
                let failure = fingerprint
                    .unwrap_err()
                    .downcast::<kasumi_store::TenantPointReadFailure>()?;
                assert_eq!(failure.stage(), "record bytes");
                let reader = failure.into_reader();
                assert_eq!(reader.phase(), kasumi_store::NodeReadPhase::Failed);
                assert_eq!(reader.finish(), kasumi_store::NodeReadPhase::Finished);
                assert_eq!(
                    reader.retire(),
                    kasumi_store::StorageCensusDisposition::Retired
                );
            } else {
                assert!(fingerprint.is_err());
            }
            assert_eq!(
                stores
                    .application()
                    .get("engine.bootstrap", b"manifest")?
                    .as_deref(),
                Some(manifest.as_slice())
            );
            stores.shutdown().await?;
            node.shutdown().await?;
        }
        Ok(())
    }

    #[test]
    fn runtime_config_requires_explicit_admission() {
        let mut encoded = serde_json::to_value(
            example_config(
                kasumi_store::DirectoryPolicy::fixture(),
                kasumi_store::FileAllocationPolicy::fixture(),
            )
            .unwrap(),
        )
        .unwrap();
        let decoded: RuntimeConfig = serde_json::from_value(encoded.clone()).unwrap();
        decoded.validate().unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), encoded);
        encoded.as_object_mut().unwrap().remove("admission");
        let error = serde_json::from_value::<RuntimeConfig>(encoded)
            .err()
            .unwrap();
        assert!(error.to_string().contains("missing field `admission`"));
    }

    fn installed_config_for_decode_test(mode: DeploymentMode) -> RuntimeConfig {
        let mut config = example_config(
            kasumi_store::DirectoryPolicy::fixture(),
            kasumi_store::FileAllocationPolicy::fixture(),
        )
        .unwrap();
        config.mode = mode;
        if mode == DeploymentMode::Standalone {
            config.replication = None;
            config.serving_authorities.clear();
            config.signer_verifier = None;
            for tenant in &mut config.tenants {
                tenant.serving = crate::serving_runtime::TenantServingConfig::Standalone {
                    installation_id: Uuid::from_u128(9),
                };
            }
        }
        config.validate().unwrap();
        config
    }

    #[test]
    fn runtime_config_load_requires_explicit_installed_incarnations() -> Result<()> {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let path = directory.path().join("kasumi.json");
        for mode in [DeploymentMode::Standalone, DeploymentMode::Replicated] {
            let config = installed_config_for_decode_test(mode);
            let original = serde_json::to_value(&config)?;
            std::fs::write(&path, serde_json::to_vec(&original)?)?;
            let loaded = RuntimeConfig::load(&path)?;
            assert_eq!(serde_json::to_value(&loaded)?, original);
            for pointer in ["/control", "/tenants/0"] {
                for (label, invalid, expected) in [
                    ("missing", None, "missing field `incarnation`"),
                    ("null", Some(serde_json::Value::Null), "expected a string"),
                    ("empty", Some(serde_json::json!("")), "incarnation"),
                    (
                        "nil",
                        Some(serde_json::json!(Uuid::nil().to_string())),
                        "incarnation cannot be nil",
                    ),
                    (
                        "malformed",
                        Some(serde_json::json!("not-an-incarnation")),
                        "invalid installed incarnation",
                    ),
                ] {
                    let mut encoded = original.clone();
                    let resource = encoded
                        .pointer_mut(pointer)
                        .unwrap()
                        .as_object_mut()
                        .unwrap();
                    match invalid {
                        Some(invalid) => {
                            resource.insert("incarnation".into(), invalid);
                        }
                        None => {
                            resource.remove("incarnation");
                        }
                    }
                    std::fs::write(&path, serde_json::to_vec(&encoded)?)?;
                    let error = RuntimeConfig::load(&path).unwrap_err();
                    assert!(
                        format!("{error:#}").contains(expected),
                        "{mode:?} {pointer} {label}: {error:#}"
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn runtime_validation_requires_installed_incarnations_and_preserves_local_fixtures() {
        for mode in [DeploymentMode::Standalone, DeploymentMode::Replicated] {
            let original = installed_config_for_decode_test(mode);
            let mut missing_control = original.clone();
            missing_control.hosted_control_mut().unwrap().incarnation = None;
            assert!(missing_control.validate().is_err());
            let mut missing_tenant = original;
            missing_tenant.tenants[0].incarnation = None;
            assert!(missing_tenant.validate().is_err());
        }
        let fixture = fixture_config();
        assert!(fixture.hosted_control().unwrap().incarnation.is_none());
        assert!(
            fixture
                .tenants
                .iter()
                .all(|tenant| tenant.incarnation.is_none())
        );
        fixture.validate().unwrap();
        // Constructed fixture state is not an installed nullable wire format.
        assert!(
            serde_json::from_value::<RuntimeConfig>(serde_json::to_value(fixture).unwrap())
                .is_err()
        );
    }

    #[test]
    fn runtime_config_load_requires_pinned_transit_ca_for_every_key_domain() -> Result<()> {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let path = directory.path().join("kasumi.json");
        let original =
            serde_json::to_value(installed_config_for_decode_test(DeploymentMode::Replicated))?;
        std::fs::write(&path, serde_json::to_vec(&original)?)?;
        RuntimeConfig::load(&path)?;
        for pointer in [
            "/control/keys",
            "/control/custody_keys",
            "/security_audit/keys",
            "/tenants/0/keys",
            "/tenants/0/custody_keys",
            "/signer_verifier/keys",
        ] {
            for (label, invalid, expected) in [
                ("missing", None, "missing field `ca_certificate`"),
                (
                    "null",
                    Some(serde_json::Value::Null),
                    "expected path string",
                ),
                (
                    "relative",
                    Some(serde_json::json!("openbao-ca.pem")),
                    "paths must be absolute",
                ),
            ] {
                let mut encoded = original.clone();
                let provider = encoded
                    .pointer_mut(pointer)
                    .unwrap()
                    .as_object_mut()
                    .unwrap();
                match invalid {
                    Some(invalid) => {
                        provider.insert("ca_certificate".into(), invalid);
                    }
                    None => {
                        provider.remove("ca_certificate");
                    }
                }
                std::fs::write(&path, serde_json::to_vec(&encoded)?)?;
                let error = RuntimeConfig::load(&path).unwrap_err();
                assert!(
                    format!("{error:#}").contains(expected),
                    "{pointer} {label}: {error:#}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn operator_example_is_valid_secret_free_and_rejects_inline_credentials() {
        let config = example_config(
            kasumi_store::DirectoryPolicy::fixture(),
            kasumi_store::FileAllocationPolicy::fixture(),
        )
        .unwrap();
        config.validate().unwrap();
        let mut value = serde_json::to_value(&config).unwrap();
        assert!(value["tenants"][0]["keys"].get("token").is_none());
        value["tenants"][0]["keys"]["token"] = serde_json::json!("must-not-be-accepted");
        assert!(serde_json::from_value::<RuntimeConfig>(value).is_err());
    }

    #[test]
    fn rejects_shared_wrapping_keys_reserved_tenants_and_ambiguous_listeners() {
        let mut config = fixture_config();
        config.hosted_control_mut().unwrap().keys = config.tenants[0].keys.clone();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.tenants[0].custody_keys = config.tenants[0].keys.clone();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.hosted_control_mut().unwrap().custody_keys = config.tenants[0].custody_keys.clone();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.security_audit.keys = config.tenants[0].keys.clone();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.tenants[0].tenant = CONTROL_TENANT.into();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.tenants[0].tenant = "kasumi.custody/other".into();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.tenants.push(config.tenants[0].clone());
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.admin.listen = config.mcp.listen;
        assert!(config.validate().is_err());
    }

    #[test]
    fn rejects_cleartext_credential_urls_ambient_variable_names_and_missing_administrators() {
        let mut config = fixture_config();
        config.tenants[0].keys.transit_mut().unwrap().endpoint = "http://localhost:8200".into();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.tenants[0].keys.transit_mut().unwrap().endpoint =
            "https://user:password@localhost".into();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.tenants[0].keys.transit_mut().unwrap().token_file = "HOME".into();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.tenants[0].keys.transit_mut().unwrap().key_name = "../different-key".into();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.tenants[0].initial_policy = Policy::default();
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.hosted_control_mut().unwrap().initial_policy.grants[0].actions =
            BTreeSet::from([Action::Admin]);
        assert!(config.validate().is_err());
        let mut config = fixture_config();
        config.admin.tls.private_key = "relative-key.pem".into();
        assert!(config.validate().is_err());
    }

    fn replicated() -> RuntimeConfig {
        let mut config = fixture_config();
        config.mode = DeploymentMode::Replicated;
        config.hosted_control_mut().unwrap().incarnation = Some(uuid::Uuid::new_v4().to_string());
        config.tenants[0].incarnation = Some(uuid::Uuid::new_v4().to_string());
        let mut listener = config.admin.clone();
        listener.listen = "127.0.0.1:9446".parse().unwrap();
        config.replication = Some(ReplicationConfig {
            initial_voters: BTreeSet::from([1, 2, 3]),
            node_id: 1,
            listener,
            peers: (1..=3)
                .map(|id| ReplicaConfig {
                    node_id: id,
                    endpoint: format!("https://node-{id}.example:9446"),
                    certificate_pins: vec![format!("{id:064x}")],
                    failure_domain: format!("zone-{id}"),
                })
                .collect(),
        });
        config
    }

    #[test]
    fn replication_requires_explicit_original_voters_when_decoding_and_validating() {
        let original = replicated().replication.unwrap();
        let mut encoded = serde_json::to_value(&original).unwrap();
        encoded.as_object_mut().unwrap().remove("initial_voters");
        assert!(serde_json::from_value::<ReplicationConfig>(encoded.clone()).is_err());
        encoded["initial_voters"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<ReplicationConfig>(encoded.clone()).is_err());
        encoded["initial_voters"] = serde_json::json!([]);
        let empty: ReplicationConfig = serde_json::from_value(encoded).unwrap();
        assert!(empty.voters().is_err());
        assert!(empty.validate().is_err());
        let mut expanded = original;
        expanded.peers.push(ReplicaConfig {
            node_id: 4,
            endpoint: "https://node-4.example:9446".into(),
            certificate_pins: vec![format!("{:064x}", 4)],
            failure_domain: "zone-4".into(),
        });
        expanded.node_id = 4;
        expanded.validate().unwrap();
        assert_eq!(expanded.voters().unwrap(), BTreeSet::from([1, 2, 3]));
        for invalid in [
            BTreeSet::new(),
            BTreeSet::from([1, 2]),
            BTreeSet::from([1, 2, 5]),
            BTreeSet::from([1, 2, 3, 4]),
        ] {
            expanded.initial_voters = invalid;
            assert!(expanded.validate().is_err());
        }
    }

    #[test]
    fn replication_is_explicit_three_voters_with_unique_pins_and_domains() {
        replicated().validate().unwrap();
        let mut config = fixture_config();
        config.mode = DeploymentMode::Replicated;
        assert!(config.validate().is_err());
        let mut config = replicated();
        config.mode = DeploymentMode::Standalone;
        assert!(config.validate().is_err());
        let mut config = replicated();
        config.replication.as_mut().unwrap().peers.pop();
        assert!(config.validate().is_err());
        let mut config = replicated();
        config.replication.as_mut().unwrap().peers[1].failure_domain = "zone-1".into();
        assert!(config.validate().is_err());
        let mut config = replicated();
        config.replication.as_mut().unwrap().peers[1].certificate_pins =
            vec![format!("{:064x}", 1)];
        assert!(config.validate().is_err());
        let mut config = replicated();
        config.tenants[0].incarnation = None;
        assert!(config.validate().is_err());
        let mut config = replicated();
        config.replication.as_mut().unwrap().node_id = 4;
        assert!(config.validate().is_err());
    }

    #[tokio::test]
    async fn service_audit_survives_reopen_and_tenant_sealing_and_fails_closed_at_quota() {
        let dir = kasumi_store::test_utils::private_tempdir().unwrap();
        let physical =
            crate::runtime_storage_fixtures::physical(dir.path(), Default::default()).unwrap();
        let path = dir.path().join("persistent/node.kv");
        let node = physical
            .create_new(&path, kasumi_store::test_utils::NODE_STORE_ID)
            .unwrap();
        let keys = Arc::new(LocalKeyProvider::new([33; 32]));
        let clock = Arc::new(ManualClock::new());
        let service = TenantStore::initialize_catalog_fixture_with_clock(
            node.clone(),
            SECURITY_TENANT.into(),
            keys.clone(),
            clock.clone(),
        )
        .await
        .unwrap();
        let tenant = TenantStore::initialize_catalog_fixture_with_clock(
            node.clone(),
            "acme".into(),
            Arc::new(LocalKeyProvider::new([34; 32])),
            clock.clone(),
        )
        .await
        .unwrap();
        let audit = SecurityAudit::initialize(
            service.clone(),
            kasumi_types::AuditRetentionBudget::default(),
            physical.admission.clone(),
        )
        .unwrap();
        audit
            .record(lifecycle(SecurityEventKind::NodeStarted))
            .await
            .unwrap();
        tenant.seal();
        audit
            .record(SecurityEvent {
                kind: SecurityEventKind::TenantSealed,
                principal: Some("principal".into()),
                tenant: Some("acme".into()),
                request_id: uuid::Uuid::new_v4().to_string(),
                outcome: SecurityOutcome::Denied,
            })
            .await
            .unwrap();
        assert_eq!(service.scan("security.audit").unwrap().len(), 2);
        assert!(
            audit
                .record(lifecycle(SecurityEventKind::NodeStopping))
                .await
                .is_ok()
        );
        audit.shutdown().await.unwrap();
        drop(audit);
        drop(service);
        drop(tenant);
        node.shutdown().await.unwrap();
        let node = physical
            .open_existing(&path, kasumi_store::test_utils::NODE_STORE_ID)
            .unwrap();
        let service = TenantStore::open_existing_fixture_with_clock(
            node.clone(),
            SECURITY_TENANT.into(),
            keys,
            clock,
        )
        .await
        .unwrap();
        let audit = SecurityAudit::open(
            service.clone(),
            kasumi_types::AuditRetentionBudget::default(),
            physical.admission.clone(),
        )
        .unwrap();
        assert!(
            audit
                .record(lifecycle(SecurityEventKind::NodeStarted))
                .await
                .is_ok()
        );
        assert_eq!(service.scan("security.audit").unwrap().len(), 4);
        audit.shutdown().await.unwrap();
        node.shutdown().await.unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn private_key_file_permissions_are_checked_on_opened_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = kasumi_store::test_utils::private_tempdir().unwrap();
        let path = dir.path().join("key.pem");
        std::fs::write(&path, b"test private material").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_private_file(&path, 1024).is_err());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            &*read_private_file(&path, 1024).unwrap(),
            b"test private material"
        );
        assert!(read_private_file(&path, 4).is_err());
        let link = dir.path().join("linked-key.pem");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(read_private_file(&link, 1024).is_err());
        let directory = dir.path().join("directory-key.pem");
        kasumi_store::private_files::create_directory(&directory).unwrap();
        assert!(read_private_file(&directory, 1024).is_err());
    }

    #[test]
    fn staged_topology_permits_supersets_but_rejects_changed_pins_and_removed_routes() {
        use kasumi_engine::control::{
            ControlNode, ControlTopology, DeploymentMode as Mode, TenantRoute,
        };
        let node = ControlNode {
            endpoint: "https://node-1.example".into(),
            failure_domain: "zone-1".into(),
            certificate_pins: BTreeSet::from(["ab".repeat(32)]),
        };
        let durable = ControlTopology {
            nodes: BTreeMap::from([(1, node.clone())]),
            tenants: BTreeMap::from([(
                "acme".into(),
                TenantRoute {
                    incarnation: uuid::Uuid::new_v4().to_string(),
                    mode: Mode::Local,
                    voters: BTreeSet::from([1]),
                },
            )]),
        };
        let mut configured = durable.clone();
        configured.nodes.insert(
            2,
            ControlNode {
                endpoint: "https://node-2.example".into(),
                failure_domain: "zone-2".into(),
                certificate_pins: BTreeSet::from(["cd".repeat(32)]),
            },
        );
        configured
            .tenants
            .insert("beta".into(), durable.tenants["acme"].clone());
        validate_configured_topology(&durable, &configured).unwrap();
        let mut changed = configured.clone();
        changed.nodes.get_mut(&1).unwrap().certificate_pins = BTreeSet::from(["ef".repeat(32)]);
        assert!(validate_configured_topology(&durable, &changed).is_err());
        let mut changed = configured.clone();
        changed.nodes.get_mut(&1).unwrap().failure_domain = "different-zone".into();
        assert!(validate_configured_topology(&durable, &changed).is_err());
        configured.tenants.remove("acme");
        assert!(validate_configured_topology(&durable, &configured).is_err());
        assert!(serde_json::from_value::<crate::administration::ManagementCommand>(serde_json::json!({"operation":"prepare_tenant","tenant":"beta","key_name":"caller-key"})).is_err());
    }

    #[test]
    fn replicated_control_origin_identity_matches_genesis_for_root_url_forms() {
        for trailing_slash in [false, true] {
            let mut config = example_config(
                kasumi_store::DirectoryPolicy::fixture(),
                kasumi_store::FileAllocationPolicy::fixture(),
            )
            .unwrap();
            if trailing_slash {
                for peer in &mut config.replication.as_mut().unwrap().peers {
                    peer.endpoint.push('/');
                }
            }
            let bootstrap = crate::control_genesis::bootstrap(&config).unwrap();
            let kasumi_engine::ReplicatedGenesis::Control(genesis) = bootstrap.genesis else {
                panic!("replicated Control enrollment lost its genesis");
            };
            for (id, node) in &genesis.topology.nodes {
                assert_eq!(node.endpoint, format!("https://node-{id}.example:9446"));
            }
            let configured = kasumi_engine::control::ControlTopology {
                nodes: config
                    .replication
                    .as_ref()
                    .unwrap()
                    .control_nodes()
                    .unwrap(),
                tenants: genesis.topology.tenants.clone(),
            };
            validate_configured_topology(&genesis.topology, &configured).unwrap();
            let mut substituted = configured;
            substituted.nodes.get_mut(&2).unwrap().endpoint =
                "https://different-node.example:9446".into();
            assert!(validate_configured_topology(&genesis.topology, &substituted).is_err());
        }
    }

    #[test]
    fn admin_client_requires_https_server_pin_and_runtime_token_reference() {
        let config = AdminClientConfig {
            endpoint: "https://localhost:9445".into(),
            identity: TlsFiles {
                certificate: "/cert.pem".into(),
                private_key: "/key.pem".into(),
            },
            server_ca: "/ca.pem".into(),
            server_certificate_pins: vec!["ab".repeat(32)],
            token_file: "/etc/kasumi/credentials/admin-token".into(),
        };
        config.validate().unwrap();
        let mut bad = config.clone();
        bad.endpoint = "http://localhost:9445".into();
        assert!(bad.validate().is_err());
        let mut bad = config.clone();
        bad.server_certificate_pins.clear();
        assert!(bad.validate().is_err());
        let mut bad = config;
        bad.token_file = "inline-token-value".into();
        assert!(bad.validate().is_err());
    }
}

#[cfg(test)]
mod lifecycle_tests {
    // Each fixture runs real replicas concurrently. Serialize separate fixtures
    // so unrelated storage/TLS bootstrap storms do not consume their test deadlines.
    pub(super) static LIFECYCLE_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    use super::*;
    use axum::{
        Json, Router,
        extract::{Path as AxumPath, State},
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
        routing::post,
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    use kasumi_store::{KeyProvider, WrappedKey, test_utils::LocalKeyProvider};
    use kasumi_types::{CollectionDefinition, Mutation, MutationBatch, Operation};
    use sha2::{Digest, Sha256};

    #[derive(Default)]
    struct TransitFixture {
        keys: Mutex<BTreeMap<String, Arc<LocalKeyProvider>>>,
    }
    async fn transit(
        State(fixture): State<Arc<TransitFixture>>,
        AxumPath(operation): AxumPath<String>,
        headers: HeaderMap,
        Json(body): Json<serde_json::Value>,
    ) -> Response {
        if headers
            .get("x-vault-token")
            .is_none_or(|value| value != "test-runtime-token")
        {
            return StatusCode::FORBIDDEN.into_response();
        }
        let (operation, key_name) = operation.rsplit_once('/').unwrap();
        let key = fixture
            .keys
            .lock()
            .unwrap()
            .entry(key_name.into())
            .or_insert_with(|| Arc::new(LocalKeyProvider::new(Sha256::digest(key_name).into())))
            .clone();
        match operation {
            "datakey/plaintext" => {
                let generated = key.generate_key(key_name).await.unwrap();
                Json(serde_json::json!({"data":{"plaintext":STANDARD.encode(generated.plaintext.as_bytes()),"ciphertext":format!("vault:v{}:{}",generated.wrapped.version,generated.wrapped.ciphertext)}})).into_response()
            }
            "rewrap" => {
                Json(serde_json::json!({"data":{"ciphertext":body["ciphertext"]}})).into_response()
            }
            "decrypt" => {
                let ciphertext = body["ciphertext"].as_str().unwrap();
                let rest = ciphertext.strip_prefix("vault:v").unwrap();
                let (version, ciphertext) = rest.split_once(':').unwrap();
                let wrapped = WrappedKey {
                    provider: "test-only".into(),
                    key_ref: key.key_ref().into(),
                    ciphertext: ciphertext.into(),
                    version: version.parse().unwrap(),
                    context: Some(key_name.into()),
                };
                match key.unwrap_key(key_name,&wrapped).await {
                    Ok(plaintext)=>Json(serde_json::json!({"data":{"plaintext":STANDARD.encode(plaintext.as_bytes())}})).into_response(),
                    Err(_)=>StatusCode::FORBIDDEN.into_response(),
                }
            }
            _ => StatusCode::NOT_FOUND.into_response(),
        }
    }
    struct FixtureAudit;
    #[async_trait::async_trait]
    impl tls::TlsHandshakeAudit for FixtureAudit {
        async fn record(&self, _: &tls::TlsHandshakeEvent) -> Result<()> {
            Ok(())
        }
    }

    fn certificate_files(dir: &Path) -> (TlsFiles, Vec<u8>) {
        save_certificate(dir, "server", crate::tls::fixture_identity().unwrap())
    }

    fn external_certificate_files(dir: &Path) -> (TlsFiles, Vec<u8>) {
        let identity =
            rcgen::generate_simple_self_signed(vec!["localhost".into(), "127.0.0.1".into()])
                .unwrap();
        save_certificate(dir, "external", identity)
    }

    fn save_certificate(
        dir: &Path,
        name: &str,
        identity: rcgen::CertifiedKey<rcgen::KeyPair>,
    ) -> (TlsFiles, Vec<u8>) {
        let rcgen::CertifiedKey { cert, signing_key } = identity;
        let files = TlsFiles {
            certificate: dir.join(format!("{name}.pem")),
            private_key: dir.join(format!("{name}-key.pem")),
        };
        let pem = cert.pem().into_bytes();
        std::fs::write(&files.certificate, &pem).unwrap();
        std::fs::write(&files.private_key, signing_key.serialize_pem()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&files.private_key, std::fs::Permissions::from_mode(0o600))
                .unwrap();
        }
        (files, pem)
    }
    fn listening_addresses() -> [SocketAddr; 3] {
        let listeners = (0..3)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect::<Vec<_>>();
        std::array::from_fn(|index| listeners[index].local_addr().unwrap())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn startup_and_serving_drains_finish_live_tls_requests_before_reopening_node() {
        use std::{
            future::{Future, poll_fn},
            task::Poll,
        };

        struct PausedRequest {
            node: NodeStore,
            entered: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
            release: Arc<tokio::sync::Notify>,
        }
        async fn paused(State(state): State<Arc<PausedRequest>>) -> &'static str {
            state
                .entered
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(())
                .unwrap();
            state.release.notified().await;
            // Keep the real node owner across the pending HTTP request.
            assert!(matches!(
                state.node.locator().try_borrow(),
                kasumi_store::NodeStoreLookup::Active(original) if kasumi_store::NodeStore::ptr_eq(&original, &state.node)
            ));
            state.node.shutdown().await.unwrap();
            "finished"
        }

        // Startup failure/cancellation drain only the cluster listener; ordinary
        // serving shutdown also drains data listeners and joins reconciliation.
        for startup in [true, false] {
            let directory = kasumi_store::test_utils::private_tempdir().unwrap();
            let physical =
                crate::runtime_storage_fixtures::physical(directory.path(), Default::default())
                    .unwrap();
            let path = directory.path().join("persistent/listener.kv");
            let node = physical
                .create_new(&path, kasumi_store::test_utils::NODE_STORE_ID)
                .unwrap();
            let weak = node.locator();
            let mut weak_retirement = node.clone().retire();
            let (files, pem) = certificate_files(directory.path());
            let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!(
                "https://localhost:{}/pause",
                socket.local_addr().unwrap().port()
            );
            let (entered, ready) = tokio::sync::oneshot::channel();
            let release = Arc::new(tokio::sync::Notify::new());
            let state = Arc::new(PausedRequest {
                node: node.clone(),
                entered: Mutex::new(Some(entered)),
                release: release.clone(),
            });
            let router = Router::new()
                .route("/pause", post(paused))
                .with_state(state);
            let mut tasks = ServingTasks::new();
            if !startup {
                let owner = node.clone();
                let mut maintenance_stop = tasks.data_stop.subscribe();
                let (started, running) = tokio::sync::oneshot::channel();
                tasks.maintenance.spawn(async move {
                    let _owner = owner;
                    let _ = started.send(());
                    let _ = maintenance_stop.changed().await;
                    Ok(())
                });
                running.await.unwrap();
            }
            drop(node);
            let notices = if startup {
                tasks.cluster_stop.subscribe()
            } else {
                tasks.data_stop.subscribe()
            };
            tasks.spawn_listener(tls::serve_tls(
                socket,
                kasumi_transport::server_config(
                    &files.load().unwrap(),
                    ClientAuthentication::OAuth,
                )
                .unwrap(),
                router,
                ListenerLimits::default(),
                Arc::new(FixtureAudit),
                notices.clone(),
            ));
            let client = crate::tls::fixture_http1_client(&pem).build().unwrap();
            let response = tokio::spawn(async move {
                client
                    .post(endpoint)
                    .send()
                    .await
                    .unwrap()
                    .text()
                    .await
                    .unwrap()
            });
            tokio::time::timeout(Duration::from_secs(10), ready)
                .await
                .unwrap()
                .unwrap();
            let mut draining = Box::pin(tasks.shutdown());
            assert!(poll_fn(|cx| Poll::Ready(draining.as_mut().poll(cx).is_pending())).await);
            assert!(*notices.borrow());
            assert!(
                matches!(weak.try_borrow(), kasumi_store::NodeStoreLookup::Active(_)),
                "the live request must still own the node"
            );
            release.notify_one();
            tokio::time::timeout(Duration::from_secs(10), draining)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(response.await.unwrap(), "finished");
            drop(tasks);
            assert!(
                {
                    assert_eq!(
                        weak_retirement.retry(),
                        kasumi_store::StorageCensusDisposition::Retired
                    );
                    matches!(weak.try_borrow(), kasumi_store::NodeStoreLookup::Missing)
                },
                "listener or request retained the node after drain"
            );
            // No delay or lock retry after the same drain used by every serve exit.
            physical
                .open_existing(&path, kasumi_store::test_utils::NODE_STORE_ID)
                .unwrap()
                .shutdown()
                .await
                .unwrap();
        }
    }

    fn replica_diagnostics(databases: &[Arc<kasumi_engine::Database>]) -> String {
        databases
            .iter()
            .map(|database| format!("{:?}", database.raft_group().metrics()))
            .collect::<Vec<_>>()
            .join("\n")
    }
    async fn quorum_ready_leader(databases: &[Arc<kasumi_engine::Database>], stage: &str) -> usize {
        let mut last_barrier = "no leader observed".to_owned();
        let result=tokio::time::timeout(Duration::from_secs(20),async {
            loop {
                for (index,database) in databases.iter().enumerate() {
                    database.raft_group().check_access().expect("fixture replica must remain available");
                    let before=database.raft_group().raft().metrics().borrow().clone();
                    if before.current_leader!=Some(before.id) { continue; }
                    let result=tokio::time::timeout(Duration::from_secs(5),database.raft_group().raft().ensure_linearizable()).await;
                    match result {
                        Ok(Ok(read_log))=>{
                            database.raft_group().check_access().unwrap();
                            let after=database.raft_group().raft().metrics().borrow().clone();
                            if after.current_leader==Some(after.id) && after.current_term==before.current_term && after.last_applied>=read_log {
                                return index;
                            }
                            last_barrier=format!("node {} changed leadership or application after successful barrier: {before:?} -> {after:?}",index+1);
                        }
                        Ok(Err(error))=>{
                            assert!(error.api_error().is_some(),"fatal readiness failure at {stage}: {error:?}\n{}",replica_diagnostics(databases));
                            // The only nonfatal errors here are ForwardToLeader
                            // and QuorumNotEnough. Retain the actual Raft error,
                            // rather than the public API's redacted Unavailable.
                            last_barrier=format!("node {} barrier={error:?} before={before:?}",index+1);
                        }
                        Err(error)=>last_barrier=format!("node {} barrier deadline={error:?} before={before:?}",index+1),
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }).await;
        result.unwrap_or_else(|_| {
            panic!(
                "{stage}: no quorum-ready leader; last {last_barrier}\n{}",
                replica_diagnostics(databases)
            )
        })
    }
    /// Use only for idempotent restore stages and reads. A successful readiness
    /// check is not a leadership lease; the following operation may still lose
    /// quorum/leadership and must resolve against the current committed state.
    async fn on_quorum_leader<T, F, Fut>(
        databases: &[Arc<kasumi_engine::Database>],
        stage: &str,
        mut operation: F,
    ) -> (usize, T)
    where
        F: FnMut(usize) -> Fut,
        Fut: std::future::Future<Output = kasumi_types::Result<T>>,
    {
        let mut last_error = "operation not attempted".to_owned();
        let result = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let index = quorum_ready_leader(databases, stage).await;
                match operation(index).await {
                    Ok(value) => return (index, value),
                    Err(error)
                        if matches!(
                            error.code,
                            kasumi_types::ErrorCode::Unavailable
                                | kasumi_types::ErrorCode::UnknownOutcome
                        ) =>
                    {
                        last_error = format!("node {}: {error:?}", index + 1);
                    }
                    Err(error) => panic!(
                        "unexpected {stage} failure: {error:?}\n{}",
                        replica_diagnostics(databases)
                    ),
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        result.unwrap_or_else(|_| {
            panic!(
                "{stage} did not resolve after quorum/leadership changes; {last_error}\n{}",
                replica_diagnostics(databases)
            )
        })
    }

    fn staged_config(base: &TenantConfig, tenant: &str, incarnation: String) -> TenantConfig {
        let mut next = base.clone();
        next.tenant = tenant.into();
        next.incarnation = Some(incarnation);
        next.keys.transit_mut().unwrap().key_name = format!("{tenant}-wrapping-key");
        next.custody_keys.transit_mut().unwrap().key_name = format!("{tenant}-custody-key");
        next.initial_policy.grants = vec![Grant {
            principal: format!("{tenant}-admin"),
            collection: None,
            actions: BTreeSet::from([Action::Read, Action::Write, Action::Admin, Action::Audit]),
        }];
        next
    }

    async fn exercise_provisioning(
        managers: &[Arc<crate::administration::Administration>],
        controls: &[Arc<kasumi_engine::Database>],
        handles: &[recovery_fixture::Handles],
        registries: &[DatabaseRegistry],
        operator: RequestContext,
    ) {
        use crate::administration::ManagementCommand as M;
        let tenant = "beta";
        let beta = RequestContext {
            tenant: tenant.into(),
            principal: "beta-admin".into(),
            ..operator.clone()
        };
        for (manager, registry) in managers.iter().zip(registries) {
            assert!(registry.database(&beta).is_err());
            assert!(manager.prepare(beta.clone(), M::Status {}).is_err());
            assert!(
                manager
                    .execute_for_test(
                        beta.clone(),
                        M::ApproveTenant {
                            tenant: tenant.into()
                        }
                    )
                    .await
                    .is_err()
            );
            assert!(
                manager
                    .execute_for_test(
                        RequestContext {
                            principal: "not-an-operator".into(),
                            ..operator.clone()
                        },
                        M::PrepareTenant {
                            tenant: tenant.into()
                        }
                    )
                    .await
                    .is_err()
            );
            assert!(
                manager
                    .execute_for_test(
                        operator.clone(),
                        M::PrepareTenant {
                            tenant: tenant.into()
                        }
                    )
                    .await
                    .is_err()
            );
        }
        let mut approval_errors = vec!["not attempted".to_owned(); managers.len()];
        let approved = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                for (index, (manager, control)) in managers.iter().zip(controls).enumerate() {
                    let metrics = control.raft_group().raft().metrics().borrow().clone();
                    if metrics.current_leader == Some(metrics.id) {
                        approval_errors[index] = "leader approval attempt in flight".to_owned();
                        match crate::api::mutation_release(
                            manager
                                .execute_for_test(
                                    operator.clone(),
                                    M::ApproveTenant {
                                        tenant: tenant.into(),
                                    },
                                )
                                .await,
                        ) {
                            Ok(_) => return,
                            Err(error) => {
                                approval_errors[index] = format!("{error:#}");
                                if !matches!(
                                    error.code,
                                    kasumi_types::ErrorCode::Unavailable
                                        | kasumi_types::ErrorCode::UnknownOutcome
                                ) {
                                    panic!(
                                        "configured tenant approval failed: {error:#}; Control={}",
                                        replica_diagnostics(controls)
                                    );
                                }
                                let ready =
                                    quorum_ready_leader(controls, "resolve tenant approval").await;
                                match managers[ready].exact_enrollment_approved_for_test(tenant) {
                                    Ok(Some(true)) => return,
                                    Ok(Some(false)) => {
                                        panic!(
                                            "committed tenant approval differs from configuration"
                                        )
                                    }
                                    Ok(None) => {}
                                    Err(read_error) => {
                                        approval_errors[ready] =
                                            format!("approval resolution failed: {read_error:#}");
                                    }
                                }
                            }
                        }
                    } else {
                        approval_errors[index] = format!(
                            "not leader; leader={:?} state={:?}",
                            metrics.current_leader, metrics.state
                        );
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        approved.unwrap_or_else(|_| {
            let controls = controls
                .iter()
                .map(|control| {
                    let metrics = control.raft_group().raft().metrics().borrow().clone();
                    format!(
                        "node={} leader={:?} state={:?} term={} applied={:?}",
                        metrics.id,
                        metrics.current_leader,
                        metrics.state,
                        metrics.current_term,
                        metrics.last_applied
                    )
                })
                .collect::<Vec<_>>();
            panic!(
                "configured tenant approval timed out: last errors={approval_errors:?}; Control={controls:?}"
            )
        });
        // Neither control approval nor one prepared replica publishes data.
        assert!(
            managers[0]
                .execute_for_test(
                    operator.clone(),
                    M::InitializeTenant {
                        tenant: tenant.into()
                    }
                )
                .await
                .is_err()
        );
        for (index, manager) in managers.iter().enumerate() {
            // Preparation is local to each replica, while its administration
            // authorization requires a fresh quorum on that replica's Control
            // group. Elect each member before preparing its own tenant state.
            recovery_fixture::elect_control_member_for_local_preparation(controls, handles, index)
                .await;
            let mut last_error = "prepare not attempted".to_owned();
            let prepared = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    match manager
                        .execute_for_test(
                            operator.clone(),
                            M::PrepareTenant {
                                tenant: tenant.into(),
                            },
                        )
                        .await
                    {
                        Ok(_) => break,
                        Err(error) => last_error = format!("{error:#}"),
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await;
            prepared.unwrap_or_else(|_| {
                panic!(
                    "configured tenant preparation timed out on manager {}: {}; Control metrics={:?}",
                    index + 1,
                    last_error,
                    controls[index].raft_group().raft().metrics().borrow().clone()
                )
            });
            assert!(registries[index].database(&beta).is_err());
            if index == 0 && managers.len() > 1 {
                assert!(
                    manager
                        .execute_for_test(
                            operator.clone(),
                            M::InitializeTenant {
                                tenant: tenant.into()
                            }
                        )
                        .await
                        .is_err()
                );
            }
        }
        // Initialization is restricted to the lowest configured data voter.
        // It also needs that node's Control administration barrier.
        recovery_fixture::elect_control_member_for_local_preparation(controls, handles, 0).await;
        managers[0]
            .execute_for_test(
                operator.clone(),
                M::InitializeTenant {
                    tenant: tenant.into(),
                },
            )
            .await
            .unwrap();
        for registry in registries {
            assert!(registry.database(&beta).is_err());
        }
        for manager in managers {
            assert!(
                manager
                    .execute_for_test(
                        operator.clone(),
                        M::ActivateTenant {
                            tenant: tenant.into(),
                            expected_topology_version: 0
                        }
                    )
                    .await
                    .is_err()
            );
        }
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                for (manager, control) in managers.iter().zip(controls) {
                    let metrics = control.raft_group().raft().metrics().borrow().clone();
                    if metrics.current_leader == Some(metrics.id) {
                        let topology = kasumi_engine::control::ControlPlane::new(control.clone())
                            .unwrap()
                            .topology(&operator)
                            .await;
                        if let Ok(Some(topology)) = topology
                            && manager
                                .execute_for_test(
                                    operator.clone(),
                                    M::ActivateTenant {
                                        tenant: tenant.into(),
                                        expected_topology_version: topology.version,
                                    },
                                )
                                .await
                                .is_ok()
                        {
                            return;
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        })
        .await
        .unwrap();
        tokio::time::timeout(Duration::from_secs(10), async {
            while registries
                .iter()
                .any(|registry| registry.database(&beta).is_err())
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        for registry in registries {
            let db = registry.database(&beta).unwrap();
            db.engine().authorize(&beta, None, Action::Admin).unwrap();
            // Routing approval does not copy the operator's control grant into a tenant.
            assert!(
                db.engine()
                    .authorize(
                        &RequestContext {
                            tenant: tenant.into(),
                            ..operator.clone()
                        },
                        None,
                        Action::Admin
                    )
                    .is_err()
            );
        }
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                for registry in registries {
                    let db = registry.database(&beta).unwrap();
                    if db
                        .administer(
                            beta.clone(),
                            Operation::CreateCollection(CollectionDefinition {
                                retention_class:
                                    kasumi_types::CollectionRetentionClass::Operational,
                                write_mode: kasumi_types::CollectionWriteMode::Mutable,
                                name: "onboarded".into(),
                                schema: serde_json::json!({"type":"object"}),
                                indexes: vec![],
                                strict_read_audit: false,
                            }),
                        )
                        .await
                        .is_ok()
                    {
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
    }

    include!("runtime_custody_tests.rs");
    include!("runtime_serving_tests.rs");
    include!("runtime_startup_tests.rs");
    include!("runtime_mcp_tests.rs");

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn local_runtime_opens_real_transit_tls_publishes_control_serves_and_reopens_durable_state()
     {
        let dir = kasumi_store::test_utils::private_tempdir().unwrap();
        let (files, pem) = certificate_files(dir.path());
        let (external, _) = external_certificate_files(dir.path());
        let mock_socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let transit_endpoint = format!(
            "https://localhost:{}",
            mock_socket.local_addr().unwrap().port()
        );
        let router = Router::new()
            .route("/v1/transit/{*operation}", post(transit))
            .with_state(Arc::new(TransitFixture::default()));
        let (mock_stop, mock_shutdown) = watch::channel(false);
        let mock = tokio::spawn(tls::serve_tls(
            mock_socket,
            kasumi_transport::external_service_fixture(&external.load().unwrap()).unwrap(),
            router,
            ListenerLimits::default(),
            Arc::new(FixtureAudit),
            mock_shutdown,
        ));
        let mut config = fixture_config();
        config.persistent_disk = crate::persistent_disk::fixture_config(&dir.path().join("data"));
        config.database_path = dir.path().join("data/node.kv");
        config.scratch_disk.directory = dir.path().join("scratch");
        config.mcp.tls = files.clone();
        config.native.tls = files.clone();
        config.admin.tls = files.clone();
        config.native.client_ca = files.certificate.clone();
        config.admin.client_ca = files.certificate.clone();
        let [mcp, native, admin] = listening_addresses();
        config.mcp.listen = mcp;
        config.native.listen = native;
        config.admin.listen = admin;
        config.mcp.protocol =
            McpConfig::new(format!("https://localhost:{}/mcp", mcp.port())).unwrap();
        let hosted = config.control.as_mut().unwrap();
        for transit in [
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
            let transit = transit.transit_mut().unwrap();
            transit.endpoint = transit_endpoint.clone();
            transit.ca_certificate = external.certificate.clone();
        }
        let context = RequestContext {
            authorization: kasumi_types::RequestAuthorization::service_identity(),
            principal: "acme-admin".into(),
            tenant: "acme".into(),
            scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin, Action::Audit]),
            request_id: uuid::Uuid::new_v4().to_string(),
        };
        let client = crate::tls::fixture_client(&pem, None)
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        // Preserve this fixture's former backup work budget alongside the
        // charged audit KV escrow and its equal protected maintenance lane.
        let former_total = config.admission.resolved_fixture_total_bytes().unwrap();
        config.admission.max_inflight_bytes = Some(
            former_total
                .checked_add(4 * kasumi_types::AuditRetentionBudget::MAINTENANCE_BYTES)
                .unwrap(),
        );
        let storage = crate::runtime_storage_fixtures::configure(&mut config).unwrap();
        create_fixture_node(&config, &storage).await;
        let mut incarnation = None;
        for round in 0..3 {
            let runtime = NodeRuntime::open_using_storage(
                config.clone(),
                |_| Ok(Zeroizing::new("test-runtime-token".into())),
                storage.clone(),
            )
            .await
            .unwrap();
            let registry = runtime.registry().clone();
            let manager = runtime.administration.clone().unwrap();
            let audit = runtime.security_audit().clone();
            let (stop, shutdown) = watch::channel(false);
            let serving = tokio::spawn(runtime.serve(shutdown));
            let database = tokio::time::timeout(Duration::from_secs(15), async {
                loop {
                    if let Ok(database) = registry.database(&context)
                        && !database.engine().generation().unwrap().retired()
                    {
                        break database;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            let operator = configured_control_context(config.hosted_control().unwrap()).unwrap();
            let control = manager.authorized_database(&operator).await.unwrap();
            if round > 0 {
                // This low-level LocalFixture has no production enrollment
                // ledger. A configured template stays staged across restarts;
                // production standalone onboarding has its own installed test.
                let beta = RequestContext {
                    tenant: "beta".into(),
                    principal: "beta-admin".into(),
                    ..operator.clone()
                };
                assert!(registry.database(&beta).is_err());
                assert!(
                    !manager
                        .committed_topology()
                        .unwrap()
                        .tenants
                        .contains_key("beta")
                );
            }
            let control_limits = control.engine().generation().unwrap().limits().clone();
            control
                .administer(operator.clone(), Operation::SetLimits(control_limits))
                .await
                .unwrap();
            assert!(registry.database(&operator).is_err());
            assert!(
                manager
                    .authorized_database(&RequestContext {
                        principal: "denied-operator".into(),
                        ..operator.clone()
                    })
                    .await
                    .is_err()
            );
            assert!(
                manager
                    .authorized_database(&RequestContext {
                        tenant: SECURITY_TENANT.into(),
                        ..operator
                    })
                    .await
                    .is_err()
            );
            let current = database
                .engine()
                .generation()
                .unwrap()
                .incarnation()
                .to_owned();
            if round == 0 {
                incarnation = Some(current);
                database
                    .administer(
                        context.clone(),
                        Operation::CreateCollection(CollectionDefinition {
                            retention_class: kasumi_types::CollectionRetentionClass::Operational,
                            write_mode: kasumi_types::CollectionWriteMode::Mutable,
                            name: "docs".into(),
                            schema: serde_json::json!({"type":"object"}),
                            indexes: Vec::new(),
                            strict_read_audit: false,
                        }),
                    )
                    .await
                    .unwrap();
                database
                    .mutate(
                        context.clone(),
                        MutationBatch {
                            read_set: Vec::new(),
                            idempotency_key: "runtime-persistence".into(),
                            operations: vec![Mutation::Put {
                                collection: "docs".into(),
                                id: "first".into(),
                                body: serde_json::json!({"exact":9007199254740993u64}),
                                expected: Precondition::Absent,
                            }],
                        },
                    )
                    .await
                    .unwrap();
            } else {
                assert_eq!(incarnation, Some(current));
            }
            assert_eq!(
                database
                    .get(&context, "docs", "first")
                    .await
                    .unwrap()
                    .expect("document exists")
                    .body["exact"],
                serde_json::json!(9007199254740993u64)
            );
            let attacker = RequestContext {
                principal: "config-change-must-not-grant".into(),
                ..context.clone()
            };
            assert!(database.get(&attacker, "docs", "first").await.is_err());
            let metadata = client
                .get(format!(
                    "https://localhost:{}/.well-known/oauth-protected-resource/mcp",
                    mcp.port()
                ))
                .send()
                .await
                .unwrap();
            assert_eq!(metadata.status(), StatusCode::OK);
            let denied = client
                .post(format!("https://localhost:{}/mcp", mcp.port()))
                .json(&serde_json::json!({"jsonrpc":"2.0","method":"initialize","id":1}))
                .send()
                .await
                .unwrap();
            assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
            let records = audit.store().scan("security.audit").unwrap();
            assert!(records.iter().any(|(_, bytes)| {
                serde_json::from_slice::<serde_json::Value>(bytes).unwrap()["event"]["kind"]
                    == "transport_authenticated"
            }));
            assert!(records.iter().any(|(_, bytes)| {
                serde_json::from_slice::<serde_json::Value>(bytes).unwrap()["event"]["kind"]
                    == "authentication_denied"
            }));
            if round == 0 {
                use crate::administration::ManagementCommand as M;
                database
                    .administer(context.clone(), Operation::Suspend(true))
                    .await
                    .unwrap();
                // Filesystem backups require an actual installed owner. The
                // installed standalone local_recovery tests cover backup and
                // verification; this LocalFixture covers runtime/key rotation.
                manager
                    .execute_for_test(context.clone(), M::RotateDataKey)
                    .await
                    .unwrap();
                manager
                    .execute_for_test(context.clone(), M::RewrapKeys)
                    .await
                    .unwrap();
                assert!(
                    serde_json::from_value::<M>(serde_json::json!({
                        "operation": "prepare_restore",
                        "destination": "primary",
                        "backup_id": uuid::Uuid::new_v4(),
                        "incarnation": uuid::Uuid::new_v4()
                    }))
                    .is_err(),
                    "removed management recovery must be rejected at decoding"
                );
                database
                    .administer(context.clone(), Operation::Suspend(false))
                    .await
                    .unwrap();
                assert_eq!(
                    database
                        .get(&context, "docs", "first")
                        .await
                        .unwrap()
                        .expect("document exists")
                        .body["exact"],
                    serde_json::json!(9007199254740993u64)
                );
            }
            if round == 1 {
                use crate::administration::ManagementCommand as M;
                let invocation = manager.prepare(context.clone(), M::Status {}).unwrap();
                let fence = invocation.response_fence().unwrap();
                let _encoded = serde_json::to_vec(&invocation.execute().await.unwrap()).unwrap();
                let policy = database.engine().generation().unwrap().policy().clone();
                let mut changed = policy.clone();
                changed
                    .grants
                    .retain(|grant| grant.principal != context.principal);
                changed.grants.push(Grant {
                    principal: "replacement-admin".into(),
                    collection: None,
                    actions: BTreeSet::from([Action::Admin]),
                });
                database
                    .administer(context.clone(), Operation::SetPolicy(changed))
                    .await
                    .unwrap();
                assert_eq!(
                    fence.check_release().unwrap_err().code,
                    kasumi_types::ErrorCode::Conflict
                );
                assert!(manager.prepare(context.clone(), M::Status {}).is_err());
                database
                    .administer(
                        RequestContext {
                            principal: "replacement-admin".into(),
                            ..context.clone()
                        },
                        Operation::SetPolicy(policy),
                    )
                    .await
                    .unwrap();
            }
            if round == 0 {
                let mut policy = control.engine().generation().unwrap().policy().clone();
                policy.grants.push(Grant {
                    principal: "rotated-startup-operator".into(),
                    collection: None,
                    actions: BTreeSet::from([
                        Action::Read,
                        Action::Write,
                        Action::Admin,
                        Action::Audit,
                    ]),
                });
                control
                    .administer(
                        configured_control_context(config.hosted_control().unwrap()).unwrap(),
                        Operation::SetPolicy(policy),
                    )
                    .await
                    .unwrap();
                config.hosted_control_mut().unwrap().startup_principal =
                    Some("rotated-startup-operator".into());
            } else {
                assert_eq!(
                    configured_control_context(config.hosted_control().unwrap())
                        .unwrap()
                        .principal,
                    "rotated-startup-operator"
                );
            }
            stop.send_replace(true);
            tokio::time::timeout(Duration::from_secs(15), serving)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert!(database.engine().generation().is_err());
            drop(database);
            drop(registry);
            drop(audit);
            if round == 0 {
                let staged =
                    staged_config(&config.tenants[0], "beta", uuid::Uuid::new_v4().to_string());
                config.tenant_audit_placements.insert(
                    staged.tenant.clone(),
                    crate::audit_destination::TenantAuditPlacementConfig::LocalReplicaOnly,
                );
                config.tenants.push(staged);
            }
            config.tenants[0].initial_policy.grants.push(Grant {
                principal: "config-change-must-not-grant".into(),
                collection: None,
                actions: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
            });
        }
        mock_stop.send_replace(true);
        mock.await.unwrap().unwrap();
    }

    async fn verify_member_key_pages(
        databases: &[Arc<Database>],
        leader: usize,
        context: &RequestContext,
    ) {
        use kasumi_types::{KeyReference, KeyRetentionScope, ReadKeyRetentionRequest};
        let expected = databases
            .iter()
            .flat_map(|database| {
                let group = database.raft_group();
                let binding = group.storage_domains().custody().binding();
                [
                    (group.node_id(), binding.application_catalog()),
                    (group.node_id(), binding.custody_catalog()),
                ]
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(expected.len(), 6);
        let started = std::time::Instant::now();
        loop {
            let mut observed = BTreeSet::new();
            let mut cursor = None;
            let mut last = None;
            let mut complete = false;
            for _ in 0..32 {
                let request = ReadKeyRetentionRequest {
                    scope: KeyRetentionScope::Tenant {
                        tenant: context.tenant.clone(),
                    },
                    limit: 1,
                    cursor: cursor.take(),
                };
                let page = match databases[leader].read_key_retention(context, request).await {
                    Ok(page) => page,
                    Err(error)
                        if matches!(
                            error.code,
                            kasumi_types::ErrorCode::CursorExpired
                                | kasumi_types::ErrorCode::Unavailable
                        ) =>
                    {
                        break;
                    }
                    Err(error) => panic!("read member key catalogs: {error:?}"),
                };
                assert!(page.entries.len() <= 1);
                for entry in &page.entries {
                    assert!(last.as_ref().is_none_or(|previous| previous < entry));
                    last = Some(entry.clone());
                    if let KeyReference::Catalog {
                        node_id,
                        catalog_id,
                        ..
                    } = entry.reference
                    {
                        observed.insert((node_id, catalog_id));
                    }
                }
                cursor = page.next_cursor.clone();
                if cursor.is_none() {
                    complete = true;
                    break;
                }
            }
            if complete && observed == expected {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(45),
                "paged catalog did not include all installed members: observed={observed:?} expected={expected:?}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn three_runtime_nodes_replicate_with_control_quorum_over_audited_pinned_mtls() {
        replicated_runtime_fixture(false, None).await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn three_runtime_nodes_report_committed_recovery_prepare_over_protected_tls() {
        replicated_runtime_fixture_inner(false, None, false, true, false, None).await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn three_runtime_nodes_resolve_lost_start_and_initialize_over_protected_tls() {
        replicated_runtime_fixture_inner(false, None, false, false, true, None).await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn three_runtime_nodes_inspect_expired_initialize_after_owned_target_restart() {
        replicated_runtime_fixture_inner(false, None, false, false, false, Some(1)).await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn three_runtime_nodes_inspect_expired_initialize_with_original_node_unavailable() {
        replicated_runtime_fixture_inner(false, None, false, false, false, Some(2)).await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn runtime_catches_up_spare_and_replaces_three_voters_through_admin_control() {
        replicated_runtime_fixture(true, None).await;
    }
    #[derive(Clone, Copy)]
    enum BootstrapFault {
        ControlPolicy,
        TenantLimits,
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn initial_control_bootstrap_rejects_mismatched_policy_and_raft_traffic() {
        replicated_runtime_fixture(false, Some(BootstrapFault::ControlPolicy)).await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn initial_tenant_bootstrap_rejects_mismatched_limits_and_raft_traffic() {
        replicated_runtime_fixture(false, Some(BootstrapFault::TenantLimits)).await;
    }
    mod recovery_fixture {
        include!("runtime_recovery_tests.rs");
    }

    // Construct large fixture futures in separate frames and keep callers small.
    fn replicated_runtime_fixture(
        with_spare: bool,
        bootstrap_fault: Option<BootstrapFault>,
    ) -> impl std::future::Future<Output = ()> {
        Box::pin(replicated_runtime_fixture_inner(
            with_spare,
            bootstrap_fault,
            false,
            false,
            false,
            None,
        ))
    }

    fn open_replicated_fixture_node(
        config: RuntimeConfig,
        credential: impl Fn(&str) -> Result<Zeroizing<String>> + Send + Sync + 'static,
        storage: crate::runtime_memory::RuntimeStorage,
    ) -> impl std::future::Future<Output = Result<NodeRuntime>> {
        Box::pin(NodeRuntime::open_using_storage(config, credential, storage))
    }

    // Construct operation futures outside the enclosing fixture poll frame.
    #[inline(never)]
    fn fixture_operation<F: std::future::Future>(
        make: impl FnOnce() -> F,
    ) -> impl std::future::Future<Output = F::Output> {
        Box::pin(make())
    }

    fn fixture_node_drain_timeout() -> Duration {
        // ListenerInventory drains connections, then HTTP/2 stream owners, each
        // with its configured finite budget. Leave a separate bounded window
        // for the runtime's actual Raft/storage/audit owners after those joins.
        // At load 500 one original node's owners outlived a 15 s window that
        // its sibling met in 142 ms, so the window matches the fixtures'
        // 120 s observation budget; a stalled owner still fails the test.
        ListenerLimits::default().drain_timeout.saturating_mul(2) + Duration::from_secs(120)
    }

    fn restored_routes_ready(
        registries: &[DatabaseRegistry],
        managers: &[Arc<crate::administration::Administration>],
        context: &RequestContext,
        incarnation: Uuid,
    ) -> bool {
        assert_eq!(registries.len(), 3);
        assert_eq!(managers.len(), registries.len());
        registries.iter().enumerate().all(|(index, registry)| {
            if !registry
                .database(context)
                .ok()
                .and_then(|database| database.engine().generation().ok())
                .is_some_and(|generation| generation.incarnation() == incarnation.to_string())
            {
                return false;
            }
            // Target activation can publish its registry before this replica
            // applies the corresponding Control route. Prepare only selects
            // and authorizes; the actual Status assertion still executes once.
            match managers[index].prepare(
                context.clone(),
                crate::administration::ManagementCommand::Status {},
            ) {
                Ok(_) => true,
                Err(error)
                    if error.code == kasumi_types::ErrorCode::Unavailable
                        && error.message
                            == "registered generation differs from committed control route" =>
                {
                    false
                }
                Err(error) => panic!(
                    "restored administrative route readiness failed with code {:?}",
                    error.code
                ),
            }
        })
    }

    /// Capture each physical member once on a readiness deadline. Route
    /// selection and the Control replica can lag independently of activation.
    fn restored_route_diagnostics(
        registries: &[DatabaseRegistry],
        managers: &[Arc<crate::administration::Administration>],
        controls: &[Arc<kasumi_engine::Database>],
        context: &RequestContext,
    ) -> Vec<String> {
        registries.iter().zip(managers).zip(controls).map(|((registry,manager),control)| {
            let metrics=control.raft_group().metrics();
            let installed=registry.database(context).and_then(|database| {
                database.engine().generation().map(|generation| (generation.incarnation().to_owned(),generation.revision()))
            }).map_err(|error|(error.code,error.message));
            let status=manager.prepare(context.clone(),crate::administration::ManagementCommand::Status{})
                .map(|_|()).map_err(|error|(error.code,error.message));
            let route=kasumi_engine::control::ControlPlane::local_topology(control).map(|selected|{
                (selected.version,selected.topology.tenants.get(&context.tenant).map(|r|r.incarnation.clone()))
            }).map_err(|error|error.to_string());
            format!("member={} registry={installed:?} administrative_status={status:?} committed_route={route:?} Control={:?}",metrics.id,(metrics.state,metrics.current_term,metrics.current_leader,metrics.last_log_index,metrics.last_applied.map(|log|log.index)))
        }).collect()
    }

    async fn replicated_runtime_fixture_inner(
        with_spare: bool,
        bootstrap_fault: Option<BootstrapFault>,
        fenced_source: bool,
        protected_prepare_only: bool,
        initial_start_only: bool,
        restart_initial_inspection: Option<u64>,
    ) {
        #[cfg(test)]
        let fixture_started = std::time::Instant::now();
        macro_rules! fixture_stage {
            ($($arg:tt)*) => {
                #[cfg(test)]
                eprintln!(
                    "[replicated fixture +{:?}] {}",
                    fixture_started.elapsed(),
                    format_args!($($arg)*)
                );
            };
        }
        fixture_stage!("waiting for lifecycle gate");
        let _fixture = LIFECYCLE_GATE.lock().await;
        fixture_stage!("acquired lifecycle gate");
        let canonical = !with_spare && bootstrap_fault.is_none();
        assert!(
            !(protected_prepare_only && initial_start_only)
                && (!(protected_prepare_only || initial_start_only)
                    || (canonical && !fenced_source))
        );
        let recovery_credentials = recovery_fixture::Credentials::new();
        let recovery_jwks = recovery_credentials.jwks.clone();
        let node_count = if with_spare { 4 } else { 3 };
        let dir = kasumi_store::test_utils::private_tempdir().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let template = fixture_config();
        let cluster_storage = crate::runtime_cluster_storage::ClusterStorage::prepare(
            dir.path(),
            node_count,
            canonical,
            &template.admission,
            &template.scratch_disk,
        )
        .unwrap();
        fixture_stage!("prepared cluster storage");
        let storage = cluster_storage.storage.clone();
        let (mock_files, _) = external_certificate_files(dir.path());
        fixture_stage!("binding mock KMS listener");
        let mock_socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
        fixture_stage!("bound mock KMS listener");
        let kms_endpoint = format!(
            "https://localhost:{}",
            mock_socket.local_addr().unwrap().port()
        );
        let (mock_stop, mock_shutdown) = watch::channel(false);
        let mock_socket = mock_socket.into_std().unwrap();
        let mock_tls =
            kasumi_transport::external_service_fixture(&mock_files.load().unwrap()).unwrap();
        let mock_router = Router::new()
            .route("/v1/transit/{*operation}", post(transit))
            .route(
                "/recovery-jwks",
                axum::routing::get(move || {
                    let jwks = recovery_jwks.clone();
                    async move { Json(jwks) }
                }),
            )
            .with_state(Arc::new(TransitFixture::default()));
        // The external provider needs its own IO driver while the fixture's Raft and
        // durable storage work is running. Keep the normal TLS and request deadlines.
        let mock = tokio::task::spawn_blocking(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(async move {
                    tls::serve_tls(
                        TcpListener::from_std(mock_socket)?,
                        mock_tls,
                        mock_router,
                        ListenerLimits::default(),
                        Arc::new(FixtureAudit),
                        mock_shutdown,
                    )
                    .await
                })
        });

        let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        ca_params.key_usages = vec![
            rcgen::KeyUsagePurpose::KeyCertSign,
            rcgen::KeyUsagePurpose::CrlSign,
            rcgen::KeyUsagePurpose::DigitalSignature,
        ];
        let ca_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
        let ca_cert = ca_params.self_signed(&ca_key).unwrap();
        let issuer = rcgen::Issuer::new(ca_params, ca_key);
        let ca_path = dir.path().join("cluster-ca.pem");
        std::fs::write(&ca_path, ca_cert.pem()).unwrap();
        let reserved = (0..node_count * 4)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect::<Vec<_>>();
        let addresses = reserved
            .iter()
            .map(|listener| listener.local_addr().unwrap())
            .collect::<Vec<_>>();
        let mut files = Vec::new();
        let mut peers = Vec::new();
        for node in 0..node_count {
            let mut params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
            params.extended_key_usages = vec![
                rcgen::ExtendedKeyUsagePurpose::ServerAuth,
                rcgen::ExtendedKeyUsagePurpose::ClientAuth,
            ];
            params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
            let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
            let cert = params.signed_by(&key, &issuer).unwrap();
            let identity = TlsFiles {
                certificate: dir.path().join(format!("node{node}.pem")),
                private_key: dir.path().join(format!("node{node}-key.pem")),
            };
            std::fs::write(&identity.certificate, cert.pem()).unwrap();
            std::fs::write(&identity.private_key, key.serialize_pem()).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(
                    &identity.private_key,
                    std::fs::Permissions::from_mode(0o600),
                )
                .unwrap();
            }
            peers.push(ReplicaConfig {
                node_id: node as u64 + 1,
                endpoint: format!("https://localhost:{}", addresses[node * 4 + 3].port()),
                certificate_pins: vec![format_certificate_pin(
                    &identity.load().unwrap().certificate_pin(),
                )],
                failure_domain: format!("zone-{node}"),
            });
            files.push(identity);
        }
        fixture_stage!("generated {node_count} node identities");
        let incarnation = uuid::Uuid::new_v4().to_string();
        let control_incarnation = uuid::Uuid::new_v4().to_string();
        let mut recovery = if canonical {
            fixture_stage!("creating recovery fixture");
            Some(
                recovery_fixture::Fixture::new(
                    dir.path(),
                    recovery_credentials,
                    &files,
                    ca_path.clone(),
                    Uuid::parse_str(&incarnation).unwrap(),
                    Uuid::parse_str(&control_incarnation).unwrap(),
                    &kms_endpoint,
                    &mock_files.certificate,
                    &cluster_storage,
                    fenced_source,
                    protected_prepare_only,
                )
                .await,
            )
        } else {
            None
        };
        fixture_stage!("recovery fixture ready");
        let mut configurations = Vec::new();
        for node in 0..node_count {
            fixture_stage!("configuring node {node}");
            let mut config = fixture_config();
            config.mode = DeploymentMode::Replicated;
            // All old per-node policies are identical; differing policies need
            // an explicit shared-budget design, not silent homogenization.
            assert_eq!(config.admission, template.admission);
            config.admission = storage.policy().clone();
            config.persistent_disk = cluster_storage.persistent.clone();
            config.database_path = dir.path().join(format!("persistent/node{node}.kv"));
            config.scratch_disk = cluster_storage.data_scratch[node].clone();
            config.mcp.tls = files[node].clone();
            config.native.tls = files[node].clone();
            config.admin.tls = files[node].clone();
            config.mcp.listen = addresses[node * 4];
            config.native.listen = addresses[node * 4 + 1];
            config.admin.listen = addresses[node * 4 + 2];
            config.mcp.protocol = McpConfig::new(format!(
                "https://localhost:{}/mcp",
                config.mcp.listen.port()
            ))
            .unwrap();
            config.native.client_ca = ca_path.clone();
            config.admin.client_ca = ca_path.clone();
            config.replication = Some(ReplicationConfig {
                initial_voters: BTreeSet::from([1, 2, 3]),
                node_id: node as u64 + 1,
                listener: MutualTlsEndpoint {
                    listen: addresses[node * 4 + 3],
                    tls: files[node].clone(),
                    client_ca: ca_path.clone(),
                    client_certificate_pins: None,
                },
                peers: peers.clone(),
            });
            config.tenants[0].incarnation = Some(incarnation.clone());
            config.hosted_control_mut().unwrap().incarnation = Some(control_incarnation.clone());
            config.security_audit.keys.transit_mut().unwrap().key_name =
                format!("node{node}-security");
            let hosted = config.control.as_mut().unwrap();
            for settings in [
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
                let settings = settings.transit_mut().unwrap();
                settings.endpoint = kms_endpoint.clone();
                settings.ca_certificate = mock_files.certificate.clone();
            }
            if node == 2 {
                match bootstrap_fault {
                    Some(BootstrapFault::ControlPolicy) => config
                        .hosted_control_mut()
                        .unwrap()
                        .initial_policy
                        .grants
                        .push(Grant {
                            principal: "unexpected-bootstrap-principal".into(),
                            collection: None,
                            actions: BTreeSet::from([Action::Read]),
                        }),
                    Some(BootstrapFault::TenantLimits) => {
                        config.tenants[0].initial_limits.max_documents -= 1
                    }
                    None => {}
                }
            }
            if let Some(recovery) = &recovery {
                fixture_stage!("node {node}: configuring recovery credentials");
                fixture_operation(|| recovery.configure(&mut config, node)).await;
                fixture_stage!("node {node}: recovery credentials configured");
                let destination = fixture_operation(|| {
                    crate::backup_destination_installation::enroll_with_storage(
                        config.clone(),
                        crate::backup_destination_installation::EnrollmentRequest {
                            format: 1,
                            destination: "primary".into(),
                            directory: dir
                                .path()
                                .join(format!("persistent/backups-node-{}", node + 1)),
                            max_bytes: 32 << 20,
                            namespace_id: Uuid::new_v4(),
                        },
                        storage.clone(),
                    )
                })
                .await
                .unwrap();
                config
                    .backup_destinations
                    .insert("primary".into(), destination.configuration);
                if fenced_source && node == 0 {
                    // Keep a distinct application credential path so a failed
                    // key-provider construction is observable on the reopen.
                    let application = config.tenants[0].keys.transit_mut().unwrap();
                    let original = std::fs::read(&application.token_file).unwrap();
                    let path = dir.path().join("fenced-application.token");
                    kasumi_store::private_files::publish(&path, &original).unwrap();
                    application.token_file = path.to_str().unwrap().into();
                }
                fixture_stage!("node {node}: enrolling storage");
                fixture_operation(|| {
                    crate::data_node_enrollment::initialize_with_storage(
                        config.clone(),
                        storage.clone(),
                    )
                })
                .await
                .unwrap();
                fixture_stage!("node {node}: storage enrolled");
            } else {
                fixture_stage!("node {node}: creating fixture storage");
                create_fixture_node(&config, &storage).await;
                fixture_stage!("node {node}: fixture storage created");
            }
            configurations.push(config);
        }
        fixture_stage!("all node configurations ready");
        drop(reserved);
        if fenced_source {
            // All three data nodes have completed explicit enrollment while
            // the real issuer was available. Its original grant was acquired
            // with Serving purpose and used to initialize the tenant catalogs.
            let recovery = recovery.as_mut().unwrap();
            fixture_operation(|| recovery.shutdown_issuer()).await;
            let mut config = configurations.remove(0);
            assert!(matches!(
                &config.tenants[0].serving,
                crate::serving_runtime::TenantServingConfig::Independent { .. }
            ));
            let application_token = config.tenants[0]
                .keys
                .transit_mut()
                .unwrap()
                .token_file
                .clone();
            let probes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let observed = probes.clone();
            let mut runtime = open_replicated_fixture_node(
                config.clone(),
                move |name| {
                    if name == application_token {
                        observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        anyhow::bail!("application key is independently unavailable");
                    }
                    Ok(Zeroizing::new("test-runtime-token".into()))
                },
                storage.clone(),
            )
            .await
            .unwrap();
            let grant_bytes = runtime
                .audit
                .store()
                .get_bounded("node.enrollment", b"grant/acme", 64 << 10)
                .unwrap()
                .unwrap();
            let grant: kasumi_serving::SignedLease = serde_json::from_slice(&grant_bytes).unwrap();
            assert_eq!(
                grant.claims.request.purpose,
                kasumi_serving::LeasePurpose::Serving
            );
            assert_eq!(
                grant.claims.authority_id,
                config.serving_authorities["issuer"].manifest.authority_id
            );
            assert_eq!(probes.load(std::sync::atomic::Ordering::SeqCst), 0);
            assert!(runtime.tenants.is_empty());
            assert!(runtime.administration.is_some());
            assert_eq!(
                runtime.unavailable_sources.get("acme"),
                config.tenants[0].incarnation.as_ref()
            );
            let topology = runtime.expected_topology().unwrap();
            assert_eq!(
                topology.tenants["acme"].incarnation,
                config.tenants[0].incarnation.as_ref().unwrap().as_str()
            );
            assert_eq!(
                runtime
                    .control_database()
                    .unwrap()
                    .engine()
                    .generation()
                    .unwrap()
                    .tenant(),
                CONTROL_TENANT
            );
            assert_eq!(runtime.data_listeners.len(), 3);
            runtime.shutdown().await.unwrap();
            mock_stop.send_replace(true);
            mock.await.unwrap().unwrap();
            return;
        }
        let context = RequestContext {
            authorization: kasumi_types::RequestAuthorization::service_identity(),
            principal: "acme-admin".into(),
            tenant: "acme".into(),
            scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin, Action::Audit]),
            request_id: uuid::Uuid::new_v4().to_string(),
        };
        let context = if let Some(recovery) = &recovery {
            fixture_stage!("creating recovery request context");
            fixture_operation(|| recovery.context(false)).await
        } else {
            context
        };
        fixture_stage!("request context ready");
        if let Some(fault) = bootstrap_fault {
            let mut runtimes = Vec::new();
            let mut servers = Vec::new();
            let (stop, shutdown) = watch::channel(false);
            for config in configurations {
                let mut runtime = open_replicated_fixture_node(
                    config,
                    |_| Ok(Zeroizing::new("test-runtime-token".into())),
                    storage.clone(),
                )
                .await
                .unwrap();
                let listener = runtime.cluster_listener.take().unwrap();
                servers.push(tokio::spawn(tls::serve_tls(
                    listener.listener,
                    listener.tls,
                    listener.router,
                    ListenerLimits::default(),
                    runtime.audit.clone(),
                    shutdown.clone(),
                )));
                runtimes.push(runtime);
            }
            fn selected(runtime: &NodeRuntime, fault: BootstrapFault) -> &OpenedTenant {
                match fault {
                    BootstrapFault::ControlPolicy => runtime.control.as_ref().unwrap(),
                    BootstrapFault::TenantLimits => &runtime.tenants[0],
                }
            }
            for runtime in &runtimes {
                let error = tokio::time::timeout(
                    Duration::from_secs(10),
                    runtime.initialize_original(selected(runtime, fault)),
                )
                .await
                .unwrap()
                .unwrap_err();
                assert!(error.to_string().contains("bootstrap mismatch"), "{error}");
                assert!(
                    selected(runtime, fault)
                        .database
                        .raft_group()
                        .raft()
                        .metrics()
                        .borrow()
                        .membership_config
                        .membership()
                        .get_joint_config()
                        .is_empty()
                );
            }
            // A fresh mismatched follower also rejects traffic from an already
            // configured peer before persistence or application; skipping a
            // startup comparison during recovery cannot bypass this fence.
            let target = selected(&runtimes[2], fault);
            let before = target
                .database
                .raft_group()
                .raft()
                .metrics()
                .borrow()
                .current_term;
            let group = format!(
                "{}/{}",
                target.store.tenant(),
                target.bootstrap.as_ref().unwrap().incarnation
            );
            let request:kasumi_raft::RpcRequest=serde_json::from_value(serde_json::json!({"rpc":"vote","payload":{
                "vote":{"leader_id":{"term":99,"node_id":1},"committed":false},"last_log_id":null
            }})).unwrap();
            assert!(
                kasumi_raft::RaftTransport::send(
                    runtimes[0].cluster.as_ref().unwrap().as_ref(),
                    &group,
                    1,
                    3,
                    &kasumi_raft::BasicNode::new("https://ignored.invalid"),
                    request
                )
                .await
                .is_err()
            );
            assert_eq!(
                target
                    .database
                    .raft_group()
                    .raft()
                    .metrics()
                    .borrow()
                    .current_term,
                before
            );
            for runtime in &mut runtimes {
                runtime.shutdown().await.unwrap();
            }
            stop.send_replace(true);
            for server in servers {
                server.await.unwrap().unwrap();
            }
            mock_stop.send_replace(true);
            mock.await.unwrap().unwrap();
            return;
        }
        let mut stops = Vec::new();
        let mut tasks = Vec::new();
        let mut registries = Vec::new();
        let mut managers = Vec::new();
        let mut controls = Vec::new();
        let mut cluster_networks = Vec::new();
        let mut recovery_handles = Vec::new();
        let mut first_facades = Vec::new();
        for (node, config) in configurations.iter().cloned().enumerate() {
            fixture_stage!("node {node}: opening runtime");
            let runtime = open_replicated_fixture_node(
                config,
                move |path| {
                    if canonical {
                        file_secret(path)
                    } else {
                        Ok(Zeroizing::new("test-runtime-token".into()))
                    }
                },
                storage.clone(),
            )
            .await
            .unwrap();
            fixture_stage!("node {node}: runtime opened");
            assert!(Arc::ptr_eq(
                runtime.audit.admission().memory(),
                storage.memory()
            ));
            assert!(first_facades.iter().all(
                |facade: &std::sync::Weak<kasumi_engine::admission::NodeAdmission>| !Arc::ptr_eq(
                    &facade.upgrade().unwrap(),
                    runtime.audit.admission()
                )
            ));
            first_facades.push(Arc::downgrade(runtime.audit.admission()));
            recovery_handles.push(recovery_fixture::Handles::capture(&runtime));
            registries.push(runtime.registry.clone());
            managers.push(runtime.administration.clone().unwrap());
            controls.push(runtime.control.as_ref().unwrap().database.clone());
            cluster_networks.push(runtime.cluster.clone().unwrap());
            let (stop, shutdown) = watch::channel(false);
            stops.push(stop);
            tasks.push(tokio::spawn(runtime.serve(shutdown)));
            fixture_stage!("node {node}: server spawned");
        }
        if with_spare {
            let control_leader = tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    for (index, control) in controls.iter().enumerate().take(3) {
                        let metrics = control.raft_group().raft().metrics().borrow().clone();
                        if metrics.current_leader == Some(metrics.id)
                            && control
                                .engine()
                                .generation()
                                .unwrap()
                                .state
                                .collections
                                .get("topology")
                                .is_some_and(|c| c.documents.contains_key("current"))
                        {
                            return index;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            let _ = control_leader;
            tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    for (index, control) in controls.iter().enumerate().take(3) {
                        let metrics = control.raft_group().raft().metrics().borrow().clone();
                        if metrics.current_leader == Some(metrics.id)
                            && managers[index]
                                .execute_for_test(
                                    control_context(
                                        &fixture_config().hosted_control().unwrap().initial_policy,
                                    )
                                    .unwrap(),
                                    crate::administration::ManagementCommand::AddLearner {
                                        node_id: 4,
                                    },
                                )
                                .await
                                .is_ok()
                        {
                            return;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
            })
            .await
            .unwrap();
        }
        fixture_stage!("waiting for tenant registries");
        let databases = tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                let databases = registries
                    .iter()
                    .take(3)
                    .map(|registry| registry.database(&context))
                    .collect::<kasumi_types::Result<Vec<_>>>();
                if let Ok(databases) = databases {
                    break databases;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
        let databases = match databases {
            Ok(databases) => databases,
            Err(elapsed) => {
                let errors = registries
                    .iter()
                    .take(3)
                    .map(|registry| registry.database(&context).map(|_| ()))
                    .collect::<Vec<_>>();
                let metrics = controls
                    .iter()
                    .map(|control| control.raft_group().raft().metrics().borrow().clone())
                    .collect::<Vec<_>>();
                let access = controls
                    .iter()
                    .map(|control| {
                        let group = control.raft_group();
                        let stores = group.storage_domains();
                        (
                            stores
                                .application()
                                .check_access()
                                .map_err(|e| e.to_string()),
                            stores
                                .custody()
                                .store()
                                .check_access()
                                .map_err(|e| e.to_string()),
                            group.check_access().map_err(|e| e.to_string()),
                        )
                    })
                    .collect::<Vec<_>>();
                let control_group = format!("{CONTROL_TENANT}/{control_incarnation}");
                // Every probe has its own bound, so a failed peer cannot hide
                // the other routes. All probes run only after the original wait
                // has failed and cannot make this fixture pass.
                let bootstrap = tokio::join!(
                    tokio::time::timeout(
                        Duration::from_secs(2),
                        cluster_networks[0].bootstrap_fingerprint(1, &control_group)
                    ),
                    tokio::time::timeout(
                        Duration::from_secs(2),
                        cluster_networks[1].bootstrap_fingerprint(2, &control_group)
                    ),
                    tokio::time::timeout(
                        Duration::from_secs(2),
                        cluster_networks[2].bootstrap_fingerprint(3, &control_group)
                    ),
                    tokio::time::timeout(
                        Duration::from_secs(2),
                        cluster_networks[0].bootstrap_fingerprint(2, &control_group)
                    ),
                    tokio::time::timeout(
                        Duration::from_secs(2),
                        cluster_networks[1].bootstrap_fingerprint(1, &control_group)
                    ),
                    tokio::time::timeout(
                        Duration::from_secs(2),
                        cluster_networks[2].bootstrap_fingerprint(1, &control_group)
                    ),
                );
                let transport_free = cluster_networks
                    .iter()
                    .map(|network| network.fixture_transport_free_slots())
                    .collect::<Vec<_>>();
                let disk = controls[0]
                    .raft_group()
                    .storage_domains()
                    .application()
                    .persistent_disk()
                    .snapshot();
                let mut finished_tasks = Vec::new();
                for (index, task) in tasks.iter_mut().enumerate() {
                    if task.is_finished() {
                        finished_tasks.push((index, task.await));
                    }
                }
                panic!(
                    "tenant registry readiness timed out: {elapsed:?}; registry errors: {errors:?}; control metrics: {metrics:?}; access (application, custody, raft): {access:?}; bootstrap probes (1->1, 2->2, 3->3, 1->2, 2->1, 3->1): {bootstrap:?}; transport free slots (incoming, outgoing): {transport_free:?}; shared disk: {disk:?}; finished server tasks: {finished_tasks:?}"
                );
            }
        };
        fixture_stage!("tenant registries ready");
        fixture_stage!("waiting for data leader");
        let leader = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                for (i, database) in databases.iter().enumerate() {
                    if database
                        .raft_group()
                        .raft()
                        .metrics()
                        .borrow()
                        .current_leader
                        == Some(i as u64 + 1)
                    {
                        return i;
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        fixture_stage!("data leader selected: node {leader}");
        if canonical
            && !fenced_source
            && !protected_prepare_only
            && !initial_start_only
            && restart_initial_inspection.is_none()
        {
            Box::pin(verify_member_key_pages(&databases, leader, &context)).await;
        }

        fixture_stage!("creating docs collection");
        let creation = fixture_operation(|| {
            databases[leader].administer(
                context.clone(),
                Operation::CreateCollection(CollectionDefinition {
                    retention_class: kasumi_types::CollectionRetentionClass::Operational,
                    write_mode: kasumi_types::CollectionWriteMode::Mutable,
                    name: "docs".into(),
                    schema: serde_json::json!({"type":"object"}),
                    indexes: Vec::new(),
                    strict_read_audit: false,
                }),
            )
        })
        .await;
        if let Err(error) = creation {
            let data_metrics = databases
                .iter()
                .map(|database| database.raft_group().raft().metrics().borrow().clone())
                .collect::<Vec<_>>();
            let control_metrics = controls
                .iter()
                .map(|control| control.raft_group().raft().metrics().borrow().clone())
                .collect::<Vec<_>>();
            let data_access = databases
                .iter()
                .map(|database| {
                    let group = database.raft_group();
                    let stores = group.storage_domains();
                    (
                        stores
                            .application()
                            .check_access()
                            .map_err(|e| e.to_string()),
                        stores
                            .custody()
                            .store()
                            .check_access()
                            .map_err(|e| e.to_string()),
                        group.check_access().map_err(|e| e.to_string()),
                    )
                })
                .collect::<Vec<_>>();
            let applied_docs = databases
                .iter()
                .map(|database| {
                    database.engine().generation().map(|generation| {
                        (
                            generation.revision(),
                            generation.state.collections.contains_key("docs"),
                        )
                    })
                })
                .collect::<Vec<_>>();
            let data_group = format!("{}/{incarnation}", context.tenant);
            let bootstrap = tokio::join!(
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[0].bootstrap_fingerprint(1, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[1].bootstrap_fingerprint(2, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[2].bootstrap_fingerprint(3, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[0].bootstrap_fingerprint(2, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[1].bootstrap_fingerprint(1, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[2].bootstrap_fingerprint(1, &data_group)
                ),
            );
            let transport_free = cluster_networks
                .iter()
                .map(|network| network.fixture_transport_free_slots())
                .collect::<Vec<_>>();
            let disk = databases[0]
                .raft_group()
                .storage_domains()
                .application()
                .persistent_disk()
                .snapshot();
            panic!(
                "initial tenant CreateCollection failed: {error:?}; selected leader: {leader}; data metrics: {data_metrics:?}; control metrics: {control_metrics:?}; data access (application, custody, raft): {data_access:?}; applied docs (revision, exists): {applied_docs:?}; bootstrap probes (1->1, 2->2, 3->3, 1->2, 2->1, 3->1): {bootstrap:?}; transport free slots (incoming, outgoing): {transport_free:?}; shared disk: {disk:?}"
            );
        }
        fixture_stage!("docs collection created");
        let batch = MutationBatch {
            read_set: Vec::new(),
            idempotency_key: "replicated-runtime".into(),
            operations: vec![Mutation::Put {
                collection: "docs".into(),
                id: "a".into(),
                body: serde_json::json!({"durable":true}),
                expected: Precondition::Absent,
            }],
        };
        fixture_stage!("writing initial document");
        let write =
            fixture_operation(|| databases[leader].mutate(context.clone(), batch.clone())).await;
        match write {
            Ok(_) => {}
            Err(error) if error.code == kasumi_types::ErrorCode::UnknownOutcome => {
                // A timed-out proposal remains owned. Only a linearizable,
                // positive receipt for the exact original batch can resolve it.
                let expected_digest = batch.digest().unwrap();
                tokio::time::timeout(Duration::from_secs(40), async {
                    loop {
                        for database in &databases {
                            if let Ok(Some(receipt)) = database
                                .operation_receipt(&context, &batch.idempotency_key)
                                .await
                            {
                                assert_eq!(receipt.request_digest, expected_digest);
                                assert_eq!(
                                    receipt.scope,
                                    kasumi_types::MutationReceiptScope {
                                        tenant: context.tenant.clone(),
                                        incarnation: incarnation.clone(),
                                        principal: context.principal.clone(),
                                    }
                                );
                                receipt.outcome.unwrap();
                                return;
                            }
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                })
                .await
                .unwrap_or_else(|_| {
                    let metrics = databases
                        .iter()
                        .map(|database| database.raft_group().raft().metrics().borrow().clone())
                        .collect::<Vec<_>>();
                    panic!(
                        "exact initial mutation receipt absent after UnknownOutcome: {error:?}; metrics={metrics:?}"
                    )
                });
            }
            Err(error) => panic!("initial tenant mutation failed: {error:?}"),
        }
        fixture_stage!("initial document write resolved");
        fixture_stage!("waiting for document replication");
        let replication = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                if databases.iter().all(|database| {
                    database
                        .engine()
                        .generation()
                        .unwrap()
                        .state
                        .collections
                        .get("docs")
                        .is_some_and(|collection| collection.documents.contains_key("a"))
                }) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        if let Err(elapsed) = replication {
            let data_metrics = databases
                .iter()
                .map(|database| database.raft_group().raft().metrics().borrow().clone())
                .collect::<Vec<_>>();
            let control_metrics = controls
                .iter()
                .map(|control| control.raft_group().raft().metrics().borrow().clone())
                .collect::<Vec<_>>();
            let registered = registries
                .iter()
                .map(|registry| {
                    registry
                        .database(&context)
                        .map(|database| database.raft_group().raft().metrics().borrow().clone())
                })
                .collect::<Vec<_>>();
            let data_access = databases
                .iter()
                .map(|database| {
                    let group = database.raft_group();
                    let stores = group.storage_domains();
                    (
                        stores
                            .application()
                            .check_access()
                            .map_err(|e| e.to_string()),
                        stores
                            .custody()
                            .store()
                            .check_access()
                            .map_err(|e| e.to_string()),
                        group.check_access().map_err(|e| e.to_string()),
                    )
                })
                .collect::<Vec<_>>();
            let applied_docs =
                databases
                    .iter()
                    .map(|database| {
                        database.engine().generation().map(|generation| {
                            (
                                generation.revision(),
                                generation.state.collections.get("docs").is_some_and(
                                    |collection| collection.documents.contains_key("a"),
                                ),
                            )
                        })
                    })
                    .collect::<Vec<_>>();
            let data_group = format!("{}/{incarnation}", context.tenant);
            // The original 20-second condition has already failed. Each route
            // probe is independently bounded and cannot satisfy it afterward.
            let bootstrap = tokio::join!(
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[0].bootstrap_fingerprint(1, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[1].bootstrap_fingerprint(2, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[2].bootstrap_fingerprint(3, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[0].bootstrap_fingerprint(2, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[1].bootstrap_fingerprint(1, &data_group)
                ),
                tokio::time::timeout(
                    Duration::from_secs(2),
                    cluster_networks[2].bootstrap_fingerprint(1, &data_group)
                ),
            );
            let transport_free = cluster_networks
                .iter()
                .map(|network| network.fixture_transport_free_slots())
                .collect::<Vec<_>>();
            let disk = databases[0]
                .raft_group()
                .storage_domains()
                .application()
                .persistent_disk()
                .snapshot();
            panic!(
                "replicated document application timed out: {elapsed:?}; original selected leader: {leader}; data metrics: {data_metrics:?}; control metrics: {control_metrics:?}; current registry routes: {registered:?}; data access (application, custody, raft): {data_access:?}; applied docs (revision, exists): {applied_docs:?}; bootstrap probes (1->1, 2->2, 3->3, 1->2, 2->1, 3->1): {bootstrap:?}; transport free slots (incoming, outgoing): {transport_free:?}; shared disk: {disk:?}"
            );
        }
        fixture_stage!("document replicated");
        use crate::administration::ManagementCommand as M;
        if with_spare {
            managers[leader]
                .execute_for_test(context.clone(), M::AddLearner { node_id: 4 })
                .await
                .unwrap();
            let final_voters = BTreeSet::from([1, 2, 4]);
            assert!(
                managers[leader]
                    .execute_for_test(
                        context.clone(),
                        M::ChangeMembership {
                            voters: BTreeSet::from([1, 2])
                        }
                    )
                    .await
                    .is_err()
            );
            // Replacing voter 3 may remove the serving leader. Resolve the
            // applied membership after an uncertain response before retrying.
            let mut last_membership_error = String::from("no membership call attempted");
            let membership_result = tokio::time::timeout(Duration::from_secs(45), async {
                loop {
                    for (manager, registry) in managers.iter().zip(&registries) {
                        let Ok(database) = registry.database(&context) else {
                            continue;
                        };
                        let metrics = database.raft_group().raft().metrics().borrow().clone();
                        if metrics.current_leader != Some(metrics.id) {
                            continue;
                        }
                        let membership = &metrics.membership_config;
                        let configs = membership.membership().get_joint_config();
                        if configs.len() == 1
                            && configs[0] == final_voters
                            && membership.log_id().is_some()
                            && metrics.last_applied >= *membership.log_id()
                        {
                            return;
                        }
                        if let Err(error) = manager
                            .execute_for_test(
                                context.clone(),
                                M::ChangeMembership {
                                    voters: final_voters.clone(),
                                },
                            )
                            .await
                        {
                            last_membership_error = format!("node {}: {error:#}", metrics.id);
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await;
            if let Err(elapsed) = membership_result {
                let data_metrics = registries
                    .iter()
                    .map(|registry| {
                        registry
                            .database(&context)
                            .map(|database| database.raft_group().raft().metrics().borrow().clone())
                    })
                    .collect::<Vec<_>>();
                let control_metrics = controls
                    .iter()
                    .map(|control| control.raft_group().raft().metrics().borrow().clone())
                    .collect::<Vec<_>>();
                panic!(
                    "membership replacement timed out: {elapsed:?}; last command error: {last_membership_error}; data metrics: {data_metrics:?}; control metrics: {control_metrics:?}"
                );
            }
            tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    for (manager, control) in managers.iter().zip(&controls) {
                        let metrics = control.raft_group().raft().metrics().borrow().clone();
                        if metrics.current_leader == Some(metrics.id)
                            && manager
                                .execute_for_test(
                                    context.clone(),
                                    M::PublishMembership {
                                        voters: final_voters.clone(),
                                    },
                                )
                                .await
                                .is_ok()
                        {
                            return;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            tokio::time::timeout(Duration::from_secs(45), async {
                loop {
                    for (index, control) in controls.iter().enumerate() {
                        let metrics = control.raft_group().raft().metrics().borrow().clone();
                        if metrics.current_leader == Some(metrics.id)
                            && managers[index]
                                .execute_for_test(
                                    control_context(
                                        &fixture_config().hosted_control().unwrap().initial_policy,
                                    )
                                    .unwrap(),
                                    M::ChangeMembership {
                                        voters: final_voters.clone(),
                                    },
                                )
                                .await
                                .is_ok()
                        {
                            return;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
            })
            .await
            .unwrap();
            let recovered = tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    for index in [0, 1, 3] {
                        if let Ok(db) = registries[index].database(&context)
                            && let Ok(Some(doc)) = db.get(&context, "docs", "a").await
                        {
                            return doc;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(recovered.body["durable"], serde_json::json!(true));
            for stop in &stops {
                stop.send_replace(true);
            }
            for task in tasks {
                tokio::time::timeout(fixture_node_drain_timeout(), task)
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap();
            }
            mock_stop.send_replace(true);
            mock.await.unwrap().unwrap();
            return;
        }
        let (leader, source_election_timers) =
            if canonical && !fenced_source && !protected_prepare_only && !initial_start_only {
                // Each voter has its own archive. Keep the elected producer
                // available to verify that archive through planned retirement.
                let elected =
                    quorum_ready_leader(&databases, "select filesystem backup producer").await;
                let timers =
                    recovery_fixture::FollowerElectionTimers::hold_followers(&databases, elected);
                (elected, Some(timers))
            } else {
                (leader, None)
            };
        fixture_stage!("suspending source database");
        fixture_operation(|| {
            databases[leader].administer(context.clone(), Operation::Suspend(true))
        })
        .await
        .unwrap();
        fixture_stage!("source suspend accepted");
        fixture_stage!("starting backup");
        if source_election_timers.is_some() {
            quorum_ready_leader(
                std::slice::from_ref(&databases[leader]),
                "source backup producer",
            )
            .await;
        }
        let backup_id = uuid::Uuid::new_v4();
        let backup = managers[leader]
            .execute_for_test(
                context.clone(),
                M::Backup {
                    session_id: backup_id,
                    destination: "primary".into(),
                },
            )
            .await;
        match &backup {
            Ok(reply) => assert_eq!(reply["backup_id"], backup_id.to_string()),
            Err(error) if error.code == kasumi_types::ErrorCode::UnknownOutcome => {}
            Err(error) => panic!("source backup failed: {error:?}"),
        }
        if backup.is_err() || protected_prepare_only {
            // The response fence can close after the original backup completed.
            // Resolve its single session on the source without resubmitting a write.
            let checkpoint = fixture_operation(|| async {
                let started = tokio::time::Instant::now();
                let request = kasumi_types::BackupSessionRequest {
                    session_id: backup_id,
                    destination: "primary".into(),
                };
                loop {
                    let status = databases[leader]
                        .backup_session_status(context.clone(), request.clone())
                        .await;
                    let observation = match status {
                        Ok(status) => {
                            assert_eq!(status.intent.session_id, backup_id);
                            assert_eq!(status.intent.tenant, context.tenant);
                            assert_eq!(status.intent.principal, context.principal);
                            match status.outcome {
                                Some(kasumi_types::BackupSessionOutcome::Complete { checkpoint, .. }) => break checkpoint,
                                Some(kasumi_types::BackupSessionOutcome::Aborted { .. }) => panic!("original source backup aborted: {backup:?}"),
                                None => "pending".to_string(),
                            }
                        }
                        Err(error) if matches!(error.code, kasumi_types::ErrorCode::Unavailable
                            | kasumi_types::ErrorCode::UnknownOutcome | kasumi_types::ErrorCode::NotFound) => format!("{error:?}"),
                        Err(error) => panic!("original source backup status failed: {error:?}; original reply: {backup:?}"),
                    };
                    assert!(started.elapsed() < Duration::from_secs(20),
                        "backup {backup_id} did not resolve: {observation}; original reply: {backup:?}");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }).await;
            assert_eq!(checkpoint.backup_id, backup_id);
            assert_eq!(checkpoint.tenant, context.tenant);
        }
        fixture_stage!("backup command completed");
        fixture_stage!("waiting for suspend replication");
        tokio::time::timeout(Duration::from_secs(20), async {
            while !databases
                .iter()
                .all(|db| db.engine().generation().unwrap().suspended())
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        fixture_stage!("suspend replicated");
        let source_incarnation = Uuid::parse_str(
            databases[leader]
                .engine()
                .generation()
                .unwrap()
                .incarnation(),
        )
        .unwrap();
        let source_context = context.clone();
        let data_metrics_before_verification = databases
            .iter()
            .map(|database| database.raft_group().raft().metrics().borrow().clone())
            .collect::<Vec<_>>();
        fixture_stage!("verifying backup checkpoint");
        let checkpoint_result = fixture_operation(|| {
            databases[leader].verify_backup_checkpoint_named(context.clone(), "primary", backup_id)
        })
        .await;
        fixture_stage!("backup checkpoint verification returned");
        let checkpoint = match checkpoint_result {
            Ok(proof) => proof.checkpoint().clone(),
            Err(error) => {
                // The verification may already have proposed a maintenance
                // audit. Observe only after the original call failed; never
                // retry it or infer rollback from a leader redirect.
                let data_metrics = databases
                    .iter()
                    .map(|database| database.raft_group().raft().metrics().borrow().clone())
                    .collect::<Vec<_>>();
                let control_metrics = controls
                    .iter()
                    .map(|control| control.raft_group().raft().metrics().borrow().clone())
                    .collect::<Vec<_>>();
                let data_access = databases
                    .iter()
                    .map(|database| {
                        let group = database.raft_group();
                        let stores = group.storage_domains();
                        (
                            stores
                                .application()
                                .check_access()
                                .map_err(|e| e.to_string()),
                            stores
                                .custody()
                                .store()
                                .check_access()
                                .map_err(|e| e.to_string()),
                            group.check_access().map_err(|e| e.to_string()),
                        )
                    })
                    .collect::<Vec<_>>();
                let applied = databases
                    .iter()
                    .map(|database| {
                        database.engine().generation().map(|generation| {
                            let verification_audit = generation
                                .state
                                .audits
                                .iter()
                                .filter(|event| {
                                    event.action == "backup_verification"
                                        && event.request_id == context.request_id
                                })
                                .last()
                                .map(|event| {
                                    (
                                        event.event_id.clone(),
                                        event.data_revision,
                                        event.outcome.clone(),
                                    )
                                });
                            (
                                generation.revision(),
                                generation.suspended(),
                                verification_audit,
                            )
                        })
                    })
                    .collect::<Vec<_>>();
                let transport_free = cluster_networks
                    .iter()
                    .map(|network| network.fixture_transport_free_slots())
                    .collect::<Vec<_>>();
                let disk = databases[0]
                    .raft_group()
                    .storage_domains()
                    .application()
                    .persistent_disk()
                    .snapshot();
                panic!(
                    "backup checkpoint verification failed: {error:?}; original selected leader: {leader}; backup ID: {backup_id}; data metrics before verification: {data_metrics_before_verification:?}; data metrics after failure: {data_metrics:?}; control metrics: {control_metrics:?}; data access (application, custody, raft): {data_access:?}; applied (revision, suspended, last matching verification audit): {applied:?}; transport free slots (incoming, outgoing): {transport_free:?}; shared disk: {disk:?}"
                );
            }
        };
        let recovery = recovery.as_mut().unwrap();
        let incarnation = recovery.target;
        fixture_stage!("installing recovery targets");
        recovery
            .install_targets(
                &configurations,
                &recovery_handles,
                &controls,
                &databases[leader],
                checkpoint,
            )
            .await;
        fixture_stage!("recovery targets installed");
        if protected_prepare_only || initial_start_only {
            // A separate installed three-node point-status acceptance case:
            // observe Prepare or resolve lost Start and Initialize replies
            // through the actual owned children. Terminal recovery is separate.
            if protected_prepare_only {
                let data_leader = quorum_ready_leader(&databases, "Data signer inventory").await;
                fixture_operation(|| {
                    recovery.assert_data_member_service_inventories(
                        &databases[data_leader],
                        &recovery_handles,
                    )
                })
                .await;
                let leader = quorum_ready_leader(&controls, "issuer signer inventory").await;
                fixture_operation(|| {
                    recovery.assert_authority_signer_inventory(&controls[leader], &recovery_handles)
                })
                .await;
                fixture_stage!("checking protected Prepare status");
                fixture_operation(|| recovery.assert_protected_prepare_status(&configurations))
                    .await;
                fixture_stage!("protected Prepare status checked");
            } else {
                fixture_stage!("checking lost Start and Initialize reply status");
                fixture_operation(|| recovery.assert_initial_start_lost_reply_status()).await;
                fixture_stage!("lost Start and Initialize reply status checked");
            }
            fixture_operation(|| recovery.close_targets()).await;
            if protected_prepare_only {
                // Pause the real serving owner between its client fence and its
                // Raft join. Closing the shared independent grant here used to
                // deny a follower's post-commit acknowledgment during shutdown.
                let source = &databases[0];
                source.stores().check_access().unwrap();
                let pause =
                    crate::startup_preparation::pause_failure(configurations[0].database_id);
                stops[0].send_replace(true);
                tokio::time::timeout(fixture_node_drain_timeout(), pause.entered())
                    .await
                    .unwrap();
                assert_eq!(
                    source.check_serving().unwrap_err().code,
                    kasumi_types::ErrorCode::Unavailable
                );
                source.stores().check_access().unwrap();
                pause.release();
            }
            for stop in &stops {
                stop.send_replace(true);
            }
            for task in tasks {
                tokio::time::timeout(fixture_node_drain_timeout(), task)
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap();
            }
            drop(databases);
            recovery_handles.clear();
            cluster_networks.clear();
            managers.clear();
            controls.clear();
            registries.clear();
            assert!(
                first_facades
                    .iter()
                    .all(|facade| facade.upgrade().is_none())
            );
            first_facades.clear();
            fixture_operation(|| recovery.shutdown_issuer()).await;
            mock_stop.send_replace(true);
            mock.await.unwrap().unwrap();
            return;
        }
        {
            let source_status = managers[leader]
                .prepare(source_context.clone(), M::Status {})
                .unwrap();
            let source_release = source_status.response_fence().unwrap();
            fixture_stage!("executing retained source status");
            let retained_source_response =
                fixture_operation(|| source_status.execute()).await.unwrap();
            fixture_stage!("retained source status completed");
            assert_eq!(
                retained_source_response["incarnation"],
                source_incarnation.to_string()
            );
            source_release.check_release().unwrap();
            if let Some(observer) = restart_initial_inspection {
                // The inspection starts real recovery and can unroute the source.
                // Carry the response selected before that transition through it.
                fixture_stage!("checking expired Initialize after owned target restart");
                fixture_operation(|| {
                    recovery
                        .assert_expired_initialize_after_target_restart(&recovery_handles, observer)
                })
                .await;
                fixture_stage!("expired Initialize after owned target restart checked");
            }
            fixture_stage!("starting recovery");
            fixture_operation(|| {
                recovery.recover(&cluster_networks, restart_initial_inspection.is_some())
            })
            .await;
            drop(source_election_timers);
            fixture_stage!("recovery completed");
            fixture_operation(|| recovery.assert_protected_status(&configurations)).await;
            // Keep the exact pre-activation database selection and request clock.
            // Target activation never upgrades this original source response fence.
            assert!(source_release.check_release().is_err());
        }
        // The planned coordinator must retain actual source custody retirement,
        // independently from the issuer's fencing and the target activation.
        tokio::time::timeout(Duration::from_secs(20), async {
            while !databases.iter().all(|db| {
                kasumi_raft::ControlLog::installed(
                    db.raft_group().storage_domains().custody().clone(),
                )
                .ok()
                .flatten()
                .is_some_and(|control| control.is_retired().unwrap_or(false))
            }) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let context = fixture_operation(|| recovery.context(true)).await;
        let readiness = tokio::time::timeout(Duration::from_secs(20), async {
            while !restored_routes_ready(&registries, &managers, &context, incarnation) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        if let Err(elapsed) = readiness {
            let nodes = restored_route_diagnostics(&registries, &managers, &controls, &context);
            let stages = recovery.target_recovery_stages(&context.tenant);
            panic!(
                "initial restored route readiness elapsed={elapsed:?} expected={incarnation} members={nodes:?} target_stages={stages:?}"
            );
        }
        let restored_databases = fixture_operation(|| recovery.databases()).await;
        let activation_facts = restored_databases
            .iter()
            .map(|database| {
                let generation = database.engine().generation().unwrap();
                let execution = generation
                    .state
                    .target_lifecycle
                    .get(generation.incarnation())
                    .cloned()
                    .unwrap();
                assert_eq!(
                    execution.origin.materialization.request.source_incarnation,
                    source_incarnation
                );
                assert!(execution.completion.is_some() && execution.activation.is_some());
                execution
            })
            .collect::<Vec<_>>();
        if restart_initial_inspection.is_none() {
            fixture_operation(|| {
                recovery.assert_target_checkpoint_inventory(
                    &controls,
                    &configurations,
                    &activation_facts[0]
                        .origin
                        .materialization
                        .request
                        .checkpoint,
                )
            })
            .await;
        }
        for manager in &managers {
            let status = manager
                .execute_for_test(context.clone(), M::Status {})
                .await
                .unwrap();
            assert_eq!(status["incarnation"], incarnation.to_string());
            assert!(status["pending_restore"].is_null());
            assert_eq!(status["observation"], "local_committed_state");
            assert!(
                manager
                    .prepare(source_context.clone(), M::Status {})
                    .is_err()
            );
        }
        let (resumed_leader, ()) = fixture_operation(|| {
            on_quorum_leader(&restored_databases, "resume restored tenant", |index| {
                let context = context.clone();
                let restored = &restored_databases[index];
                async move {
                    // Resolve an uncertain resume from quorum-committed state before
                    // issuing another administrative operation.
                    if restored.engine().generation()?.suspended() {
                        restored
                            .administer(context, Operation::Suspend(false))
                            .await?;
                    }
                    Ok(())
                }
            })
        })
        .await;
        let restored = registries[resumed_leader].database(&context).unwrap();
        let (_, document) = fixture_operation(|| {
            on_quorum_leader(&restored_databases, "read restored document", |index| {
                restored_databases[index].get(&context, "docs", "a")
            })
        })
        .await;
        assert_eq!(
            document.expect("restored document").body["durable"],
            serde_json::json!(true)
        );
        assert!(
            databases[leader]
                .get(&source_context, "docs", "a")
                .await
                .is_err()
        );
        for registry in &registries {
            assert!(registry.database(&source_context).is_err());
        }
        drop(restored);
        drop(restored_databases);
        let target_drain_failures =
            fixture_operation(|| recovery.drain_serving_targets(&managers, &stops)).await;
        // The terminal three-node recovery has already proved every voter
        // confirmed and the restored document is readable. A final
        // confirmation or Complete may leave one late response in local
        // custody. Require its exact joined diagnostic. Other fixture modes
        // and all other shutdown issues remain failures.
        assert!(
            target_drain_failures.len() <= usize::from(canonical),
            "unexpected target drain failures: {target_drain_failures:?}"
        );
        for (index, failure) in &target_drain_failures {
            assert!(*index < 3, "unexpected target drain node: {failure:?}");
            assert_eq!(
                failure.completion(),
                kasumi_types::drain::DrainCompletion::Complete,
                "target drain retained an owner: {failure:?}"
            );
            assert_eq!(
                failure.issues().len(),
                1,
                "target drain issues: {failure:?}"
            );
            let issue = &failure.issues()[0];
            assert_eq!(
                issue.component(),
                "abandoned target call",
                "target {index} drain issue instance {}: {:#}",
                issue.instance(),
                issue.error()
            );
            let joined = issue
                .error()
                .downcast_ref::<crate::target_runtime::TargetCallFailure>()
                .expect("joined diagnostic retains its admitted cell");
            assert!(!joined.unresolved_custody());
            let marker = joined.marker().code;
            joined.with_report(|report| {
                let report = report.expect("joined target call retains its report");
                assert!(report.body_returned() && report.future_disposal_returned());
                assert!(!report.has_output() && !report.output_disposal_returned());
                assert!(report.dispatch_error().is_none() && report.cleanup().is_none());
                match report
                    .original()
                    .expect("joined target call retains its original error")
                {
                    kasumi_engine::SnapshotFailure::Operation(operation) => {
                        assert_eq!(operation.code, kasumi_types::ErrorCode::Unavailable);
                        assert_eq!(operation.message, "backup verification deadline expired");
                    }
                    kasumi_engine::SnapshotFailure::Source(source) => {
                        let outer: &(dyn std::error::Error + Send + Sync) = source.as_ref();
                        if let Some(closed) = outer
                            .downcast_ref::<crate::target_phase_runtime::InactiveTargetCallback>(
                        ) {
                            let (phase, command_id) = closed
                                .operation()
                                .expect("expected a verified operation, not a request read");
                            assert_eq!(phase, kasumi_types::LifecyclePhase::Complete);
                            assert_eq!(marker, kasumi_types::ErrorCode::UnknownOutcome);
                            // A closed callback says nothing about the effect. Match it
                            // independently to the committed fact on every restored voter.
                            assert_eq!(activation_facts.len(), 3);
                            for execution in &activation_facts {
                                let fact = execution.completion.as_ref().unwrap();
                                assert_eq!(fact.completion_intent.request.command_id, command_id);
                            }
                            return;
                        }
                        let Some(kasumi_client::ClientError::LocalDeadline(deadline)) =
                            outer.downcast_ref::<kasumi_client::ClientError>()
                        else {
                            panic!("expected a locally measured recovery deadline: {source:?}");
                        };
                        assert_eq!(
                            deadline.reason(),
                            "installed recovery operation deadline elapsed"
                        );
                    }
                    other => panic!("unexpected joined target call error: {other:?}"),
                }
            });
        }
        for (index, task) in tasks.into_iter().enumerate() {
            let draining = std::time::Instant::now();
            tokio::time::timeout(fixture_node_drain_timeout(), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            fixture_stage!(
                "original node {index} owners joined in {:?}",
                draining.elapsed()
            );
        }
        for database in databases {
            assert!(database.engine().generation().is_err());
        }
        recovery_handles.clear();
        cluster_networks.clear();
        managers.clear();
        controls.clear();
        registries.clear();
        assert!(
            first_facades
                .iter()
                .all(|facade| facade.upgrade().is_none()),
            "the first runtime facade generation remains physically retained"
        );
        first_facades.clear();
        // Reopening from original operator bootstrap must follow the durable
        // replacement route, never silently resurrect the retired source.
        let mut second_tasks = Vec::new();
        let mut second_stops = Vec::new();
        let mut second_registries = Vec::new();
        let beta_incarnation = uuid::Uuid::new_v4().to_string();
        let mismatched_incarnation = uuid::Uuid::new_v4().to_string();
        let mut second_managers = Vec::new();
        let mut second_controls = Vec::new();
        let mut second_recovery_handles = Vec::new();
        fixture_operation(|| {
            recovery.enroll_tenant("beta", Uuid::parse_str(&beta_incarnation).unwrap())
        })
        .await;
        fixture_operation(|| {
            recovery.enroll_tenant(
                "mismatched",
                Uuid::parse_str(&mismatched_incarnation).unwrap(),
            )
        })
        .await;
        // This remains a release assertion, not an ignored case: strict startup
        // must support explicit dormant tenant enrollment before these new
        // catalogs can be opened. The production enrollment path is a remaining
        // prerequisite; this fixture must never recreate missing catalogs itself.
        for (index, mut config) in configurations.into_iter().enumerate() {
            config
                .replication
                .as_mut()
                .unwrap()
                .peers
                .push(ReplicaConfig {
                    node_id: 44,
                    endpoint: "https://localhost:1".into(),
                    certificate_pins: vec!["ab".repeat(32)],
                    failure_domain: "approved-future-zone".into(),
                });
            config.tenants.push(staged_config(
                &config.tenants[0],
                "beta",
                beta_incarnation.clone(),
            ));
            config.tenant_audit_placements.insert(
                "beta".into(),
                crate::audit_destination::TenantAuditPlacementConfig::LocalReplicaOnly,
            );
            let mut mismatched = staged_config(
                &config.tenants[0],
                "mismatched",
                mismatched_incarnation.clone(),
            );
            if index == 2 {
                mismatched.initial_limits.max_documents -= 1;
            }
            config.tenants.push(mismatched);
            config.tenant_audit_placements.insert(
                "mismatched".into(),
                crate::audit_destination::TenantAuditPlacementConfig::LocalReplicaOnly,
            );
            let runtime = open_replicated_fixture_node(config, file_secret, storage.clone())
                .await
                .unwrap();
            for tenant in ["beta", "mismatched"] {
                assert!(
                    crate::node_enrollment::tenant_record(runtime.audit.store(), tenant)
                        .unwrap()
                        .is_none()
                );
                assert!(
                    !kasumi_store::CustodyStore::catalog_installed(
                        &runtime
                            .administration
                            .as_ref()
                            .unwrap()
                            .node_for_enrollment_test(),
                        tenant
                    )
                    .unwrap()
                );
            }
            second_recovery_handles.push(recovery_fixture::Handles::capture(&runtime));
            second_registries.push(runtime.registry.clone());
            second_managers.push(runtime.administration.clone().unwrap());
            second_controls.push(runtime.control.as_ref().unwrap().database.clone());
            let (stop, shutdown) = watch::channel(false);
            second_stops.push(stop);
            second_tasks.push(tokio::spawn(runtime.serve(shutdown)));
        }
        fixture_operation(|| recovery.reopen_targets(&second_recovery_handles)).await;
        // BOOTSTRAP_GATE serializes the three cold target loads and Raft
        // replays. Use the fixture's existing aggregate native-startup budget;
        // the individual RPC, lease and recovery-phase bounds stay unchanged.
        let reopening_started = std::time::Instant::now();
        fixture_stage!("waiting for restarted target registries");
        let readiness = tokio::time::timeout(Duration::from_secs(180), async {
            loop {
                for task in &mut second_tasks {
                    if task.is_finished() {
                        panic!("restarted runtime exited: {:?}", task.await);
                    }
                }
                if restored_routes_ready(
                    &second_registries,
                    &second_managers,
                    &context,
                    incarnation,
                ) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        })
        .await;
        if let Err(elapsed) = readiness {
            let nodes = restored_route_diagnostics(
                &second_registries,
                &second_managers,
                &second_controls,
                &context,
            );
            let target_stages = recovery.target_recovery_stages(&context.tenant);
            panic!(
                "restarted route readiness elapsed={elapsed:?} expected={incarnation} members={nodes:?} target_stages={target_stages:?}"
            );
        }
        fixture_stage!(
            "restarted target registries ready elapsed_ms={}",
            reopening_started.elapsed().as_millis()
        );
        for (index, registry) in second_registries.iter().enumerate() {
            assert!(registry.database(&source_context).is_err());
            let database = registry.database(&context).unwrap();
            assert_eq!(
                database
                    .engine()
                    .generation()
                    .unwrap()
                    .state
                    .target_lifecycle
                    .get(&incarnation.to_string()),
                Some(&activation_facts[index])
            );
            let status = second_managers[index]
                .execute_for_test(context.clone(), M::Status {})
                .await
                .unwrap();
            assert_eq!(status["incarnation"], incarnation.to_string());
            assert!(status["pending_restore"].is_null());
        }
        let recovered = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                for registry in &second_registries {
                    let db = registry.database(&context).unwrap();
                    if let Ok(Some(doc)) = db.get(&context, "docs", "a").await {
                        return doc;
                    }
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(recovered.body["durable"], serde_json::json!(true));
        let operator =
            control_context(&fixture_config().hosted_control().unwrap().initial_policy).unwrap();
        assert!(
            second_managers[0]
                .execute_for_test(
                    context.clone(),
                    M::ApprovePeerPool {
                        expected_topology_version: 0
                    }
                )
                .await
                .is_err()
        );
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                for (manager, control) in second_managers.iter().zip(&second_controls) {
                    let metrics = control.raft_group().raft().metrics().borrow().clone();
                    if metrics.current_leader == Some(metrics.id)
                        && let Ok(Some(topology)) =
                            kasumi_engine::control::ControlPlane::new(control.clone())
                                .unwrap()
                                .topology(&operator)
                                .await
                    {
                        if topology.topology.nodes.contains_key(&44) {
                            return;
                        }
                        assert!(
                            manager
                                .execute_for_test(
                                    operator.clone(),
                                    M::ApprovePeerPool {
                                        expected_topology_version: 0
                                    }
                                )
                                .await
                                .is_err()
                        );
                        if manager
                            .execute_for_test(
                                operator.clone(),
                                M::ApprovePeerPool {
                                    expected_topology_version: topology.version,
                                },
                            )
                            .await
                            .is_ok()
                        {
                            return;
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        fixture_operation(|| {
            exercise_provisioning(
                &second_managers,
                &second_controls,
                &second_recovery_handles,
                &second_registries,
                operator.clone(),
            )
        })
        .await;
        // Approving one replica's immutable configuration cannot authorize a
        // differently configured voter or create a partial two-voter group.
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                for (manager, control) in second_managers.iter().zip(&second_controls) {
                    let metrics = control.raft_group().raft().metrics().borrow().clone();
                    if metrics.current_leader == Some(metrics.id)
                        && manager
                            .execute_for_test(
                                operator.clone(),
                                M::ApproveTenant {
                                    tenant: "mismatched".into(),
                                },
                            )
                            .await
                            .is_ok()
                    {
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut rejected = 0;
        for manager in &second_managers {
            if manager
                .execute_for_test(
                    operator.clone(),
                    M::PrepareTenant {
                        tenant: "mismatched".into(),
                    },
                )
                .await
                .is_err()
            {
                rejected += 1;
            }
        }
        assert!(rejected > 0);
        assert!(
            second_managers[0]
                .execute_for_test(
                    operator.clone(),
                    M::InitializeTenant {
                        tenant: "mismatched".into()
                    }
                )
                .await
                .is_err()
        );
        for registry in &second_registries {
            assert!(
                registry
                    .database(&RequestContext {
                        tenant: "mismatched".into(),
                        ..operator.clone()
                    })
                    .is_err()
            );
            assert!(registry.database(&context).is_ok());
        }
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                for registry in &second_registries {
                    if let Ok(Some(document)) = registry
                        .database(&context)
                        .unwrap()
                        .get(&context, "docs", "a")
                        .await
                    {
                        assert_eq!(document.body["durable"], serde_json::json!(true));
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let failures =
            fixture_operation(|| recovery.drain_serving_targets(&second_managers, &second_stops))
                .await;
        assert!(
            failures.is_empty(),
            "restarted target drains failed: {failures:?}"
        );
        for task in second_tasks {
            tokio::time::timeout(fixture_node_drain_timeout(), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        }
        second_recovery_handles.clear();
        // Release the issuer only after every source/target renewal owner drains.
        // Its retained activation is reused on restart, never synthesized again.
        fixture_operation(|| recovery.shutdown_issuer()).await;
        mock_stop.send_replace(true);
        mock.await.unwrap().unwrap();
    }
}

/// Open only the installed source's original consensus identity. The persisted
/// deployment binding prevents configuration from downgrading replication.
pub(crate) async fn open_retired_source(
    config: &RuntimeConfig,
    store: Arc<kasumi_store::CustodyStore>,
    cluster: Option<&Arc<ClusterNetwork>>,
    audit: Arc<SecurityAudit>,
    admission: Arc<kasumi_engine::admission::NodeAdmission>,
) -> std::result::Result<Arc<kasumi_engine::RetiredCustody>, RetiredSourceFailure> {
    // Every production caller runs inside an already retained startup or
    // reconciliation task. Keep this nested inventory outside the caught future;
    // never register a task in its parent's global startup registry.
    let mut pending = crate::startup_resources::Resources::default();
    // Both allocations are quoted by the same preheld donor seat before any
    // constructor effect: one custody-alias vector and the actual preparation future.
    pending.custodies = Vec::with_capacity(1);
    let outcome = crate::startup_preparation::capture(
        "retired custody",
        prepare_retired_source(config, store, cluster, audit, admission, &mut pending),
    )
    .await;
    match outcome {
        Ok(custody) => Ok(custody),
        Err(original) => Err(RetiredSourceFailure::new(original, pending)),
    }
}

/// Pure layout quotation: the function is never invoked. Lifetimes change no
/// representation, and these static arguments select the actual future type.
pub(crate) fn retired_source_preparation_bytes() -> std::io::Result<u64> {
    fn quote<F, Fut>(_: F) -> std::io::Result<u64>
    where
        F: FnOnce(
            &'static RuntimeConfig,
            Arc<kasumi_store::CustodyStore>,
            Option<&'static Arc<ClusterNetwork>>,
            Arc<SecurityAudit>,
            Arc<kasumi_engine::admission::NodeAdmission>,
            &'static mut crate::startup_resources::Resources,
        ) -> Fut,
    {
        u64::try_from(std::alloc::Layout::new::<Fut>().size())
            .ok()
            .and_then(|bytes| bytes.checked_add(64))
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::OutOfMemory))
    }
    quote(prepare_retired_source)
}
pub(crate) fn retired_source_preparation_backing()
-> anyhow::Result<kasumi_engine::admission::startup::StartupBacking> {
    fn quote<F, Fut>(_: F) -> anyhow::Result<kasumi_engine::admission::startup::StartupBacking>
    where
        F: FnOnce(
            &'static RuntimeConfig,
            Arc<kasumi_store::CustodyStore>,
            Option<&'static Arc<ClusterNetwork>>,
            Arc<SecurityAudit>,
            Arc<kasumi_engine::admission::NodeAdmission>,
            &'static mut crate::startup_resources::Resources,
        ) -> Fut,
    {
        kasumi_engine::admission::startup::StartupBacking::empty().boxed::<Fut>()
    }
    quote(prepare_retired_source)
}
async fn prepare_retired_source(
    config: &RuntimeConfig,
    store: Arc<kasumi_store::CustodyStore>,
    cluster: Option<&Arc<ClusterNetwork>>,
    audit: Arc<SecurityAudit>,
    admission: Arc<kasumi_engine::admission::NodeAdmission>,
    pending: &mut crate::startup_resources::Resources,
) -> std::result::Result<Arc<kasumi_engine::RetiredCustody>, kasumi_engine::SnapshotFailure> {
    macro_rules! ensure_result {
        ($condition:expr, $message:expr) => {
            if !$condition {
                return Err(kasumi_engine::SnapshotFailure::from(anyhow::anyhow!(
                    $message
                )));
            }
        };
    }
    let snapshot_limit = if store.binding().tenant() == CONTROL_TENANT {
        config
            .hosted_control()
            .unwrap()
            .initial_limits
            .max_snapshot_bytes
    } else {
        config
            .tenants
            .iter()
            .find(|tenant| tenant.tenant == store.binding().tenant())
            .context("retired source lacks installed capacity settings")?
            .initial_limits
            .max_snapshot_bytes
    };
    let control = kasumi_raft::ControlLog::installed(store.clone())?
        .context("installed custody consensus absent")?;
    let group = control.group().to_owned();
    let id = control.node_id();
    let binding = store
        .store()
        .get("engine.deployment", b"mode")?
        .context("custody deployment binding absent")?;
    if let Some(replication) = &config.replication {
        let (mode, bootstrap): (String, ReplicatedBootstrap) = serde_json::from_slice(&binding)?;
        bootstrap.validate()?;
        ensure_result!(
            mode == "replicated"
                && id == replication.node_id
                && group == format!("{}/{}", store.binding().tenant(), bootstrap.incarnation),
            "custody deployment differs from installed replication"
        );
        let network = cluster.context("custody peer transport absent")?;
        let fingerprint = retired_custody_bootstrap_fingerprint(&store, &binding)?;
        let access = store.store().clone();
        let custody = kasumi_engine::RetiredCustody::open_replicated(
            store,
            id,
            group.clone(),
            network.clone(),
            kasumi_raft::RaftGroupConfig {
                raft: kasumi_raft::server_config(),
                limits: kasumi_raft::RaftLimits {
                    max_snapshot_bytes: snapshot_limit,
                },
            },
            admission,
            audit,
        )
        .await?;
        pending.custodies.push(custody.clone());
        #[cfg(test)]
        {
            crate::startup_preparation::checkpoint(config.database_id, "retired-custody-owner");
            retired_source_tests::after_open(config.database_id, &custody).await?;
        }
        network.register_group_with_bootstrap(
            group,
            custody
                .raft_group()
                .context("closed custody group absent")?
                .raft()
                .clone(),
            replication.peers.iter().map(|peer| peer.node_id).collect(),
            fingerprint,
            Arc::new(move || access.check_access()),
        )?;
        Ok::<_, kasumi_engine::SnapshotFailure>(custody)
    } else {
        ensure_result!(
            binding == b"local-v1" && id == 1,
            "replicated custody cannot use local transport"
        );
        let custody = kasumi_engine::RetiredCustody::open_local(
            store,
            id,
            group,
            kasumi_raft::RaftGroupConfig {
                raft: kasumi_raft::Config::default(),
                limits: kasumi_raft::RaftLimits {
                    max_snapshot_bytes: snapshot_limit,
                },
            },
            admission,
            audit,
        )
        .await?;
        pending.custodies.push(custody.clone());
        #[cfg(test)]
        {
            crate::startup_preparation::checkpoint(config.database_id, "retired-custody-owner");
            retired_source_tests::after_open(config.database_id, &custody).await?;
        }
        Ok::<_, kasumi_engine::SnapshotFailure>(custody)
    }
}

#[cfg(test)]
#[path = "runtime_retired_source_tests.rs"]
mod retired_source_tests;

#[cfg(test)]
#[path = "runtime_audit_tests.rs"]
mod audit_tests;

#[cfg(test)]
#[path = "runtime_observability_tests.rs"]
mod observability_tests;

#[cfg(test)]
#[path = "runtime_deployed_format_tests.rs"]
mod deployed_format_tests;

impl crate::startup_owner::Runtime for NodeRuntime {
    fn handoff(&mut self) -> Result<()> {
        self.serving_registration
            .as_ref()
            .expect("a prepared runtime owns its serving reservation")
            .admit(crate::serving_owner::Kind::Data)?;
        // Ticket::claim calls this synchronously while retaining the entire
        // runtime. Failed/abandoned publication still drains dormant workers.
        for node in &self.owned_nodes {
            node.activate_cache_warming()?;
        }
        if let Some(verifier) = &self.signer_verifier {
            verifier.activate_cache_warming()?;
        }
        if let Some(target) = &self.target_recovery {
            target.activate_cache_warming()?;
        }
        Ok(())
    }

    fn close(
        &mut self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = kasumi_types::drain::DrainResult> + Send + '_>,
    > {
        Box::pin(NodeRuntime::shutdown(self))
    }
}
