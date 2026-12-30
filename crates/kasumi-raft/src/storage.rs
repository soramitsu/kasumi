use crate::Entry;
use crate::command::sha256;
use crate::control::{AppliedEntryContext, HEADERS, HeaderPayload, LogHeader, RetainedSeed, SEEDS};
use crate::ensure_result as ensure;
use crate::lifetime::{StorageHandle, StorageLease, StoragePlaintext};
use crate::{
    BasicNode, RaftLimits, SnapshotBuffer, SnapshotBufferOwner, StateMachineBackend, TypeConfig,
};
use anyhow::{Context, Result};
use kasumi_store::ScratchOperationFailure;
use kasumi_store::{EncryptedSpool, SnapshotImage};
use kasumi_store::{TenantStorageSet, TenantStore, WriteOp};
use openraft::{
    EntryPayload, LogId, LogState, OptionalSend, RaftLogReader, RaftSnapshotBuilder, Snapshot,
    SnapshotMeta, StorageError, StorageIOError, StoredMembership, Vote,
    storage::{LogFlushed, RaftLogStorage, RaftStateMachine},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io::{Read, Write};
use std::{
    collections::HashMap,
    fmt::Debug,
    io,
    ops::RangeBounds,
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

#[path = "storage/original_snapshot.rs"]
mod original_snapshot;
pub(crate) mod receive;
#[path = "storage/retained_logs.rs"]
pub(crate) mod retained_logs;
mod streaming;
use retained_logs::{EntryBatches, RetainedSpan, read_header, retained_span};

const LOG: &str = "raft.log";
pub(crate) const CUSTODY_LOG: &str = "raft.custody-log";
const LOG_FORMAT: &[u8] = b"kasumi-log\x01";
const META: &str = "raft.meta";
const SNAPSHOT: &str = "raft.snapshot";
// Store records are capped at 32 MiB. Snapshots have a separate, much larger
// tenant limit and must be installed through bounded encrypted chunks.
const SNAPSHOT_CHUNK_BYTES: usize = 4 * 1024 * 1024;
// A coverage record must fit the same bounded control read on every path.
pub(crate) const MAX_SNAPSHOT_COVERAGE_BYTES: usize = 2 << 20;
// The largest purge chunk covers its first index and this many more: three
// deletes an entry and the purge cursor fit one transaction's operation bound.
// A direct purge during consensus or reopen uses it.
const PURGE_CHUNK_SPAN: u64 = 21844;
// A paced purge (a standalone group's own, after each periodic snapshot) sizes
// its chunks by time instead. Each delete looks its key up in a directory whose
// record keys are keyed hashes, so the deletes of consecutive entries land all
// over it and a cold lookup reads and digests whole pages: thousands of entries
// keep the node database's commit, and so every tenant's writes and audited
// reads, for seconds on a host without SHA instructions. A chunk aims at
// `PACED_PURGE_CHUNK_TIME` of database time, from `PACED_PURGE_MIN_ENTRIES`
// entries up. Below that a commit's fixed cost (its durable sync, the leaves it
// rewrites) dominates: smaller chunks would hardly shorten one, while each
// rewrites leaves the next rewrites again.
const PACED_PURGE_CHUNK_TIME: std::time::Duration = std::time::Duration::from_millis(25);
const PACED_PURGE_MIN_ENTRIES: u64 = 64;

fn err(error: impl std::fmt::Display) -> StorageError<u64> {
    StorageIOError::write(&io::Error::other(error.to_string())).into()
}
fn put(namespace: &str, key: &[u8], value: Vec<u8>) -> WriteOp {
    WriteOp::Put {
        namespace: namespace.into(),
        key: key.into(),
        value,
    }
}
fn delete(namespace: &str, key: Vec<u8>) -> WriteOp {
    WriteOp::Delete {
        namespace: namespace.into(),
        key,
    }
}
fn load<T: DeserializeOwned + Serialize>(
    store: &TenantStore,
    namespace: &str,
    key: &[u8],
) -> Result<Option<T>> {
    store
        .get(namespace, key)?
        .map(|bytes| {
            crate::control::decode_canonical(&bytes).context("invalid raft storage record")
        })
        .transpose()
}

/// Snapshot metadata has exactly one first-release writer encoding. Neither
/// discarded fields nor alternate JSON spellings may enter restore or cleanup.
fn load_canonical_snapshot_record<T: DeserializeOwned + Serialize>(
    store: &TenantStore,
    namespace: &str,
    key: &[u8],
) -> Result<Option<T>> {
    let Some(bytes) = store.get_bounded(namespace, key, MAX_SNAPSHOT_COVERAGE_BYTES)? else {
        return Ok(None);
    };
    decode_snapshot_record_admitted(&bytes, |_| Ok(())).map(Some)
}

pub(crate) fn decode_snapshot_record_admitted<T: DeserializeOwned + Serialize>(
    bytes: &[u8],
    before_encode: impl FnOnce(&T) -> Result<()>,
) -> Result<T> {
    let record: T = serde_json::from_slice(bytes).context("invalid raft snapshot record")?;
    before_encode(&record)?;
    ensure!(
        serde_json::to_vec(&record)? == bytes,
        "noncanonical raft snapshot record"
    );
    Ok(record)
}

/// Every production snapshot writer generates a random RFC UUID and writes its
/// lower-case hyphenated form. Parseable aliases are not persisted identities.
pub(crate) fn current_snapshot_id(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|id| {
        id.to_string() == value
            && id.get_version() == Some(uuid::Version::Random)
            && id.get_variant() == uuid::Variant::RFC4122
    })
}

/// How a run of bounded background commits (a snapshot build's pending
/// marker, chunk uploads and chunk cleanup; a journal purge's chunks) shares
/// the node database with every tenant's foreground operations. Each commit is
/// as atomic and as ordered as before; only the time between two changes.
#[derive(Clone)]
pub(crate) enum BackgroundCommits {
    /// Back to back: an open, an install or a consensus build that its group
    /// or its peers wait for.
    Direct,
    /// A standalone group's own background work. Each commit is one paced
    /// unit (`kasumi_store::NodeStore::paced_background_write`): after a
    /// commit, while foreground operations are active, the next waits
    /// `kasumi_store::FOREGROUND_SHARE` times as long as that commit took, up
    /// to `kasumi_store::MAX_PACED_DELAY`. Once the group is closing (the
    /// flag), a pause ends. Snapshot publication finishes and optional journal
    /// cleanup stops at the next committed chunk boundary.
    Paced(Arc<AtomicBool>),
}

impl BackgroundCommits {
    /// The closing flag of a group whose commits are still paced.
    fn paced(&self) -> Option<&AtomicBool> {
        match self {
            Self::Direct => None,
            Self::Paced(closing) => (!closing.load(Ordering::Acquire)).then_some(closing),
        }
    }

    /// One commit of a snapshot build, on the stream every tenant of the
    /// node database shares: concurrent builds keep to one share between
    /// them. The caller holds only its own snapshot gate.
    fn snapshot_commit(&self, store: &TenantStore, writes: &[WriteOp]) -> Result<()> {
        match self.paced() {
            Some(closing) => store
                .node_store()
                .shared_background_write(closing, || store.write_batch(writes)),
            None => store.write_batch(writes),
        }
    }

    fn closing(&self) -> bool {
        matches!(self, Self::Paced(closing) if closing.load(Ordering::Acquire))
    }

    fn check_private_capture(&self) -> Result<()> {
        if self.closing() {
            Err(PrivateCaptureStopped.into())
        } else {
            Ok(())
        }
    }

    /// Before a journal purge chunk: the pause of the purge's own stream
    /// `pace`, which the caller takes holding none of its group's gates, so
    /// that the group's appends and audited reads run meanwhile. Nothing for
    /// a direct purge or before a stream's first chunk.
    fn purge_pause(&self, store: &TenantStore, pace: &kasumi_store::BackgroundPace) {
        if let Some(closing) = self.paced() {
            store
                .node_store()
                .pause_before_background_unit(pace, closing);
        }
    }

    /// One chunk of a journal purge, on the purge's own stream `pace`: the
    /// caller holds its group's journal and control gates for exactly this
    /// chunk, which must never wait for another tenant's background work.
    fn purge_commit(
        &self,
        store: &TenantStore,
        pace: &mut kasumi_store::BackgroundPace,
        commit: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        match self.paced() {
            Some(_) => store.node_store().run_background_unit(pace, commit),
            None => commit(),
        }
    }

    /// The span (last index minus first) of a purge's next chunk, at most
    /// `limit`. A direct purge uses `limit`. A paced one starts with
    /// `PACED_PURGE_MIN_ENTRIES` entries, then fits `PACED_PURGE_CHUNK_TIME`
    /// at the rate of its last chunk (`last`: its entries and database time),
    /// at most doubling and never under `PACED_PURGE_MIN_ENTRIES`.
    fn purge_span(&self, last: Option<(u64, std::time::Duration)>, limit: u64) -> u64 {
        if matches!(self, Self::Direct) {
            return limit;
        }
        let entries = match last {
            None => PACED_PURGE_MIN_ENTRIES,
            Some((entries, held)) => {
                let fitted = if held.is_zero() {
                    u64::MAX
                } else {
                    u64::try_from(
                        u128::from(entries) * PACED_PURGE_CHUNK_TIME.as_nanos() / held.as_nanos(),
                    )
                    .unwrap_or(u64::MAX)
                };
                fitted.clamp(
                    PACED_PURGE_MIN_ENTRIES,
                    entries.saturating_mul(2).max(PACED_PURGE_MIN_ENTRIES),
                )
            }
        };
        (entries - 1).min(limit)
    }
}

/// What one chunk of a journal purge left: whether entries through the
/// purge's target remain, and how many entries it removed (none when nothing
/// was left to remove).
struct PurgeChunk {
    more: bool,
    entries: u64,
}

// Log cleanup, accepted application cursors and snapshot publication share this
// per-store gate. It is process-local ordering, never durable authority.
type ControlGateMap = Mutex<HashMap<usize, Weak<Mutex<()>>>>;
static CONTROL_GATES: LazyLock<ControlGateMap> = LazyLock::new(|| Mutex::new(HashMap::new()));
pub(crate) fn control_gate(custody: &kasumi_store::CustodyStore) -> Result<Arc<Mutex<()>>> {
    let mut gates = CONTROL_GATES
        .lock()
        .map_err(|_| anyhow::anyhow!("control gate registry poisoned"))?;
    gates.retain(|_, gate| gate.strong_count() > 0);
    let key = Arc::as_ptr(custody.store()) as usize;
    if let Some(gate) = gates.get(&key).and_then(Weak::upgrade) {
        return Ok(gate);
    }
    let gate = Arc::new(Mutex::new(()));
    gates.insert(key, Arc::downgrade(&gate));
    Ok(gate)
}

#[derive(Clone)]
pub struct LogStore {
    store: StorageHandle<TenantStore>,
    domains: StorageHandle<crate::domains::Domains>,
    // Cloned log readers and snapshot writers can run concurrently. Every log/vote
    // mutation shares this gate, including read/modify/write deletion operations.
    io_gate: Arc<tokio::sync::Mutex<()>>,
    control_gate: Arc<Mutex<()>>,
    // Only the two retained endpoints are resident. Authenticated headers remain
    // authoritative; requested IDs are loaded by exact index from disk.
    retained: Arc<Mutex<Option<RetainedSpan>>>,
}

impl LogStore {
    pub async fn open(domains: Arc<TenantStorageSet>, node_id: u64) -> Result<Self> {
        Self::open_inner(
            Arc::new(crate::domains::Domains::Serving(domains)),
            node_id,
            None,
        )
        .await
    }

    pub(crate) async fn open_tracked(
        domains: Arc<TenantStorageSet>,
        node_id: u64,
        lease: Arc<StorageLease>,
    ) -> Result<Self> {
        Self::open_inner(
            Arc::new(crate::domains::Domains::Serving(domains)),
            node_id,
            Some(lease),
        )
        .await
    }

    pub(crate) async fn open_custody(
        custody: Arc<kasumi_store::CustodyStore>,
        node_id: u64,
        lease: Arc<StorageLease>,
    ) -> Result<Self> {
        Self::open_inner(
            Arc::new(crate::domains::Domains::Custody(custody)),
            node_id,
            Some(lease),
        )
        .await
    }

    async fn open_inner(
        domains: Arc<crate::domains::Domains>,
        node_id: u64,
        lease: Option<Arc<StorageLease>>,
    ) -> Result<Self> {
        let control_gate = control_gate(domains.custody())?;
        let store = StorageHandle::new(domains.custody().store().clone(), lease.clone());
        let domains = StorageHandle::new(domains, lease);
        let captured = store.clone();
        let retained = tokio::task::spawn_blocking(move || -> Result<Option<RetainedSpan>> {
            let saved = load::<u64>(&captured, META, b"node_id")?
                .context("persisted raft node identity is missing")?;
            ensure!(
                saved == node_id,
                "persisted raft node identity differs from configuration"
            );
            // HMAC order is unrelated to log order. Fold authenticated unique
            // keys into a checked span without collecting or sorting headers.
            retained_span(&captured)
        })
        .await??;
        Ok(Self {
            store,
            domains,
            io_gate: Arc::new(tokio::sync::Mutex::new(())),
            control_gate,
            retained: Arc::new(Mutex::new(retained)),
        })
    }

    async fn read<T: Send + 'static>(
        &self,
        f: impl FnOnce(&StorageHandle<TenantStore>) -> Result<T> + Send + 'static,
    ) -> Result<T, StorageError<u64>> {
        self.mutate(f).await
    }

    async fn mutate<T: Send + 'static>(
        &self,
        f: impl FnOnce(&StorageHandle<TenantStore>) -> Result<T> + Send + 'static,
    ) -> Result<T, StorageError<u64>> {
        self.mutate_original(f).await.map_err(err)
    }

    // The same ordered mutation, returning its original error so a standalone
    // caller can tell a proven capacity refusal from a storage failure.
    async fn mutate_original<T: Send + 'static>(
        &self,
        f: impl FnOnce(&StorageHandle<TenantStore>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let gate = self.io_gate.clone().lock_owned().await;
        let store = self.store.clone();
        let control = self.control_gate.clone();
        tokio::task::spawn_blocking(move || {
            // Keep ordering even when the awaiting future is cancelled: blocking
            // persistence must finish before the next mutation acquires this gate.
            let _gate = gate;
            let _control = control
                .lock()
                .map_err(|_| anyhow::anyhow!("control publication lock poisoned"))?;
            f(&store)
        })
        .await?
    }

    pub(crate) async fn validate_local_membership(&self, id: u64) -> Result<(), StorageError<u64>> {
        let retained = self.retained.clone();
        self.read(move |store| {
            let span = *retained
                .lock()
                .map_err(|_| anyhow::anyhow!("retained span lock poisoned"))?;
            if let Some(span) = span {
                for index in span.first.index..=span.last.index {
                    let header = read_header(store, index)?;
                    span.check_endpoint(header.log_id)?;
                    if let HeaderPayload::Membership(membership) = &header.payload {
                        crate::local::check_membership(membership, id)?;
                    }
                }
            }
            Ok(())
        })
        .await
    }

    /// Whether this log belongs to a serving domain pair.
    pub(crate) fn serving(&self) -> bool {
        self.domains.serving().is_some()
    }

    pub(crate) async fn bind_group(&self, group: String) -> Result<(), StorageError<u64>> {
        self.mutate(move |store| {
            let saved = load::<String>(store, META, b"group")?
                .context("persisted raft group identity is missing")?;
            ensure!(
                saved == group,
                "persisted raft group identity differs from configuration"
            );
            Ok(())
        })
        .await
    }
}

