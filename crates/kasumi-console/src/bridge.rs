//! One page request becomes one typed call to the instance.
//!
//! Payloads are decoded as their Kasumi types here and encoded again, so a
//! malformed one never leaves this machine. JSON numbers keep their exact text.

use crate::instances::Identity;
use anyhow::Context;
use kasumi_server::{
    administration::ManagementCommand,
    rpc::proto::{
        self, kasumi_admin_client::KasumiAdminClient, kasumi_data_client::KasumiDataClient,
    },
};
use kasumi_types::{
    AbortBackupSession, Action, BackupSessionRequest, CleanupBackupSession, CollectionDefinition,
    CreateBackupCheckpoint, CredentialReference, Error, ErrorCode, Limits, Policy,
    PolicyLimitsSnapshot, QueryRequest, ReadPolicyLimits, ReadSchema, ReadSchemaActivation,
    SchemaChangeSet, SecurityAuditExportRequest, TenantAuditExportRequest, VerifyBackupCheckpoint,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::time::Duration;
use tonic::{
    metadata::{Ascii, MetadataValue},
    transport::Channel,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TIMEOUT: Duration = Duration::from_secs(15);
const BACKUP_TIMEOUT: Duration = Duration::from_secs(300);
/// A schema activation builds indexes and `manage` moves replicas; both answer
/// when they finish. The same bound as kasumictl.
const LONG_TIMEOUT: Duration = Duration::from_secs(3600);
const MAX_REQUEST_BYTES: usize = (8 << 20) + (64 << 10);
const MAX_RESPONSE_BYTES: usize = 16 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    // Observations.
    Health,
    Ready,
    Metrics,
    Status,
    ReadSchema,
    ReadPolicyLimits,
    SchemaStatus,
    Query,
    GetDocument,
    BackupStatus,
    BackupVerify,
    TenantAuditStatus,
    TenantAuditCapacity,
    TenantAuditExport,
    ServiceAuditStatus,
    ServiceAuditCapacity,
    ServiceAuditExport,
    CredentialStatus,
    // Changes.
    Compact,
    Manage,
    CreateCollection,
    ActivateSchema,
    SetPolicy,
    SetLimits,
    SetSuspended,
    BackupCreate,
    BackupAbort,
    BackupCleanup,
    CredentialRevoke,
}

impl Operation {
    /// Whether the operation can change the instance or its backups. A new
    /// operation must say so here before it compiles.
    pub fn writes(self) -> bool {
        match self {
            Self::Health
            | Self::Ready
            | Self::Metrics
            | Self::Status
            | Self::ReadSchema
            | Self::ReadPolicyLimits
            | Self::SchemaStatus
            | Self::Query
            | Self::GetDocument
            | Self::BackupStatus
            | Self::BackupVerify
            | Self::TenantAuditStatus
            | Self::TenantAuditCapacity
            | Self::TenantAuditExport
            | Self::ServiceAuditStatus
            | Self::ServiceAuditCapacity
            | Self::ServiceAuditExport
            | Self::CredentialStatus => false,
            Self::Compact
            | Self::Manage
            | Self::CreateCollection
            | Self::ActivateSchema
            | Self::SetPolicy
            | Self::SetLimits
            | Self::SetSuspended
            | Self::BackupCreate
            | Self::BackupAbort
            | Self::BackupCleanup
            | Self::CredentialRevoke => true,
        }
    }
}

/// What is known about a change that did not report success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Nothing was changed: it was refused, or never sent.
    NotApplied,
    /// It may have been applied. Read the state before trying again.
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub code: String,
    pub message: String,
    /// Absent for reads.
    pub outcome: Option<Outcome>,
    pub leader_node_id: Option<u64>,
}

