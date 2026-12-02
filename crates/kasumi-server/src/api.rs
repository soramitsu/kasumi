//! Tenant routing shared by the HTTP and native adapters.
use kasumi_engine::Database;
use kasumi_types::{Error, ErrorCode, RequestContext, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

pub const MAX_REQUEST_BYTES: usize = (8 << 20) + (64 << 10);
pub const MAX_RESPONSE_BYTES: usize = 16 << 20;

#[path = "response_owner.rs"]
pub mod response_owner;

#[derive(Clone, Default)]
pub struct DatabaseRegistry {
    remote_backup: Arc<std::sync::OnceLock<Arc<dyn kasumi_engine::RemoteBackupTransport>>>,
    backup_control: Arc<std::sync::OnceLock<(Arc<Database>, RequestContext)>>,
    route_epoch: Arc<AtomicU64>,
    membership_epoch: Arc<crate::readiness::MembershipEpoch>,
    databases: Arc<RwLock<BTreeMap<String, Arc<Database>>>>,
    approved_nodes: Arc<RwLock<BTreeSet<u64>>>,
    retirement_sources:
        Arc<RwLock<BTreeMap<(String, String), kasumi_engine::InstalledRetirementSource>>>,
    // Closed original (tenant, incarnation) pairs awaiting fresh admission.
    pending_admission: Arc<RwLock<BTreeSet<(String, String)>>>,
}

impl DatabaseRegistry {
    pub(crate) fn install_remote_backup(
        &self,
        transport: Arc<dyn kasumi_engine::RemoteBackupTransport>,
    ) -> Result<()> {
        let sources = self.retirement_sources.write().map_err(|_| {
            Error::new(ErrorCode::Unavailable, "backup source registry unavailable")
        })?;
        if self.backup_control.get().is_some()
            || !Arc::ptr_eq(
                self.remote_backup.get_or_init(|| transport.clone()),
                &transport,
            )
        {
            return Err(Error::new(
                ErrorCode::Conflict,
                "another backup Control is installed",
            ));
        }
        for source in sources.values() {
            if let kasumi_engine::InstalledRetirementSource::Serving(database) = source {
                database.install_remote_backup_transport(transport.clone())?;
            }
        }
        Ok(())
    }
    pub(crate) fn install_backup_control(
        &self,
        control: &Arc<Database>,
        operator: &RequestContext,
    ) -> Result<()> {
        let mut sources = self
            .retirement_sources
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "source registry unavailable"))?;
        if self.remote_backup.get().is_some() {
            return Err(Error::new(
                ErrorCode::Conflict,
                "remote backup Control is installed",
            ));
        }
        let (existing, context) = self
            .backup_control
            .get_or_init(|| (control.clone(), operator.clone()));
        if !Arc::ptr_eq(existing, control) || context.principal != operator.principal {
            return Err(Error::new(
                ErrorCode::Conflict,
                "source registry already has another backup Control owner",
            ));
        }
        for source in sources.values_mut() {
            if let kasumi_engine::InstalledRetirementSource::Serving(database) = source {
                database.install_backup_control(control, operator)?;
            }
        }
        Ok(())
    }
    pub(crate) fn membership_epoch(&self) -> Result<u64> {
        self.membership_epoch.current()
    }
    pub(crate) fn observe_membership(&self, database: &Arc<Database>) -> Result<()> {
        database
            .raft_group()
            .install_membership_observer(self.membership_epoch.clone())
            .map_err(|_| {
                Error::new(
                    ErrorCode::Unavailable,
                    "membership observer already belongs to another node",
                )
            })
    }
    pub(crate) fn route_epoch(&self) -> Result<u64> {
        let epoch = self.route_epoch.load(Ordering::Acquire);
        if epoch == u64::MAX {
            return Err(Error::new(
                ErrorCode::Unavailable,
                "routing epoch exhausted",
            ));
        }
        Ok(epoch)
    }

    // Called while the route write lock is held, before publication. Saturation
    // permanently closes observation rather than allowing an ABA epoch wrap.
    fn advance_route_epoch(&self) {
        let _ = self
            .route_epoch
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                Some(n.saturating_add(1))
            });
    }
    /// Read-only internal observation of one committed route. This neither
    /// authorizes a request nor transfers the installed runner's ownership.
    pub(crate) fn installed_generation(
        &self,
        tenant: &str,
        incarnation: &str,
    ) -> Result<Option<Arc<Database>>> {
        let databases = self
            .databases
            .read()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "tenant registry unavailable"))?;
        let Some(database) = databases.get(tenant) else {
            return Ok(None);
        };
        // Registration binds this exact handle to its immutable installed
        // identity before publishing the route. Observe that binding even when
        // its access-fenced generation is unavailable, without opening state or
        // authorizing any data operation. Keep the route lock through selection.
        let sources = self
            .retirement_sources
            .read()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "source registry unavailable"))?;
        Ok(matches!(
            sources.get(&(tenant.to_owned(), incarnation.to_owned())),
            Some(kasumi_engine::InstalledRetirementSource::Serving(installed))
                if Arc::ptr_eq(installed, database)
        )
        .then(|| database.clone()))
    }

    /// Installed source custody is retained separately from mutable data routes.
    /// This takes a typed service handle, never wire-selected keys or locations.
    pub fn install_retirement_source(
        &self,
        source: kasumi_engine::InstalledRetirementSource,
    ) -> Result<()> {
        let identity = source.identity()?;
        if identity.0.starts_with("__kasumi_") {
            return Ok(());
        }
        let mut sources = self
            .retirement_sources
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "source registry unavailable"))?;
        if let Some((control, operator)) = self.backup_control.get()
            && let kasumi_engine::InstalledRetirementSource::Serving(database) = &source
        {
            database.install_backup_control(control, operator)?;
        }
        if let Some(remote) = self.remote_backup.get()
            && let kasumi_engine::InstalledRetirementSource::Serving(database) = &source
        {
            database.install_remote_backup_transport(remote.clone())?;
        }
        sources.insert(identity, source);
        Ok(())
    }
    pub fn retirement_source(
        &self,
        context: &RequestContext,
        incarnation: &str,
    ) -> Result<kasumi_engine::InstalledRetirementSource> {
        context.authorization.check_live()?;
        kasumi_types::validate_name(incarnation)?;
        if context.tenant.starts_with("__kasumi_") {
            return Err(Error::new(ErrorCode::Forbidden, "source access denied"));
        }
        self.retirement_sources
            .read()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "source registry unavailable"))?
            .get(&(context.tenant.clone(), incarnation.into()))
            .cloned()
            .ok_or_else(|| Error::new(ErrorCode::Forbidden, "source access denied"))
    }
    pub(crate) fn set_approved_nodes(&self, nodes: BTreeSet<u64>) -> Result<()> {
        *self
            .approved_nodes
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "routing unavailable"))? = nodes;
        Ok(())
    }
    /// A hint is advisory. Clients choose only an operator-configured endpoint
    /// for this authenticated node and retry the same idempotency key.
    pub fn leader_hint(&self, context: &RequestContext, error: &Error) -> Option<u64> {
        if !matches!(
            error.code,
            ErrorCode::Unavailable | ErrorCode::UnknownOutcome
        ) {
            return None;
        }
        let database = self.database(context).ok()?;
        if database.raft_group().is_local() {
            return None;
        }
        let generation = database.engine().generation().ok()?;
        if !generation.policy().grants.iter().any(|grant| {
            grant.principal == context.principal && !grant.actions.is_disjoint(&context.scopes)
        }) {
            return None;
        }
        let leader = database.raft_group().metrics().current_leader?;
        self.approved_nodes
            .read()
            .ok()?
            .contains(&leader)
            .then_some(leader)
    }
    pub(crate) fn status(&self, context: &RequestContext, error: Error) -> tonic::Status {
        let hint = self.leader_hint(context, &error);
        let mut status = status(error);
        if let Some(leader) = hint
            && let Ok(value) = leader.to_string().parse()
        {
            status.metadata_mut().insert("kasumi-leader-node-id", value);
        }
        status
    }

    /// Register an opened tenant; its engine, rather than caller input, supplies
    /// the routing key. Replacing a serving tenant requires an explicit removal.
    pub fn insert(&self, database: Arc<Database>) -> Result<()> {
        database.check_serving()?;
        let generation = database.engine().generation()?;
        if generation.retired() {
            return Err(Error::new(
                ErrorCode::Sealed,
                "retired source cannot enter data routing",
            ));
        }
        let tenant = generation.tenant().to_owned();
        if tenant.starts_with("__kasumi_") {
            return Err(Error::new(
                ErrorCode::Forbidden,
                "reserved service tenants cannot be exposed through data APIs",
            ));
        }
        let mut databases = self
            .databases
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "tenant registry unavailable"))?;
        if databases.contains_key(&tenant) {
            return Err(Error::new(
                ErrorCode::AlreadyExists,
                "tenant already registered",
            ));
        }
        self.observe_membership(&database)?;
        self.install_retirement_source(kasumi_engine::InstalledRetirementSource::Serving(
            database.clone(),
        ))?;
        // The routed fresh generation ends this exact pending admission.
        self.pending_admission
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "tenant registry unavailable"))?
            .remove(&(tenant.clone(), generation.incarnation().to_owned()));
        self.advance_route_epoch();
        databases.insert(tenant, database);
        Ok(())
    }

    /// Detach only the installed runner's exact generation. Old source recovery
    /// remains explicitly closed until independent custody reopens its quorum.
    pub(crate) fn detach_target_generation(
        &self,
        tenant: &str,
        incarnation: &str,
        database: &Arc<Database>,
    ) -> Result<()> {
        let mut databases = self
            .databases
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "tenant registry unavailable"))?;
        let mut sources = self
            .retirement_sources
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "custody registry unavailable"))?;
        if databases
            .get(tenant)
            .is_some_and(|current| Arc::ptr_eq(current, database))
        {
            self.advance_route_epoch();
            databases.remove(tenant);
        }
        let key = (tenant.to_owned(), incarnation.to_owned());
        if matches!(sources.get(&key), Some(kasumi_engine::InstalledRetirementSource::Serving(current)) if Arc::ptr_eq(current, database))
        {
            sources.insert(
                key,
                kasumi_engine::InstalledRetirementSource::RecoveringControl {
                    tenant: tenant.into(),
                    source_incarnation: incarnation.into(),
                },
            );
        }
        Ok(())
    }

    pub(crate) fn detach_target_custody(
        &self,
        tenant: &str,
        incarnation: &str,
        custody: &Arc<kasumi_engine::RetiredCustody>,
    ) -> Result<()> {
        let mut sources = self
            .retirement_sources
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "custody registry unavailable"))?;
        let key = (tenant.to_owned(), incarnation.to_owned());
        if matches!(sources.get(&key), Some(kasumi_engine::InstalledRetirementSource::RetiredCustody(current)) if Arc::ptr_eq(current, custody))
        {
            sources.insert(
                key,
                kasumi_engine::InstalledRetirementSource::RecoveringControl {
                    tenant: tenant.into(),
                    source_incarnation: incarnation.into(),
                },
            );
        }
        Ok(())
    }

    pub fn remove(&self, tenant: &str) -> Result<Option<Arc<Database>>> {
        let mut databases = self
            .databases
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "tenant registry unavailable"))?;
        if databases.contains_key(tenant) {
            self.advance_route_epoch();
        }
        Ok(databases.remove(tenant))
    }

    /// Only a verified context selects the tenant. No data request has a tenant
    /// override, and unknown tenants do not reveal the registry's contents.
    pub fn database(&self, context: &RequestContext) -> Result<Arc<Database>> {
        if context.tenant.starts_with("__kasumi_") {
            return Err(Error::new(ErrorCode::Forbidden, "tenant access denied"));
        }
        context.authorization.check_live()?;
        let database = self
            .databases
            .read()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "tenant registry unavailable"))?
            .get(&context.tenant)
            .cloned();
        let Some(database) = database else {
            return Err(self.unrouted(context));
        };
        context
            .authorization
            .require_database(database.engine().generation()?.incarnation())?;
        Ok(database)
    }

    /// Mark or clear one installed original generation that closed and awaits
    /// fresh admission. This never routes, authorizes or reopens a database.
    pub(crate) fn set_pending_admission(
        &self,
        tenant: &str,
        incarnation: &str,
        pending: bool,
    ) -> Result<()> {
        let mut admitting = self
            .pending_admission
            .write()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "tenant registry unavailable"))?;
        let key = (tenant.to_owned(), incarnation.to_owned());
        if pending {
            admitting.insert(key);
        } else {
            admitting.remove(&key);
        }
        Ok(())
    }

    /// An installed original generation closed for fresh admission is a
    /// retryable outage for a live credential bound to that exact incarnation.
    /// Unknown tenants, retired sources and every other credential stay denied.
    fn unrouted(&self, context: &RequestContext) -> Error {
        let Ok(admitting) = self.pending_admission.read() else {
            return Error::new(ErrorCode::Unavailable, "tenant registry unavailable");
        };
        let recovering = admitting
            .range((context.tenant.clone(), String::new())..)
            .take_while(|(tenant, _)| tenant == &context.tenant)
            .any(|(_, incarnation)| context.authorization.require_database(incarnation).is_ok());
        if recovering {
            Error::new(
                ErrorCode::Unavailable,
                "tenant is recovering; retry the same request",
            )
        } else {
            Error::new(ErrorCode::Forbidden, "tenant access denied")
        }
    }
}

