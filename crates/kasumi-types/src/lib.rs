//! Transport-independent, exact JSON contracts shared by every Kasumi interface.
// Shared contract modules name their serde helpers by the public crate path.
extern crate self as kasumi_types;
pub mod control_topology;
mod control_topology_protocol;
pub mod drain;
mod shared_budget_charge;
pub use control_topology_protocol::*;
pub use shared_budget_charge::SharedBudgetCharge;
mod security_audit;
pub use security_audit::*;
mod tenant_audit;
pub use tenant_audit::*;
mod audit;
pub use audit::*;
mod canonical_json;
pub use canonical_json::CanonicalJsonValue;
mod canonical_keys;
pub use canonical_keys::{deserialize_u16_map, deserialize_u64_map};
mod data_member_catalog;
pub mod exact_json;
pub use data_member_catalog::*;
mod key_retention;
pub use key_retention::*;
mod target;
pub use target::*;
mod target_completion;
pub use target_completion::*;
mod target_initialization_association;
pub use target_initialization_association::*;
mod target_initial_membership_status;
pub use target_initial_membership_status::*;
mod target_completion_status;
pub use target_completion_status::*;
mod target_terminal_status;
pub use target_terminal_status::*;
mod authority_protocol;
pub use authority_protocol::*;
mod target_runtime_protocol;
pub use target_runtime_protocol::*;
mod recovery;
pub use recovery::*;
mod lifecycle;
pub use lifecycle::*;
mod lifecycle_intent_history;
pub use lifecycle_intent_history::*;
mod authorization;
pub use authorization::{CredentialLiveness, RequestAuthorization, credential_expired};
mod credential_resource;
mod credentials;
pub use credentials::*;
mod restore_lineage;
pub use credential_resource::CredentialResource;
pub use restore_lineage::*;
mod backup;
pub use backup::*;
mod remote_backup;
pub use remote_backup::*;
mod remote_backup_inventory;
pub use remote_backup_inventory::*;
mod atomic;
pub use atomic::*;
mod mutation_capacity;
pub use mutation_capacity::*;
mod history;
pub use history::*;
mod shared_document;
pub use shared_document::{AdmittedDocumentOwner, SharedDocument};
mod stored_document;
pub use stored_document::{
    DocumentLoan, DocumentResolver, DocumentSlot, LocatedDocument, OwnedDocument, StoredDocument,
};
mod retirement;
pub use retirement::*;
mod custody;
pub use custody::*;
mod schema;
pub use schema::*;
mod query;
pub use query::*;
mod signing;
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use signing::*;
use std::collections::{BTreeMap, BTreeSet};

pub type Result<T> = std::result::Result<T, Error>;

fn invalid(message: &str) -> Error {
    Error::new(ErrorCode::InvalidArgument, message)
}

fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(invalid(message))
    }
}

#[derive(Clone, Serialize, Deserialize, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct Error {
    pub code: ErrorCode,
    #[serde(deserialize_with = "Error::deserialize_message")]
    pub message: String,
    // Request-local composition state. Never accepted from or sent over a wire,
    // and never persisted in an idempotency receipt.
    #[serde(skip)]
    denial_audit_attempted: bool,
    /// An installed storage failure has no serializable or replayable domain outcome.
    #[source]
    #[serde(skip)]
    physical_cause: Option<std::sync::Arc<PhysicalCause>>,
}
#[derive(Debug)]
struct PhysicalCause(anyhow::Error);
impl std::fmt::Display for PhysicalCause {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, formatter)
    }
}
impl std::error::Error for PhysicalCause {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}
impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Error")
            .field("code", &self.code)
            .field("message", &self.message)
            .finish()
    }
}
impl PartialEq for Error {
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code && self.message == other.message
    }
}
impl Eq for Error {}
impl Error {
    // Keep worst-case JSON/base64 details plus percent-encoded gRPC messages
    // below common 8 KiB header budgets, including protocol framing.
    pub fn from_physical_source(original: anyhow::Error) -> Self {
        Self::new(
            ErrorCode::Corruption,
            "selected permanent history could not be read",
        )
        .with_physical_source(original)
    }

    /// Retain the local operation's original cause behind its public response.
    pub fn with_physical_source(mut self, original: anyhow::Error) -> Self {
        self.physical_cause = Some(std::sync::Arc::new(PhysicalCause(original)));
        self
    }

    pub fn has_physical_source(&self) -> bool {
        self.physical_cause.is_some()
    }

    pub const MAX_MESSAGE_BYTES: usize = 512;

    /// Internal adapter composition; a new request or deserialized receipt always
    /// starts without this marker. It is not a claim that the audit write succeeded.
    #[doc(hidden)]
    pub fn denial_audit_attempted(&self) -> bool {
        self.denial_audit_attempted
    }

    #[doc(hidden)]
    pub fn mark_denial_audit_attempted(&mut self) {
        self.denial_audit_attempted = true;
    }

    fn bounded_message(mut message: String) -> String {
        if message.len() > Self::MAX_MESSAGE_BYTES {
            let mut end = Self::MAX_MESSAGE_BYTES - 3;
            while !message.is_char_boundary(end) {
                end -= 1;
            }
            // Drop the original allocation so retained receipts cannot keep
            // a large document property path alive behind a truncated string.
            let mut bounded = String::with_capacity(Self::MAX_MESSAGE_BYTES);
            bounded.push_str(&message[..end]);
            bounded.push_str("...");
            message = bounded;
        }
        message
    }

    fn deserialize_message<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<String, D::Error> {
        String::deserialize(deserializer).map(Self::bounded_message)
    }

    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: Self::bounded_message(message.into()),
            denial_audit_attempted: false,
            physical_cause: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidArgument,
    Unauthorized,
    Forbidden,
    NotFound,
    AlreadyExists,
    Conflict,
    SchemaViolation,
    QuotaExceeded,
    ResourceExhausted,
    IndexRequired,
    CursorExpired,
    Unavailable,
    UnknownOutcome,
    Corruption,
    Sealed,
    AuditUnavailable,
}