impl Failure {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
            outcome: None,
            leader_node_id: None,
        }
    }

    fn invalid(message: impl std::fmt::Display) -> Self {
        Self::new("INVALID_ARGUMENT", message.to_string())
    }

    /// The call was never sent.
    fn unreachable(error: &anyhow::Error) -> Self {
        Self::new("UNREACHABLE", format!("{error:#}"))
    }

    fn from_status(status: &tonic::Status) -> Self {
        let leader_node_id = status
            .metadata()
            .get("kasumi-leader-node-id")
            .and_then(|value| value.to_str().ok()?.parse().ok());
        let (code, message, uncertain) = match serde_json::from_slice::<Error>(status.details()) {
            Ok(error) => (
                serde_json::to_value(error.code)
                    .ok()
                    .and_then(|code| code.as_str().map(str::to_owned))
                    .unwrap_or_else(|| "UNKNOWN".into()),
                error.message.clone(),
                matches!(
                    error.code,
                    ErrorCode::UnknownOutcome
                        | ErrorCode::Unavailable
                        | ErrorCode::AuditUnavailable
                        | ErrorCode::Corruption
                ),
            ),
            // Only the server's own errors settle an outcome.
            Err(_) => (
                format!("{:?}", status.code()).to_uppercase(),
                match status.message() {
                    "" => "the connection ended before an answer arrived".to_owned(),
                    message => message.to_owned(),
                },
                true,
            ),
        };
        Self {
            code,
            message,
            outcome: Some(if uncertain {
                Outcome::Unknown
            } else {
                Outcome::NotApplied
            }),
            leader_node_id,
        }
    }
}

type Answer<T = Value> = Result<T, Failure>;
type Admin = KasumiAdminClient<Channel>;
type Authorization = MetadataValue<Ascii>;

/// One identity at one node.
pub struct Target<'a> {
    pub identity: &'a Identity,
    pub node: Option<u64>,
}

fn typed<T: DeserializeOwned>(input: &Value) -> Answer<(T, Vec<u8>)> {
    let bytes = serde_json::to_vec(input).map_err(Failure::invalid)?;
    let value = serde_json::from_slice(&bytes).map_err(Failure::invalid)?;
    Ok((value, bytes))
}

fn encoded(value: &impl Serialize) -> Answer<Vec<u8>> {
    serde_json::to_vec(value).map_err(Failure::invalid)
}

fn answer(bytes: &[u8]) -> Answer {
    serde_json::from_slice(bytes).map_err(|_| Failure {
        outcome: Some(Outcome::Unknown),
        ..Failure::new("INVALID_RESPONSE", "the server's answer is not JSON")
    })
}

fn receipt(wire: proto::WriteReceipt) -> Answer {
    let receipt = kasumi_client::decode_native_write_receipt(wire).map_err(|_| Failure {
        outcome: Some(Outcome::Unknown),
        ..Failure::new("INVALID_RESPONSE", "the server's receipt could not be read")
    })?;
    serde_json::to_value(receipt).map_err(|error| Failure {
        outcome: Some(Outcome::Unknown),
        ..Failure::invalid(error)
    })
}

fn request<T>(message: T, authorization: &Authorization, timeout: Duration) -> tonic::Request<T> {
    let mut request = tonic::Request::new(message);
    request
        .metadata_mut()
        .insert("authorization", authorization.clone());
    request.set_timeout(timeout);
    request
}

/// Send `$message` to `$method` and keep the answer's inner message.
macro_rules! send {
    ($connection:expr, $method:ident, $message:expr, $timeout:expr) => {{
        let (client, authorization) = &mut $connection;
        client
            .$method(request($message, authorization, $timeout))
            .await
            .map(tonic::Response::into_inner)
            .map_err(|status| Failure::from_status(&status))
    }};
}
/// The same, for the methods whose request and response are one JSON document.
macro_rules! send_json {
    ($target:expr, $method:ident, $wire:ident, $bytes:expr, $timeout:expr) => {{
        let request_json = $bytes;
        let mut connection = $target.connect().await?;
        answer(&send!(connection, $method, proto::$wire { request_json }, $timeout)?.response_json)
    }};
}