pub(crate) fn encode_entry(entry: &Entry<TypeConfig>) -> Result<Vec<u8>> {
    // Leave space for the log ID, tags, length and trailing initialization
    // field so an ordinary command needs only the final journal allocation.
    // This is a capacity hint, never a wire limit or an admission quote.
    let payload = match &entry.payload {
        EntryPayload::Normal(command) => command.bytes().len(),
        _ => 0,
    };
    let mut bytes = Vec::with_capacity(LOG_FORMAT.len() + 64 + payload);
    bytes.extend_from_slice(LOG_FORMAT);
    Ok(postcard::to_extend(entry, bytes)?)
}

// Generated consensus metadata and admitted stored records have distinct
// ownership. Borrow either encoding while retaining its original backing.
enum EncodedLogEntry {
    Generated(Vec<u8>),
    Stored(StoragePlaintext),
}
impl std::ops::Deref for EncodedLogEntry {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Self::Generated(bytes) => bytes,
            Self::Stored(bytes) => bytes.as_bytes(),
        }
    }
}

fn decode_entry(bytes: &[u8]) -> Result<Entry<TypeConfig>> {
    let bytes = bytes
        .strip_prefix(LOG_FORMAT)
        .context("unknown raft log record format")?;
    postcard::from_bytes(bytes).context("invalid binary raft log entry")
}

impl LogStore {
    async fn read_entries(
        &self,
        bounds: (std::ops::Bound<u64>, std::ops::Bound<u64>),
        mut batch: Option<retained_logs::ReadBatch>,
    ) -> Result<Vec<Entry<TypeConfig>>, StorageError<u64>> {
        let retained = self.retained.clone();
        let domains = self.domains.clone();
        self.mutate_original(move |store| {
            let unavailable = || {
                let std::ops::Bound::Included(start) = bounds.0 else {
                    unreachable!("limited reads have an inclusive start")
                };
                anyhow::Error::new(openraft::DefensiveError::new(
                    openraft::ErrorSubject::Logs,
                    openraft::Violation::<u64>::LogReadPrefixUnavailable { start },
                ))
            };
            let span = *retained
                .lock()
                .map_err(|_| anyhow::anyhow!("raft retained span lock poisoned"))?;
            let Some(range) = span.and_then(|span| span.intersect(bounds)) else {
                if batch.is_some() {
                    return Err(unavailable());
                }
                return Ok(Vec::new());
            };
            if batch.is_some() && bounds.0 != std::ops::Bound::Included(*range.start()) {
                return Err(unavailable());
            }
            // Exact reads retain the complete requested EntryVec. Limited reads
            // retain one prefix, plus at most one authenticated encoded candidate
            // before deciding whether its decoded entry belongs in this batch.
            let mut entries = Vec::new();
            for index in range {
                if batch.as_ref().is_some_and(retained_logs::ReadBatch::full) {
                    break;
                }
                let header = read_header(store, index)?;
                if let Some(span) = span {
                    span.check_endpoint(header.log_id)?;
                }
                let metadata = match &header.payload {
                    HeaderPayload::Blank => Some(Entry {
                        initialization: None,
                        log_id: header.log_id,
                        payload: EntryPayload::Blank,
                    }),
                    HeaderPayload::Membership(membership) => Some(Entry {
                        initialization: header.initialization.clone(),
                        log_id: header.log_id,
                        payload: EntryPayload::Membership(membership.clone()),
                    }),
                    _ => None,
                };
                // Only the inspected ordinary Application producer receives a
                // replay loan. No semantic/metadata/retirement fallback is certified.
                if matches!(header.payload, HeaderPayload::Application { .. }) {
                    let encoded = domains
                        .application_get_retained(LOG, &index.to_be_bytes())?
                        .context("missing application raft body")?;
                    if let Some(batch) = &mut batch
                        && !batch.admit(encoded.as_bytes().len())?
                    {
                        break;
                    }
                    let entry =
                        crate::replay_input::decode_application_entry(&encoded, LOG_FORMAT)?;
                    header.check_entry(&entry, encoded.as_bytes())?;
                    entries.push(entry);
                    continue;
                }
                let encoded = match &metadata {
                    Some(entry) => EncodedLogEntry::Generated(encode_entry(entry)?),
                    None if matches!(header.payload, HeaderPayload::Custody { .. }) => store
                        .get(CUSTODY_LOG, &index.to_be_bytes())?
                        .map(EncodedLogEntry::Stored)
                        .context("missing closed custody raft body")?,
                    None => domains
                        .application_get(LOG, &index.to_be_bytes())?
                        .map(EncodedLogEntry::Stored)
                        .context("missing application raft body")?,
                };
                if let Some(batch) = &mut batch
                    && !batch.admit(encoded.len())?
                {
                    break;
                }
                let entry = match metadata {
                    Some(entry) => entry,
                    None => decode_entry(&encoded)?,
                };
                header.check_entry(&entry, &encoded)?;
                entries.push(entry);
            }
            Ok(entries)
        })
        .await
        .map_err(
            |error| match error.downcast::<openraft::DefensiveError<u64>>() {
                Ok(error) => error.into(),
                Err(error) => err(error),
            },
        )
    }
}

impl RaftLogReader<TypeConfig> for LogStore {
    async fn try_get_log_entries<RB: RangeBounds<u64> + Clone + Debug + OptionalSend>(
        &mut self,
        range: RB,
    ) -> Result<Vec<Entry<TypeConfig>>, StorageError<u64>> {
        self.read_entries(
            (range.start_bound().cloned(), range.end_bound().cloned()),
            None,
        )
        .await
    }

    async fn limited_get_log_entries(
        &mut self,
        start: u64,
        end: u64,
    ) -> Result<Vec<Entry<TypeConfig>>, StorageError<u64>> {
        if start >= end {
            return Ok(Vec::new());
        }
        self.read_entries(
            (
                std::ops::Bound::Included(start),
                std::ops::Bound::Excluded(end),
            ),
            Some(retained_logs::ReadBatch::default()),
        )
        .await
    }
}

/// Opt-in observation of the actual vote write; no error text or storage name.
/// Queue time includes the original I/O gate, blocking dispatch and control gate.
#[cfg(any(test, feature = "test-utils"))]
#[derive(Clone, Copy)]
struct VoteSaveObservation {
    started: std::time::Instant,
    owner: usize,
    term: u64,
    leader: u64,
}
#[cfg(any(test, feature = "test-utils"))]
impl VoteSaveObservation {
    fn start(store: &TenantStore, vote: &Vote<u64>) -> Option<Self> {
        if std::env::var_os("KASUMI_TEST_REPLICA_TRACE").as_deref()
            != Some(std::ffi::OsStr::new("1"))
        {
            return None;
        }
        let trace = Self {
            started: std::time::Instant::now(),
            // Process-local correlation only, never a protocol/storage identity.
            owner: store as *const TenantStore as usize,
            term: vote.leader_id.term,
            leader: vote.leader_id.node_id,
        };
        Self::emit(Some(trace), "submitted", None);
        Some(trace)
    }
    fn emit(trace: Option<Self>, phase: &'static str, succeeded: Option<bool>) {
        let Some(trace) = trace else {
            return;
        };
        // Ignore diagnostic-output failure; persistence retains its exact result.
        let _ = writeln!(
            std::io::stderr().lock(),
            "raft_vote_save phase={phase} owner={} term={} leader={} elapsed_ms={} succeeded={succeeded:?}",
            trace.owner,
            trace.term,
            trace.leader,
            trace.started.elapsed().as_millis(),
        );
    }
}

/// One standalone journal append: its entry and commit cursor in one durable
/// batch, or a proof that nothing reached the journal.
pub(crate) enum LocalAppend {
    Committed,
    /// Capacity was refused before the batch, or the batch itself was refused
    /// with no effect. The retained span and the commit cursor are unchanged.
    Refused,
}

impl LogStore {
    pub(crate) async fn append_local(
        &mut self,
        entry: Entry<TypeConfig>,
    ) -> Result<LocalAppend, StorageError<u64>> {
        match self.append_original([entry], true).await {
            Ok(()) => Ok(LocalAppend::Committed),
            Err(error) => crate::capacity_refusal::take(error)
                .map(|()| LocalAppend::Refused)
                .inspect_err(|error| {
                    crate::write_diagnostics::local_operation("journal_append", error)
                })
                .map_err(err),
        }
    }

    async fn append_entries<I>(
        &mut self,
        entries: I,
        commit_local: bool,
    ) -> Result<(), StorageError<u64>>
    where
        I: IntoIterator<Item = Entry<TypeConfig>> + OptionalSend,
        I::IntoIter: OptionalSend,
    {
        self.append_original(entries, commit_local)
            .await
            .map_err(err)
    }

    async fn append_original<I>(&mut self, entries: I, commit_local: bool) -> Result<()>
    where
        I: IntoIterator<Item = Entry<TypeConfig>> + OptionalSend,
        I::IntoIter: OptionalSend,
    {
        let entries = entries.into_iter().collect::<Vec<_>>();
        if commit_local {
            ensure!(entries.len() == 1, "local append requires one entry");
        }
        let writes = self.entry_writes(&entries)?;
        let retained = self.retained.clone();
        let domains = self.domains.clone();
        self.mutate_original(move |store| {
            check_append(store, &domains, &entries, commit_local)?;
            let mut retained = retained
                .lock()
                .map_err(|_| anyhow::anyhow!("raft retained span lock poisoned"))?;
            let mut batches = EntryBatches::new(*retained, &entries)?;
            // Commit the overlap/suffix forward, then a prepended prefix
            // backward. Every durable chunk remains contiguous after crash,
            // including physical logs repopulated below a snapshot.
            while let Some(range) = batches.next_range(&writes)? {
                let mut data = Vec::new();
                let mut control = Vec::new();
                for (application, custody) in &writes[range.clone()] {
                    data.extend(application.iter().cloned());
                    control.extend(custody.iter().cloned());
                }
                let next = RetainedSpan::including(*retained, &entries[range])?;
                if commit_local {
                    // The local WAL entry and commit cursor share the same
                    // durable transaction. There is no quorum to wait for.
                    control.push(committed_write(entries[0].log_id)?);
                }
                domains.write_batch(&data, &control)?;
                *retained = Some(next);
            }
            Ok(())
        })
        .await
    }

    // Each entry's journal record: its application-domain body write and its
    // header, seed and custody-log writes. Nothing is written here.
    fn entry_writes(&self, entries: &[Entry<TypeConfig>]) -> Result<Vec<EntryWrites>> {
        for entry in entries {
            if let EntryPayload::Normal(crate::RaftCommand::Application(input)) = &entry.payload {
                input.bind_input(entry.log_id)?;
            }
        }
        let bootstrap_sha256 = load::<String>(&self.store, META, b"application_bootstrap_sha256")?;
        let storage_binding_sha256 = self.domains.custody().binding().digest()?;
        entries
            .iter()
            .map(|entry| {
                crate::initialization_association::validate_entry(self.domains.custody(), entry)?;
                let encoded = encode_entry(entry)?;
                let (header, seed) = LogHeader::build(entry, &encoded)?;
                header.validate()?;
                let key = entry.log_id.index.to_be_bytes();
                let closed = matches!(header.payload, HeaderPayload::Custody { .. });
                let mut control = vec![put(HEADERS, &key, serde_json::to_vec(&header)?)];
                if let Some(seed) = seed {
                    control.push(put(
                        SEEDS,
                        &key,
                        serde_json::to_vec(&RetainedSeed {
                            header,
                            seed,
                            bootstrap_sha256: bootstrap_sha256
                                .clone()
                                .context("retirement seed lacks installed application bootstrap")?,
                            storage_binding_sha256: storage_binding_sha256.clone(),
                        })?,
                    ));
                } else {
                    control.push(delete(SEEDS, key.to_vec()));
                }
                let application = if closed {
                    control.push(put(CUSTODY_LOG, &key, encoded));
                    self.domains.serving().map(|_| delete(LOG, key.to_vec()))
                } else {
                    control.push(delete(CUSTODY_LOG, key.to_vec()));
                    if self.domains.serving().is_some() {
                        Some(put(LOG, &key, encoded))
                    } else {
                        ensure!(
                            !matches!(entry.payload, EntryPayload::Normal(_)),
                            "payload log append forbidden in retired custody"
                        );
                        None
                    }
                };
                Ok((application, control))
            })
            .collect()
    }