pub(crate) fn decode_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(Error::new(
            ErrorCode::ResourceExhausted,
            "request body too large",
        ));
    }
    // The parser's reason (bounded by Error::new) names the caller's own
    // mistake, such as an unknown filter key and its correct spelling.
    serde_json::from_slice(bytes).map_err(|error| {
        Error::new(
            ErrorCode::InvalidArgument,
            format!("invalid request JSON: {error}"),
        )
    })
}

pub(crate) fn encode_json(value: &impl Serialize) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(value)
        .map_err(|_| Error::new(ErrorCode::Corruption, "response encoding failed"))?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err(Error::new(
            ErrorCode::ResourceExhausted,
            "response too large",
        ));
    }
    Ok(bytes)
}

/// Once a mutation enters an admitted operation boundary, response fencing
/// cannot prove that its effect was rejected. Preserve uncertainty conservatively;
/// when the operation commits, its retained receipt resolves the original identity.
pub(crate) fn mutation_release<T>(result: Result<T>) -> Result<T> {
    result.map_err(|error| {
        if matches!(
            error.code,
            ErrorCode::Conflict
                | ErrorCode::Unauthorized
                | ErrorCode::Unavailable
                | ErrorCode::Corruption
        ) {
            Error::new(
                ErrorCode::UnknownOutcome,
                "write response release was fenced; resolve or retry the same idempotency key",
            )
        } else {
            error
        }
    })
}

/// After a mutation's effect committed, a later fence, encoding or release
/// failure of any code withholds its acknowledgement but cannot reject it.
pub(crate) fn committed_release<T>(result: Result<T>) -> Result<T> {
    result.map_err(|_| {
        Error::new(
            ErrorCode::UnknownOutcome,
            "write response release was fenced; resolve or retry the same idempotency key",
        )
    })
}

/// Release an already encoded adapter response only while its captured access
/// fence still holds. Database methods cannot audit a denial arising after
/// their result was returned, so this boundary owns its separate denial event.
pub(crate) async fn release_response<T>(
    auth: &crate::auth::Authenticator,
    context: &RequestContext,
    fence: impl kasumi_engine::EncodedResponseFence,
    response: T,
    mutation: bool,
) -> Result<T> {
    let release = auth.audit_result(context, fence.check()).await;
    if mutation {
        // The response exists, so the effect was accepted. A seal, policy
        // change or admission cancellation now withholds it but cannot reject it.
        committed_release(release)?;
    } else {
        release?;
    }
    Ok(response)
}

pub(crate) fn status(error: Error) -> tonic::Status {
    use tonic::Code;
    // Normalize even manually constructed or legacy external error values.
    let error = Error::new(error.code, error.message);
    let code = match error.code {
        ErrorCode::InvalidArgument | ErrorCode::SchemaViolation => Code::InvalidArgument,
        ErrorCode::Unauthorized => Code::Unauthenticated,
        ErrorCode::Forbidden => Code::PermissionDenied,
        ErrorCode::NotFound => Code::NotFound,
        ErrorCode::AlreadyExists => Code::AlreadyExists,
        ErrorCode::Conflict => Code::Aborted,
        ErrorCode::QuotaExceeded | ErrorCode::ResourceExhausted => Code::ResourceExhausted,
        ErrorCode::IndexRequired | ErrorCode::CursorExpired | ErrorCode::Sealed => {
            Code::FailedPrecondition
        }
        ErrorCode::Unavailable | ErrorCode::UnknownOutcome | ErrorCode::AuditUnavailable => {
            Code::Unavailable
        }
        ErrorCode::Corruption => Code::DataLoss,
    };
    // In particular, UNKNOWN_OUTCOME remains machine-readable so callers know
    // to resolve/retry their existing idempotency key instead of issuing a new one.
    let details = serde_json::to_vec(&error).unwrap_or_default();
    tonic::Status::with_details(code, error.message, details.into())
}