impl ErrorCode {
    /// The code's wire name, as in `{"code":"INDEX_REQUIRED"}`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArgument => "INVALID_ARGUMENT",
            Self::Unauthorized => "UNAUTHORIZED",
            Self::Forbidden => "FORBIDDEN",
            Self::NotFound => "NOT_FOUND",
            Self::AlreadyExists => "ALREADY_EXISTS",
            Self::Conflict => "CONFLICT",
            Self::SchemaViolation => "SCHEMA_VIOLATION",
            Self::QuotaExceeded => "QUOTA_EXCEEDED",
            Self::ResourceExhausted => "RESOURCE_EXHAUSTED",
            Self::IndexRequired => "INDEX_REQUIRED",
            Self::CursorExpired => "CURSOR_EXPIRED",
            Self::Unavailable => "UNAVAILABLE",
            Self::UnknownOutcome => "UNKNOWN_OUTCOME",
            Self::Corruption => "CORRUPTION",
            Self::Sealed => "SEALED",
            Self::AuditUnavailable => "AUDIT_UNAVAILABLE",
        }
    }
}

/// Displays the wire name, so logs and messages match documents and replies.
impl std::fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod error_code_name_tests {
    use super::ErrorCode;

    #[test]
    fn every_code_displays_its_wire_name() {
        let codes = [
            ErrorCode::InvalidArgument,
            ErrorCode::Unauthorized,
            ErrorCode::Forbidden,
            ErrorCode::NotFound,
            ErrorCode::AlreadyExists,
            ErrorCode::Conflict,
            ErrorCode::SchemaViolation,
            ErrorCode::QuotaExceeded,
            ErrorCode::ResourceExhausted,
            ErrorCode::IndexRequired,
            ErrorCode::CursorExpired,
            ErrorCode::Unavailable,
            ErrorCode::UnknownOutcome,
            ErrorCode::Corruption,
            ErrorCode::Sealed,
            ErrorCode::AuditUnavailable,
        ];
        for code in codes {
            // Adding a variant fails to compile here until it is listed above.
            match code {
                ErrorCode::InvalidArgument
                | ErrorCode::Unauthorized
                | ErrorCode::Forbidden
                | ErrorCode::NotFound
                | ErrorCode::AlreadyExists
                | ErrorCode::Conflict
                | ErrorCode::SchemaViolation
                | ErrorCode::QuotaExceeded
                | ErrorCode::ResourceExhausted
                | ErrorCode::IndexRequired
                | ErrorCode::CursorExpired
                | ErrorCode::Unavailable
                | ErrorCode::UnknownOutcome
                | ErrorCode::Corruption
                | ErrorCode::Sealed
                | ErrorCode::AuditUnavailable => {}
            }
            assert_eq!(
                serde_json::to_value(code).unwrap(),
                serde_json::Value::String(code.to_string())
            );
        }
    }
}

/// Constructed by the authentication boundary, never from remote operation input.
/// Embedding applications are trusted and may provide their own verified context.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RequestContext {
    pub authorization: RequestAuthorization,
    pub principal: String,
    pub tenant: String,
    pub scopes: BTreeSet<Action>,
    pub request_id: String,
}

impl RequestContext {
    /// Context for an embedding application that has already authenticated
    /// `principal`. Current policy grants still decide every action.
    pub fn trusted(
        tenant: impl Into<String>,
        principal: impl Into<String>,
        scopes: impl IntoIterator<Item = Action>,
    ) -> Self {
        Self {
            authorization: RequestAuthorization::service_identity(),
            principal: principal.into(),
            tenant: tenant.into(),
            scopes: scopes.into_iter().collect(),
            request_id: uuid::Uuid::new_v4().to_string(),
        }
    }

    /// Every replicated audit event copies the request ID. Admission refuses a
    /// longer one: its event could not fit MAX_AUDIT_EVENT_BYTES, and an audit
    /// that cannot be appended fails the ordered apply instead of the request.
    pub fn validate_request_id(&self) -> Result<()> {
        if self.request_id.len() > MAX_REQUEST_ID_BYTES {
            return Err(Error::new(
                ErrorCode::InvalidArgument,
                "request ID exceeds 256 bytes",
            ));
        }
        Ok(())
    }
}

/// Largest admitted RequestContext::request_id, in UTF-8 bytes.
pub const MAX_REQUEST_ID_BYTES: usize = 256;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Read,
    Write,
    Admin,
    Audit,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub principal: String,
    pub collection: Option<String>,
    pub actions: BTreeSet<Action>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub grants: Vec<Grant>,
    pub strict_read_audit: bool,
}

/// Tenant-bound current administrative readback. A caller cannot choose a
/// different tenant or generation through an authenticated credential.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadPolicyLimits {
    pub tenant: String,
    pub expected_incarnation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyLimitsSnapshot {
    pub tenant: String,
    pub incarnation: String,
    pub revision: u64,
    pub policy_epoch: u64,
    pub schema_epoch: u64,
    pub policy: Policy,
    pub limits: Limits,
}

pub const MAX_POLICY_LIMITS_SNAPSHOT_BYTES: usize = 4 << 20;
impl Policy {
    pub fn allows(
        &self,
        context: &RequestContext,
        collection: Option<&str>,
        action: Action,
    ) -> bool {
        context.scopes.contains(&action)
            && self.grants.iter().any(|g| {
                g.principal == context.principal
                    && g.actions.contains(&action)
                    && (g.collection.is_none() || g.collection.as_deref() == collection)
            })
    }
}