impl Target<'_> {
    async fn connect(&self) -> Answer<(Admin, Authorization)> {
        let connection = async {
            let config = self.identity.administration(self.node)?;
            tokio::time::timeout(CONNECT_TIMEOUT, config.connect())
                .await
                .with_context(|| format!("{} did not answer in time", config.endpoint))?
                .with_context(|| format!("cannot connect to {}", config.endpoint))
        };
        let (client, authorization) = connection.await.map_err(|e| Failure::unreachable(&e))?;
        Ok((
            client
                .max_encoding_message_size(MAX_REQUEST_BYTES)
                .max_decoding_message_size(MAX_RESPONSE_BYTES),
            authorization,
        ))
    }

    async fn read_data<T>(
        &self,
        send: impl AsyncFnOnce((KasumiDataClient<Channel>, Authorization)) -> Answer<T>,
    ) -> Answer<T> {
        let connection = async {
            let (profile, digest) = self
                .identity
                .profile_with_sha256()?
                .context("an administrative client file has no data endpoint")?;
            let config = profile.connection(false)?;
            let bearer = profile.bearer()?;
            let mut authorization: Authorization = format!("Bearer {}", bearer.as_str())
                .parse()
                .map_err(|_| anyhow::anyhow!("the bearer token is malformed"))?;
            authorization.set_sensitive(true);
            let (channel, entry) = tokio::time::timeout(
                CONNECT_TIMEOUT,
                self.identity.data.connect(&digest, &config, &bearer),
            )
            .await
            .with_context(|| format!("{} did not answer in time", config.endpoint))?
            .with_context(|| format!("cannot connect to {}", config.endpoint))?;
            anyhow::Ok((channel, authorization, entry))
        };
        let (channel, authorization, entry) =
            connection.await.map_err(|e| Failure::unreachable(&e))?;
        let result = send((
            KasumiDataClient::new(channel)
                .max_encoding_message_size(MAX_REQUEST_BYTES)
                .max_decoding_message_size(MAX_RESPONSE_BYTES),
            authorization,
        ))
        .await;
        if result.is_err()
            && let Some(entry) = entry
        {
            // Only a later request may start a new connection. Never replay.
            self.identity.data.discard(&entry);
        }
        result
    }

    /// Run one operation. Reads never carry an outcome; a failed change always
    /// says whether it may have been applied.
    pub async fn run(&self, operation: Operation, input: &Value) -> Answer {
        self.dispatch(operation, input)
            .await
            .map_err(|mut failure| {
                failure.outcome = operation
                    .writes()
                    .then(|| failure.outcome.unwrap_or(Outcome::NotApplied));
                failure
            })
    }

    async fn dispatch(&self, operation: Operation, input: &Value) -> Answer {
        match operation {
            Operation::Health => self.observe("/health").await,
            Operation::Ready => self.observe("/ready").await,
            Operation::Metrics => self.observe("/metrics").await,
            Operation::Compact => {
                let config = self
                    .identity
                    .administration(self.node)
                    .map_err(|e| Failure::unreachable(&e))?;
                let (status, body) =
                    config.request_compaction().await.map_err(|error| Failure {
                        outcome: Some(Outcome::Unknown),
                        ..Failure::unreachable(&error)
                    })?;
                observed(status, body)
            }
            Operation::Status => self.manage(&ManagementCommand::Status {}, TIMEOUT).await,
            Operation::Manage => {
                let (command, _) = typed::<ManagementCommand>(input)?;
                self.manage(&command, LONG_TIMEOUT).await
            }
            Operation::ReadSchema => {
                let (_, bytes) = typed::<ReadSchema>(input)?;
                send_json!(self, read_schema, ReadSchemaRequest, bytes, TIMEOUT)
            }
            Operation::ReadPolicyLimits => {
                let (read, _) = typed::<ReadPolicyLimits>(input)?;
                let mut connection = self.connect().await?;
                let snapshot = settings(&mut connection, &read).await?;
                serde_json::to_value(snapshot).map_err(Failure::invalid)
            }
            Operation::SchemaStatus => {
                // The digest covers the whole change, so it is computed from the
                // change that was sent rather than typed by a person.
                let (change, _) = typed::<SchemaChangeSet>(input)?;
                let read = ReadSchemaActivation {
                    reference: change.reference().map_err(Failure::invalid)?,
                    read_set: change.read_set,
                };
                send_json!(
                    self,
                    schema_activation_status,
                    SchemaActivationStatusRequest,
                    encoded(&read)?,
                    TIMEOUT
                )
            }
            Operation::CreateCollection => {
                let (_, definition_json) = typed::<CollectionDefinition>(input)?;
                let mut connection = self.connect().await?;
                receipt(send!(
                    connection,
                    create_collection,
                    proto::CollectionDefinitionRequest { definition_json },
                    TIMEOUT
                )?)
            }
            Operation::ActivateSchema => {
                let (change, _) = typed::<SchemaChangeSet>(input)?;
                let request_json = encoded(&change)?;
                let mut connection = self.connect().await?;
                receipt(send!(
                    connection,
                    activate_schema,
                    proto::SchemaChangeSetRequest { request_json },
                    LONG_TIMEOUT
                )?)
            }
            Operation::SetPolicy => self.set_policy(input).await,
            Operation::SetLimits => self.set_limits(input).await,
            Operation::SetSuspended => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Input {
                    suspended: bool,
                }
                let (Input { suspended }, _) = typed(input)?;
                let mut connection = self.connect().await?;
                receipt(send!(
                    connection,
                    set_suspended,
                    proto::SetSuspendedRequest { suspended },
                    TIMEOUT
                )?)
            }
            Operation::BackupCreate => {
                let (_, bytes) = typed::<CreateBackupCheckpoint>(input)?;
                send_json!(
                    self,
                    create_backup_checkpoint,
                    CreateBackupCheckpointRequest,
                    bytes,
                    BACKUP_TIMEOUT
                )
            }
            Operation::BackupVerify => {
                let (_, bytes) = typed::<VerifyBackupCheckpoint>(input)?;
                send_json!(
                    self,
                    verify_backup_checkpoint,
                    VerifyBackupCheckpointRequest,
                    bytes,
                    BACKUP_TIMEOUT
                )
            }
            Operation::BackupStatus => {
                let (_, bytes) = typed::<BackupSessionRequest>(input)?;
                send_json!(
                    self,
                    backup_session_status,
                    BackupSessionJsonRequest,
                    bytes,
                    BACKUP_TIMEOUT
                )
            }
            Operation::BackupAbort => {
                let (_, bytes) = typed::<AbortBackupSession>(input)?;
                send_json!(
                    self,
                    abort_backup_session,
                    BackupSessionJsonRequest,
                    bytes,
                    BACKUP_TIMEOUT
                )
            }
            Operation::BackupCleanup => {
                let (_, bytes) = typed::<CleanupBackupSession>(input)?;
                send_json!(
                    self,
                    cleanup_backup_session,
                    BackupSessionJsonRequest,
                    bytes,
                    BACKUP_TIMEOUT
                )
            }
            Operation::TenantAuditStatus => {
                send_json!(
                    self,
                    tenant_audit_status,
                    PrivateReadJsonRequest,
                    b"{}".to_vec(),
                    TIMEOUT
                )
            }
            Operation::TenantAuditCapacity => {
                send_json!(
                    self,
                    tenant_audit_capacity,
                    PrivateReadJsonRequest,
                    b"{}".to_vec(),
                    TIMEOUT
                )
            }
            Operation::TenantAuditExport => {
                let (read, bytes) = typed::<TenantAuditExportRequest>(input)?;
                read.validate().map_err(Failure::invalid)?;
                send_json!(
                    self,
                    export_tenant_audit,
                    PrivateReadJsonRequest,
                    bytes,
                    TIMEOUT
                )
            }
            Operation::ServiceAuditStatus => {
                send_json!(
                    self,
                    security_audit_status,
                    SecurityAuditJsonRequest,
                    b"{}".to_vec(),
                    TIMEOUT
                )
            }
            Operation::ServiceAuditCapacity => {
                send_json!(
                    self,
                    security_audit_capacity,
                    SecurityAuditJsonRequest,
                    b"{}".to_vec(),
                    TIMEOUT
                )
            }
            Operation::ServiceAuditExport => {
                let (read, bytes) = typed::<SecurityAuditExportRequest>(input)?;
                read.validate().map_err(Failure::invalid)?;
                send_json!(
                    self,
                    security_audit_export,
                    SecurityAuditJsonRequest,
                    bytes,
                    TIMEOUT
                )
            }
            Operation::CredentialStatus => {
                let (_, bytes) = typed::<CredentialReference>(input)?;
                send_json!(
                    self,
                    credential_status,
                    CredentialJsonRequest,
                    bytes,
                    TIMEOUT
                )
            }
            Operation::CredentialRevoke => {
                let (_, bytes) = typed::<CredentialReference>(input)?;
                send_json!(
                    self,
                    revoke_credential,
                    CredentialJsonRequest,
                    bytes,
                    TIMEOUT
                )
            }
            Operation::Query => {
                let (_, query_json) = typed::<QueryRequest>(input)?;
                let page = self
                    .read_data(async |mut connection| {
                        send!(
                            connection,
                            query,
                            proto::QueryRequest { query_json },
                            TIMEOUT
                        )
                    })
                    .await?;
                let rows = page
                    .rows
                    .into_iter()
                    .map(|row| {
                        let mut value = document(row.document.unwrap_or_default())?;
                        value["score"] = json!(row.score);
                        Ok(value)
                    })
                    .collect::<Answer<Vec<_>>>()?;
                let aggregates = page
                    .aggregates_json
                    .iter()
                    .map(|bytes| answer(bytes))
                    .collect::<Answer<Vec<_>>>()?;
                Ok(json!({
                    "revision": page.revision,
                    "rows": rows,
                    "aggregates": aggregates,
                    "cursor": page.cursor,
                }))
            }
            Operation::GetDocument => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Input {
                    collection: String,
                    id: String,
                }
                let (Input { collection, id }, _) = typed(input)?;
                let found = self
                    .read_data(async |mut connection| {
                        send!(
                            connection,
                            get,
                            proto::GetRequest { collection, id },
                            TIMEOUT
                        )
                    })
                    .await?;
                Ok(json!({ "document": found.document.map(document).transpose()? }))
            }
        }
    }

    async fn observe(&self, route: &str) -> Answer {
        let result = async {
            let config = self.identity.administration(self.node)?;
            // Its own limit is longer than an operator should wait to learn
            // that a node hangs.
            tokio::time::timeout(TIMEOUT, config.observe(route))
                .await
                .with_context(|| format!("{} did not answer in time", config.endpoint))?
        }
        .await;
        let (status, body) = result.map_err(|e| Failure::unreachable(&e))?;
        observed(status, body)
    }

    async fn manage(&self, command: &ManagementCommand, timeout: Duration) -> Answer {
        let command_json = encoded(command)?;
        let mut connection = self.connect().await?;
        answer(
            &send!(
                connection,
                manage,
                proto::ManagementRequest { command_json },
                timeout
            )?
            .result_json,
        )
    }

    async fn set_policy(&self, input: &Value) -> Answer {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Input {
            database: ReadPolicyLimits,
            expected: Policy,
            policy: Policy,
        }
        let (input, _) = typed::<Input>(input)?;
        let mut connection = self.connect().await?;
        let current = settings(&mut connection, &input.database).await?;
        unchanged("policy", &current.policy, &input.expected)?;
        let principal = self
            .identity
            .profile()
            .map_err(|e| Failure::unreachable(&e))?
            .map(|profile| profile.principal);
        if let Some(principal) = principal
            && administers(&current.policy, &principal)
            && !administers(&input.policy, &principal)
        {
            return Err(Failure::new(
                "WOULD_LOCK_YOU_OUT",
                format!(
                    "this policy would take tenant administration away from {principal}, \
                     the identity you are using. Use another administrator, or kasumictl"
                ),
            ));
        }
        let policy_json = encoded(&input.policy)?;
        receipt(send!(
            connection,
            set_policy,
            proto::SetPolicyRequest { policy_json },
            TIMEOUT
        )?)
    }

    async fn set_limits(&self, input: &Value) -> Answer {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Input {
            database: ReadPolicyLimits,
            expected: Limits,
            limits: Limits,
        }
        let (input, _) = typed::<Input>(input)?;
        let mut connection = self.connect().await?;
        let current = settings(&mut connection, &input.database).await?;
        unchanged("limits", &current.limits, &input.expected)?;
        let limits_json = encoded(&input.limits)?;
        receipt(send!(
            connection,
            set_limits,
            proto::SetLimitsRequest { limits_json },
            TIMEOUT
        )?)
    }
}