    /// Validate consecutive standalone entries and build their journal
    /// records, which the entries' one publication then commits with the
    /// committed cursor at the last of them. Nothing is written here. The
    /// returned owner holds this log's I/O gate, so no purge, truncation,
    /// read or other append runs until it is dropped, and the retained span
    /// changes only through [`Self::install_local_append`].
    pub(crate) async fn prepare_local_append(
        &self,
        entries: &[Entry<TypeConfig>],
    ) -> Result<PreparedLocalAppend> {
        let count = entries.len();
        ensure!(count > 0, "standalone append has no entry");
        let entries = entries.to_vec();
        let writes = self.entry_writes(&entries)?;
        let gate = self.io_gate.clone().lock_owned().await;
        let store = self.store.clone();
        let domains = self.domains.clone();
        let retained = self.retained.clone();
        let control = self.control_gate.clone();
        tokio::task::spawn_blocking(move || {
            let _control = control
                .lock()
                .map_err(|_| anyhow::anyhow!("control publication lock poisoned"))?;
            check_append(&store, &domains, &entries, true)?;
            let previous = *retained
                .lock()
                .map_err(|_| anyhow::anyhow!("raft retained span lock poisoned"))?;
            let mut batches = EntryBatches::new(previous, &entries)?;
            ensure!(
                batches.next_range(&writes)? == Some(0..count)
                    && batches.next_range(&writes)?.is_none()
                    && previous.is_none_or(|span| {
                        span.last.index.checked_add(1) == Some(entries[0].log_id.index)
                    }),
                "standalone append must extend the retained journal"
            );
            let next = RetainedSpan::including(previous, &entries)?;
            let mut application = Vec::with_capacity(count);
            let mut custody = Vec::new();
            for (data, control) in writes {
                application.extend(data);
                custody.extend(control);
            }
            custody.push(committed_write(next.last)?);
            Ok(PreparedLocalAppend {
                application,
                custody,
                next,
                previous,
                _gate: gate,
            })
        })
        .await?
    }

    /// Publish the span of an entry whose journal record committed with its
    /// publication. The same I/O gate has been held since it was prepared.
    pub(crate) fn install_local_append(&self, prepared: PreparedLocalAppend) -> Result<()> {
        let mut retained = self
            .retained
            .lock()
            .map_err(|_| anyhow::anyhow!("raft retained span lock poisoned"))?;
        ensure!(
            *retained == prepared.previous,
            "raft retained span changed during a standalone append"
        );
        *retained = Some(prepared.next);
        Ok(())
    }
}

type EntryWrites = (Option<WriteOp>, Vec<WriteOp>);

fn committed_write(id: LogId<u64>) -> Result<WriteOp> {
    Ok(put(META, b"committed", serde_json::to_vec(&Some(id))?))
}

// Under the I/O and control gates, before any of the entries' writes.
fn check_append(
    store: &TenantStore,
    domains: &crate::domains::Domains,
    entries: &[Entry<TypeConfig>],
    commit_local: bool,
) -> Result<()> {
    // OpenRaft may repopulate physical logs beneath a snapshot.
    // That does not change the separately committed snapshot. Only
    // an exact accepted retirement identity is immutable here.
    if let Some(boundary) = crate::control::retired_boundary(domains.custody())? {
        for entry in entries {
            if entry.log_id.index > boundary.position.log_id.index
                && let EntryPayload::Normal(command) = &entry.payload
            {
                ensure!(
                    command.custody_command()?.is_some(),
                    "application log entry after permanent retirement"
                );
            }
        }
        for entry in entries
            .iter()
            .filter(|entry| entry.log_id.index == boundary.position.log_id.index)
        {
            let retained: RetainedSeed = load(store, SEEDS, &entry.log_id.index.to_be_bytes())?
                .context("accepted retirement seed absent")?;
            retained.header.check_entry(entry, &encode_entry(entry)?)?;
        }
    }
    if commit_local {
        let previous = load::<Option<LogId<u64>>>(store, META, b"committed")?.flatten();
        ensure!(
            Some(entries[0].log_id) > previous,
            "local committed cursor must advance"
        );
    }
    Ok(())
}

/// Standalone entries' journal records, prepared for their publication to
/// commit, with the log's I/O gate held until it is installed or dropped.
pub(crate) struct PreparedLocalAppend {
    pub(crate) application: Vec<WriteOp>,
    pub(crate) custody: Vec<WriteOp>,
    next: RetainedSpan,
    previous: Option<RetainedSpan>,
    _gate: tokio::sync::OwnedMutexGuard<()>,
}

impl RaftLogStorage<TypeConfig> for LogStore {
    type LogReader = Self;

    async fn get_log_state(&mut self) -> Result<LogState<TypeConfig>, StorageError<u64>> {
        let retained = self.retained.clone();
        self.read(move |store| {
            let last_purged_log_id = load(store, META, b"purged")?;
            let last_log_id = retained
                .lock()
                .map_err(|_| anyhow::anyhow!("raft retained span lock poisoned"))?
                .map(|span| span.last)
                .or(last_purged_log_id);
            Ok(LogState {
                last_purged_log_id,
                last_log_id,
            })
        })
        .await
    }

    async fn get_log_reader(&mut self) -> Self {
        self.clone()
    }

    async fn save_vote(&mut self, vote: &Vote<u64>) -> Result<(), StorageError<u64>> {
        let bytes = serde_json::to_vec(vote).map_err(err)?;
        #[cfg(any(test, feature = "test-utils"))]
        let trace = VoteSaveObservation::start(&self.store, vote);
        let result = self
            .mutate(move |store| {
                #[cfg(any(test, feature = "test-utils"))]
                VoteSaveObservation::emit(trace, "write_entered", None);
                let result = store.write_batch(&[put(META, b"vote", bytes)]);
                #[cfg(any(test, feature = "test-utils"))]
                VoteSaveObservation::emit(trace, "write_returned", Some(result.is_ok()));
                result
            })
            .await;
        #[cfg(any(test, feature = "test-utils"))]
        VoteSaveObservation::emit(trace, "wait_returned", Some(result.is_ok()));
        result
    }

    async fn read_vote(&mut self) -> Result<Option<Vote<u64>>, StorageError<u64>> {
        self.read(|store| load(store, META, b"vote")).await
    }

    async fn save_committed(
        &mut self,
        committed: Option<LogId<u64>>,
    ) -> Result<(), StorageError<u64>> {
        let bytes = serde_json::to_vec(&committed).map_err(err)?;
        self.mutate(move |store| {
            let previous = load::<Option<LogId<u64>>>(store, META, b"committed")?.flatten();
            ensure!(
                committed >= previous,
                "committed source position cannot regress"
            );
            if let Some(id) = committed {
                let active = load::<LogHeader>(store, HEADERS, &id.index.to_be_bytes())?;
                let covered = load::<LogId<u64>>(store, META, b"purged")?;
                ensure!(
                    active.is_some_and(|header| header.log_id == id) || covered == Some(id),
                    "commit position lacks exact source log coverage"
                );
            }
            store.write_batch(&[put(META, b"committed", bytes)])
        })
        .await
    }

    async fn read_committed(&mut self) -> Result<Option<LogId<u64>>, StorageError<u64>> {
        self.read(|store| Ok(load::<Option<LogId<u64>>>(store, META, b"committed")?.flatten()))
            .await
    }

    async fn append<I>(
        &mut self,
        entries: I,
        callback: LogFlushed<TypeConfig>,
    ) -> Result<(), StorageError<u64>>
    where
        I: IntoIterator<Item = Entry<TypeConfig>> + OptionalSend,
        I::IntoIter: OptionalSend,
    {
        let result = self.append_entries(entries, false).await;
        // Completion is sent only after the transactional store's durable commit.
        callback.log_io_completed(
            result
                .as_ref()
                .map(|_| ())
                .map_err(|error| io::Error::other(error.to_string())),
        );
        result
    }

    async fn truncate(&mut self, log_id: LogId<u64>) -> Result<(), StorageError<u64>> {
        let retained = self.retained.clone();
        let domains = self.domains.clone();
        self.mutate(move |store| {
            let mut retained = retained
                .lock()
                .map_err(|_| anyhow::anyhow!("raft retained span lock poisoned"))?;
            if let Some(committed) =
                load::<Option<LogId<u64>>>(store, META, b"committed")?.flatten()
            {
                ensure!(
                    log_id.index > committed.index,
                    "cannot truncate committed source log"
                );
            }
            let protected = crate::control::retired_boundary(domains.custody())?
                .map(|boundary| boundary.position.log_id.index);
            while let Some(span) = *retained {
                if span.last.index < log_id.index {
                    break;
                }
                let end = span.last.index;
                let start = end
                    .saturating_sub(16383)
                    .max(log_id.index)
                    .max(span.first.index);
                // Observe the exact new endpoint before publishing any deletion.
                let next = if start == span.first.index {
                    None
                } else {
                    Some(RetainedSpan {
                        first: span.first,
                        last: read_header(store, start - 1)?.log_id,
                    })
                };
                let writes = if domains.serving().is_some() {
                    (start..=end)
                        .rev()
                        .map(|index| delete(LOG, index.to_be_bytes().to_vec()))
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                let control = (start..=end)
                    .rev()
                    .flat_map(|index| {
                        [
                            delete(HEADERS, index.to_be_bytes().to_vec()),
                            delete(CUSTODY_LOG, index.to_be_bytes().to_vec()),
                        ]
                        .into_iter()
                        .chain(
                            (Some(index) != protected)
                                .then(|| delete(SEEDS, index.to_be_bytes().to_vec())),
                        )
                    })
                    .collect::<Vec<_>>();
                domains.write_batch(&writes, &control)?;
                *retained = next;
            }
            Ok(())
        })
        .await
    }

    async fn purge(&mut self, log_id: LogId<u64>) -> Result<(), StorageError<u64>> {
        self.purge_original(log_id, BackgroundCommits::Direct, PURGE_CHUNK_SPAN)
            .await
            .map(|_| ())
            .map_err(err)
    }
}

impl LogStore {
    /// Purge the standalone journal through a published snapshot. `false`
    /// means closure or a capacity refusal stopped it after zero or more whole chunks,
    /// each committed with its purge cursor: every remaining entry stays
    /// retained for a later snapshot to purge. Its chunks are sized by time
    /// and, between two of them, it yields to foreground operations
    /// (`BackgroundCommits::Paced`). Closure leaves the published snapshot and
    /// remaining journal in a recoverable state. It holds this
    /// group's journal and control gates for one chunk at a time and pauses
    /// without them, so an append or audited read of this group waits for at
    /// most one chunk, and every other tenant's commit for at most one chunk
    /// commit.
    pub(crate) async fn purge_local(
        &mut self,
        log_id: LogId<u64>,
        closing: &Arc<AtomicBool>,
    ) -> Result<bool, StorageError<u64>> {
        match self
            .purge_original(
                log_id,
                BackgroundCommits::Paced(closing.clone()),
                PURGE_CHUNK_SPAN,
            )
            .await
        {
            Ok(completed) => Ok(completed),
            Err(error) => crate::capacity_refusal::take(error)
                .map(|()| false)
                .inspect_err(|error| {
                    crate::write_diagnostics::local_operation("snapshot_purge", error)
                })
                .map_err(err),
        }
    }