#[cfg(test)]
mod tests {
    include!("api_response_owner_tests.rs");
    include!("api_resource_lineage_tests.rs");
    include!("api_staging_tests.rs");
    include!("api_guarded_staging_tests.rs");
    include!("api_private_evidence_tests.rs");
    include!("api_history_tests.rs");
    include!("api_schema_tests.rs");
    include!("api_backup_checkpoint_tests.rs");
    include!("api_routing_tests.rs");
    include!("api_tls_reload_tests.rs");
    include!("api_sdk_literal_tests.rs");
    include!("api_facade_tests.rs");
    include!("api_client_transport_tests.rs");
    include!("api_data_cli_tests.rs");
    include!("rpc_seek_paging_tests.rs");
    include!("api_request_admission_tests.rs");
    include!("api_reporting_tests.rs");
    use super::*;
    use crate::{
        auth::{AuthConfig, Authenticator},
        mcp::{McpConfig, routes},
        rpc::{
            NativeAdmin, NativeData,
            proto::{self, kasumi_admin_server::KasumiAdmin, kasumi_data_server::KasumiData},
        },
    };
    use axum::{
        Router,
        body::Body,
        http::{Request as HttpRequest, StatusCode},
    };
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use kasumi_store::{NodeStore, TenantStore, test_utils::LocalKeyProvider};
    use kasumi_types::{
        Action, CollectionDefinition, Grant, IndexDefinition, IndexField, Limits, Mutation,
        MutationBatch, Operation, Policy, ScalarType, WriteReceipt,
    };
    use prost::Message;
    use serde_json::{Value, json};
    use std::collections::BTreeSet;
    use tonic::{Code, Request};
    use tower::ServiceExt;