/// Default resource quota; the streaming format has no aggregate size ceiling.
pub fn default_snapshot_bytes() -> u64 {
    3 << 29
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub history: HistoryLimits,
    pub atomic: AtomicLimits,
    pub max_document_bytes: usize,
    pub max_batch_operations: usize,
    pub max_batch_bytes: usize,
    pub max_documents: u64,
    pub max_collections: usize,
    pub max_schema_bytes: usize,
    pub max_schema_activation_bytes: u64,
    pub max_retirement_bytes: u64,
    pub max_target_resolution_bytes: u64,
    pub max_backup_binding_bytes: u64,
    #[serde(
        default = "default_lifecycle_intent_bytes",
        skip_serializing_if = "is_default_lifecycle_intent_bytes"
    )]
    pub max_lifecycle_intent_bytes: u64,
    pub max_policy_grants: usize,
    pub max_logical_bytes: u64,
    pub max_snapshot_bytes: u64,
    pub max_mutation_receipt_bytes: u64,
    pub audit_retention: AuditRetentionBudget,
    pub max_query_candidates: usize,
    pub max_query_groups: usize,
    pub max_result_bytes: usize,
    pub max_page_size: usize,
    pub max_cursors: usize,
    /// Admitted resident bytes a tenant's open cursors may retain (each pinned
    /// document is charged as if only the cursor kept it), and the archived
    /// plaintext one cold read may materialize.
    pub max_cursor_bytes: usize,
    pub cursor_ttl_ms: u64,
}
fn default_lifecycle_intent_bytes() -> u64 {
    128 << 20
}
fn is_default_lifecycle_intent_bytes(bytes: &u64) -> bool {
    *bytes == default_lifecycle_intent_bytes()
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            atomic: AtomicLimits::default(),
            history: HistoryLimits::default(),
            max_document_bytes: 1 << 20,
            max_batch_operations: 256,
            max_batch_bytes: 8 << 20,
            max_documents: 1_000_000,
            max_collections: 128,
            max_schema_bytes: 8 << 20,
            max_schema_activation_bytes: 64 << 20,
            max_retirement_bytes: 64 << 20,
            max_target_resolution_bytes: 64 << 20,
            max_backup_binding_bytes: 128 << 20,
            max_lifecycle_intent_bytes: default_lifecycle_intent_bytes(),
            max_policy_grants: 4096,
            max_logical_bytes: 1 << 30,
            max_snapshot_bytes: default_snapshot_bytes(),
            max_mutation_receipt_bytes: 128 << 20,
            audit_retention: AuditRetentionBudget::default(),
            max_query_candidates: 100_000,
            max_query_groups: 10_000,
            max_result_bytes: 8 << 20,
            max_page_size: 1000,
            max_cursors: 128,
            max_cursor_bytes: 256 << 20,
            cursor_ttl_ms: 60_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Document {
    pub id: String,
    pub version: u64,
    #[serde(serialize_with = "canonical_json::serialize")]
    pub body: Value,
}

/// `Eq` is load-bearing for speed, not only for correctness: generations share
/// one `Arc<CollectionDefinition>` until a schema change, and `Arc` equality
/// answers from the shared pointer only when the value is `Eq`. Without it
/// every write compares the whole schema of every collection in its tenant.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CollectionDefinition {
    pub name: String,
    pub write_mode: CollectionWriteMode,
    pub retention_class: CollectionRetentionClass,
    #[serde(serialize_with = "canonical_json::serialize")]
    pub schema: Value,
    #[serde(default)]
    pub indexes: Vec<IndexDefinition>,
    #[serde(default)]
    pub strict_read_audit: bool,
}

// Removing `Eq` would compile everywhere else and silently restore the deep
// comparison on each write, so the requirement is checked here.
const _: fn() = || {
    fn shares_arc_equality<T: Eq>() {}
    shares_arc_equality::<CollectionDefinition>();
};