    // `chunk_span` is `PURGE_CHUNK_SPAN` outside tests: the largest chunk.
    //
    // Each chunk runs under this log's I/O and control gates by itself
    // (`mutate_original`), exactly as the whole purge used to: the custody
    // checks, its fixed-size prefix and that prefix's purge cursor in one
    // commit, then the retained span. Between chunks the gates are free, so
    // appends interleave; every state between two chunks is one a crash after
    // a chunk leaves, which open already recovers.
    async fn purge_original(
        &self,
        log_id: LogId<u64>,
        commits: BackgroundCommits,
        chunk_span: u64,
    ) -> Result<bool> {
        let mut pace = kasumi_store::BackgroundPace::default();
        let mut last = None;
        loop {
            if commits.closing() {
                return Ok(false);
            }
            let span = commits.purge_span(last, chunk_span);
            if last.is_some() && commits.paced().is_some() {
                let (store, paced) = (self.store.clone(), commits.clone());
                pace = tokio::task::spawn_blocking(move || {
                    paced.purge_pause(&store, &pace);
                    pace
                })
                .await?;
            }
            let retained = self.retained.clone();
            let domains = self.domains.clone();
            let chunk_commits = commits.clone();
            let (chunk, returned) = self
                .mutate_original(move |store| {
                    // Recheck after acquiring the journal gates. A caller may
                    // close while a foreground writer or paced delay owns them.
                    if chunk_commits.closing() {
                        return Ok((None, pace));
                    }
                    let mut pace = pace;
                    let mut retained = retained
                        .lock()
                        .map_err(|_| anyhow::anyhow!("raft retained span lock poisoned"))?;
                    let first =
                        crate::control::first_applied_membership(domains.custody().store())?;
                    crate::control::local_first_association_write(
                        domains.custody(),
                        first.as_ref(),
                        None,
                    )?;
                    crate::initialization_association::load_state(
                        domains.custody(),
                        first.as_ref(),
                    )?;
                    let retired = crate::control::retired_boundary(domains.custody())?.is_some();
                    let Some(span_now) = retained.filter(|span| span.first.index <= log_id.index)
                    else {
                        // Nothing retained through the target: only the cursor moves.
                        store.write_batch(&[put(META, b"purged", serde_json::to_vec(&log_id)?)])?;
                        return Ok((
                            Some(PurgeChunk {
                                more: false,
                                entries: 0,
                            }),
                            pace,
                        ));
                    };
                    let start = span_now.first.index;
                    let end = start
                        .saturating_add(span)
                        .min(log_id.index)
                        .min(span_now.last.index);
                    let purged = read_header(store, end)?.log_id;
                    span_now.check_endpoint(purged)?;
                    let next = if end == span_now.last.index {
                        None
                    } else {
                        Some(RetainedSpan {
                            first: read_header(store, end + 1)?.log_id,
                            last: span_now.last,
                        })
                    };
                    let mut writes = (start..=end)
                        .flat_map(|index| {
                            [
                                delete(HEADERS, index.to_be_bytes().to_vec()),
                                delete(CUSTODY_LOG, index.to_be_bytes().to_vec()),
                            ]
                        })
                        .collect::<Vec<_>>();
                    writes.push(put(META, b"purged", serde_json::to_vec(&purged)?));
                    chunk_commits.purge_commit(store, &mut pace, || {
                        if retired {
                            store.write_batch(&writes)
                        } else {
                            let bodies = (start..=end)
                                .map(|index| delete(LOG, index.to_be_bytes().to_vec()))
                                .collect::<Vec<_>>();
                            domains.write_batch(&bodies, &writes)
                        }
                    })?;
                    *retained = next;
                    let more = next.is_some_and(|span| span.first.index <= log_id.index);
                    if !more && purged != log_id {
                        // The target is past the retained journal's end.
                        store.write_batch(&[put(META, b"purged", serde_json::to_vec(&log_id)?)])?;
                    }
                    Ok((
                        Some(PurgeChunk {
                            more,
                            entries: end - start + 1,
                        }),
                        pace,
                    ))
                })
                .await?;
            let Some(chunk) = chunk else { return Ok(false) };
            pace = returned;
            if !chunk.more {
                return Ok(true);
            }
            // A direct chunk is no unit: its span stays the limit.
            last = Some((chunk.entries, pace.last_unit_time().unwrap_or_default()));
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum SnapshotKind {
    Application,
    Custody,
}

#[derive(Clone)]
pub(crate) struct SnapshotEnvelope {
    pub(crate) version: u32,
    pub(crate) kind: SnapshotKind,
    pub(crate) meta: SnapshotMeta<u64, BasicNode>,
    pub(crate) backend: SnapshotImage,
    pub(crate) retirement: Option<crate::snapshot_custody::SnapshotRetirement>,
    pub(crate) first_membership: Option<crate::control::FirstAppliedMembership>,
    pub(crate) initialization_association:
        Option<crate::initialization_association::AssociationState>,
}

/// What a follower holds once a leader's application snapshot of `backend` at
/// `meta` has arrived, for a group with no retirement or first applied
/// membership. Install it through the actual `install_snapshot`.
#[cfg(any(test, feature = "test-utils"))]
pub fn received_application_snapshot_for_test(
    meta: &SnapshotMeta<u64, BasicNode>,
    backend: SnapshotImage,
    limit: u64,
    owner: &Arc<SnapshotBufferOwner>,
) -> Result<SnapshotBuffer> {
    let envelope = SnapshotEnvelope {
        version: 2,
        kind: SnapshotKind::Application,
        meta: meta.clone(),
        backend,
        retirement: None,
        first_membership: None,
        initialization_association: None,
    };
    Ok(SnapshotBuffer::from_image(envelope.encode(limit)?, owner)?)
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SnapshotManifest {
    pub(crate) version: u32,
    pub(crate) sha256: String,
    pub(crate) id: String,
    pub(crate) bytes: u64,
    pub(crate) chunks: u64,
}

fn chunk_key(manifest: &SnapshotManifest, chunk: u64) -> Vec<u8> {
    let mut key = manifest.id.as_bytes().to_vec();
    key.push(b'/');
    key.extend_from_slice(&chunk.to_be_bytes());
    key
}

fn load_manifest(store: &TenantStore, key: &[u8], limit: u64) -> Result<Option<SnapshotManifest>> {
    let manifest = load_canonical_snapshot_record::<SnapshotManifest>(store, SNAPSHOT, key)?;
    if let Some(manifest) = &manifest {
        validate_snapshot_manifest(manifest, limit)?;
    }
    Ok(manifest)
}

pub(crate) fn validate_snapshot_manifest(manifest: &SnapshotManifest, limit: u64) -> Result<()> {
    kasumi_types::validate_sha256(&manifest.sha256)?;
    ensure!(
        manifest.version == 1 && current_snapshot_id(&manifest.id),
        "invalid snapshot manifest"
    );
    ensure!(
        manifest.bytes <= limit,
        "stored snapshot exceeds byte limit"
    );
    ensure!(
        manifest.chunks == manifest.bytes.div_ceil(SNAPSHOT_CHUNK_BYTES as u64),
        "invalid snapshot chunk count"
    );
    Ok(())
}

// Pending chunks and an obsolete manifest have durable cleanup cursors. A crash
// at any chunk or manifest write leaves either the entire old snapshot or the
// entire new snapshot recoverable, with bounded cleanup on the next open/build.
fn cleanup_snapshots(store: &TenantStore, limit: u64, commits: &BackgroundCommits) -> Result<()> {
    for marker in [b"pending".as_slice(), b"obsolete".as_slice()] {
        if let Some(manifest) = load_manifest(store, marker, limit)? {
            for start in (0..manifest.chunks).step_by(1024) {
                let writes = (start..manifest.chunks.min(start + 1024))
                    .map(|chunk| delete(SNAPSHOT, chunk_key(&manifest, chunk)))
                    .collect::<Vec<_>>();
                commits.snapshot_commit(store, &writes)?;
            }
            commits.snapshot_commit(store, &[delete(SNAPSHOT, marker.to_vec())])?;
        }
    }
    Ok(())
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SnapshotCoverage {
    pub(crate) kind: SnapshotKind,
    pub(crate) manifest_id: String,
    pub(crate) snapshot_sha256: String,
    pub(crate) backend_sha256: String,
    pub(crate) meta: SnapshotMeta<u64, BasicNode>,
}

pub(crate) fn encode_snapshot_coverage(coverage: &SnapshotCoverage) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(coverage)?;
    ensure!(
        bytes.len() <= MAX_SNAPSHOT_COVERAGE_BYTES,
        "snapshot coverage exceeds byte limit"
    );
    Ok(bytes)
}

pub(crate) fn load_snapshot_coverage(store: &TenantStore) -> Result<Option<SnapshotCoverage>> {
    load_snapshot_coverage_at(&mut &*store)
}

pub(crate) fn load_snapshot_coverage_at(
    reads: &mut impl crate::control::CustodyRead,
) -> Result<Option<SnapshotCoverage>> {
    reads.with_point(
        META,
        b"snapshot_coverage",
        MAX_SNAPSHOT_COVERAGE_BYTES,
        |bytes| {
            let coverage = bytes
                .map(|bytes| decode_snapshot_record_admitted::<SnapshotCoverage>(bytes, |_| Ok(())))
                .transpose()?;
            if let Some(coverage) = &coverage {
                validate_snapshot_coverage_record(coverage)?;
            }
            Ok(coverage)
        },
    )
}

pub(crate) fn validate_snapshot_coverage_record(coverage: &SnapshotCoverage) -> Result<()> {
    ensure!(
        current_snapshot_id(&coverage.manifest_id)
            && current_snapshot_id(&coverage.meta.snapshot_id),
        "invalid snapshot coverage identity"
    );
    kasumi_types::validate_sha256(&coverage.snapshot_sha256)?;
    kasumi_types::validate_sha256(&coverage.backend_sha256)?;
    Ok(())
}

pub fn recovery_snapshot_bytes(domains: &TenantStorageSet) -> Result<u64> {
    Ok(load_manifest(
        domains.application(),
        b"current",
        RaftLimits::default().max_snapshot_bytes,
    )?
    .map_or(0, |manifest| manifest.bytes))
}

/// Load the application bytes covered by the authenticated current snapshot.
pub fn recovery_snapshot_backend(
    domains: &TenantStorageSet,
) -> Result<SnapshotImage, ScratchOperationFailure> {
    recovery_snapshot_backend_while(domains, &|| Ok(()))
}

/// Authenticate the same selected envelope under the opening operation's
/// deadline and cancellation. Both native passes can cover the entire image.
pub fn recovery_snapshot_backend_while(
    domains: &TenantStorageSet,
    check: &dyn Fn() -> Result<()>,
) -> Result<SnapshotImage, ScratchOperationFailure> {
    let limit = RaftLimits::default().max_snapshot_bytes;
    let snapshot = original_snapshot::load_while(domains, limit, check)?
        .context("recovery snapshot absent")?;
    Ok(snapshot.backend)
}

fn validate_snapshot_coverage(
    domains: &TenantStorageSet,
    snapshot: &SnapshotEnvelope,
    limit: u64,
) -> Result<()> {
    let manifest = load_manifest(domains.application(), b"current", limit)?
        .context("snapshot manifest absent")?;
    validate_selected_snapshot_coverage(domains, snapshot, &manifest)
}

fn validate_selected_snapshot_coverage(
    domains: &TenantStorageSet,
    snapshot: &SnapshotEnvelope,
    manifest: &SnapshotManifest,
) -> Result<()> {
    let coverage = load_snapshot_coverage(domains.custody().store())?
        .context("snapshot lacks independently readable control coverage")?;
    ensure!(
        coverage.kind == SnapshotKind::Application
            && snapshot.kind == SnapshotKind::Application
            && coverage.manifest_id == manifest.id
            && coverage.snapshot_sha256 == manifest.sha256
            && coverage.backend_sha256 == snapshot.backend.sha256()
            && coverage.meta == snapshot.meta,
        "snapshot/control coverage mismatch"
    );
    crate::snapshot_custody::check_published(
        domains.custody(),
        &snapshot.meta,
        &manifest.sha256,
        snapshot.retirement.as_ref(),
        snapshot.first_membership.as_ref(),
        snapshot.initialization_association.as_ref(),
    )?;
    Ok(())
}

/// A historical target read cannot treat a custody cursor as a complete
/// snapshot proof. Read the bounded published image and match its manifest,
/// control coverage, portable first fact and any snapshot applied cursor.
pub(crate) fn validate_target_history_snapshot(
    domains: &TenantStorageSet,
    first: &crate::control::FirstAppliedMembership,
    applied: &crate::control::AppliedCursor,
) -> Result<(), ScratchOperationFailure> {
    let custody = domains.custody().store();
    let limit = RaftLimits::default().max_snapshot_bytes;
    let coverage = load_snapshot_coverage(custody)?;
    let snapshot = original_snapshot::load(domains, limit)?;
    let checked = check_target_history(coverage, snapshot.as_ref(), first, applied);
    if let Some(snapshot) = snapshot {
        snapshot.backend.close()?;
    }
    checked
}

fn check_target_history(
    coverage: Option<SnapshotCoverage>,
    snapshot: Option<&SnapshotEnvelope>,
    first: &crate::control::FirstAppliedMembership,
    applied: &crate::control::AppliedCursor,
) -> Result<(), ScratchOperationFailure> {
    match (coverage, snapshot) {
        (None, None) => {
            ensure!(
                !matches!(applied, crate::control::AppliedCursor::Snapshot { .. }),
                "target snapshot applied cursor lacks published image"
            );
            Ok(())
        }
        (Some(coverage), Some(snapshot)) => {
            ensure!(
                coverage.kind == SnapshotKind::Application,
                "target history snapshot has another kind"
            );
            // original_snapshot::load checked the full manifest, backend
            // digest, membership and custody under the same control gate.
            if snapshot
                .meta
                .last_log_id
                .is_some_and(|id| id >= first.header.log_id)
            {
                ensure!(
                    snapshot.first_membership.as_ref() == Some(first),
                    "target history snapshot lost exact first membership"
                );
            }
            if let crate::control::AppliedCursor::Snapshot {
                meta,
                backend_sha256,
                snapshot_sha256,
            } = applied
            {
                ensure!(
                    meta == &coverage.meta
                        && backend_sha256 == &coverage.backend_sha256
                        && snapshot_sha256 == &coverage.snapshot_sha256,
                    "target applied snapshot differs from published coverage"
                );
            }
            Ok(())
        }
        _ => Err(anyhow::anyhow!("target snapshot manifest or control coverage absent").into()),
    }
}

struct PendingSnapshot {
    application: Vec<WriteOp>,
    coverage: SnapshotCoverage,
    coverage_bytes: Vec<u8>,
}

// Every chunk is its own commit, and `SNAPSHOT_CHUNK_BYTES` is part of the
// stored format (`validate_snapshot_manifest`, `load_snapshot`): a build
// bounds what each commit keeps the node database for only by `commits`,
// which spaces them out for foreground operations.
fn stage_snapshot(
    domains: &TenantStorageSet,
    bytes: &SnapshotImage,
    limit: u64,
    snapshot: &SnapshotEnvelope,
    commits: &BackgroundCommits,
) -> Result<PendingSnapshot> {
    let store = domains.application();
    let digest = crate::snapshot_codec::StreamDigest {
        len: bytes.len(),
        sha256: bytes.sha256().into(),
        backend_len: snapshot.backend.len(),
        backend_sha256: snapshot.backend.sha256().into(),
    };
    let (manifest, pending) = begin_staging(
        domains,
        &snapshot.meta,
        snapshot.retirement.as_ref(),
        &digest,
        limit,
        commits,
    )?;
    let mut reader = bytes.reader();
    let mut remaining = bytes.len();
    for index in 0..manifest.chunks {
        let mut chunk = vec![0; remaining.min(SNAPSHOT_CHUNK_BYTES as u64) as usize];
        reader.read_exact(&mut chunk)?;
        remaining -= chunk.len() as u64;
        commits.snapshot_commit(store, &[put(SNAPSHOT, &chunk_key(&manifest, index), chunk)])?;
    }
    Ok(pending)
}

fn begin_staging(
    domains: &TenantStorageSet,
    meta: &SnapshotMeta<u64, BasicNode>,
    retirement: Option<&crate::snapshot_custody::SnapshotRetirement>,
    digest: &crate::snapshot_codec::StreamDigest,
    limit: u64,
    commits: &BackgroundCommits,
) -> Result<(SnapshotManifest, PendingSnapshot)> {
    begin_staging_from(domains, meta, retirement, digest, limit, commits, None)
}

fn begin_staging_from(
    domains: &TenantStorageSet,
    meta: &SnapshotMeta<u64, BasicNode>,
    retirement: Option<&crate::snapshot_custody::SnapshotRetirement>,
    digest: &crate::snapshot_codec::StreamDigest,
    limit: u64,
    commits: &BackgroundCommits,
    received: Option<(&[u8], &SnapshotManifest)>,
) -> Result<(SnapshotManifest, PendingSnapshot)> {
    let store = domains.application();
    ensure!(digest.len <= limit, "snapshot exceeds byte limit");
    // All application publication paths pass through this function. Refuse a
    // deterministic projection overflow before cleanup or pending chunk writes.
    crate::snapshot_custody::preflight_projection(meta, retirement, &digest.sha256)?;
    let manifest = SnapshotManifest {
        version: 1,
        sha256: digest.sha256.clone(),
        id: received.map_or_else(
            || uuid::Uuid::new_v4().to_string(),
            |(_, input)| input.id.clone(),
        ),
        bytes: digest.len,
        chunks: digest.len.div_ceil(SNAPSHOT_CHUNK_BYTES as u64),
    };
    let coverage = SnapshotCoverage {
        kind: SnapshotKind::Application,
        manifest_id: manifest.id.clone(),
        snapshot_sha256: manifest.sha256.clone(),
        backend_sha256: digest.backend_sha256.clone(),
        meta: meta.clone(),
    };
    // Reject before cleanup or the first pending/chunk write; the prior
    // snapshot remains intact when current-format coverage is too large.
    let coverage_bytes = encode_snapshot_coverage(&coverage)?;
    if let Some((marker, input)) = received {
        ensure!(
            &manifest == input && load_manifest(store, marker, limit)?.as_ref() == Some(input),
            "received snapshot changed before staging"
        );
    }
    cleanup_snapshots(store, limit, commits)?;
    let previous = load_manifest(store, b"current", limit)?;
    let encoded = serde_json::to_vec(&manifest)?;
    let pending = put(SNAPSHOT, b"pending", encoded.clone());
    if let Some((marker, _)) = received {
        // Move the cleanup obligation with the same atomic commit. From
        // here on, only ordinary pending/current/obsolete recovery applies.
        commits.snapshot_commit(store, &[pending, delete(SNAPSHOT, marker.to_vec())])?;
    } else {
        commits.snapshot_commit(store, &[pending])?;
    }
    let mut install = vec![
        put(SNAPSHOT, b"current", encoded),
        delete(SNAPSHOT, b"pending".to_vec()),
    ];
    if let Some(previous) = previous {
        install.push(put(SNAPSHOT, b"obsolete", serde_json::to_vec(&previous)?));
    }
    Ok((
        manifest,
        PendingSnapshot {
            application: install,
            coverage,
            coverage_bytes,
        },
    ))
}

enum InstallSource {
    Received(receive::Sealed),
    Detached(SnapshotImage),
}

// The caller holds the state-machine applied lock through this exact publication.
// Chunk upload does not hold that lock, and cannot advance the durable cursor.
#[cfg(test)]
fn publish_snapshot(
    domains: &TenantStorageSet,
    pending: PendingSnapshot,
    snapshot: &SnapshotEnvelope,
    backend: Option<&dyn crate::PreparedStateMachineRestore>,
) -> Result<()> {
    publish_staged(
        domains,
        pending,
        snapshot.retirement.as_ref(),
        snapshot.first_membership.as_ref(),
        snapshot.initialization_association.as_ref(),
        backend,
    )?;
    Ok(())
}

fn publish_staged(
    domains: &TenantStorageSet,
    pending: PendingSnapshot,
    retirement: Option<&crate::snapshot_custody::SnapshotRetirement>,
    first_membership: Option<&crate::control::FirstAppliedMembership>,
    initialization_association: Option<&crate::initialization_association::AssociationState>,
    backend: Option<&dyn crate::PreparedStateMachineRestore>,
) -> Result<SnapshotCoverage> {
    let coverage = pending.coverage;
    let coverage_bytes = pending.coverage_bytes;
    let mut custody = crate::snapshot_custody::installation_writes(
        domains.custody(),
        &coverage.meta,
        retirement,
        first_membership,
        initialization_association,
        &coverage.backend_sha256,
        &coverage.snapshot_sha256,
    )?;
    custody
        .writes
        .push(put(META, b"snapshot_coverage", coverage_bytes));
    // The caller holds the control gate: an extended custody history is staged
    // in bounded batches and selected below, never replaced in this commit.
    let custody_store = domains.custody().store();
    let history = custody
        .records
        .as_ref()
        .map(|records| crate::custody_tables::stage_history(custody_store, records))
        .transpose()?
        .flatten();
    if let Some(history) = &history {
        custody.writes.extend_from_slice(&history.writes);
    }
    let mut application = pending.application;
    if let Some(backend) = backend {
        application.extend_from_slice(backend.application_writes());
    }
    domains.write_batch(&application, &custody.writes)?;
    if history.is_some() {
        drop(history);
        kasumi_store::NamespaceStage::reclaim_unselected(custody_store)?;
    }
    Ok(coverage)
}

#[cfg(test)]
fn persist_snapshot(
    domains: &TenantStorageSet,
    bytes: &[u8],
    limit: u64,
    snapshot: &SnapshotEnvelope,
) -> Result<()> {
    let pending = stage_snapshot(
        domains,
        &SnapshotImage::from_bytes(domains.application().scratch_disk(), bytes)?,
        limit,
        snapshot,
        &BackgroundCommits::Direct,
    )?;
    publish_snapshot(domains, pending, snapshot, None)?;
    cleanup_snapshots(domains.application(), limit, &BackgroundCommits::Direct)
}

#[derive(Default)]
struct AppliedState {
    log_id: Option<LogId<u64>>,
    membership: StoredMembership<u64, BasicNode>,
}

/// The applied position of a backend whose selected state is durable at the
/// custody cursor. Snapshot publication never leaves that cursor behind the
/// published image, so an earlier cursor is corruption, not a reason to rewind.
fn durable_applied_state(
    domains: &TenantStorageSet,
    snapshot: Option<&SnapshotEnvelope>,
) -> Result<AppliedState> {
    let state = match crate::control::load::<crate::control::AppliedCursor>(
        domains.custody().store(),
        META,
        b"applied",
    )? {
        None => AppliedState::default(),
        Some(crate::control::AppliedCursor::Entry(position)) => AppliedState {
            log_id: Some(position.log_id),
            membership: position.membership,
        },
        Some(crate::control::AppliedCursor::Snapshot { meta, .. }) => AppliedState {
            log_id: meta.last_log_id,
            membership: meta.last_membership,
        },
    };
    if let Some(snapshot) = snapshot {
        ensure!(
            state.log_id.map(|id| id.index) >= snapshot.meta.last_log_id.map(|id| id.index),
            "durable applied cursor precedes the published snapshot"
        );
    }
    Ok(state)
}

/// Lives inside actual blocking work, not its cancellable async waiter. Failure
/// or unwinding must close serving even if nobody remains to receive the result.
/// Drop only publishes an atomic fence: storage drain and teardown happen later.
struct StorageWorkFailure {
    failed: Arc<AtomicBool>,
    complete: bool,
}
impl StorageWorkFailure {
    fn new(failed: Arc<AtomicBool>) -> Self {
        Self {
            failed,
            complete: false,
        }
    }
    fn complete(mut self) {
        self.complete = true;
    }
}
impl Drop for StorageWorkFailure {
    fn drop(&mut self) {
        if !self.complete {
            self.failed.store(true, Ordering::Release);
        }
    }
}

#[derive(Clone)]
pub struct StateMachine {
    // Drop this clone's diagnostic owner before its last tracked storage handle
    // can wake the process drain.
    snapshot_buffers: Arc<SnapshotBufferOwner>,
    domains: StorageHandle<TenantStorageSet>,
    store: StorageHandle<TenantStore>,
    backend: StorageHandle<dyn StateMachineBackend>,
    state: Arc<Mutex<AppliedState>>,
    snapshot_gate: Arc<tokio::sync::Mutex<()>>,
    control_gate: Arc<Mutex<()>>,
    failed: Arc<AtomicBool>,
    limits: RaftLimits,
    /// A standalone (`local-v1`) group's machine stores snapshots for its own reopen
    /// only, so they may reference immutable dependencies this node retains
    /// ([`StateMachineBackend::capture_local_snapshot`]). Never set for a machine
    /// whose snapshots can be sent to another replica.
    local_snapshots: bool,
}

impl StateMachine {
    pub async fn open(
        domains: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
    ) -> Result<Self, ScratchOperationFailure> {
        Self::open_with_limits(domains, backend, RaftLimits::default(), snapshot_buffers).await
    }

    pub async fn open_with_limits(
        domains: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        limits: RaftLimits,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
    ) -> Result<Self, ScratchOperationFailure> {
        Self::open_inner(domains, backend, limits, None, snapshot_buffers).await
    }

    pub(crate) async fn open_tracked(
        domains: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        limits: RaftLimits,
        lease: Arc<StorageLease>,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
    ) -> Result<Self, ScratchOperationFailure> {
        Self::open_inner(domains, backend, limits, Some(lease), snapshot_buffers).await
    }

    async fn open_inner(
        domains: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        limits: RaftLimits,
        lease: Option<Arc<StorageLease>>,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
    ) -> Result<Self, ScratchOperationFailure> {
        let control_gate = control_gate(domains.custody())?;
        let store = StorageHandle::new(domains.application().clone(), lease.clone());
        let domains = StorageHandle::new(domains, lease.clone());
        let backend = StorageHandle::new(backend, lease);
        let captured_domains = domains.clone();
        let opening_gate = control_gate.clone();
        let captured = store.clone();
        let target = backend.clone();
        let limit = limits.max_snapshot_bytes;
        let opening_buffers = snapshot_buffers.clone();
        let state = tokio::task::spawn_blocking(
            move || -> Result<AppliedState, ScratchOperationFailure> {
                let scratch_guard = opening_buffers.scratch_failure_guard()?;
                let result = (|| -> Result<_, ScratchOperationFailure> {
                    captured_domains.check_access()?;
                    let first = crate::control::first_applied_membership(
                        captured_domains.custody().store(),
                    )?;
                    crate::control::local_first_association_write(
                        captured_domains.custody(),
                        first.as_ref(),
                        None,
                    )?;
                    crate::initialization_association::load_state(
                        captured_domains.custody(),
                        first.as_ref(),
                    )?;
                    {
                        // Custody generations an interrupted installation
                        // staged or retired; selection shares this gate.
                        let _control = opening_gate
                            .lock()
                            .map_err(|_| anyhow::anyhow!("control publication lock poisoned"))?;
                        kasumi_store::NamespaceStage::reclaim_unselected(
                            captured_domains.custody().store(),
                        )?;
                    }
                    receive::recover(&captured_domains, limit)?;
                    cleanup_snapshots(&captured, limit, &BackgroundCommits::Direct)?;
                    let snapshot = original_snapshot::load(&captured_domains, limit)?;
                    if let Some(snapshot) = &snapshot {
                        ensure!(snapshot.version == 2, "unsupported raft snapshot version");
                    }
                    target
                        .verify_reopen_image(snapshot.as_ref().map(|envelope| &envelope.backend))?;
                    if target.resumes_durable_selection() {
                        let state = durable_applied_state(&captured_domains, snapshot.as_ref())?;
                        if let Some(snapshot) = snapshot {
                            snapshot.backend.close()?;
                        }
                        return Ok(state);
                    }
                    if let Some(snapshot) = snapshot {
                        let context = crate::SnapshotRestoreContext {
                            mode: crate::SnapshotRestoreMode::Reopen,
                            backend_sha256: snapshot.backend.sha256().into(),
                            meta: snapshot.meta.clone(),
                        };
                        let prepared =
                            target.prepare_restore(&context, &mut snapshot.backend.reader());
                        let close = snapshot.backend.close();
                        // A creation failure owns a registered native resource.
                        // Other read failures retain their typed cause at close.
                        if let Err(error @ ScratchOperationFailure::Creation(_)) = prepared {
                            return Err(error);
                        }
                        close?;
                        let prepared = prepared?;
                        crate::snapshot_custody::check_backend(
                            &snapshot.meta,
                            snapshot.retirement.as_ref(),
                            prepared.retirement(),
                        )?;
                        prepared.stage_application()?;
                        captured_domains.write_batch(prepared.application_writes(), &[])?;
                        prepared.publish()?;
                        Ok(AppliedState {
                            log_id: snapshot.meta.last_log_id,
                            membership: snapshot.meta.last_membership,
                        })
                    } else {
                        Ok(AppliedState::default())
                    }
                })();
                scratch_guard.capture_result(result)
            },
        )
        .await??;
        Ok(Self {
            domains,
            store,
            backend,
            state: Arc::new(Mutex::new(state)),
            snapshot_gate: Arc::new(tokio::sync::Mutex::new(())),
            snapshot_buffers,
            control_gate,
            failed: Arc::new(AtomicBool::new(false)),
            limits,
            local_snapshots: false,
        })
    }

    /// Store snapshots for this standalone group's own reopen only (see
    /// `local_snapshots`). Its snapshots are never installed on another replica.
    pub(crate) fn with_local_snapshots(mut self) -> Self {
        self.local_snapshots = true;
        self
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    pub(crate) fn failure_flag(&self) -> Arc<AtomicBool> {
        self.failed.clone()
    }

    fn storage_failure(&self, error: impl std::fmt::Display) -> StorageError<u64> {
        self.failed.store(true, Ordering::Release);
        err(error)
    }
}

struct LogicalSnapshot {
    meta: SnapshotMeta<u64, BasicNode>,
    backend: crate::CapturedSnapshot,
    retirement: Option<crate::snapshot_custody::SnapshotRetirement>,
    first_membership: Option<crate::control::FirstAppliedMembership>,
    initialization_association: Option<crate::initialization_association::AssociationState>,
}
pub struct SnapshotBuilder {
    machine: StateMachine,
    captured: Result<Arc<LogicalSnapshot>, ScratchOperationFailure>,
}

/// Whether the published snapshot may be at or past `index`, from its manifest
/// and coverage record alone: `false` when there is none, or when both records
/// name the same application snapshot and its position is before `index`. Any
/// other case (no coverage record, or one of another kind or manifest) is
/// `true`, and the caller reads the image itself.
fn stored_snapshot_may_cover(
    domains: &TenantStorageSet,
    store: &TenantStore,
    limit: u64,
    index: Option<u64>,
) -> Result<bool> {
    let Some(manifest) = load_manifest(store, b"current", limit)? else {
        return Ok(false);
    };
    let Some(coverage) = load_snapshot_coverage(domains.custody().store())? else {
        return Ok(true);
    };
    Ok(coverage.kind != SnapshotKind::Application
        || coverage.manifest_id != manifest.id
        || coverage.meta.last_log_id.map(|id| id.index) >= index)
}

fn load_snapshot(
    store: &TenantStore,
    limit: u64,
) -> Result<Option<SnapshotEnvelope>, ScratchOperationFailure> {
    load_manifest(store, b"current", limit)?
        .map(|manifest| {
            let mut spool = EncryptedSpool::new(store.scratch_disk(), limit)?;
            // Admitted whole before the first chunk: the extent then grows in
            // steps instead of one block at a time.
            spool.reserve(manifest.bytes.min(limit))?;
            for index in 0..manifest.chunks {
                let data = store
                    .get(SNAPSHOT, &chunk_key(&manifest, index))?
                    .context("missing snapshot chunk")?;
                let expected =
                    (manifest.bytes - spool.len()).min(SNAPSHOT_CHUNK_BYTES as u64) as usize;
                ensure!(data.len() == expected, "snapshot chunk length mismatch");
                spool.write_all(&data)?;
            }
            let image = SnapshotImage::freeze(spool)?;
            ensure!(
                image.len() == manifest.bytes && image.sha256() == manifest.sha256,
                "snapshot content digest differs"
            );
            SnapshotEnvelope::decode_image(&image, limit)
        })
        .transpose()
}

pub(crate) fn as_snapshot(
    snapshot: &SnapshotEnvelope,
    limit: u64,
    snapshot_buffers: &Arc<SnapshotBufferOwner>,
) -> Result<Snapshot<TypeConfig>> {
    Ok(Snapshot {
        meta: snapshot.meta.clone(),
        snapshot: Box::new(SnapshotBuffer::from_image(
            snapshot.encode(limit)?,
            snapshot_buffers,
        )?),
    })
}

// Bind the source grants to every application transfer, including
// detached spools. A cached byte must still be authorized at release.
fn application_transfer(
    meta: SnapshotMeta<u64, BasicNode>,
    image: SnapshotImage,
    domains: &StorageHandle<TenantStorageSet>,
    owner: &Arc<SnapshotBufferOwner>,
) -> Result<Snapshot<TypeConfig>> {
    Ok(Snapshot {
        meta,
        snapshot: Box::new(SnapshotBuffer::from_stored(image, domains.clone(), owner)?),
    })
}

// How a build returns the snapshot covering its capture. Consensus transfers
// the encoded image in a snapshot buffer; the standalone writer needs only
// the covered position, and nothing waits on an image it could defer.
trait CoveringSnapshot: Sized + Send + 'static {
    fn local_publication(_meta: &SnapshotMeta<u64, BasicNode>) -> Option<Self> {
        None
    }
    fn current(
        domains: &StorageHandle<TenantStorageSet>,
        limit: u64,
        snapshot_buffers: &Arc<SnapshotBufferOwner>,
        commits: &BackgroundCommits,
        accept: impl FnOnce(&SnapshotEnvelope) -> Result<bool>,
    ) -> Result<Option<Self>, ScratchOperationFailure>;
    /// The covering value and the encoded image to stage.
    fn captured(
        domains: &StorageHandle<TenantStorageSet>,
        snapshot: &SnapshotEnvelope,
        limit: u64,
        snapshot_buffers: &Arc<SnapshotBufferOwner>,
        commits: &BackgroundCommits,
    ) -> Result<(Self, SnapshotImage)>;
    /// The outcome of a build refused for capacity, where it can be deferred.
    fn deferred() -> Option<Self>;
}
impl CoveringSnapshot for Snapshot<TypeConfig> {
    fn current(
        domains: &StorageHandle<TenantStorageSet>,
        limit: u64,
        snapshot_buffers: &Arc<SnapshotBufferOwner>,
        _commits: &BackgroundCommits,
        accept: impl FnOnce(&SnapshotEnvelope) -> Result<bool>,
    ) -> Result<Option<Self>, ScratchOperationFailure> {
        original_snapshot::transfer(domains, limit, snapshot_buffers, accept)
    }
    fn captured(
        domains: &StorageHandle<TenantStorageSet>,
        snapshot: &SnapshotEnvelope,
        limit: u64,
        snapshot_buffers: &Arc<SnapshotBufferOwner>,
        _commits: &BackgroundCommits,
    ) -> Result<(Self, SnapshotImage)> {
        let image = snapshot.encode(limit)?;
        let transfer = application_transfer(
            snapshot.meta.clone(),
            image.clone(),
            domains,
            snapshot_buffers,
        )?;
        Ok((transfer, image))
    }
    fn deferred() -> Option<Self> {
        None
    }
}
impl CoveringSnapshot for crate::local::LocalSnapshot {
    fn local_publication(meta: &SnapshotMeta<u64, BasicNode>) -> Option<Self> {
        Some(Self::Published(meta.last_log_id))
    }
    fn current(
        domains: &StorageHandle<TenantStorageSet>,
        limit: u64,
        snapshot_buffers: &Arc<SnapshotBufferOwner>,
        commits: &BackgroundCommits,
        accept: impl FnOnce(&SnapshotEnvelope) -> Result<bool>,
    ) -> Result<Option<Self>, ScratchOperationFailure> {
        let Some(snapshot) =
            original_snapshot::load_while(domains, limit, &|| commits.check_private_capture())?
        else {
            return Ok(None);
        };
        let accepted = accept(&snapshot);
        snapshot.backend.close()?;
        if !accepted? {
            return Ok(None);
        }
        snapshot_buffers.check()?;
        Ok(Some(Self::Published(snapshot.meta.last_log_id)))
    }
    fn captured(
        _domains: &StorageHandle<TenantStorageSet>,
        snapshot: &SnapshotEnvelope,
        limit: u64,
        snapshot_buffers: &Arc<SnapshotBufferOwner>,
        commits: &BackgroundCommits,
    ) -> Result<(Self, SnapshotImage)> {
        snapshot_buffers.check()?;
        Ok((
            Self::Published(snapshot.meta.last_log_id),
            snapshot.encode_while(limit, || commits.check_private_capture())?,
        ))
    }
    fn deferred() -> Option<Self> {
        Some(Self::Deferred)
    }
}

#[derive(Debug)]
struct PrivateCaptureStopped;

impl std::fmt::Display for PrivateCaptureStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("standalone group closed during private snapshot capture")
    }
}
impl std::error::Error for PrivateCaptureStopped {}

struct PrivateCaptureWriter<'a> {
    spool: &'a mut EncryptedSpool,
    commits: &'a BackgroundCommits,
}

impl PrivateCaptureWriter<'_> {
    fn check(&self) -> io::Result<()> {
        // Both io::Error and serde_json's writer error expose their inner
        // error's source. Keep a typed cause across either codec.
        self.commits
            .check_private_capture()
            .map_err(|error| io::Error::other(error.context("private snapshot output stopped")))
    }
}
impl Write for PrivateCaptureWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.check()?;
        self.spool.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.check()?;
        self.spool.flush()
    }
}

