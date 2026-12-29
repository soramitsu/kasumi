//! Durable change feeds and verified archive contracts. All fields are v1 inputs.
use crate::{Document, Result, require};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryLimits {
    pub max_feed_events: usize,
    pub max_feed_bytes: usize,
    pub max_archive_segments: usize,
}
impl Default for HistoryLimits {
    fn default() -> Self {
        Self {
            max_feed_events: 100_000,
            max_feed_bytes: 128 << 20,
            max_archive_segments: 4096,
        }
    }
}

/// Operational documents cannot be moved out of their resident namespace.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CollectionRetentionClass {
    Operational,
    ArchivableHistory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeRecord {
    pub collection: String,
    pub id: String,
    /// Full immutable after-image, or None for a deletion.
    pub document: Option<Arc<crate::DocumentSlot>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeCommit {
    pub revision: u64,
    pub first_sequence: u64,
    pub records: Vec<ChangeRecord>,
    /// Exact canonical encoded records, excluding vector framing.
    pub record_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeFeedState {
    /// The next globally unique event sequence in this incarnation.
    pub next_sequence: u64,
    pub commits: imbl::OrdMap<u64, Arc<ChangeCommit>>,
    pub event_count: usize,
    pub encoded_commit_bytes: usize,
}
impl ChangeFeedState {
    pub fn empty() -> Self {
        Self {
            next_sequence: 1,
            commits: imbl::OrdMap::new(),
            event_count: 0,
            encoded_commit_bytes: 0,
        }
    }
    pub fn first_available_sequence(&self) -> u64 {
        self.commits
            .get_min()
            .map_or(self.next_sequence, |(sequence, _)| *sequence)
    }
}

/// A resumable position, never an authorization grant. Every field is checked
/// against current trusted request identity, collection scope and incarnation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ChangeFeedCursor {
    pub tenant: String,
    pub incarnation: String,
    pub principal: String,
    pub collections: BTreeSet<String>,
    pub after_sequence: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChangeFeedStart {
    /// From incarnation sequence one; yields RetentionGap if it has expired.
    Beginning,
    /// Establish a position at the currently committed head, returning no events.
    Now,
    After {
        cursor: ChangeFeedCursor,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadChangeFeed {
    pub collections: BTreeSet<String>,
    pub start: ChangeFeedStart,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeEvent {
    pub sequence: u64,
    pub revision: u64,
    pub ordinal: usize,
    pub commit_event_count: usize,
    pub collection: String,
    pub id: String,
    /// Owned public after-image. Internal committed records retain shared Arcs;
    /// a released page must not expose a cloneable uncharged internal handle.
    pub document: Option<Document>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChangeFeedPage {
    Events {
        revision: u64,
        first_available_sequence: u64,
        head_sequence: u64,
        events: Vec<ChangeEvent>,
        next: ChangeFeedCursor,
        caught_up: bool,
    },
    RetentionGap {
        first_available_sequence: u64,
        head_sequence: u64,
        requested_after_sequence: u64,
    },
}

pub const MAX_ARCHIVE_CHUNK_BYTES: usize = 8 << 20;
pub const MAX_ARCHIVE_CHUNKS: usize = 4096;
pub const MAX_ARCHIVE_MANIFEST_BYTES: usize = 4 << 20;
pub const MAX_ARCHIVE_DOCUMENTS: usize = 100_000;
pub const MAX_ARCHIVE_SOURCE_BYTES: usize = 64 << 20;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ArchivedDocument {
    pub version: u64,
    pub archive_id: String,
    pub chunk_index: usize,
    pub document_sha256: String,
    pub document_bytes: usize,
    /// Exact declared structured index fields preserve uniqueness and candidate
    /// planning without retaining the rest of an archived document body.
    pub indexed_fields: std::collections::BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ArchiveChunkDescriptor {
    pub object_id: String,
    pub ciphertext_sha256: String,
    pub plaintext_sha256: String,
    pub plaintext_bytes: usize,
    pub document_count: usize,
    pub first_id: String,
    pub last_id: String,
}

/// This is a subset of logical history and is never a full database backup.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HistoryArchiveManifest {
    pub kind: HistoryArchiveKind,
    pub archive_id: String,
    pub tenant: String,
    pub source_incarnation: String,
    pub collection: String,
    pub cutoff_revision: u64,
    pub destination: String,
    pub document_count: usize,
    pub chunks: Vec<ArchiveChunkDescriptor>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HistoryArchiveKind {
    HistorySubset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryArchiveChunk {
    pub kind: HistoryArchiveKind,
    pub archive_id: String,
    pub source_incarnation: String,
    pub collection: String,
    pub index: usize,
    pub documents: Vec<Arc<Document>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchiveHistory {
    pub archive_id: String,
    pub collection: String,
    pub cutoff_revision: u64,
    /// An operator-installed destination alias, never a caller-supplied URL.
    pub destination: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishHistoryArchive {
    pub manifest: HistoryArchiveManifest,
    pub manifest_object_id: String,
    pub manifest_ciphertext_sha256: String,
    pub expected_policy_epoch: u64,
    /// Fence the current selection at publication without changing immutable object bytes.
    pub expected_schema_epoch: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RetainedHistoryArchive {
    /// Current operator binding, distinct from immutable source provenance.
    pub storage_destination: String,
    /// Full-backup copies remain in their completed immutable session namespace.
    #[serde(deserialize_with = "crate::require_explicit_option")]
    pub storage_backup_session: Option<uuid::Uuid>,
    pub manifest: HistoryArchiveManifest,
    pub manifest_object_id: String,
    pub manifest_ciphertext_sha256: String,
    pub published_revision: u64,
}

pub(crate) fn is_lower_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether `value` is a SHA-256 digest in its canonical form, 64 lowercase hex digits.
pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && is_lower_hex(value)
}

pub fn validate_sha256(value: &str) -> Result<()> {
    require(is_sha256_hex(value), "invalid SHA-256 digest")
}

#[cfg(test)]
mod archive_wire_tests {
    use super::*;

    #[test]
    fn digests_require_exactly_64_lowercase_hex_digits() {
        validate_sha256(&"0123456789abcdef".repeat(4)).unwrap();
        for bad in [
            "0".repeat(63),
            "0".repeat(65),
            "A".repeat(64),
            "g".repeat(64),
            "é".repeat(32),
        ] {
            assert_eq!(
                validate_sha256(&bad).unwrap_err().message,
                "invalid SHA-256 digest"
            );
        }
    }

    #[test]
    fn archive_publication_requires_current_schema_fence_outside_manifest() {
        let manifest = HistoryArchiveManifest {
            kind: HistoryArchiveKind::HistorySubset,
            archive_id: "period".into(),
            tenant: "tenant".into(),
            source_incarnation: "source".into(),
            collection: "history".into(),
            cutoff_revision: 7,
            destination: "cold".into(),
            document_count: 1,
            chunks: vec![],
        };
        let request = PublishHistoryArchive {
            manifest,
            manifest_object_id: uuid::Uuid::new_v4().to_string(),
            manifest_ciphertext_sha256: "12".repeat(32),
            expected_policy_epoch: 3,
            expected_schema_epoch: 5,
        };
        let mut wire = serde_json::to_value(&request).unwrap();
        assert!(wire["manifest"].get("source_schema_epoch").is_none());
        assert!(serde_json::from_value::<PublishHistoryArchive>(wire.clone()).is_ok());
        wire.as_object_mut()
            .unwrap()
            .remove("expected_schema_epoch");
        assert!(serde_json::from_value::<PublishHistoryArchive>(wire).is_err());
        let mut obsolete = serde_json::to_value(&request.manifest).unwrap();
        obsolete["source_schema_epoch"] = 5.into();
        assert!(serde_json::from_value::<HistoryArchiveManifest>(obsolete).is_err());
    }
}