    struct Fixture {
        incarnation: uuid::Uuid,
        _dir: tempfile::TempDir,
        physical: kasumi_engine::test_utils::FixtureStorage,
        node: NodeStore,
        db: Arc<Database>,
        registry: DatabaseRegistry,
        auth: Arc<Authenticator>,
        key: EncodingKey,
        audit_store: Arc<TenantStore>,
        audit: Arc<crate::runtime::SecurityAudit>,
        failures: crate::administration::OriginalRecoveries,
    }
    impl Fixture {
        async fn new() -> Self {
            Self::new_with_admission(Default::default()).await
        }
        async fn new_with_admission(admission: kasumi_engine::admission::AdmissionConfig) -> Self {
            let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).unwrap();
            let keys = serde_json::from_value(json!({"keys":[{"kty":"OKP","crv":"Ed25519","alg":"EdDSA","use":"sig","kid":"test-key","x":URL_SAFE_NO_PAD.encode(key.public_key_raw())}]})).unwrap();
            let auth = Authenticator::with_test_keys(
                AuthConfig {
                    issuer: "https://issuer.example".into(),
                    audience: "https://kasumi.example/mcp".into(),
                    source: crate::auth::AuthKeySource::ExternalOAuth {
                        jwks_uri: "https://issuer.example/keys".into(),
                        trusted_ca_pem: None,
                    },
                    algorithms: vec![Algorithm::EdDSA],
                    access_token_types: BTreeSet::from(["at+jwt".into()]),
                    mcp_audience: None,
                    require_certificate_binding: false,
                },
                keys,
            )
            .await;
            let key = EncodingKey::from_ed_pem(key.serialize_pem().as_bytes()).unwrap();
            let dir = kasumi_store::test_utils::private_tempdir().unwrap();
            let physical =
                crate::runtime_storage_fixtures::physical(dir.path(), admission).unwrap();
            let failures = crate::administration::OriginalRecoveries::new(
                &physical.admission,
                crate::administration::OriginalRecoveryParticipants::one("tenant-a"),
            )
            .unwrap();
            let node = physical
                .create_new(
                    dir.path().join("persistent/node.kv"),
                    kasumi_store::test_utils::NODE_STORE_ID,
                )
                .unwrap();
            let audit_store = TenantStore::initialize_catalog_fixture(
                node.clone(),
                crate::runtime::SECURITY_TENANT.into(),
                Arc::new(LocalKeyProvider::new([9; 32])),
            )
            .await
            .unwrap();
            // The audit and its databases share this fixture's exact governor.
            let node_admission = physical.admission.clone();
            let audit = crate::runtime::SecurityAudit::initialize(
                audit_store.clone(),
                kasumi_types::AuditRetentionBudget::default(),
                node_admission,
            )
            .unwrap();
            auth.install_audit(audit.clone()).unwrap();
            let store = TenantStore::initialize_catalog_fixture(
                node.clone(),
                "tenant-a".into(),
                Arc::new(LocalKeyProvider::new([3; 32])),
            )
            .await
            .unwrap();
            let actions = BTreeSet::from([Action::Read, Action::Write, Action::Admin]);
            let policy = Policy {
                grants: vec![
                    Grant {
                        principal: "person".into(),
                        collection: None,
                        actions: actions.clone(),
                    },
                    Grant {
                        principal: "reader".into(),
                        collection: Some("docs".into()),
                        actions: BTreeSet::from([Action::Read]),
                    },
                ],
                strict_read_audit: false,
            };
            let db = kasumi_engine::test_utils::open_fixture(
                kasumi_store::test_utils::initialize_custody_fixture(
                    store.clone(),
                    Arc::new(kasumi_store::test_utils::LocalKeyProvider::new([241; 32])),
                )
                .await
                .unwrap(),
                policy,
                Limits::default(),
                audit.clone(),
            )
            .await
            .unwrap();
            db.administer(
                RequestContext {
                    authorization: kasumi_types::RequestAuthorization::service_identity(),
                    principal: "person".into(),
                    tenant: "tenant-a".into(),
                    scopes: actions,
                    request_id: "bootstrap".into(),
                },
                Operation::CreateCollection(CollectionDefinition {
                    retention_class: kasumi_types::CollectionRetentionClass::Operational,
                    write_mode: kasumi_types::CollectionWriteMode::Mutable,
                    name: "docs".into(),
                    schema: json!({"type":"object"}),
                    indexes: vec![IndexDefinition {
                        name: "n".into(),
                        fields: vec![IndexField {
                            path: "/n".into(),
                            kind: ScalarType::Number,
                        }],
                        unique: false,
                        text: None,
                    }],
                    strict_read_audit: false,
                }),
            )
            .await
            .unwrap();
            let registry = DatabaseRegistry::default();
            registry.insert(db.clone()).unwrap();
            let incarnation =
                uuid::Uuid::parse_str(db.engine().generation().unwrap().incarnation()).unwrap();
            Self {
                incarnation,
                _dir: dir,
                physical,
                node,
                db,
                registry,
                auth,
                key,
                audit_store,
                audit,
                failures,
            }
        }
        fn token(&self, principal: &str, tenant: &str, scope: &str) -> String {
            self.resource_token(
                principal,
                tenant,
                scope,
                Some(json!({"kind":"database","incarnation":self.incarnation})),
            )
        }
        fn custody_token(&self, principal: &str) -> String {
            self.resource_token(
                principal,
                "tenant-a",
                "kasumi:admin",
                Some(json!({"kind":"custody","incarnation":self.incarnation})),
            )
        }
        fn resource_token(
            &self,
            principal: &str,
            tenant: &str,
            scope: &str,
            resource: Option<Value>,
        ) -> String {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let mut header = Header::new(Algorithm::EdDSA);
            header.kid = Some("test-key".into());
            header.typ = Some("at+jwt".into());
            let mut claims = json!({"sub":principal,"tenant":tenant,"scope":scope,"iss":"https://issuer.example","aud":"https://kasumi.example/mcp","exp":now+300});
            if let Some(resource) = resource {
                claims["kasumi_resource"] = resource;
            }
            format!("Bearer {}", encode(&header, &claims, &self.key).unwrap())
        }
        fn router(&self) -> Router {
            routes(
                McpConfig::new("https://kasumi.example/mcp".into()).unwrap(),
                self.registry.clone(),
                self.auth.clone(),
                None,
            )
            .unwrap()
        }
        fn data(&self) -> NativeData {
            NativeData::new(self.registry.clone(), self.auth.clone())
        }
        async fn close(&self) {
            self.db.shutdown().await.unwrap();
            self.audit.shutdown().await.unwrap();
            self.node.shutdown().await.unwrap();
        }
    }
    fn native<T>(message: T, token: &str) -> Request<T> {
        let mut request = Request::new(message);
        request
            .metadata_mut()
            .insert("authorization", token.parse().unwrap());
        request
    }
    fn mcp_body(method: &str, mut params: Value) -> Value {
        params["_meta"] = json!({"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"kasumi-tests","version":"1"},"io.modelcontextprotocol/clientCapabilities":{}});
        json!({"jsonrpc":"2.0","id":1,"method":method,"params":params})
    }
    async fn post(
        router: &Router,
        token: Option<&str>,
        body: Value,
        headers: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let method = body["method"].as_str().unwrap();
        let mut request = HttpRequest::builder()
            .method("POST")
            .uri("/mcp")
            .header("host", "kasumi.example")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", method);
        if let Some(name) = body.pointer("/params/name").and_then(Value::as_str) {
            request = request.header("mcp-name", name);
        }
        if let Some(token) = token {
            request = request.header("authorization", token);
        }
        let mut request = request
            .body(Body::from(serde_json::to_vec(&body).unwrap()))
            .unwrap();
        for (key, value) in headers {
            request.headers_mut().insert(
                axum::http::HeaderName::from_bytes(key.as_bytes()).unwrap(),
                value.parse().unwrap(),
            );
        }
        let response = router.clone().oneshot(request).await.unwrap();
        let code = response.status();
        assert!(response.headers().get("mcp-session-id").is_none());
        let body = axum::body::to_bytes(response.into_body(), 32 << 20)
            .await
            .unwrap();
        (
            code,
            serde_json::from_slice(&body)
                .unwrap_or_else(|_| json!({"raw":String::from_utf8_lossy(&body)})),
        )
    }
    fn batch() -> Value {
        serde_json::from_str(r#"{"read_set":[],"idempotency_key":"write-once","operations":[{"op":"put","collection":"docs","id":"one","body":{"n":90071992547409931234567890.123456789},"expected":"absent"}]}"#).unwrap()
    }

    // Model the delivery boundary deterministically: run the complete adapter,
    // consume its encoded response, then lose that response before the client
    // receives it. This is not a kernel/TCP fault injector.
    fn lose_first_response(router: Router) -> Router {
        async fn intercept(
            axum::extract::State(first): axum::extract::State<Arc<std::sync::atomic::AtomicBool>>,
            request: HttpRequest<Body>,
            next: axum::middleware::Next,
        ) -> axum::response::Response {
            let response = next.run(request).await;
            if first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                assert_eq!(response.status(), StatusCode::OK);
                let bytes = axum::body::to_bytes(response.into_body(), 32 << 20)
                    .await
                    .unwrap();
                assert!(!bytes.is_empty());
                axum::http::Response::builder()
                    .status(StatusCode::SERVICE_UNAVAILABLE)
                    .body(Body::from(r#"{"error":"injected_response_loss"}"#))
                    .unwrap()
            } else {
                response
            }
        }
        router.layer(axum::middleware::from_fn_with_state(
            Arc::new(std::sync::atomic::AtomicBool::new(true)),
            intercept,
        ))
    }

    async fn grpc_post<M: Message>(
        router: &Router,
        method: &str,
        message: M,
        token: &str,
    ) -> (StatusCode, Vec<u8>) {
        let protobuf = message.encode_to_vec();
        let mut frame = vec![0];
        frame.extend_from_slice(&u32::try_from(protobuf.len()).unwrap().to_be_bytes());
        frame.extend_from_slice(&protobuf);
        let request = HttpRequest::builder()
            .method("POST")
            .uri(format!("/kasumi.v1.KasumiData/{method}"))
            .version(axum::http::Version::HTTP_2)
            .header("content-type", "application/grpc")
            .header("te", "trailers")
            .header("authorization", token)
            .body(Body::from(frame))
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 32 << 20)
            .await
            .unwrap();
        (status, bytes.to_vec())
    }

    fn receipt_scope(fixture: &Fixture) -> kasumi_types::MutationReceiptScope {
        kasumi_types::MutationReceiptScope {
            tenant: "tenant-a".into(),
            incarnation: fixture.incarnation.to_string(),
            principal: "person".into(),
        }
    }

    fn decode_grpc<M: Message + Default>(frame: &[u8]) -> M {
        assert!(frame.len() >= 5);
        assert_eq!(frame[0], 0, "uncompressed protobuf response expected");
        assert_eq!(
            u32::from_be_bytes(frame[1..5].try_into().unwrap()) as usize,
            frame.len() - 5
        );
        M::decode(&frame[5..]).unwrap()
    }

    #[tokio::test]
    async fn native_and_mcp_lost_committed_responses_resolve_without_reapplying() {
        for mcp in [false, true] {
            let fixture = Fixture::new().await;
            let token = fixture.token("person", "tenant-a", "kasumi:read kasumi:write");
            let router = lose_first_response(if mcp {
                fixture.router()
            } else {
                tonic::service::Routes::new(fixture.data().service()).into_axum_router()
            });
            if mcp {
                let (status, response) = post(
                    &router,
                    Some(&token),
                    mcp_body(
                        "tools/call",
                        json!({"name":"kasumi_mutate","arguments":batch()}),
                    ),
                    &[],
                )
                .await;
                assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
                assert_eq!(response, json!({"error":"injected_response_loss"}));
            } else {
                let (status, response) = grpc_post(
                    &router,
                    "Mutate",
                    proto::MutateRequest {
                        batch_json: serde_json::to_vec(&batch()).unwrap(),
                    },
                    &token,
                )
                .await;
                assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
                assert_eq!(
                    serde_json::from_slice::<Value>(&response).unwrap(),
                    json!({"error":"injected_response_loss"})
                );
            }
            // The caller received only the injected failure. Resolve the
            // uncertain outcome through a separate authenticated adapter call.
            let committed = fixture.db.engine().generation().unwrap();
            let original = committed.state.collections["docs"].documents["one"].clone();
            assert_eq!(committed.document_count(), 1);
            assert_eq!(committed.state.mutation_receipt_head.count, 1);
            let original_head = committed.state.mutation_receipt_head.clone();
            let original_batch: MutationBatch = serde_json::from_value(batch()).unwrap();
            let request_digest = original_batch.digest().unwrap();
            // Compare the separately authenticated point result with the
            // actual original committed document position; no resident outcome
            // map is retained or used as an alternate resolution path.
            let expected = WriteReceipt {
                revision: original.version(),
                versions: std::collections::BTreeMap::from([(
                    "/docs/one".into(),
                    original.version(),
                )]),
            };
            if mcp {
                let (status, receipt) = post(
                    &router, Some(&token),
                    mcp_body("tools/call", json!({"name":"kasumi_receipt","arguments":{"idempotency_key":"write-once"}})),
                    &[],
                ).await;
                assert_eq!(status, StatusCode::OK);
                assert_eq!(
                    receipt["result"]["structuredContent"]["outcome"]["Ok"],
                    serde_json::to_value(&expected).unwrap(),
                    "{receipt}"
                );
                assert_eq!(
                    receipt["result"]["structuredContent"]["request_digest"],
                    request_digest
                );
                let (status, retried) = post(
                    &router,
                    Some(&token),
                    mcp_body(
                        "tools/call",
                        json!({"name":"kasumi_mutate","arguments":batch()}),
                    ),
                    &[],
                )
                .await;
                assert_eq!(status, StatusCode::OK);
                assert_eq!(
                    retried["result"]["structuredContent"],
                    serde_json::to_value(&expected).unwrap(),
                    "{retried}"
                );
            } else {
                let (status, receipt) = grpc_post(
                    &router,
                    "Receipt",
                    proto::ReceiptRequest {
                        idempotency_key: "write-once".into(),
                    },
                    &token,
                )
                .await;
                assert_eq!(status, StatusCode::OK);
                let receipt: proto::ReceiptResponse = decode_grpc(&receipt);
                assert_eq!(receipt.request_digest, request_digest);
                let matched = kasumi_client::verify_mutation_receipt(
                    &receipt_scope(&fixture),
                    &original_batch,
                    receipt.clone(),
                )
                .unwrap()
                .unwrap();
                assert_eq!(matched.outcome.unwrap(), expected);
                let mut substituted = original_batch.clone();
                let Mutation::Put { body, .. } = &mut substituted.operations[0] else {
                    unreachable!()
                };
                *body = json!({"different":"same key and document ID"});
                assert!(
                    kasumi_client::verify_mutation_receipt(
                        &receipt_scope(&fixture),
                        &substituted,
                        receipt.clone()
                    )
                    .is_err()
                );
                let Some(proto::receipt_response::Outcome::Committed(receipt)) = receipt.outcome
                else {
                    panic!("lost response must resolve to a committed receipt");
                };
                assert_eq!(receipt.revision, expected.revision);
                let (status, retried) = grpc_post(
                    &router,
                    "Mutate",
                    proto::MutateRequest {
                        batch_json: serde_json::to_vec(&batch()).unwrap(),
                    },
                    &token,
                )
                .await;
                assert_eq!(status, StatusCode::OK);
                assert_eq!(decode_grpc::<proto::WriteReceipt>(&retried), receipt);
            }
            let after = fixture.db.engine().generation().unwrap();
            assert_eq!(after.document_count(), 1);
            assert_eq!(after.state.mutation_receipt_head, original_head);
            assert_eq!(after.state.collections["docs"].documents["one"], original);
            assert_eq!(
                kasumi_engine::test_utils::fixture_document(&committed, "docs", "one")
                    .unwrap()
                    .body["n"]
                    .to_string(),
                "90071992547409931234567890.123456789"
            );
            fixture.close().await;
        }
    }

    #[test]
    fn native_status_bounds_worst_case_header_escaping() {
        let mut error = Error::new(ErrorCode::SchemaViolation, "");
        error.message = "\u{0001}".repeat(1 << 20);
        let status = status(error);
        assert_eq!(status.code(), Code::InvalidArgument);
        assert!(status.message().len() <= Error::MAX_MESSAGE_BYTES);
        let mut headers = axum::http::HeaderMap::new();
        status.add_header(&mut headers).unwrap();
        let size: usize = headers
            .iter()
            .map(|(name, value)| name.as_str().len() + value.len() + 32)
            .sum();
        assert!(
            size < 8 << 10,
            "encoded status headers exceed budget: {size}"
        );
        let details: Error = serde_json::from_slice(status.details()).unwrap();
        assert_eq!(details.code, ErrorCode::SchemaViolation);
        assert_eq!(details.message, status.message());
    }

    #[tokio::test]
    async fn long_schema_property_errors_match_native_mcp_and_durable_receipts() {
        let fixture = Fixture::new().await;
        let token = fixture.token(
            "person",
            "tenant-a",
            "kasumi:read kasumi:write kasumi:admin",
        );
        let admin = NativeAdmin::new(
            fixture.registry.clone(),
            fixture.auth.clone(),
            fixture.failures.clone(),
        );
        admin.replace_collection(native(proto::CollectionDefinitionRequest {
            definition_json: serde_json::to_vec(&CollectionDefinition {
                retention_class: kasumi_types::CollectionRetentionClass::Operational,
                write_mode: kasumi_types::CollectionWriteMode::Mutable,
name: "docs".into(),
                schema: json!({"type":"object", "patternProperties":{".*":{"type":"integer"}}}),
                indexes: Vec::new(), strict_read_audit: false,
            }).unwrap(),
        }, &token)).await.unwrap();
        let mut object = serde_json::Map::new();
        object.insert("猫".repeat(349_500), json!("invalid"));
        let body = Value::Object(object);
        assert!(serde_json::to_vec(&body).unwrap().len() < 1 << 20);
        assert!(serde_json::to_vec(&body).unwrap().len() > (1 << 20) - 1024);
        let batch = json!({"read_set":[],"idempotency_key":"long-schema-error", "operations":[{"op":"put", "collection":"docs", "id":"bad", "body":body}]});
        let native_api = fixture.data();
        let rejected = native_api
            .mutate(native(
                proto::MutateRequest {
                    batch_json: serde_json::to_vec(&batch).unwrap(),
                },
                &token,
            ))
            .await
            .unwrap_err();
        assert_eq!(rejected.code(), Code::InvalidArgument);
        let error: Error = serde_json::from_slice(rejected.details()).unwrap();
        assert_eq!(error.code, ErrorCode::SchemaViolation);
        assert!(error.message.starts_with("/猫"));
        assert!(error.message.len() <= Error::MAX_MESSAGE_BYTES);
        let (_, response) = post(
            &fixture.router(),
            Some(&token),
            mcp_body(
                "tools/call",
                json!({"name":"kasumi_mutate", "arguments":batch}),
            ),
            &[],
        )
        .await;
        assert_eq!(response["result"]["isError"], true);
        assert_eq!(
            response["result"]["structuredContent"]["error"],
            serde_json::to_value(&error).unwrap()
        );
        let receipt = native_api
            .receipt(native(
                proto::ReceiptRequest {
                    idempotency_key: "long-schema-error".into(),
                },
                &token,
            ))
            .await
            .unwrap()
            .into_inner();
        let original: MutationBatch = serde_json::from_value(batch).unwrap();
        assert_eq!(receipt.request_digest, original.digest().unwrap());
        let verified = kasumi_client::verify_mutation_receipt(
            &receipt_scope(&fixture),
            &original,
            receipt.clone(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(verified.outcome.unwrap_err(), error);
        match receipt.outcome.unwrap() {
            proto::receipt_response::Outcome::Rejected(receipt) => {
                assert_eq!(receipt.code, "SCHEMA_VIOLATION");
                assert_eq!(receipt.message, error.message);
            }
            _ => panic!("schema failure must retain a rejected receipt"),
        }
        fixture.close().await;
    }

    #[tokio::test]
    async fn native_and_mcp_share_exact_data_receipts_query_and_authorization() {
        let fixture = Fixture::new().await;
        let token = fixture.token(
            "person",
            "tenant-a",
            "kasumi:read kasumi:write kasumi:admin",
        );
        let native_api = fixture.data();
        let original = proto::MutateRequest {
            batch_json: serde_json::to_vec(&batch()).unwrap(),
        };
        // Real protobuf encoding/decoding must preserve the JSON numeric literal.
        let decoded = proto::MutateRequest::decode(original.encode_to_vec().as_slice()).unwrap();
        let written = native_api
            .mutate(native(decoded, &token))
            .await
            .unwrap()
            .into_inner();
        let router = fixture.router();
        let (status, response) = post(
            &router,
            Some(&token),
            mcp_body(
                "tools/call",
                json!({"name":"kasumi_get","arguments":{"collection":"docs","id":"one"}}),
            ),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{response}");
        assert_eq!(
            response["result"]["structuredContent"]["body"]["n"].to_string(),
            "90071992547409931234567890.123456789"
        );
        let fetched = native_api
            .get(native(
                proto::GetRequest {
                    collection: "docs".into(),
                    id: "one".into(),
                },
                &token,
            ))
            .await
            .unwrap()
            .into_inner()
            .document
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&fetched.body_json).unwrap()["n"].to_string(),
            "90071992547409931234567890.123456789"
        );
        let (_, retried) = post(
            &router,
            Some(&token),
            mcp_body(
                "tools/call",
                json!({"name":"kasumi_mutate","arguments":batch()}),
            ),
            &[],
        )
        .await;
        assert_eq!(
            retried["result"]["structuredContent"]["revision"],
            json!(written.revision)
        );
        let receipt = native_api
            .receipt(native(
                proto::ReceiptRequest {
                    idempotency_key: "write-once".into(),
                },
                &token,
            ))
            .await
            .unwrap()
            .into_inner();
        assert!(matches!(
            receipt.outcome,
            Some(proto::receipt_response::Outcome::Committed(_))
        ));
        let query = json!({"collection":"docs","aggregate":{"sum":{"sum":"/n"}}});
        let response = native_api
            .query(native(
                proto::QueryRequest {
                    query_json: serde_json::to_vec(&query).unwrap(),
                },
                &token,
            ))
            .await
            .unwrap()
            .into_inner();
        assert!(response.rows.is_empty());
        // A number field's exact sum stays an exact JSON number on the wire.
        assert_eq!(
            serde_json::from_slice::<Value>(&response.aggregates_json[0]).unwrap()["values"]["sum"],
            serde_json::from_str::<Value>("90071992547409931234567890.123456789").unwrap()
        );
        let collections = native_api
            .collections(native(proto::CollectionsRequest {}, &token))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(
            serde_json::from_slice::<Value>(&collections.definitions_json[0]).unwrap()["name"],
            json!("docs")
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn current_mcp_discovery_and_tool_catalog_work_without_initialize() {
        let fixture = Fixture::new().await;
        let token = fixture.token("person", "tenant-a", "kasumi:read kasumi:write");
        let router = fixture.router();
        let (code, result) = post(
            &router,
            Some(&token),
            mcp_body("server/discover", json!({})),
            &[],
        )
        .await;
        assert_eq!(code, StatusCode::OK, "{result}");
        assert_eq!(result["result"]["supportedVersions"], json!(["2026-07-28"]));
        let (code, result) = post(
            &router,
            Some(&token),
            mcp_body("tools/list", json!({})),
            &[],
        )
        .await;
        assert_eq!(code, StatusCode::OK, "{result}");
        let tools = result["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 5);
        assert!(
            !tools
                .iter()
                .any(|tool| tool["name"].as_str().unwrap().contains("admin"))
        );
        let query = tools
            .iter()
            .find(|tool| tool["name"] == "kasumi_query")
            .unwrap();
        let filter = &query["inputSchema"]["$defs"]["filter"];
        assert_eq!(filter["additionalProperties"], false);
        assert!(filter["patternProperties"]["^/"]["anyOf"].is_array());
        assert!(filter["properties"]["or"]["items"]["$ref"].is_string());
        assert_eq!(query["inputSchema"]["additionalProperties"], false);
        assert_eq!(
            query["inputSchema"]["properties"]["sort"]["items"]["pattern"],
            "^-?/"
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn native_snapshot_preserves_exact_data_and_its_read_set_rejects_a_stale_commit() {
        let fixture = Fixture::new().await;
        let token = fixture.token(
            "person",
            "tenant-a",
            "kasumi:read kasumi:write kasumi:admin",
        );
        let api = fixture.data();
        api.mutate(native(
            proto::MutateRequest {
                batch_json: serde_json::to_vec(&batch()).unwrap(),
            },
            &token,
        ))
        .await
        .unwrap();
        let response = api
            .read_snapshot(native(
                proto::ReadSnapshotRequest {
                    request_json: serde_json::to_vec(
                        &json!({"documents":[{"collection":"docs","id":"one"}],"queries":[],"time_bounds":null}),
                    )
                    .unwrap(),
                },
                &token,
            ))
            .await
            .unwrap()
            .into_inner();
        let snapshot: kasumi_types::SnapshotReadResponse =
            serde_json::from_slice(&response.response_json).unwrap();
        assert_eq!(
            snapshot.documents[0].document.as_ref().unwrap().body["n"].to_string(),
            "90071992547409931234567890.123456789"
        );
        let conditional = json!({"idempotency_key":"conditional-native","read_set":snapshot.read_assertions(),"operations":[{"op":"put","collection":"docs","id":"one","body":{"n":2},"expected":"any"}]});
        api.mutate(native(
            proto::MutateRequest {
                batch_json: serde_json::to_vec(&conditional).unwrap(),
            },
            &token,
        ))
        .await
        .unwrap();
        let mut stale = conditional;
        stale["idempotency_key"] = json!("stale-native");
        stale["operations"][0]["id"] = json!("other");
        let error = api
            .mutate(native(
                proto::MutateRequest {
                    batch_json: serde_json::to_vec(&stale).unwrap(),
                },
                &token,
            ))
            .await
            .unwrap_err();
        assert_eq!(error.code(), tonic::Code::Aborted);
        fixture.close().await;
    }

    #[tokio::test]
    async fn both_adapters_reject_wrong_identity_tenant_scope_and_admin_escalation() {
        let fixture = Fixture::new().await;
        let reader = fixture.token(
            "reader",
            "tenant-a",
            "kasumi:read kasumi:write kasumi:admin",
        );
        let native_api = fixture.data();
        let error = native_api
            .mutate(native(
                proto::MutateRequest {
                    batch_json: serde_json::to_vec(&batch()).unwrap(),
                },
                &reader,
            ))
            .await
            .unwrap_err();
        assert_eq!(error.code(), Code::PermissionDenied);
        let mut forged = native(
            proto::MutateRequest {
                batch_json: serde_json::to_vec(&batch()).unwrap(),
            },
            &reader,
        );
        forged
            .metadata_mut()
            .insert("x-principal", "person".parse().unwrap());
        assert_eq!(
            native_api.mutate(forged).await.unwrap_err().code(),
            Code::PermissionDenied
        );
        let router = fixture.router();
        let (_, result) = post(
            &router,
            Some(&reader),
            mcp_body(
                "tools/call",
                json!({"name":"kasumi_mutate","arguments":batch()}),
            ),
            &[("x-principal", "person"), ("x-tenant", "tenant-b")],
        )
        .await;
        assert_eq!(result["result"]["isError"], true, "{result}");
        assert_eq!(
            result["result"]["structuredContent"]["error"]["code"],
            "FORBIDDEN"
        );
        let other_tenant = fixture.token("person", "tenant-b", "kasumi:read");
        assert_eq!(
            native_api
                .get(native(
                    proto::GetRequest {
                        collection: "docs".into(),
                        id: "one".into()
                    },
                    &other_tenant
                ))
                .await
                .unwrap_err()
                .code(),
            Code::PermissionDenied
        );
        let no_scope = fixture.token("person", "tenant-a", "");
        assert_eq!(
            native_api
                .get(native(
                    proto::GetRequest {
                        collection: "docs".into(),
                        id: "one".into()
                    },
                    &no_scope
                ))
                .await
                .unwrap_err()
                .code(),
            Code::PermissionDenied
        );
        let admin = NativeAdmin::new(
            fixture.registry.clone(),
            fixture.auth.clone(),
            fixture.failures.clone(),
        );
        assert_eq!(
            admin
                .set_suspended(native(
                    proto::SetSuspendedRequest { suspended: true },
                    &reader
                ))
                .await
                .unwrap_err()
                .code(),
            Code::PermissionDenied
        );
        let mut override_batch = batch();
        override_batch["tenant"] = json!("tenant-b");
        assert_eq!(
            native_api
                .mutate(native(
                    proto::MutateRequest {
                        batch_json: serde_json::to_vec(&override_batch).unwrap()
                    },
                    &reader
                ))
                .await
                .unwrap_err()
                .code(),
            Code::InvalidArgument
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn mcp_rejects_legacy_mismatched_metadata_bad_origins_and_unauthenticated_calls() {
        let fixture = Fixture::new().await;
        let router = fixture.router();
        let token = fixture.token("person", "tenant-a", "kasumi:read");
        let request = mcp_body("tools/list", json!({}));
        assert_eq!(
            post(&router, None, request.clone(), &[]).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            post(&router, Some("Bearer forged"), request.clone(), &[])
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            post(
                &router,
                Some(&token),
                request.clone(),
                &[("origin", "https://attacker.example")]
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            post(
                &router,
                Some(&token),
                request.clone(),
                &[("host", "attacker.example")]
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (code, result) = post(
            &router,
            Some(&token),
            request.clone(),
            &[("mcp-method", "tools/call")],
        )
        .await;
        assert_eq!(code, StatusCode::BAD_REQUEST);
        assert_eq!(result["error"]["code"], -32020);
        let mut legacy = request.clone();
        legacy["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("2025-11-25");
        let (code, result) = post(
            &router,
            Some(&token),
            legacy,
            &[("mcp-protocol-version", "2025-11-25")],
        )
        .await;
        assert_eq!(code, StatusCode::BAD_REQUEST);
        assert_eq!(result["error"]["code"], -32022);
        let mut missing = request.clone();
        missing["params"] = json!({});
        assert_eq!(
            post(&router, Some(&token), missing, &[]).await.0,
            StatusCode::BAD_REQUEST
        );
        let initialize = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2026-07-28","capabilities":{},"clientInfo":{"name":"test","version":"1"}}});
        let (_, result) = post(&router, Some(&token), initialize, &[]).await;
        assert_eq!(result["error"]["code"], -32601, "{result}");
        assert!(result.get("result").is_none());
        fixture.close().await;
    }

    #[tokio::test]
    async fn protected_resource_metadata_and_challenges_advertise_only_configured_issuer() {
        let fixture = Fixture::new().await;
        let router = fixture.router();
        for path in [
            "/.well-known/oauth-protected-resource/mcp",
            "/.well-known/oauth-protected-resource",
        ] {
            let response = router
                .clone()
                .oneshot(
                    HttpRequest::builder()
                        .uri(path)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body: Value = serde_json::from_slice(
                &axum::body::to_bytes(response.into_body(), 65536)
                    .await
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(body["resource"], "https://kasumi.example/mcp");
            assert_eq!(
                body["authorization_servers"],
                json!(["https://issuer.example"])
            );
        }
        let response = router
            .oneshot(
                HttpRequest::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("host", "kasumi.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.headers()["www-authenticate"],
            "Bearer resource_metadata=\"https://kasumi.example/.well-known/oauth-protected-resource/mcp\""
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn embedded_native_and_mcp_denials_have_one_durable_record_per_request() {
        let fixture = Fixture::new().await;
        let denials = || -> Vec<Value> {
            fixture
                .audit_store
                .scan("security.audit")
                .unwrap()
                .into_iter()
                .map(|(_, body)| serde_json::from_slice::<Value>(body).unwrap())
                .filter(|event| {
                    matches!(
                        event["event"]["kind"].as_str(),
                        Some("access_denied" | "tenant_sealed")
                    )
                })
                .collect()
        };
        let context = RequestContext {
            authorization: kasumi_types::RequestAuthorization::service_identity(),
            principal: "reader".into(),
            tenant: "tenant-a".into(),
            scopes: BTreeSet::from([Action::Read, Action::Write]),
            request_id: "embedded-denial".into(),
        };
        let error = fixture
            .db
            .mutate(context, serde_json::from_value(batch()).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Forbidden);
        assert_eq!(denials().len(), 1);
        assert_eq!(denials()[0]["event"]["request_id"], "embedded-denial");

        let token = fixture.token("reader", "tenant-a", "kasumi:read kasumi:write");
        let error = fixture
            .data()
            .mutate(native(
                proto::MutateRequest {
                    batch_json: serde_json::to_vec(&batch()).unwrap(),
                },
                &token,
            ))
            .await
            .unwrap_err();
        assert_eq!(error.code(), Code::PermissionDenied);
        assert_eq!(
            denials().len(),
            2,
            "native must not duplicate the Database audit"
        );

        let router = fixture.router();
        let (status, response) = post(
            &router,
            Some(&token),
            mcp_body(
                "tools/call",
                json!({"name":"kasumi_mutate","arguments":batch()}),
            ),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            response["result"]["structuredContent"]["error"]["code"],
            "FORBIDDEN"
        );
        assert_eq!(
            denials().len(),
            3,
            "MCP must not duplicate the Database audit"
        );

        // These rejections originate before Database dispatch and still need
        // an adapter-owned audit, with only verified token identity recorded.
        let unknown = fixture.token("reader", "unknown-tenant", "kasumi:read");
        assert_eq!(
            fixture
                .data()
                .get(native(
                    proto::GetRequest {
                        collection: "docs".into(),
                        id: "one".into(),
                    },
                    &unknown
                ))
                .await
                .unwrap_err()
                .code(),
            Code::PermissionDenied
        );
        assert_eq!(denials().len(), 4);
        let (_, response) = post(
            &router,
            Some(&unknown),
            mcp_body(
                "tools/call",
                json!({"name":"kasumi_get","arguments":{"collection":"docs","id":"one"}}),
            ),
            &[],
        )
        .await;
        assert_eq!(
            response["result"]["structuredContent"]["error"]["code"],
            "FORBIDDEN"
        );
        assert_eq!(denials().len(), 5);
        assert!(
            denials()[3..]
                .iter()
                .all(|event| event["event"]["tenant"] == "unknown-tenant")
        );

        let (status, _) = post(
            &router,
            Some(&token),
            mcp_body("tools/list", json!({})),
            &[("host", "unapproved.example")],
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(denials().len(), 6, "SDK protocol rejection remains audited");

        fixture.db.engine().seal();
        assert_eq!(
            fixture
                .data()
                .get(native(
                    proto::GetRequest {
                        collection: "docs".into(),
                        id: "one".into(),
                    },
                    &token
                ))
                .await
                .unwrap_err()
                .code(),
            Code::FailedPrecondition
        );
        assert_eq!(
            denials().len(),
            7,
            "native predispatch response fence owns this denial"
        );
        let (_, response) = post(
            &router,
            Some(&token),
            mcp_body(
                "tools/call",
                json!({"name":"kasumi_get","arguments":{"collection":"docs","id":"one"}}),
            ),
            &[],
        )
        .await;
        assert_eq!(
            response["result"]["structuredContent"]["error"]["code"],
            "SEALED"
        );
        assert_eq!(
            denials().len(),
            8,
            "MCP predispatch response fence owns this denial"
        );
        assert!(
            denials()[6..]
                .iter()
                .all(|event| event["event"]["kind"] == "tenant_sealed")
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn shared_adapter_release_audits_a_seal_after_response_encoding() {
        for mutation in [false, true] {
            let fixture = Fixture::new().await;
            let context = RequestContext {
                authorization: kasumi_types::RequestAuthorization::service_identity(),
                principal: "person".into(),
                tenant: "tenant-a".into(),
                scopes: BTreeSet::from([Action::Read, Action::Write]),
                request_id: "encoded-response-denial".into(),
            };
            let fence = fixture.db.response_fence(&context).unwrap();
            let encoded = if mutation {
                let result = fixture
                    .db
                    .mutate(context.clone(), serde_json::from_value(batch()).unwrap())
                    .await
                    .unwrap();
                encode_json(&result).unwrap()
            } else {
                encode_json(&fixture.db.collections(&context).await.unwrap()).unwrap()
            };
            assert!(!encoded.is_empty());
            assert!(
                fixture
                    .audit_store
                    .scan("security.audit")
                    .unwrap()
                    .is_empty()
            );
            // Both native and MCP use this shared boundary after constructing
            // their payload. Seal deterministically between encoding and release.
            fixture.db.engine().seal();
            let error = release_response(&fixture.auth, &context, fence, encoded, mutation)
                .await
                .unwrap_err();
            // The committed write is withheld, never reported as refused.
            assert_eq!(
                error.code,
                if mutation {
                    ErrorCode::UnknownOutcome
                } else {
                    ErrorCode::Sealed
                }
            );
            let records = fixture.audit_store.scan("security.audit").unwrap();
            assert_eq!(records.len(), 1);
            let event: Value = serde_json::from_slice(records[0].value()).unwrap();
            assert_eq!(event["event"]["kind"], "tenant_sealed");
            assert_eq!(event["event"]["request_id"], context.request_id);
            fixture.close().await;
        }
    }

    #[tokio::test]
    async fn encoded_response_credential_expiry_is_audited_and_preserves_committed_receipt() {
        struct Clock(std::sync::atomic::AtomicU64);
        impl kasumi_clock::LeaseClock for Clock {
            fn now(&self) -> std::time::Duration {
                std::time::Duration::from_millis(self.0.load(std::sync::atomic::Ordering::SeqCst))
            }
        }
        for mutation in [false, true] {
            let fixture = Fixture::new().await;
            let clock = Arc::new(Clock(std::sync::atomic::AtomicU64::new(0)));
            let epoch = kasumi_clock::EpochClock::new(
                clock.clone(),
                Arc::new(kasumi_clock::SystemWallClock),
            )
            .unwrap();
            let observation = epoch.observe().unwrap();
            let context = RequestContext {
                authorization: kasumi_types::RequestAuthorization::from_verified_credential(
                    observation.utc_ms() + 1000,
                    &observation,
                    kasumi_types::CredentialResource::Database {
                        incarnation: uuid::Uuid::parse_str(
                            fixture.db.engine().generation().unwrap().incarnation(),
                        )
                        .unwrap(),
                    },
                )
                .unwrap(),
                principal: "person".into(),
                tenant: "tenant-a".into(),
                scopes: BTreeSet::from([Action::Read, Action::Write]),
                request_id: "encoded-expiry".into(),
            };
            let fence = fixture.db.response_fence(&context).unwrap();
            let encoded = if mutation {
                encode_json(
                    &fixture
                        .db
                        .mutate(context.clone(), serde_json::from_value(batch()).unwrap())
                        .await
                        .unwrap(),
                )
                .unwrap()
            } else {
                encode_json(&fixture.db.collections(&context).await.unwrap()).unwrap()
            };
            clock.0.store(1000, std::sync::atomic::Ordering::SeqCst);
            let error = release_response(&fixture.auth, &context, fence, encoded, mutation)
                .await
                .unwrap_err();
            assert_eq!(
                error.code,
                if mutation {
                    ErrorCode::UnknownOutcome
                } else {
                    ErrorCode::Unauthorized
                }
            );
            let records = fixture.audit_store.scan("security.audit").unwrap();
            assert_eq!(records.len(), 1);
            let event: Value = serde_json::from_slice(records[0].value()).unwrap();
            assert_eq!(event["event"]["kind"], "access_denied");
            assert_eq!(event["event"]["request_id"], context.request_id);
            if mutation {
                let fresh = fixture
                    .auth
                    .authenticate(&fixture.token("person", "tenant-a", "kasumi:read kasumi:write"))
                    .await
                    .unwrap();
                let key = batch()["idempotency_key"].as_str().unwrap().to_owned();
                assert!(
                    fixture
                        .db
                        .operation_receipt(&fresh, &key)
                        .await
                        .unwrap()
                        .unwrap()
                        .outcome
                        .is_ok()
                );
            }
            fixture.close().await;
        }
    }

    #[tokio::test]
    async fn required_service_audits_are_durable_and_exclude_unverified_identity_and_payloads() {
        let fixture = Fixture::new().await;
        let reader = fixture.token("reader", "tenant-a", "kasumi:read kasumi:write");
        let data = fixture.data();
        assert_eq!(
            data.mutate(native(
                proto::MutateRequest {
                    batch_json: serde_json::to_vec(&batch()).unwrap()
                },
                &reader
            ))
            .await
            .unwrap_err()
            .code(),
            Code::PermissionDenied
        );
        let router = fixture.router();
        assert_eq!(
            post(
                &router,
                Some("Bearer unverified-secret-token"),
                mcp_body("tools/list", json!({})),
                &[]
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        fixture.db.engine().seal();
        assert_eq!(
            data.get(native(
                proto::GetRequest {
                    collection: "docs".into(),
                    id: "private-document-id".into()
                },
                &reader
            ))
            .await
            .unwrap_err()
            .code(),
            Code::FailedPrecondition
        );
        let records = fixture.audit_store.scan("security.audit").unwrap();
        let events: Vec<Value> = records
            .iter()
            .map(|(_, body)| serde_json::from_slice(body).unwrap())
            .collect();
        assert!(
            events
                .iter()
                .any(|event| event["event"]["kind"] == "authentication_succeeded"
                    && event["event"]["principal"] == "reader")
        );
        assert!(
            events
                .iter()
                .any(|event| event["event"]["kind"] == "access_denied"
                    && event["event"]["principal"] == "reader")
        );
        assert!(
            events
                .iter()
                .any(|event| event["event"]["kind"] == "tenant_sealed"
                    && event["event"]["tenant"] == "tenant-a")
        );
        let denied = events
            .iter()
            .find(|event| event["event"]["kind"] == "authentication_denied")
            .unwrap();
        assert!(denied["event"]["principal"].is_null());
        assert!(denied["event"]["tenant"].is_null());
        let serialized = serde_json::to_string(&events).unwrap();
        for forbidden in [
            "unverified-secret-token",
            "private-document-id",
            "90071992547409931234567890",
            reader.as_str(),
        ] {
            assert!(!serialized.contains(forbidden));
        }
        // Reopening the service sink recovers the durable sequence, independently
        // of the now-sealed data tenant and its Raft log compaction.
        let reopened = crate::runtime::SecurityAudit::open(
            fixture.audit_store.clone(),
            kasumi_types::AuditRetentionBudget::default(),
            fixture.audit.admission().clone(),
        )
        .unwrap();
        reopened
            .record(crate::runtime::SecurityEvent {
                kind: crate::runtime::SecurityEventKind::NodeStarted,
                principal: None,
                tenant: None,
                request_id: "reopen-proof".into(),
                outcome: crate::runtime::SecurityOutcome::Succeeded,
            })
            .await
            .unwrap();
        assert_eq!(
            fixture.audit_store.scan("security.audit").unwrap().len(),
            events.len() + 1
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn required_audit_failure_blocks_dispatch_and_preserves_authentication_denials() {
        let fixture = Fixture::new().await;
        let token = fixture.token("person", "tenant-a", "kasumi:read kasumi:write");
        let revision = fixture.db.engine().generation().unwrap().revision();
        fixture.audit_store.seal();
        let error = fixture
            .data()
            .mutate(native(
                proto::MutateRequest {
                    batch_json: serde_json::to_vec(&batch()).unwrap(),
                },
                &token,
            ))
            .await
            .unwrap_err();
        assert_eq!(error.code(), Code::Unavailable);
        assert_eq!(
            serde_json::from_slice::<Value>(error.details()).unwrap()["code"],
            "AUDIT_UNAVAILABLE"
        );
        let router = fixture.router();
        assert_eq!(
            post(
                &router,
                Some(&token),
                mcp_body(
                    "tools/call",
                    json!({"name":"kasumi_mutate","arguments":batch()})
                ),
                &[]
            )
            .await
            .0,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            post(
                &router,
                Some("Bearer forged"),
                mcp_body("tools/list", json!({})),
                &[]
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            fixture.db.engine().generation().unwrap().revision(),
            revision
        );
        assert!(
            fixture.db.engine().generation().unwrap().state.collections["docs"]
                .documents
                .is_empty()
        );
        fixture.db.shutdown().await.unwrap();
        let failure = fixture.audit.shutdown().await.unwrap_err();
        assert_eq!(
            failure.completion(),
            kasumi_types::drain::DrainCompletion::Complete
        );
        assert!(failure.issues().iter().any(|issue| {
            issue.component() == "audit persistence"
                && issue.error().to_string()
                    == "tenant is sealed: key-access lease unavailable or expired"
        }));
        fixture.node.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn private_native_control_route_can_raise_a_full_audit_budget() {
        use crate::administration::{Administration, ManagedTenant};
        let fixture = Fixture::new().await;
        let tenant = crate::runtime::CONTROL_TENANT;
        let context = RequestContext {
            authorization: kasumi_types::RequestAuthorization::service_identity(),
            tenant: tenant.into(),
            principal: "person".into(),
            scopes: BTreeSet::from([Action::Admin, Action::Read, Action::Write]),
            request_id: "control-bootstrap".into(),
        };
        let policy = Policy {
            grants: vec![Grant {
                principal: "person".into(),
                collection: None,
                actions: context.scopes.clone(),
            }],
            strict_read_audit: true,
        };
        let provider = Arc::new(LocalKeyProvider::new([61; 32]));
        let node = fixture
            .physical
            .create_new(
                fixture._dir.path().join("persistent/control.kv"),
                kasumi_store::test_utils::NODE_STORE_ID,
            )
            .unwrap();
        let store =
            TenantStore::initialize_catalog_fixture(node.clone(), tenant.into(), provider.clone())
                .await
                .unwrap();
        let limits = Limits {
            audit_retention: kasumi_types::AuditRetentionBudget {
                hot_bytes: 128 << 10,
                ..Default::default()
            },
            ..Limits::default()
        };
        let control = kasumi_engine::test_utils::open_fixture(
            kasumi_store::test_utils::initialize_custody_fixture(
                store.clone(),
                std::sync::Arc::new(kasumi_store::test_utils::LocalKeyProvider::new([241; 32])),
            )
            .await
            .unwrap(),
            policy.clone(),
            limits,
            fixture.audit.clone(),
        )
        .await
        .unwrap();
        control
            .administer(context.clone(), Operation::SetPolicy(policy.clone()))
            .await
            .unwrap();
        for attempt in 0..2000 {
            match control
                .administer(context.clone(), Operation::SetPolicy(policy.clone()))
                .await
            {
                Ok(_) => assert!(attempt < 1999, "hot byte budget did not fill"),
                Err(error) => {
                    assert_eq!(error.code, ErrorCode::AuditUnavailable);
                    break;
                }
            }
        }
        let retained = control.engine().generation().unwrap().state.audits.len();
        assert!(retained > 1);
        let mut config = crate::runtime::example_config(
            kasumi_store::DirectoryPolicy::fixture(),
            kasumi_store::FileAllocationPolicy::fixture(),
        )
        .unwrap();
        config.hosted_control_mut().unwrap().initial_policy = policy;
        let original_recoveries =
            crate::administration::original_serving_runtime::OriginalRecoveries::new(
                fixture.audit.admission(),
                crate::administration::OriginalRecoveryParticipants::configured(&config),
            )
            .unwrap();
        let manager = Administration::new(
            config,
            BTreeMap::new(),
            node.clone(),
            fixture.registry.clone(),
            crate::administration::ControlAccess::Local(control.clone()),
            fixture.audit.clone(),
            None,
            vec![ManagedTenant {
                database: control.clone(),
                store,
                bootstrap: None,
                lease: None,
            }],
            BTreeMap::new(),
            fixture.audit.admission().clone(),
            Arc::new(|_| anyhow::bail!("fixture has no installed authority credential")),
            original_recoveries.clone(),
        )
        .unwrap();
        let token = fixture.resource_token("person", tenant, "kasumi:admin kasumi:read kasumi:write", Some(json!({"kind":"control","incarnation":control.engine().generation().unwrap().incarnation()})));
        let limits = Limits {
            audit_retention: kasumi_types::AuditRetentionBudget {
                hot_bytes: 256 << 10,
                ..Default::default()
            },
            ..Limits::default()
        };
        let payload = serde_json::to_vec(&limits).unwrap();
        let bare = NativeAdmin::new(
            fixture.registry.clone(),
            fixture.auth.clone(),
            original_recoveries,
        );
        let assert_denied = |route: &str, status: tonic::Status| {
            assert_eq!(
                status.code(),
                Code::PermissionDenied,
                "{route}: {}",
                status.message()
            );
        };
        assert_denied(
            "Control without management",
            bare.set_limits(native(
                proto::SetLimitsRequest {
                    limits_json: payload.clone(),
                },
                &token,
            ))
            .await
            .unwrap_err(),
        );
        let admin = bare.with_management(manager);
        let impostor = fixture.resource_token("reader", tenant, "kasumi:admin", Some(json!({"kind":"control","incarnation":control.engine().generation().unwrap().incarnation()})));
        assert_denied(
            "Control with an unauthorized principal",
            admin
                .set_limits(native(
                    proto::SetLimitsRequest {
                        limits_json: payload.clone(),
                    },
                    &impostor,
                ))
                .await
                .unwrap_err(),
        );
        admin
            .set_limits(native(
                proto::SetLimitsRequest {
                    limits_json: payload.clone(),
                },
                &token,
            ))
            .await
            .unwrap();
        assert_eq!(
            control
                .engine()
                .generation()
                .unwrap()
                .limits()
                .audit_retention
                .hot_bytes,
            256 << 10
        );
        assert_eq!(
            control.engine().generation().unwrap().state.audits.len(),
            retained + 1
        );
        assert_eq!(
            fixture.registry.database(&context).err().unwrap().code,
            ErrorCode::Forbidden
        );
        let security = fixture.token("person", crate::runtime::SECURITY_TENANT, "kasumi:admin");
        assert_denied(
            "security tenant",
            admin
                .set_limits(native(
                    proto::SetLimitsRequest {
                        limits_json: payload,
                    },
                    &security,
                ))
                .await
                .unwrap_err(),
        );
        control.shutdown().await.unwrap();
        node.shutdown().await.unwrap();
        fixture.close().await;
    }

    #[tokio::test]
    async fn reserved_control_and_security_tenants_are_never_data_routes() {
        let fixture = Fixture::new().await;
        for tenant in ["__kasumi_control", "__kasumi_security"] {
            let token = fixture.token("person", tenant, "kasumi:read kasumi:admin");
            let error = fixture
                .data()
                .get(native(
                    proto::GetRequest {
                        collection: "docs".into(),
                        id: "one".into(),
                    },
                    &token,
                ))
                .await
                .unwrap_err();
            assert_eq!(error.code(), Code::PermissionDenied);
        }
        fixture.close().await;
    }
}