fn stopped_private_capture(error: &ScratchOperationFailure) -> bool {
    use std::error::Error;
    let ScratchOperationFailure::Operation(error) = error else {
        return false;
    };
    if error.is::<PrivateCaptureStopped>() {
        return true;
    }
    let cause = if let Some(io) = error.downcast_ref::<io::Error>() {
        io.source()
    } else if let Some(json) = error.downcast_ref::<serde_json::Error>() {
        json.source()
    } else {
        None
    };
    cause.is_some_and(|cause| cause.is::<PrivateCaptureStopped>())
}

impl SnapshotBuilder {
    // The pending marker, the chunk uploads and the cleanup run under the
    // snapshot gate only and follow `commits`. The publication, under the
    // applied and control locks its group's applies wait for, never pauses.
    async fn build<O: CoveringSnapshot>(
        &mut self,
        commits: BackgroundCommits,
    ) -> Result<O, StorageError<u64>> {
        let gate = self.machine.snapshot_gate.clone().lock_owned().await;
        let local = O::deferred().is_some();
        let captured = match &self.captured {
            Ok(captured) => captured.clone(),
            // A capture refused for capacity left nothing to build.
            Err(error) => {
                return match O::deferred() {
                    Some(deferred) if crate::capacity_refusal::scratch_refused(error) => {
                        Ok(deferred)
                    }
                    _ => {
                        if local {
                            crate::write_diagnostics::local_snapshot("snapshot_capture", error);
                        }
                        Err(err(error))
                    }
                };
            }
        };
        let domains = self.machine.domains.clone();
        let store = self.machine.store.clone();
        let limit = self.machine.limits.max_snapshot_bytes;
        let snapshot_buffers = self.machine.snapshot_buffers.clone();
        let applied = self.machine.state.clone();
        let control = self.machine.control_gate.clone();
        let failed = self.machine.failure_flag();
        tokio::task::spawn_blocking(move || -> Result<O, ScratchOperationFailure> {
            let scratch_guard = match snapshot_buffers.scratch_failure_guard() {
                Ok(guard) => guard,
                Err(error) => {
                    return match O::deferred() {
                        Some(deferred) if crate::capacity_refusal::scratch_refused(&error) => {
                            Ok(deferred)
                        }
                        _ => {
                            if local {
                                crate::write_diagnostics::local_snapshot(
                                    "snapshot_scratch_seat",
                                    &error,
                                );
                            }
                            Err(error)
                        }
                    };
                }
            };
            let failure = StorageWorkFailure::new(failed.clone());
            let mut stage = "snapshot_access";
            let result = (|| -> Result<O, ScratchOperationFailure> {
                let _gate = gate;
                ensure!(
                    !failed.load(Ordering::Acquire),
                    "state machine requires recovery"
                );
                domains.check_access()?;
                commits.check_private_capture()?;
                // Only a stored snapshot at or past the capture is served in its
                // place. Its position comes from its coverage record, so a build
                // does not read back (decrypt, re-spool and digest) the whole
                // image it is about to replace.
                let captured_index = captured.meta.last_log_id.map(|id| id.index);
                stage = "snapshot_read_current";
                if stored_snapshot_may_cover(&domains, &store, limit, captured_index)?
                    && let Some(covering) = O::current(
                        &domains, limit, &snapshot_buffers, &commits, |current| {
                            let index = current.meta.last_log_id.map(|id| id.index);
                            if index < captured_index {
                                return Ok(false);
                            }
                            stage = "snapshot_verify_current";
                            if index == captured_index {
                                ensure!(
                                    current.meta.last_log_id == captured.meta.last_log_id
                                        && current.meta.last_membership == captured.meta.last_membership,
                                    "snapshot log or membership identity differs at the same position"
                                );
                                crate::snapshot_custody::check_same_retirement(
                                    current.retirement.as_ref(),
                                    captured.retirement.as_ref(),
                                )?;
                            }
                            Ok(true)
                        },
                    )?
                {
                    return Ok(covering);
                }
                let logical = captured;
                let (covering, mut pending) = if logical.backend.streams(local) {
                    snapshot_buffers.check()?;
                    stage = "snapshot_stream_generation";
                    (
                        O::local_publication(&logical.meta),
                        streaming::stage(&domains, &logical, limit, &commits)?,
                    )
                } else {
                    let captured = SnapshotEnvelope {
                        version: 2,
                        kind: SnapshotKind::Application,
                        meta: logical.meta.clone(),
                        backend: {
                            stage = "snapshot_open_spool";
                            let mut spool = EncryptedSpool::new(store.scratch_disk(), limit)?;
                            let mut output = PrivateCaptureWriter {
                                spool: &mut spool,
                                commits: &commits,
                            };
                            stage = "snapshot_encode_generation";
                            logical.backend.write(&mut output)?;
                            commits.check_private_capture()?;
                            stage = "snapshot_freeze";
                            SnapshotImage::freeze(spool)?
                        },
                        retirement: logical.retirement.clone(),
                        first_membership: logical.first_membership.clone(),
                        initialization_association: logical.initialization_association.clone(),
                    };
                    stage = "snapshot_encode_envelope";
                    let (covering, image) =
                        O::captured(&domains, &captured, limit, &snapshot_buffers, &commits)?;
                    commits.check_private_capture()?;
                    // Staging transfers ownership to the durable publication
                    // protocol. Finish it even if the standalone group now closes.
                    stage = "snapshot_stage_chunks";
                    let pending = stage_snapshot(&domains, &image, limit, &captured, &commits)?;
                    (Some(covering), pending)
                };
                stage = "snapshot_checkpoint";
                pending
                    .application
                    .extend(
                        logical
                            .backend
                            .checkpoint_writes(&crate::SnapshotRestoreContext {
                                mode: crate::SnapshotRestoreMode::Install,
                                backend_sha256: pending.coverage.backend_sha256.clone(),
                                meta: logical.meta.clone(),
                            })?,
                    );
                stage = "snapshot_publish";
                let publication = applied
                    .lock()
                    .map_err(|_| anyhow::anyhow!("applied publication lock poisoned"))?;
                let control_publication = control
                    .lock()
                    .map_err(|_| anyhow::anyhow!("control publication lock poisoned"))?;
                let published = publish_staged(
                    &domains,
                    pending,
                    logical.retirement.as_ref(),
                    logical.first_membership.as_ref(),
                    logical.initialization_association.as_ref(),
                    None,
                )?;
                drop(control_publication);
                drop(publication);
                // Once the image is published its predecessor's chunks are
                // garbage: the next build or open removes what a refused
                // standalone cleanup leaves.
                stage = "snapshot_cleanup";
                if let Err(error) = cleanup_snapshots(&store, limit, &commits) {
                    match O::deferred() {
                        Some(_) => crate::capacity_refusal::take(error)?,
                        None => return Err(error.into()),
                    }
                }
                if let Some(covering) = covering {
                    return Ok(covering);
                }
                // A streamed Raft build has no detached transfer. Keep the
                // snapshot gate, but release both publication locks before
                // authenticating the newly selected wire image for the sender.
                stage = "snapshot_verify_publication";
                let transfer = O::current(
                    &domains, limit, &snapshot_buffers, &commits, |current| {
                        ensure!(
                            current.meta == published.meta
                                && current.backend.sha256() == published.backend_sha256
                                && load_snapshot_coverage(domains.custody().store())?.as_ref()
                                    == Some(&published),
                            "streamed snapshot publication differs from capture"
                        );
                        Ok(true)
                    },
                )?
                .context("streamed snapshot publication missing")?;
                domains.check_access()?;
                Ok(transfer)
            })();
            // A refusal before publication leaves the published snapshot, the
            // applied state and the journal unchanged. Staged chunks are
            // crash-equivalent: the next build or open removes them.
            let result = match result {
                Err(error) => match O::deferred() {
                    Some(deferred) if stopped_private_capture(&error) => Ok(deferred),
                    Some(deferred) => {
                        crate::capacity_refusal::take_scratch(error).map(|()| deferred)
                    }
                    None => Err(error),
                },
                built => built,
            };
            match &result {
                Ok(_) => failure.complete(),
                Err(error) => {
                    if local {
                        crate::write_diagnostics::local_snapshot(stage, error);
                    }
                    drop(failure);
                }
            }
            scratch_guard.capture_result(result)
        })
        .await
        .map_err(|error| self.machine.storage_failure(error))?
        .map_err(|error| self.machine.storage_failure(error))
    }
}