/// Append-only protection is enforced during ordered application, including
/// administrative callers. A collection cannot later weaken this protection.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CollectionWriteMode {
    Mutable,
    AppendOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionState {
    /// Shared by every generation until a schema change replaces it: a
    /// definition's schema can reach 8 MiB. Serialized as the definition.
    pub definition: std::sync::Arc<CollectionDefinition>,
    /// Last committed document-change revision; reads, denials and replays do
    /// not change it. Schema changes are fenced separately by schema_epoch.
    pub data_epoch: u64,
    #[serde(serialize_with = "serialize_resident_map")]
    // Leaf copy-on-write clones Arc handles, never unrelated JSON bodies.
    pub documents: imbl::OrdMap<String, std::sync::Arc<DocumentSlot>>,
    #[serde(serialize_with = "serialize_resident_map")]
    pub archived_documents: imbl::OrdMap<String, std::sync::Arc<ArchivedDocument>>,
    pub archived_document_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IndexDefinition {
    pub name: String,
    pub fields: Vec<IndexField>,
    #[serde(default)]
    pub unique: bool,
    #[serde(default)]
    pub text: Option<TextIndex>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IndexField {
    pub path: String,
    pub kind: ScalarType,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScalarType {
    String,
    Number,
    Boolean,
    Decimal,
    StringArray,
    NumberArray,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TextIndex {
    pub analyzer: Analyzer,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Analyzer {
    UnicodeV1,
    EnglishV1,
    JapaneseV1,
}

/// One write in a batch. `expected` is checked against the document's current
/// state when the batch applies and defaults to `any`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Mutation {
    Put {
        collection: String,
        id: String,
        #[serde(serialize_with = "canonical_json::serialize")]
        body: Value,
        #[serde(default, skip_serializing_if = "Precondition::is_any")]
        expected: Precondition,
    },
    /// Apply an RFC 7396 JSON Merge Patch to an existing document: members
    /// set to `null` are removed, objects merge recursively, and every other
    /// value replaces the member. The result is validated like a `put` body.
    Patch {
        collection: String,
        id: String,
        #[serde(serialize_with = "canonical_json::serialize")]
        patch: Value,
        #[serde(default, skip_serializing_if = "Precondition::is_any")]
        expected: Precondition,
    },
    Delete {
        collection: String,
        id: String,
        #[serde(default, skip_serializing_if = "Precondition::is_any")]
        expected: Precondition,
    },
}
impl Mutation {
    pub fn put(
        collection: impl Into<String>,
        id: impl Into<String>,
        body: impl Into<Value>,
        expected: Precondition,
    ) -> Self {
        Self::Put {
            collection: collection.into(),
            id: id.into(),
            body: body.into(),
            expected,
        }
    }
    pub fn patch(
        collection: impl Into<String>,
        id: impl Into<String>,
        patch: impl Into<Value>,
        expected: Precondition,
    ) -> Self {
        Self::Patch {
            collection: collection.into(),
            id: id.into(),
            patch: patch.into(),
            expected,
        }
    }
    pub fn delete(
        collection: impl Into<String>,
        id: impl Into<String>,
        expected: Precondition,
    ) -> Self {
        Self::Delete {
            collection: collection.into(),
            id: id.into(),
            expected,
        }
    }
    pub fn target(&self) -> (&str, &str) {
        match self {
            Self::Put { collection, id, .. }
            | Self::Patch { collection, id, .. }
            | Self::Delete { collection, id, .. } => (collection, id),
        }
    }
    pub fn expected(&self) -> &Precondition {
        match self {
            Self::Put { expected, .. }
            | Self::Patch { expected, .. }
            | Self::Delete { expected, .. } => expected,
        }
    }
}

/// Nesting accepted in one merge patch; documents allow less.
pub const MAX_MERGE_PATCH_DEPTH: usize = 64;

/// Apply an RFC 7396 JSON Merge Patch to `target` in place. A document patch
/// must be an object; `null` members remove, objects merge recursively and
/// any other value (including arrays) replaces the member.
pub fn apply_merge_patch(target: &mut Value, patch: &Value) -> Result<()> {
    fn merge(target: &mut Value, patch: &Value, depth: usize) -> Result<()> {
        let Value::Object(members) = patch else {
            *target = patch.clone();
            return Ok(());
        };
        if depth > MAX_MERGE_PATCH_DEPTH {
            return Err(Error::new(
                ErrorCode::InvalidArgument,
                "merge patch exceeds its nesting limit",
            ));
        }
        if !target.is_object() {
            *target = Value::Object(serde_json::Map::new());
        }
        let Value::Object(object) = target else {
            unreachable!("target was just made an object")
        };
        for (key, value) in members {
            if value.is_null() {
                object.remove(key);
            } else {
                merge(
                    object.entry(key.clone()).or_insert(Value::Null),
                    value,
                    depth + 1,
                )?;
            }
        }
        Ok(())
    }
    if !patch.is_object() {
        return Err(Error::new(
            ErrorCode::InvalidArgument,
            "a document merge patch must be a JSON object",
        ));
    }
    merge(target, patch, 0)
}
/// Expected current document state: `"any"`, `"absent"` or `{"version": 42}`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Precondition {
    #[default]
    Any,
    Absent,
    Version(u64),
}
impl Precondition {
    pub fn is_any(&self) -> bool {
        *self == Self::Any
    }
}

/// An atomic, idempotent set of writes within one tenant.
///
/// Retry an uncertain outcome with the same batch value: it keeps its
/// idempotency key, so the database applies it at most once.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MutationBatch {
    pub idempotency_key: String,
    /// Reads this batch depends on, checked against one pre-write state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_set: Vec<ReadAssertion>,
    pub operations: Vec<Mutation>,
}

impl Default for MutationBatch {
    fn default() -> Self {
        Self::new()
    }
}

impl MutationBatch {
    /// An empty batch with a fresh random idempotency key.
    pub fn new() -> Self {
        Self::with_key(uuid::Uuid::new_v4().to_string())
    }
    /// An empty batch with a caller-chosen idempotency key, for example one
    /// derived from an application request ID.
    pub fn with_key(idempotency_key: impl Into<String>) -> Self {
        Self {
            idempotency_key: idempotency_key.into(),
            read_set: Vec::new(),
            operations: Vec::new(),
        }
    }
    /// Create a document that must not already exist.
    pub fn insert(
        self,
        collection: impl Into<String>,
        id: impl Into<String>,
        body: impl Into<Value>,
    ) -> Self {
        self.push(Mutation::put(collection, id, body, Precondition::Absent))
    }
    /// Create or overwrite a document.
    pub fn upsert(
        self,
        collection: impl Into<String>,
        id: impl Into<String>,
        body: impl Into<Value>,
    ) -> Self {
        self.push(Mutation::put(collection, id, body, Precondition::Any))
    }
    /// Overwrite a document only if it is still at `version`.
    pub fn replace(
        self,
        collection: impl Into<String>,
        id: impl Into<String>,
        body: impl Into<Value>,
        version: u64,
    ) -> Self {
        self.push(Mutation::put(
            collection,
            id,
            body,
            Precondition::Version(version),
        ))
    }
    /// Merge `patch` into an existing document (RFC 7396): `null` removes a
    /// member and nested objects merge. Use `patch_version` to also require
    /// that the document is still at a known version.
    pub fn patch(
        self,
        collection: impl Into<String>,
        id: impl Into<String>,
        patch: impl Into<Value>,
    ) -> Self {
        self.push(Mutation::patch(collection, id, patch, Precondition::Any))
    }
    pub fn patch_version(
        self,
        collection: impl Into<String>,
        id: impl Into<String>,
        patch: impl Into<Value>,
        version: u64,
    ) -> Self {
        self.push(Mutation::patch(
            collection,
            id,
            patch,
            Precondition::Version(version),
        ))
    }
    /// Delete a document if it exists.
    pub fn delete(self, collection: impl Into<String>, id: impl Into<String>) -> Self {
        self.push(Mutation::delete(collection, id, Precondition::Any))
    }
    /// Delete a document only if it is still at `version`.
    pub fn delete_version(
        self,
        collection: impl Into<String>,
        id: impl Into<String>,
        version: u64,
    ) -> Self {
        self.push(Mutation::delete(
            collection,
            id,
            Precondition::Version(version),
        ))
    }
    pub fn push(mut self, mutation: Mutation) -> Self {
        self.operations.push(mutation);
        self
    }
    /// Fence this batch on earlier reads, e.g. `snapshot.read_assertions()`.
    pub fn read_set(mut self, assertions: impl IntoIterator<Item = ReadAssertion>) -> Self {
        self.read_set.extend(assertions);
        self
    }

    /// Exact canonical input identity retained with the mutation outcome.
    /// Includes the original idempotency key, read set and preconditions.
    pub fn digest(&self) -> Result<String> {
        staged_digest(self).map(|(digest, _)| digest)
    }
}

/// Expected state of a read dependency: `"absent"` or `{"version": 42}`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReadPrecondition {
    Absent,
    Version(u64),
}

/// Read-only dependencies checked against one pre-write state, after exact
/// idempotent replay. Collection epochs fence inserts/deletes (phantoms).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReadAssertion {
    /// Trusted execution-admission time must not exceed this bound. Replicas
    /// evaluate the leader-stamped command time, never their local wall clock.
    Before {
        not_after_ms: u64,
    },
    /// Trusted leader admission time must be at or after this inclusive bound.
    NotBefore {
        not_before_ms: u64,
    },
    Snapshot {
        incarnation: String,
        policy_epoch: u64,
        schema_epoch: u64,
    },
    Document {
        collection: String,
        id: String,
        expected: ReadPrecondition,
    },
    Collection {
        collection: String,
        data_epoch: u64,
    },
}