/// The server replaces a policy or limits whole, without a precondition. Reading
/// them on the same connection just before narrows a lost update to the time
/// between the two calls; it cannot rule one out.
async fn settings(
    connection: &mut (Admin, Authorization),
    read: &ReadPolicyLimits,
) -> Answer<PolicyLimitsSnapshot> {
    let request_json = encoded(read)?;
    let response = send!(
        *connection,
        read_policy_limits,
        proto::ReadPolicyLimitsRequest { request_json },
        TIMEOUT
    )
    .map_err(|failure| Failure {
        // Only the read failed; the change was not sent.
        outcome: Some(Outcome::NotApplied),
        ..failure
    })?;
    let snapshot: PolicyLimitsSnapshot =
        serde_json::from_slice(&response.response_json).map_err(|_| {
            Failure::new(
                "INVALID_RESPONSE",
                "the server's settings could not be read",
            )
        })?;
    if snapshot.tenant != read.tenant || snapshot.incarnation != read.expected_incarnation {
        return Err(Failure::new(
            "INVALID_RESPONSE",
            "the server answered for a different database",
        ));
    }
    Ok(snapshot)
}

fn unchanged(what: &str, current: &impl Serialize, expected: &impl Serialize) -> Answer<()> {
    let same = serde_json::to_value(current).map_err(Failure::invalid)?
        == serde_json::to_value(expected).map_err(Failure::invalid)?;
    if same {
        Ok(())
    } else {
        Err(Failure::new(
            "CONFLICT",
            format!("the {what} changed after you opened it. Reload it and make your change again"),
        ))
    }
}