impl RaftSnapshotBuilder<TypeConfig> for SnapshotBuilder {
    async fn build_snapshot(&mut self) -> Result<Snapshot<TypeConfig>, StorageError<u64>> {
        self.build(BackgroundCommits::Direct).await
    }
}

impl crate::local::LocalSnapshotBuilder for SnapshotBuilder {
    async fn build_local(
        &mut self,
        closing: &Arc<AtomicBool>,
    ) -> Result<crate::local::LocalSnapshot, StorageError<u64>> {
        self.build(BackgroundCommits::Paced(closing.clone())).await
    }
}

/// What became of a standalone group inside the serialized apply worker.
pub(crate) enum GroupApplied {
    /// Each entry's response, in order.
    Applied(Vec<Vec<u8>>),
    /// The one publication carrying every entry's journal record was refused
    /// for capacity with no effect: no entry is journaled or applied.
    Refused,
}

/// What became of one entry inside the serialized apply worker.
pub(crate) enum EntryApplied {
    Applied(Vec<u8>),
    /// Its publication, carrying its journal record, was refused for capacity
    /// with no effect: the entry is neither journaled nor applied.
    Refused,
}

impl StateMachine {
    // The apply worker's serialization, fence and failure custody, around
    // `work` over the applied state. `work` returns its retained failure
    // owner instead of an error once a publication has failed.
    async fn apply_serialized<T: Send + 'static>(
        &self,
        work: impl FnOnce(
            &StateMachine,
            &mut AppliedState,
        )
            -> Result<std::result::Result<T, crate::apply_failure::RetainedApplyFailure>>
        + Send
        + 'static,
    ) -> Result<T, StorageError<u64>> {
        let machine = self.clone();
        // A cancelled waiter may leave the blocking task's return value with
        // the executor after storage drain. Return only the public message.
        // The machine's prepaid slot already owns the exact original.
        use crate::apply_failure::RetainedApplyFailure;
        tokio::task::spawn_blocking(move || -> std::result::Result<T, &'static str> {
            // Recheck the terminal fence only after serialization. A queued
            // worker must not create a second independent failure owner.
            let (mut state, poisoned) = match machine.state.lock() {
                Ok(state) => (state, false),
                Err(poisoned) => (poisoned.into_inner(), true),
            };
            if machine.snapshot_buffers.apply_failure().is_some() {
                return Err(RetainedApplyFailure::MESSAGE);
            }
            if machine.failed() {
                return Err("state machine requires recovery");
            }
            let failure = StorageWorkFailure::new(machine.failure_flag());
            let outcome = (|| {
                ensure!(!poisoned, "state machine lock poisoned");
                machine.snapshot_buffers.check()?;
                // No backend or publication has entered for this apply yet.
                if let Err(refusal) = machine.domains.check_access() {
                    return Ok(Err(machine.snapshot_buffers.retain_apply_refusal(refusal)));
                }
                work(&machine, &mut state)
            })();
            match outcome {
                Ok(Err(_)) => {
                    machine.failed.store(true, Ordering::Release);
                    Err(RetainedApplyFailure::MESSAGE)
                }
                Ok(Ok(output)) => {
                    failure.complete();
                    Ok(output)
                }
                Err(error) => {
                    machine.failed.store(true, Ordering::Release);
                    drop(machine.snapshot_buffers.retain_apply_failure(error));
                    Err(RetainedApplyFailure::MESSAGE)
                }
            }
        })
        .await
        .map_err(|error| self.storage_failure(error))?
        .map_err(|error| self.storage_failure(error))
    }

    /// Apply one standalone application entry whose journal record, `journal`,
    /// is committed by the entry's own publication in the same transaction.
    /// `Refused` means capacity refused that publication before either took
    /// effect: the applied state, its position and this machine are unchanged
    /// and serving goes on. Any other failure fences, as `apply`'s does; the
    /// entry is then durable in both its record and its effects, or in
    /// neither, unless another write of this apply committed the record first.
    pub(crate) async fn apply_joined(
        &mut self,
        entry: Entry<TypeConfig>,
        application: Vec<WriteOp>,
        custody: Vec<WriteOp>,
    ) -> Result<EntryApplied, StorageError<u64>> {
        let gate = self.control_gate.clone();
        self.apply_serialized(move |machine, state| {
            ensure!(
                matches!(
                    &entry.payload,
                    EntryPayload::Normal(crate::RaftCommand::Application(_))
                ),
                "only an application entry joins its journal record"
            );
            let deferred = kasumi_store::TenantStorageSet::defer_batch(
                machine.domains.clone(),
                application,
                custody,
                gate,
            )?;
            let outcome = apply_entry(machine, state, entry, Some(&deferred))?;
            if matches!(outcome, Ok(EntryApplied::Refused)) {
                ensure!(
                    deferred.state() == kasumi_store::DeferredState::Carried,
                    "a refused publication did not carry its journal record"
                );
            }
            Ok(outcome)
        })
        .await
    }

    /// Whether this machine's backend applies standalone groups.
    pub(crate) fn applies_groups(&self) -> bool {
        self.backend.supports_group_apply()
    }

    /// [`Self::apply_joined`] for consecutive standalone application entries:
    /// the backend applies them as it would one by one and publishes their
    /// effects once, with every entry's journal record, in one transaction.
    /// `Refused` leaves every entry unjournaled and unapplied.
    pub(crate) async fn apply_joined_group(
        &mut self,
        entries: Vec<Entry<TypeConfig>>,
        application: Vec<WriteOp>,
        custody: Vec<WriteOp>,
    ) -> Result<GroupApplied, StorageError<u64>> {
        let gate = self.control_gate.clone();
        self.apply_serialized(move |machine, state| {
            ensure!(
                entries.len() > 1
                    && entries.iter().all(|entry| matches!(
                        &entry.payload,
                        EntryPayload::Normal(crate::RaftCommand::Application(_))
                    )),
                "a joined group has several application entries"
            );
            let deferred = kasumi_store::TenantStorageSet::defer_batch(
                machine.domains.clone(),
                application,
                custody,
                gate,
            )?;
            let outcome = apply_group(machine, state, entries, &deferred)?;
            if matches!(outcome, Ok(GroupApplied::Refused)) {
                ensure!(
                    deferred.state() == kasumi_store::DeferredState::Carried,
                    "a refused publication did not carry its journal records"
                );
            }
            Ok(outcome)
        })
        .await
    }
}