/// All nondeterministic values (identity, time, IDs) are fixed before proposal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Command {
    pub context: RequestContext,
    pub timestamp_ms: u64,
    pub operation: Operation,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", content = "data", rename_all = "snake_case")]
pub enum Operation {
    LifecycleControl(LifecycleControlCommand),
    ActivateSchema(SchemaChangeSet),
    PublishHistoryArchive(PublishHistoryArchive),
    Mutate(MutationBatch),
    BeginStaged(BeginStagedTransaction),
    AppendStaged(AppendStagedChunk),
    FinalizeStaged(StagedTransactionRef),
    StopStaged(StopStagedTransaction),
    CreateCollection(CollectionDefinition),
    ReplaceCollection(CollectionDefinition),
    SetPolicy(Policy),
    SetLimits(Limits),
    Suspend(bool),
    /// Terminal fence for a replaced incarnation; only restore creates a new one.
    RetireSource(PreparedRetirement),
    AbortRetirement(RetireSourceRequest),
    Audit(AuditEvent),
    /// One durable release containing bounded, individually authorized records.
    AuditBatch(Vec<AuditEvent>),
    MaintenanceAudit(AuditEvent),
    /// Commit the fence of one wrapping-key retirement of this scope.
    BeginKeyRetirement(BeginKeyRetirement),
    /// Decide a fenced retirement against its exact dependency position.
    CompleteKeyRetirement(CompleteKeyRetirement),
    /// Remove the fence of an undecided retirement.
    AbortKeyRetirement(AbortKeyRetirement),
    /// Independent target writer decisions have their own ordinal sequence.
    RegisterTargetJournalWriter(TargetWriterRegistration),
    CompleteTargetJournalRetirement(CompleteKeyRetirement),
    AbortTargetJournalRetirement(AbortKeyRetirement),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WriteReceipt {
    pub revision: u64,
    pub versions: BTreeMap<String, u64>,
}
/// A retained outcome is meaningful only for this exact original batch digest.
/// Absence of this record is not proof that an invocation never committed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MutationReceipt {
    pub scope: MutationReceiptScope,
    pub request_digest: String,
    pub outcome: Result<WriteReceipt>,
}
/// Retain this expected namespace with the original invocation across renewals.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MutationReceiptScope {
    pub tenant: String,
    pub incarnation: String,
    pub principal: String,
}
/// Authenticated Control point-table prefix. Only this fixed head is resident.
/// Rows persisted ahead of the selected generation remain invisible.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BackupBindingHead {
    pub origin_incarnation: String,
    pub count: u64,
    pub encoded_bytes: u64,
    pub last_applied_revision: u64,
    pub sha256: String,
}
impl BackupBindingHead {
    pub fn empty(incarnation: &str) -> crate::Result<Self> {
        crate::validate_name(incarnation)?;
        Ok(Self {
            origin_incarnation: incarnation.into(),
            count: 0,
            encoded_bytes: 0,
            last_applied_revision: 0,
            sha256: crate::staged_digest(&("kasumi.backup-binding-root.v1", incarnation))?.0,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MutationReceiptHead {
    pub origin_incarnation: String,
    pub count: u64,
    pub encoded_bytes: u64,
    pub last_applied_revision: u64,
    pub sha256: String,
}
impl MutationReceiptHead {
    pub fn empty(tenant: &str, incarnation: &str) -> Result<Self> {
        validate_name(tenant)?;
        validate_name(incarnation)?;
        Ok(Self {
            origin_incarnation: incarnation.into(),
            count: 0,
            encoded_bytes: 0,
            last_applied_revision: 0,
            sha256: staged_digest(&("kasumi.mutation-receipt-root.v1", tenant, incarnation))?.0,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredReceipt {
    pub scope: MutationReceiptScope,
    pub idempotency_key: String,
    pub recorded_revision: u64,
    pub request_digest: String,
    pub collections: Vec<String>,
    pub outcome: Result<WriteReceipt>,
}
impl StoredReceipt {
    pub fn validate_identity(
        &self,
        key: &str,
        tenant: &str,
        genesis_revision: u64,
        maximum_revision: u64,
    ) -> Result<()> {
        validate_name(&self.scope.tenant)?;
        validate_name(&self.scope.incarnation)?;
        validate_name(&self.scope.principal)?;
        validate_name(&self.idempotency_key)?;
        validate_sha256(&self.request_digest)?;
        let (identity, _) = staged_digest(&(&self.scope.principal, &self.idempotency_key))?;
        if self.scope.tenant != tenant
            || identity != key
            || self.recorded_revision <= genesis_revision
            || self.recorded_revision > maximum_revision
            || self
                .outcome
                .as_ref()
                .is_ok_and(|r| r.revision != self.recorded_revision)
        {
            return Err(Error::new(
                ErrorCode::Corruption,
                "receipt original identity or position differs",
            ));
        }
        Ok(())
    }
}
/// Replicated and snapshotted audit record. Unknown fields are rejected; there
/// is no compatibility decoder for another writer's audit shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditEvent {
    pub event_id: String,
    pub principal: String,
    pub action: String,
    pub request_id: String,
    pub timestamp_ms: u64,
    #[serde(deserialize_with = "require_explicit_option")]
    pub data_revision: Option<u64>,
    pub outcome: String,
    #[serde(deserialize_with = "require_explicit_option")]
    pub collection: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TenantState {
    pub tenant: String,
    pub incarnation: String,
    pub revision: u64,
    /// Logical revisions stay increasing when a backup starts a new Raft history.
    pub revision_base: u64,
    pub policy_epoch: u64,
    pub schema_epoch: u64,
    pub suspended: bool,
    pub retired: bool,
    pub pending_restore: Option<PendingRestore>,
    pub restored_from: Option<FullBackupCheckpoint>,
    // Generations share these until a command changes them; every write
    // clones its state several times. Each serializes as its contents.
    pub restore_lineage: std::sync::Arc<Vec<RestoreLineageLink>>,
    #[serde(deserialize_with = "require_explicit_option")]
    pub lifecycle_control: Option<std::sync::Arc<LifecycleControlState>>,
    pub target_lifecycle: imbl::OrdMap<String, TargetExecutionState>,
    pub recovery_control: RecoveryControlState,
    pub document_count: u64,
    pub logical_bytes: u64,
    pub policy: std::sync::Arc<Policy>,
    pub limits: Limits,
    pub collections: BTreeMap<String, CollectionState>,
    pub mutation_receipt_head: MutationReceiptHead,
    pub backup_binding_head: BackupBindingHead,
    #[serde(serialize_with = "serialize_resident_map")]
    pub staged_transactions: imbl::OrdMap<String, StagedTransaction>,
    pub active_staged_transactions: BTreeSet<String>,
    /// Exact canonical headers and point identities; uploaded chunks are separate.
    pub permanent_staged_bytes: u64,
    /// Outstanding capacity owned by active stages for counter growth and termination.
    pub reserved_staged_terminal_bytes: u64,
    pub staged_terminal_head: StagedTerminalHead,
    pub target_resolution_head: TargetResolutionPrefixHead,
    #[serde(deserialize_with = "crate::require_explicit_option")]
    pub target_completion_head: Option<TargetCompletionHead>,
    pub change_feed: ChangeFeedState,
    #[serde(serialize_with = "serialize_resident_map")]
    pub history_archives: imbl::OrdMap<String, std::sync::Arc<RetainedHistoryArchive>>,
    pub history_archive_bytes: usize,
    #[serde(serialize_with = "serialize_resident_map")]
    pub schema_activations: imbl::OrdMap<String, StoredSchemaActivation>,
    pub schema_activation_bytes: u64,
    #[serde(serialize_with = "serialize_resident_map")]
    pub retirements: imbl::OrdMap<String, StoredRetirement>,
    pub retirement_bytes: u64,
    pub audit_retention: AuditRetentionState,
    /// Wrapping-key retirement fence and floors of this scope. State written
    /// before any retirement began has none, and an empty value is not written.
    #[serde(default, skip_serializing_if = "KeyRetirementState::is_empty")]
    pub key_retirements: KeyRetirementState,
    /// The Control log orders target-journal writer fences independently of
    /// the Control store's own wrapping identities and request ordinals.
    #[serde(default, skip_serializing_if = "KeyRetirementState::is_empty")]
    pub target_journal_retirements: KeyRetirementState,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "key_retention::writer_participants"
    )]
    pub target_journal_writers: Vec<TargetWriterParticipant>,
    pub audits: imbl::Vector<AuditEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingRestore {
    pub backup_id: String,
    pub source_revision: u64,
}

/// Hash randomization must not change snapshot identity across replicas. Sort
/// borrowed map entries while serializing, without cloning document bodies.
fn serialize_resident_map<V: Serialize + Clone, S: serde::Serializer>(
    map: &imbl::OrdMap<String, V>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    map.serialize(serializer)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct DocumentKey {
    pub collection: String,
    pub id: String,
}

/// A bounded, complete read from one generation. Queries cannot use cursors;
/// exceeding a requested row limit fails instead of returning a partial set.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReadTimeBounds {
    /// Inclusive lower bound on the current leader's command admission clock.
    pub not_before_ms: u64,
    /// Inclusive upper bound on the same trusted clock.
    pub not_after_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReadSnapshotRequest {
    pub documents: Vec<DocumentKey>,
    pub queries: Vec<QueryRequest>,
    #[serde(deserialize_with = "require_explicit_option")]
    pub time_bounds: Option<ReadTimeBounds>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SnapshotDocument {
    pub key: DocumentKey,
    pub document: Option<Document>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SnapshotReadResponse {
    pub revision: u64,
    pub incarnation: String,
    pub policy_epoch: u64,
    pub schema_epoch: u64,
    pub collection_epochs: BTreeMap<String, u64>,
    /// Present only for a bounded read, sampled on the current leader after
    /// linearizable admission and checked against the returned generation.
    #[serde(deserialize_with = "require_explicit_option")]
    pub trusted_leader_time_ms: Option<u64>,
    pub documents: Vec<SnapshotDocument>,
    pub queries: Vec<QueryResponse>,
}

impl SnapshotReadResponse {
    /// Conservative serializable read set: querying a collection fences all
    /// writes in that collection. Point reads fence only their exact document.
    pub fn read_assertions(&self) -> Vec<ReadAssertion> {
        let mut result = vec![ReadAssertion::Snapshot {
            incarnation: self.incarnation.clone(),
            policy_epoch: self.policy_epoch,
            schema_epoch: self.schema_epoch,
        }];
        for row in &self.documents {
            result.push(ReadAssertion::Document {
                collection: row.key.collection.clone(),
                id: row.key.id.clone(),
                expected: row
                    .document
                    .as_ref()
                    .map_or(ReadPrecondition::Absent, |document| {
                        ReadPrecondition::Version(document.version)
                    }),
            });
        }
        for (collection, data_epoch) in &self.collection_epochs {
            result.push(ReadAssertion::Collection {
                collection: collection.clone(),
                data_epoch: *data_epoch,
            });
        }
        result
    }
}

pub fn validate_name(value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 256 || value.chars().any(|c| c.is_control()) {
        return Err(Error::new(
            ErrorCode::InvalidArgument,
            "name must contain 1–256 bytes without control characters",
        ));
    }
    Ok(())
}

/// First-release nullable wire fields must be present explicitly. Serde's
/// implicit missing-Option behavior is not a version migration mechanism.
pub fn require_explicit_option<'de, D, T>(
    deserializer: D,
) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn denial_audit_marker_is_request_local_and_never_wire_controlled() {
        let plain = Error::new(ErrorCode::Forbidden, "access denied");
        let mut audited = plain.clone();
        audited.mark_denial_audit_attempted();
        assert!(audited.clone().denial_audit_attempted());
        assert_eq!(plain, audited);
        assert_eq!(format!("{plain:?}"), format!("{audited:?}"));
        let encoded = serde_json::to_value(&audited).unwrap();
        assert_eq!(
            encoded,
            serde_json::json!({"code":"FORBIDDEN","message":"access denied"})
        );
        let recovered: Error = serde_json::from_value(encoded).unwrap();
        assert!(!recovered.denial_audit_attempted());
        let injected: Error = serde_json::from_value(serde_json::json!({
            "code":"FORBIDDEN","message":"access denied","denial_audit_attempted":true
        }))
        .unwrap();
        assert!(!injected.denial_audit_attempted());
    }
    #[test]
    fn request_id_bound_counts_utf8_bytes() {
        let mut context = RequestContext::trusted("tenant", "principal", [Action::Read]);
        context.validate_request_id().unwrap();
        context.request_id = "x".repeat(MAX_REQUEST_ID_BYTES);
        context.validate_request_id().unwrap();
        context.request_id.push('x');
        let error = context.validate_request_id().unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
        // 86 three-byte characters are 258 bytes.
        context.request_id = "猫".repeat(86);
        assert!(context.validate_request_id().is_err());
    }
    #[test]
    fn error_messages_bound_utf8_and_recovered_receipt_allocations() {
        let error = Error::new(ErrorCode::SchemaViolation, "猫".repeat(400_000));
        assert_eq!(error.code, ErrorCode::SchemaViolation);
        assert!(error.message.len() <= Error::MAX_MESSAGE_BYTES);
        assert!(error.message.ends_with("..."));
        assert!(error.message.capacity() <= Error::MAX_MESSAGE_BYTES);
        let recovered: Error = serde_json::from_value(serde_json::json!({
            "code":"SCHEMA_VIOLATION", "message":"猫".repeat(400_000)
        }))
        .unwrap();
        assert_eq!(recovered, error);
        let unchanged = Error::new(ErrorCode::UnknownOutcome, "resolve operation receipt");
        assert_eq!(unchanged.message, "resolve operation receipt");
    }
    #[test]
    fn exact_number_wire_round_trip() {
        let text = r#"{"n":900719925474099312345678901234567890.123456789}"#;
        let value: Value = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_string(&value).unwrap(), text);
    }
    #[test]
    fn remote_mutation_fields_are_closed() {
        assert!(
            serde_json::from_value::<MutationBatch>(
                serde_json::json!({"read_set":[],"idempotency_key":"x","operations":[],"principal":"admin"})
            )
            .is_err()
        );
    }

    #[test]
    fn first_release_admin_nested_fields_reject_unknown_keys() {
        let definition = serde_json::json!({
            "name":"docs",
            "write_mode":"mutable",
            "retention_class":"operational",
            "schema":{"type":"object"},
            "indexes":[{"name":"amount","fields":[{"path":"/amount","kind":"number"}]}],
            "strict_read_audit":false
        });
        assert!(serde_json::from_value::<CollectionDefinition>(definition.clone()).is_ok());
        let mut changed = definition.clone();
        changed["legacy_definition"] = serde_json::json!(true);
        assert!(serde_json::from_value::<CollectionDefinition>(changed).is_err());
        let mut changed = definition.clone();
        changed["indexes"][0]["uniqe"] = serde_json::json!(true);
        assert!(serde_json::from_value::<CollectionDefinition>(changed).is_err());
        let mut changed = definition;
        changed["indexes"][0]["fields"][0]["legacy_kind"] = serde_json::json!("number");
        assert!(serde_json::from_value::<CollectionDefinition>(changed).is_err());

        let text_index = serde_json::json!({"analyzer":"unicode_v1"});
        assert!(serde_json::from_value::<TextIndex>(text_index.clone()).is_ok());
        let mut changed = text_index;
        changed["legacy_analyzer"] = serde_json::json!("unicode_v1");
        assert!(serde_json::from_value::<TextIndex>(changed).is_err());

        let policy = serde_json::json!({
            "grants":[{"principal":"owner","collection":null,"actions":["admin"]}],
            "strict_read_audit":false
        });
        assert!(serde_json::from_value::<Policy>(policy.clone()).is_ok());
        let mut changed = policy.clone();
        changed["legacy_policy"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Policy>(changed).is_err());
        let mut changed = policy;
        changed["grants"][0]["legacy_grant"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Policy>(changed).is_err());
    }

    #[test]
    fn audit_events_reject_unknown_and_missing_fields() {
        let event = serde_json::json!({
            "event_id":"event-1",
            "principal":"admin",
            "action":"write",
            "request_id":"request-1",
            "timestamp_ms":1,
            "data_revision":2,
            "outcome":"ok",
            "collection":"docs"
        });
        let decoded = serde_json::from_value::<AuditEvent>(event.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), event);
        let mut changed = event.clone();
        changed["legacy_actor"] = serde_json::json!("admin");
        assert!(serde_json::from_value::<AuditEvent>(changed.clone()).is_err());
        let bytes = serde_json::to_vec(&changed).unwrap();
        assert!(exact_json::decode_exact::<AuditEvent>(&bytes, 1 << 10, "audit event").is_err());
        for field in ["outcome", "data_revision", "collection"] {
            let mut missing = event.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<AuditEvent>(missing).is_err(),
                "{field}"
            );
        }
        // Replicated operations and resident state carry the same strict shape.
        let operation = serde_json::json!({"op":"audit","data":changed});
        assert!(serde_json::from_value::<Operation>(operation).is_err());
        let operation = serde_json::json!({"op":"maintenance_audit","data":event});
        assert!(serde_json::from_value::<Operation>(operation).is_ok());
    }

    #[test]
    fn first_release_nested_query_fields_reject_unknown_keys() {
        let query = serde_json::json!({
            "collection":"docs",
            "sort":["/amount"],
            "aggregate":{"n":{"count":"*"}},
            "search":{"index":"body","query":"foo","mode":"fuzzy","distance":1}
        });
        assert!(serde_json::from_value::<QueryRequest>(query.clone()).is_ok());
        for (path, field) in [("aggregate", Some("n")), ("search", None)] {
            let mut changed = query.clone();
            match field {
                Some(alias) => changed[path][alias]["legacy_field"] = serde_json::json!(true),
                None => changed[path]["legacy_text"] = serde_json::json!(true),
            }
            assert!(
                serde_json::from_value::<QueryRequest>(changed).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn merge_patch_follows_rfc_7396() {
        // The RFC's own test vectors, applied to object documents.
        for (target, patch, expected) in [
            (r#"{"a":"b"}"#, r#"{"a":"c"}"#, r#"{"a":"c"}"#),
            (r#"{"a":"b"}"#, r#"{"b":"c"}"#, r#"{"a":"b","b":"c"}"#),
            (r#"{"a":"b"}"#, r#"{"a":null}"#, r#"{}"#),
            (r#"{"a":"b","b":"c"}"#, r#"{"a":null}"#, r#"{"b":"c"}"#),
            (r#"{"a":["b"]}"#, r#"{"a":"c"}"#, r#"{"a":"c"}"#),
            (r#"{"a":"c"}"#, r#"{"a":["b"]}"#, r#"{"a":["b"]}"#),
            (
                r#"{"a":{"b":"c"}}"#,
                r#"{"a":{"b":"d","c":null}}"#,
                r#"{"a":{"b":"d"}}"#,
            ),
            (r#"{"a":[{"b":"c"}]}"#, r#"{"a":[1]}"#, r#"{"a":[1]}"#),
            (r#"{"e":null}"#, r#"{"a":1}"#, r#"{"e":null,"a":1}"#),
            (
                r#"{}"#,
                r#"{"a":{"bb":{"ccc":null}}}"#,
                r#"{"a":{"bb":{}}}"#,
            ),
            (
                r#"{"a":1.000000000000000000001}"#,
                r#"{"b":2}"#,
                r#"{"a":1.000000000000000000001,"b":2}"#,
            ),
        ] {
            let mut document: Value = serde_json::from_str(target).unwrap();
            apply_merge_patch(&mut document, &serde_json::from_str(patch).unwrap()).unwrap();
            assert_eq!(
                document,
                serde_json::from_str::<Value>(expected).unwrap(),
                "{patch}"
            );
        }
        let mut document = serde_json::json!({"a": 1});
        assert!(apply_merge_patch(&mut document, &serde_json::json!(["a"])).is_err());
        let mut deep = serde_json::json!({});
        for _ in 0..=MAX_MERGE_PATCH_DEPTH + 1 {
            deep = serde_json::json!({ "n": deep });
        }
        assert!(apply_merge_patch(&mut document, &deep).is_err());
        let batch = MutationBatch::with_key("p").patch("docs", "a", serde_json::json!({"x": null}));
        assert_eq!(
            serde_json::to_value(&batch).unwrap()["operations"][0],
            serde_json::json!({"op":"patch","collection":"docs","id":"a","patch":{"x":null}})
        );
        assert_eq!(batch.operations[0].target(), ("docs", "a"));
    }

    #[test]
    fn preconditions_and_batches_use_compact_json() {
        let batch = MutationBatch::with_key("order-7")
            .insert("docs", "a", serde_json::json!({"n": 1}))
            .replace("docs", "b", serde_json::json!({"n": 2}), 4)
            .delete("docs", "c");
        let encoded = serde_json::to_value(&batch).unwrap();
        assert_eq!(
            encoded,
            serde_json::json!({
                "idempotency_key": "order-7",
                "operations": [
                    {"op":"put","collection":"docs","id":"a","body":{"n":1},"expected":"absent"},
                    {"op":"put","collection":"docs","id":"b","body":{"n":2},"expected":{"version":4}},
                    {"op":"delete","collection":"docs","id":"c"}
                ]
            })
        );
        assert_eq!(
            serde_json::from_value::<MutationBatch>(encoded).unwrap(),
            batch
        );
        assert_ne!(
            MutationBatch::new().idempotency_key,
            MutationBatch::new().idempotency_key
        );
        let assertion: ReadAssertion = serde_json::from_value(serde_json::json!(
            {"kind":"document","collection":"docs","id":"a","expected":{"version":3}}
        ))
        .unwrap();
        assert_eq!(
            assertion,
            ReadAssertion::Document {
                collection: "docs".into(),
                id: "a".into(),
                expected: ReadPrecondition::Version(3),
            }
        );
        assert!(serde_json::from_value::<ReadPrecondition>(serde_json::json!("any")).is_err());
    }
}