/// Whether `policy` lets `principal` administer the whole tenant.
fn administers(policy: &Policy, principal: &str) -> bool {
    policy.grants.iter().any(|grant| {
        grant.principal == principal
            && grant.collection.is_none()
            && grant.actions.contains(&Action::Admin)
    })
}

fn document(document: proto::Document) -> Answer {
    Ok(json!({
        "id": document.id,
        "version": document.version,
        "body": answer(&document.body_json)?,
    }))
}

/// `/health` and `/ready` describe the node even when they answer 503. Any other
/// answer than 200 withheld the report or refused the request, and says why.
fn observed(status: u16, body: String) -> Answer {
    let body = serde_json::from_str(&body).unwrap_or(Value::String(body));
    if status == 200 || body.get("lifecycle").is_some() {
        return Ok(json!({ "status": status, "body": body }));
    }
    let named = |field: &str| body.get(field).and_then(Value::as_str);
    let (code, message) = match (status, named("reason")) {
        (401, _) if named("error") == Some("credential_expired") => (
            "UNAUTHORIZED".into(),
            "the access token expired. Run `kasumid credential watch` for this profile".into(),
        ),
        (401 | 403, _) => (
            "FORBIDDEN".into(),
            "this identity may not use the node's protected endpoints. Use a Control administrator"
                .into(),
        ),
        (_, Some(reason)) => (
            reason.to_uppercase(),
            format!("the node refused with HTTP {status}"),
        ),
        (_, None) => (
            "UNAVAILABLE".to_owned(),
            format!("the node answered HTTP {status}"),
        ),
    };
    Err(Failure {
        outcome: Some(if status < 500 {
            Outcome::NotApplied
        } else {
            Outcome::Unknown
        }),
        ..Failure::new(&code, message)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasumi_types::Grant;

    fn policy(principal: &str, collection: Option<&str>, action: Action) -> Policy {
        Policy {
            grants: vec![Grant {
                principal: principal.into(),
                collection: collection.map(str::to_owned),
                actions: [action].into(),
            }],
            strict_read_audit: false,
        }
    }

    #[test]
    fn only_a_tenant_wide_admin_grant_administers() {
        assert!(administers(&policy("ops", None, Action::Admin), "ops"));
        assert!(!administers(&policy("ops", None, Action::Write), "ops"));
        assert!(!administers(
            &policy("ops", Some("a"), Action::Admin),
            "ops"
        ));
        assert!(!administers(&policy("other", None, Action::Admin), "ops"));
    }

    #[test]
    fn a_changed_policy_is_a_conflict() {
        let before = policy("ops", None, Action::Admin);
        assert!(unchanged("policy", &before, &before.clone()).is_ok());
        let failure =
            unchanged("policy", &policy("ops", None, Action::Audit), &before).unwrap_err();
        assert_eq!(failure.code, "CONFLICT");
    }

    #[test]
    fn a_status_settles_an_outcome_only_when_kasumi_sent_it() {
        let of = |code| {
            let details = serde_json::to_vec(&Error::new(code, "reason")).unwrap();
            let status = tonic::Status::with_details(tonic::Code::Internal, "wire", details.into());
            let failure = Failure::from_status(&status);
            (failure.code, failure.outcome.unwrap())
        };
        assert_eq!(
            of(ErrorCode::Conflict),
            ("CONFLICT".into(), Outcome::NotApplied)
        );
        assert_eq!(
            of(ErrorCode::Forbidden),
            ("FORBIDDEN".into(), Outcome::NotApplied)
        );
        assert_eq!(
            of(ErrorCode::Unavailable),
            ("UNAVAILABLE".into(), Outcome::Unknown)
        );
        assert_eq!(
            of(ErrorCode::UnknownOutcome),
            ("UNKNOWN_OUTCOME".into(), Outcome::Unknown)
        );
        let lost = Failure::from_status(&tonic::Status::unavailable("broken pipe"));
        assert_eq!(lost.outcome, Some(Outcome::Unknown));
    }

    #[test]
    fn a_withheld_report_is_a_failure_and_an_unready_node_is_not() {
        let of = |status, body: &str| observed(status, body.to_owned());
        assert_eq!(of(200, "kasumi_up 1").unwrap()["body"], "kasumi_up 1");
        let unready = of(503, r#"{"lifecycle":"draining","ready":false}"#).unwrap();
        assert_eq!(unready["status"], 503);
        let failure = |status, body| {
            let failure = of(status, body).unwrap_err();
            (failure.code, failure.outcome.unwrap())
        };
        assert_eq!(
            failure(503, r#"{"error":"withheld","reason":"audit_unavailable"}"#),
            ("AUDIT_UNAVAILABLE".into(), Outcome::Unknown)
        );
        assert_eq!(
            failure(401, r#"{"error":"credential_expired","detail":"x"}"#),
            ("UNAUTHORIZED".into(), Outcome::NotApplied)
        );
        assert_eq!(
            failure(403, "protected node observation unavailable"),
            ("FORBIDDEN".into(), Outcome::NotApplied)
        );
        assert_eq!(
            failure(502, "bad gateway"),
            ("UNAVAILABLE".into(), Outcome::Unknown)
        );
    }

    #[test]
    fn payloads_keep_exact_numbers_and_refuse_unknown_fields() {
        let input: Value = serde_json::from_str(
            r#"{"collection":"c","filter":{"/n":12345678901234567890.123456789}}"#,
        )
        .unwrap();
        let (_, bytes) = typed::<QueryRequest>(&input).unwrap();
        assert!(
            String::from_utf8(bytes)
                .unwrap()
                .contains("12345678901234567890.123456789")
        );
        assert!(typed::<QueryRequest>(&json!({"collection":"c","where":{}})).is_err());
        let (command, _) = typed::<ManagementCommand>(&json!({
            "operation": "approve_peer_pool", "expected_topology_version": 7
        }))
        .unwrap();
        assert!(matches!(
            command,
            ManagementCommand::ApprovePeerPool {
                expected_topology_version: 7
            }
        ));
    }
}