// Consecutive application entries on the serialized apply worker, published
// once with their journal records.
fn apply_group(
    machine: &StateMachine,
    state: &mut AppliedState,
    entries: Vec<Entry<TypeConfig>>,
    journal: &kasumi_store::DeferredBatch,
) -> Result<std::result::Result<GroupApplied, crate::apply_failure::RetainedApplyFailure>> {
    if let Err(refusal) = machine.domains.check_access() {
        return Ok(Err(machine.snapshot_buffers.retain_apply_refusal(refusal)));
    }
    let mut positions = Vec::with_capacity(entries.len());
    let mut inputs = Vec::with_capacity(entries.len());
    let mut retentions = Vec::with_capacity(entries.len());
    let mut previous = state.log_id;
    for entry in &entries {
        let EntryPayload::Normal(command @ crate::RaftCommand::Application(input)) = &entry.payload
        else {
            anyhow::bail!("a joined group has only application entries");
        };
        ensure!(
            command.custody_command()?.is_none() && command.seed()?.is_none(),
            "a joined group has only ordinary application entries"
        );
        positions.push(AppliedEntryContext {
            log_id: entry.log_id,
            previous,
            membership: state.membership.clone(),
            command_sha256: sha256(command.bytes()),
            retirement_seed: None,
        });
        inputs.push(command.bytes());
        retentions.push(input.input_loan(entry.log_id)?);
        previous = Some(entry.log_id);
    }
    let last = positions.last().context("empty joined group")?;
    let sink = crate::apply_publication::EntryPublicationSink::new(
        &machine.domains,
        last,
        Some(&machine.control_gate),
        false,
    );
    let mut sink = sink.carrying(journal);
    let mut publication = crate::apply_publication::ApplyPublication::new_bound(
        &mut sink,
        machine.snapshot_buffers.apply_slot(),
    );
    publication.retain_inputs(&retentions);
    let backend = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        machine
            .backend
            .apply_group_with_publisher(&positions, &inputs, &mut publication)
    }));
    let unentered = publication.unentered();
    let finished = match publication.finish_observed(backend, || {}) {
        Ok(finished) => finished,
        Err(crate::apply_publication::FinishFailure::Single(error)) if unentered => {
            return Ok(Err(machine.snapshot_buffers.retain_apply_refusal(error)));
        }
        Err(crate::apply_publication::FinishFailure::Single(error)) => return Err(error),
        Err(crate::apply_publication::FinishFailure::Retained(failure)) => {
            return Ok(Err(failure));
        }
        Err(crate::apply_publication::FinishFailure::Refused) => {
            return Ok(Ok(GroupApplied::Refused));
        }
    };
    let crate::apply_publication::FinishedPublication {
        response,
        acknowledgment,
    } = finished;
    let responses = crate::decode_group_responses(&response.data, entries.len())?;
    ensure!(
        response.retirement.is_none(),
        "a joined group has no retirement"
    );
    state.log_id = Some(last.log_id);
    crate::apply_publication::acknowledge_publication(acknowledgment);
    Ok(Ok(GroupApplied::Applied(responses)))
}

// One entry, on the serialized apply worker. `journal` is the entry's
// deferred journal record when its publication carries it.
fn apply_entry(
    machine: &StateMachine,
    state: &mut AppliedState,
    entry: Entry<TypeConfig>,
    journal: Option<&kasumi_store::DeferredBatch>,
) -> Result<std::result::Result<EntryApplied, crate::apply_failure::RetainedApplyFailure>> {
    if let Err(refusal) = machine.domains.check_access() {
        return Ok(Err(machine.snapshot_buffers.retain_apply_refusal(refusal)));
    }
    let (command_sha256, retirement_seed) = match &entry.payload {
        EntryPayload::Normal(command) => (sha256(command.bytes()), command.seed()?),
        _ => (sha256(&encode_entry(&entry)?), None),
    };
    let membership = match &entry.payload {
        EntryPayload::Membership(membership) => {
            StoredMembership::new(Some(entry.log_id), membership.clone())
        }
        _ => state.membership.clone(),
    };
    let position = AppliedEntryContext {
        log_id: entry.log_id,
        previous: state.log_id,
        membership,
        command_sha256,
        retirement_seed,
    };
    let input = match &entry.payload {
        EntryPayload::Normal(command) => {
            if let Some(closed) = command.custody_command()? {
                ensure!(
                    journal.is_none(),
                    "a custody command does not join its journal record"
                );
                let _control = machine
                    .control_gate
                    .lock()
                    .map_err(|_| anyhow::anyhow!("control publication lock poisoned"))?;
                let data =
                    crate::control::apply_custody(machine.domains.custody(), &position, &closed)?;
                state.log_id = Some(entry.log_id);
                return Ok(Ok(EntryApplied::Applied(data)));
            }
            crate::AppliedInput::Command(command.bytes())
        }
        _ => crate::AppliedInput::Metadata,
    };
    let metadata = matches!(input, crate::AppliedInput::Metadata);
    let retired_metadata =
        metadata && crate::control::retired_boundary(machine.domains.custody())?.is_some();
    let sink = crate::apply_publication::EntryPublicationSink::new(
        &machine.domains,
        &position,
        Some(&machine.control_gate),
        metadata,
    );
    let mut sink = match journal {
        Some(journal) => sink.carrying(journal),
        None => sink,
    };
    // Keep the publisher and its original failure outside the
    // catcher. A backend may panic after a failed callback.
    let input_retention = match &entry.payload {
        EntryPayload::Normal(crate::RaftCommand::Application(input)) => {
            input.input_loan(entry.log_id)?
        }
        _ => None,
    };
    let mut publication = crate::apply_publication::ApplyPublication::new_bound(
        &mut sink,
        machine.snapshot_buffers.apply_slot(),
    );
    publication.retain_inputs(std::slice::from_ref(&input_retention));
    let backend = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if retired_metadata {
            crate::ApplyPublisher::commit(
                &mut publication,
                crate::AppliedResponse::application(Vec::new()),
                &[],
            )
            .map_err(anyhow::Error::from)?;
            Ok(())
        } else {
            machine
                .backend
                .apply_with_publisher(&position, input, &mut publication)
        }
    }));
    // The engine's apply owner refuses an expired phase capability or key
    // lease before it enters this publication; such a bare refusal owns no
    // native child. Any other unentered error stays fully retained.
    let unentered = publication.unentered();
    let finished = match publication.finish_observed(backend, || {}) {
        Ok(finished) => finished,
        Err(crate::apply_publication::FinishFailure::Single(error)) if unentered => {
            return Ok(Err(machine.snapshot_buffers.retain_apply_refusal(error)));
        }
        Err(crate::apply_publication::FinishFailure::Single(error)) => return Err(error),
        Err(crate::apply_publication::FinishFailure::Retained(failure)) => {
            return Ok(Err(failure));
        }
        // Neither the entry nor its record took effect; the position and
        // membership stay where they were.
        Err(crate::apply_publication::FinishFailure::Refused) => {
            return Ok(Ok(EntryApplied::Refused));
        }
    };
    let crate::apply_publication::FinishedPublication {
        response,
        acknowledgment,
    } = finished;
    // Backend preparation/guard has been released only after
    // successful joint publication. Failed metadata cannot
    // advance either this membership or its cursor.
    state.membership = position.membership;
    state.log_id = Some(entry.log_id);
    crate::apply_publication::acknowledge_publication(acknowledgment);
    Ok(Ok(EntryApplied::Applied(response.data)))
}

impl RaftStateMachine<TypeConfig> for StateMachine {
    type SnapshotBuilder = SnapshotBuilder;

    async fn applied_state(
        &mut self,
    ) -> Result<(Option<LogId<u64>>, StoredMembership<u64, BasicNode>), StorageError<u64>> {
        let state = self.state.clone();
        // Snapshot capture holds this lock while serializing its matching
        // generation. Never wait for that potentially large job on a Tokio worker.
        tokio::task::spawn_blocking(move || -> Result<_> {
            let state = state
                .lock()
                .map_err(|_| anyhow::anyhow!("applied state lock poisoned"))?;
            Ok((state.log_id, state.membership.clone()))
        })
        .await
        .map_err(err)?
        .map_err(err)
    }

    async fn apply<I>(&mut self, entries: I) -> Result<Vec<Vec<u8>>, StorageError<u64>>
    where
        I: IntoIterator<Item = Entry<TypeConfig>> + OptionalSend,
        I::IntoIter: OptionalSend,
    {
        let entries = entries.into_iter().collect::<Vec<_>>();
        self.apply_serialized(move |machine, state| {
            let mut responses = Vec::with_capacity(entries.len());
            for entry in entries {
                match apply_entry(machine, state, entry, None)? {
                    Ok(EntryApplied::Applied(data)) => responses.push(data),
                    // Only a publication carrying a journal record is refused.
                    Ok(EntryApplied::Refused) => {
                        anyhow::bail!("publication without a journal record was refused")
                    }
                    Err(retained) => return Ok(Err(retained)),
                }
            }
            Ok(Ok(responses))
        })
        .await
    }

    async fn get_snapshot_builder(&mut self) -> Self::SnapshotBuilder {
        let machine = self.clone();
        let captured = tokio::task::spawn_blocking(
            move || -> Result<LogicalSnapshot, ScratchOperationFailure> {
                let scratch_guard = machine.snapshot_buffers.scratch_failure_guard()?;
                let result = (|| -> Result<_, ScratchOperationFailure> {
                    machine.domains.check_access()?;
                    let state = machine
                        .state
                        .lock()
                        .map_err(|_| anyhow::anyhow!("state machine lock poisoned"))?;
                    let meta = SnapshotMeta {
                        last_log_id: state.log_id,
                        last_membership: state.membership.clone(),
                        snapshot_id: uuid::Uuid::new_v4().to_string(),
                    };
                    let captured = if machine.local_snapshots {
                        machine.backend.capture_local_snapshot()?
                    } else {
                        machine.backend.capture_snapshot()?
                    };
                    let retirement = crate::snapshot_custody::capture(
                        machine.domains.custody(),
                        &meta,
                        captured.retirement.clone(),
                    )?;
                    let first_membership = crate::control::first_membership_for_snapshot(
                        machine.domains.custody(),
                        &meta,
                    )?;
                    Ok(LogicalSnapshot {
                        meta,
                        backend: captured,
                        retirement,
                        initialization_association: crate::initialization_association::load_state(
                            machine.domains.custody(),
                            first_membership.as_ref(),
                        )?,
                        first_membership,
                    })
                })();
                scratch_guard.capture_result(result)
            },
        )
        .await
        .map_err(|original| ScratchOperationFailure::Operation(original.into()))
        .and_then(|result| result);
        SnapshotBuilder {
            machine: self.clone(),
            // Cloning the builder's captured payload must only clone an Arc;
            // serialization belongs to the blocking storage worker below.
            captured: captured.map(Arc::new),
        }
    }

    async fn begin_receiving_snapshot(&mut self) -> Result<Box<SnapshotBuffer>, StorageError<u64>> {
        // No data or disk access at admission. If a key writer owns a
        // lock, the first tracked I/O must still check both domains.
        if let Some(checked) = self.domains.try_snapshot_release() {
            checked.map_err(err)?;
        }
        Ok(Box::new(
            SnapshotBuffer::receiving_application(
                self.domains.clone(),
                self.limits.max_snapshot_bytes,
                &self.snapshot_buffers,
            )
            .map_err(err)?,
        ))
    }

    async fn install_snapshot(
        &mut self,
        meta: &SnapshotMeta<u64, BasicNode>,
        snapshot: Box<SnapshotBuffer>,
    ) -> Result<(), StorageError<u64>> {
        let gate = self.snapshot_gate.clone().lock_owned().await;
        if snapshot.len() > self.limits.max_snapshot_bytes {
            return Err(err("snapshot exceeds byte limit"));
        }
        let meta = meta.clone();
        let machine = self.clone();
        tokio::task::spawn_blocking(move || -> Result<(), ScratchOperationFailure> {
            let scratch_guard = machine.snapshot_buffers.scratch_failure_guard()?;
            let _gate = gate;
            let mut snapshot = snapshot;
            let mut cleanup = None;
            let result =
                (|| -> Result<_, ScratchOperationFailure> {
                    let failure = StorageWorkFailure::new(machine.failure_flag());
                    ensure!(!machine.failed(), "state machine requires recovery");
                    // Keep the original cell until adoption, even when the
                    // network stream was already closed. Its marker cannot be
                    // reused by another receiver during validation.
                    use crate::snapshot_buffer::Installation;
                    let (envelope, source) =
                        match snapshot.take_installation(machine.store.scratch_disk())? {
                            Installation::Incoming(receiver) => {
                                let _permit = snapshot.transfer_permit()?;
                                cleanup = Some(receiver.cleanup_token());
                                let (envelope, sealed) = receiver.finish(&machine.domains)?;
                                if envelope.kind == SnapshotKind::Custody {
                                    cleanup = None;
                                }
                                (envelope, InstallSource::Received(sealed))
                            }
                            Installation::Detached(image) => {
                                let envelope = SnapshotEnvelope::decode_image(
                                    &image,
                                    machine.limits.max_snapshot_bytes,
                                )?;
                                (envelope, InstallSource::Detached(image))
                            }
                        };
                    let ready = (|| -> Result<_, ScratchOperationFailure> {
                        ensure!(
                            envelope.version == 2 && envelope.meta == meta,
                            "snapshot metadata mismatch"
                        );
                        let state = machine
                            .state
                            .lock()
                            .map_err(|_| anyhow::anyhow!("state machine lock poisoned"))?;
                        ensure!(
                            envelope.meta.last_log_id.map(|id| id.index)
                                >= state.log_id.map(|id| id.index),
                            "snapshot would revert applied state"
                        );
                        if envelope.kind == SnapshotKind::Custody {
                            ensure!(
                                envelope.backend.is_empty(),
                                "custody snapshot contains application payload"
                            );
                            envelope
                                .retirement
                                .as_ref()
                                .context("custody snapshot retirement absent")?
                                .validate(&meta)?;
                            // Fence apply while serialized. Queued apply workers recheck
                            // this flag under the same lock. The snapshot gate remains
                            // held, so neither builders nor installers can replace state.
                            machine.failed.store(true, Ordering::Release);
                            drop(state);
                            machine.snapshot_buffers.retire_application_transfers()?;
                            // A custody-only restart cannot recover application markers.
                            // An interrupted cleanup must leave the application selected.
                            receive::recover(&machine.domains, machine.limits.max_snapshot_bytes)?;
                            let state = machine
                                .state
                                .lock()
                                .map_err(|_| anyhow::anyhow!("state machine lock poisoned"))?;
                            let _control = machine.control_gate.lock().map_err(|_| {
                                anyhow::anyhow!("control publication lock poisoned")
                            })?;
                            machine.backend.close_application();
                            crate::custody_machine::publish(
                                machine.domains.custody(),
                                &envelope,
                                machine.limits.max_snapshot_bytes,
                            )?;

                            return Ok((state, None));
                        }
                        let context = crate::SnapshotRestoreContext {
                            mode: crate::SnapshotRestoreMode::Install,
                            backend_sha256: envelope.backend.sha256().into(),
                            meta: envelope.meta.clone(),
                        };
                        let prepared = machine
                            .backend
                            .prepare_restore_image(&context, &envelope.backend)?;
                        crate::snapshot_custody::check_backend(
                            &meta,
                            envelope.retirement.as_ref(),
                            prepared.retirement(),
                        )?;

                        let pending = match source {
                            InstallSource::Received(sealed) => {
                                let pending = sealed.stage(&machine.domains, &envelope)?;
                                cleanup = None;
                                pending
                            }
                            InstallSource::Detached(image) => stage_snapshot(
                                &machine.domains,
                                &image,
                                machine.limits.max_snapshot_bytes,
                                &envelope,
                                &BackgroundCommits::Direct,
                            )?,
                        };
                        // Rows too large for that one publication are written first.
                        // Until it commits no published state names them.
                        prepared.stage_application()?;

                        Ok((state, Some((pending, prepared))))
                    })();
                    // All verification aliases are gone. Any failed source
                    // read or close must still prevent application publication.
                    let (mut state, prepared) = machine
                        .snapshot_buffers
                        .settle_transfer(ready, envelope.backend.close())?;
                    if let Some((pending, prepared)) = prepared {
                        {
                            let _control = machine.control_gate.lock().map_err(|_| {
                                anyhow::anyhow!("control publication lock poisoned")
                            })?;
                            publish_staged(
                                &machine.domains,
                                pending,
                                envelope.retirement.as_ref(),
                                envelope.first_membership.as_ref(),
                                envelope.initialization_association.as_ref(),
                                Some(prepared.as_ref()),
                            )?;
                        }
                        cleanup_snapshots(
                            &machine.store,
                            machine.limits.max_snapshot_bytes,
                            &BackgroundCommits::Direct,
                        )?;
                        prepared.publish()?;
                    }
                    state.log_id = envelope.meta.last_log_id;
                    state.membership = envelope.meta.last_membership;
                    failure.complete();
                    Ok(())
                })();
            let result = match cleanup {
                Some(token) => match snapshot.transfer_permit() {
                    Ok(_permit) => machine
                        .snapshot_buffers
                        .settle_transfer(result, token.abandon()),
                    // A foreign source may have retired while the destination
                    // rejected its identity. Its own fence owns that cleanup.
                    Err(_) => result,
                },
                None => result,
            };
            drop(snapshot);
            scratch_guard.capture_result(result)
        })
        .await
        .map_err(|error| self.storage_failure(error))?
        .map_err(|error| self.storage_failure(error))
    }

    async fn get_current_snapshot(
        &mut self,
    ) -> Result<Option<Snapshot<TypeConfig>>, StorageError<u64>> {
        // OpenRaft runs builds concurrently with this read. A build publishes
        // a new manifest and deletes its predecessor's chunks, so the manifest,
        // its chunks and the control coverage are read under the same gate.
        let gate = self.snapshot_gate.clone().lock_owned().await;
        let domains = self.domains.clone();
        let limit = self.limits.max_snapshot_bytes;
        let snapshot_buffers = self.snapshot_buffers.clone();
        tokio::task::spawn_blocking(move || -> Result<_, ScratchOperationFailure> {
            let _gate = gate;
            let scratch_guard = snapshot_buffers.scratch_failure_guard()?;
            let result = (|| -> Result<_, ScratchOperationFailure> {
                domains.check_access()?;
                let result =
                    original_snapshot::transfer(&domains, limit, &snapshot_buffers, |_| Ok(true))?;
                domains.check_access()?;
                Ok::<_, ScratchOperationFailure>(result)
            })();
            scratch_guard.capture_result(result)
        })
        .await
        .map_err(err)?
        .map_err(err)
    }
}

#[cfg(test)]
mod tests;
