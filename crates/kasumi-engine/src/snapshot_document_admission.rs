//! Admission for live, payload-free document maps. Only snapshots whose
//! complete collection roster needs no secondary indexes or archive merge
//! can use the installed row roots for both startup and verified restore.
use super::StreamSummary;
use kasumi_types::{DocumentSlot, StoredDocument};
use std::sync::Arc;

// The canonical KASUMIT8 collection ends with these fields, two unsigned
// counters and a boolean. Match from EOF, so a lookalike inside the schema,
// name, index definition or an escaped string cannot classify the collection.
// Canonical decoding still checks the entire record before any document can
// be installed. The typed summary obtains this fact from the actual Vec.
const INDEXES: &[u8] = br#","indexes":[],"strict_read_audit":"#;
const EPOCH: &[u8] = br#"},"data_epoch":"#;
const MAPS: &[u8] = br#","documents":{},"archived_documents":{},"archived_document_bytes":"#;
const END: &[u8] = b"}]}";
const DIGITS: usize = u64::MAX.ilog10() as usize + 1;
const TAIL: usize = INDEXES.len() + 5 + EPOCH.len() + DIGITS + MAPS.len() + DIGITS + END.len();

pub(super) struct CollectionTail([u8; TAIL]);
impl Default for CollectionTail {
    fn default() -> Self {
        Self([0; TAIL])
    }
}

impl CollectionTail {
    pub(super) fn push(&mut self, bytes: &[u8]) {
        let take = bytes.len().min(TAIL);
        self.0.copy_within(take.., 0);
        self.0[TAIL - take..].copy_from_slice(&bytes[bytes.len() - take..]);
    }

    pub(super) fn unindexed(&self) -> bool {
        fn strip_counter(bytes: &[u8]) -> Option<&[u8]> {
            let start = bytes.iter().rposition(|byte| !byte.is_ascii_digit())? + 1;
            let digits = &bytes[start..];
            if digits.is_empty() || digits.len() > DIGITS || (digits.len() > 1 && digits[0] == b'0')
            {
                return None;
            }
            std::str::from_utf8(digits).ok()?.parse::<u64>().ok()?;
            Some(&bytes[..start])
        }
        self.0
            .strip_suffix(END)
            .and_then(strip_counter)
            .and_then(|bytes| bytes.strip_suffix(MAPS))
            .and_then(strip_counter)
            .and_then(|bytes| bytes.strip_suffix(EPOCH))
            .and_then(|bytes| {
                bytes
                    .strip_suffix(b"true")
                    .or_else(|| bytes.strip_suffix(b"false"))
            })
            .is_some_and(|bytes| bytes.ends_with(INDEXES))
    }
}

// DocumentMeasurement::descriptor validates every id with validate_name
// before insertion. Both String clones need the full 256-byte maximum. The
// slot and boxed descriptor use the same extra Arc/allocation allowance as
// lease_retention::document_slot_heap. The map stores its inline pair below.
const NAME: u64 = 256;
const SLOT: u64 =
    size_of::<DocumentSlot>() as u64 + size_of::<StoredDocument>() as u64 + 128 + 2 * NAME;
const WORD: u64 = size_of::<usize>() as u64;
const STRING: u64 = size_of::<String>() as u64;
const PAIR: u64 = size_of::<(String, Arc<DocumentSlot>)>() as u64;

/// imbl 7.0.2 nodes/btree.rs and config.rs: every non-root leaf contains at
/// least floor(slots / 3) pairs. Allow one extra sparse root per collection.
/// With L leaves, there are at most L branches (minimum fanout two) and
/// at most L separator strings (sum of child counts minus one per branch).
/// Charge full inline capacity even on minimum-fill nodes. Each Chunk has two
/// cursors. The branch has two chunks, a level and a discriminant. Include
/// both Arc counters on each node, plus the full heap key for each separator.
fn tree_bytes(rows: u64, collections: u64, slots: u64) -> Option<u64> {
    let leaves = rows.min(collections.checked_add(rows.checked_div(slots / 3)?)?);
    let leaf = slots.checked_mul(PAIR)?.checked_add(4 * WORD)?;
    let branch = slots
        .checked_mul(STRING)?
        .checked_add(slots.checked_add(1)?.checked_mul(WORD)?)?
        .checked_add(8 * WORD)?;
    leaves.checked_mul(leaf.checked_add(branch)?.checked_add(NAME)?)
}

// SnapshotIndexBuilder::finish_installed and CollectionIndexes::prepare
// both select LogicalIds::Rows, sharing the imbl roots. There is no second
// per-row ID set. Retain a complete original 4 KiB control allowance per
// populated map for roots, names and the ordered digest. Include the optional
// learned-scan model even when disabled: four fields of four 64-word spans,
// two 16-word exception arrays, two lengths and a "/"+64-byte key, plus
// prefix, Vec and model control. Allow two copies during construction.
const ORIGINAL: u64 = 4096;
const FIELD: u64 = (4 * 64 + 2 * 16 + 2) * size_of::<u32>() as u64 + STRING + 2 * 65;
const MODEL: u64 = 4 * FIELD + STRING + NAME + size_of::<Vec<()>>() as u64 + 2 * WORD + 8 + 128;
const COLLECTION: u64 = ORIGINAL + 2 * MODEL;

fn shared(summary: &StreamSummary) -> bool {
    let collections = summary.kinds[2].records;
    summary.kinds[3].records != 0
        && collections != 0
        && summary.unindexed_collections == collections
        && summary.kinds[4].records == 0
}

// read_placed inserts every live descriptor into one persistent map, moved
// into the generation. LogicalIds::rows only clones its imbl root. Neither
// rebind nor snapshot encoding mutates this map or duplicates its payloads.
// The individual record, model, root handles and transient decode work are
// budgeted separately. No such deduction applies to secondary indexes or
// collections merging archived rows.
pub(super) fn shared_bytes(summary: &StreamSummary) -> Option<u64> {
    if !shared(summary) {
        return Some(0);
    }
    let rows = summary.kinds[3].records;
    let collections = summary.kinds[2].records;
    let tree = tree_bytes(rows, collections, 16)?.max(tree_bytes(rows, collections, 6)?);
    rows.checked_mul(SLOT)?.checked_add(tree)
}

/// Extra allocations of compact_reopened before the new query roots
/// replace the old. The existing resident quote holds the original tree,
/// descriptors, all feed records, controls and model copies. Only the
/// unindexed case shared that tree instead of charging three whole owners.
pub(super) fn install_compaction(summary: &StreamSummary) -> Option<u64> {
    if !shared(summary) {
        return Some(0);
    }
    let rows = summary.kinds[3].records;
    let collections = summary.kinds[2].records;
    let tree = tree_bytes(rows, collections, 16)?.max(tree_bytes(rows, collections, 6)?);
    // get_mut never inserts or splits. It clones the map key and Arc
    // handle, not the boxed StoredDocument or its id. A replacement is
    // always a single inline Located variant. Feed aliases clone its Arc.
    const LOCATED: u64 = size_of::<DocumentSlot>() as u64 + 128 + NAME;
    let second = rows.checked_mul(LOCATED)?.checked_add(tree)?;

    // In addition to those two maps, the page iterator keeps a temporary
    // pre-update root. imbl lookup_mut copies at most one node per level.
    // Nonempty leaves and minimum fanout two give at most 1+ilog2(rows)
    // levels. Budget every path separately, with 16 full heap keys per
    // leaf or branch, plus a fixed cursor / last-key allowance.
    const LEAF: u64 = 16 * (PAIR + NAME) + 4 * WORD;
    const BRANCH: u64 = 16 * (STRING + NAME) + 17 * WORD + 8 * WORD;
    let path = u64::from(rows.ilog2() + 1).checked_mul(LEAF.max(BRANCH) + 128)?;
    let page = u64::try_from(crate::document_store::COMPACTION_PAGE_ROWS).ok()?;
    second
        .checked_add(page.checked_mul(path)?)?
        .checked_add(64 << 10)
}

pub(super) fn resident_bytes(summary: &StreamSummary) -> Option<u64> {
    let rows = summary.kinds[3].records;
    let collections = summary.kinds[2].records;
    if !shared(summary) {
        return rows.checked_mul(ORIGINAL);
    }
    // Collection frames pay for the definitions. A single eligible row can
    // also initialize an entire learned model and a sparse map root. At most
    // min(rows, collections) collections can own these document allocations.
    // The old linear rate is not an upper bound for such sparse maps.
    shared_bytes(summary)?.checked_add(rows.min(collections).checked_mul(COLLECTION)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot_codec::{Encoder, Record, StreamInspector, inspect, tests::state, visit};
    use kasumi_types::{
        CollectionDefinition, CollectionRetentionClass, CollectionState, CollectionWriteMode,
        Document, IndexDefinition, IndexField, OwnedDocument, ScalarType,
    };

    fn collection(name: &str, indexed: bool, strict: bool) -> Record {
        let indexes = if indexed {
            vec![IndexDefinition {
                name: "secondary".into(),
                fields: vec![IndexField {
                    path: "/title".into(),
                    kind: ScalarType::String,
                }],
                unique: false,
                text: None,
            }]
        } else {
            vec![]
        };
        Record::Collection(
            name.into(),
            CollectionState {
                definition: Arc::new(CollectionDefinition {
                    name: name.into(),
                    write_mode: CollectionWriteMode::Mutable,
                    retention_class: CollectionRetentionClass::Operational,
                    schema: serde_json::json!({
                        "description": std::str::from_utf8(INDEXES).unwrap(),
                        "nested": {"indexes": [], "strict_read_audit": false}
                    }),
                    indexes,
                    strict_read_audit: strict,
                }),
                data_epoch: if strict { 0 } else { u64::MAX },
                documents: Default::default(),
                archived_documents: Default::default(),
                archived_document_bytes: if strict { 0 } else { usize::MAX },
            },
        )
    }

    #[test]
    fn only_the_canonical_collection_suffix_can_prove_empty_indexes() {
        for indexed in [false, true] {
            for strict in [false, true] {
                let record = collection("escaped\"\\名", indexed, strict);
                let wire = serde_json::to_vec(&record).unwrap();
                for split in 0..=wire.len() {
                    let mut tail = CollectionTail::default();
                    tail.push(&wire[..split]);
                    tail.push(&wire[split..]);
                    assert_eq!(tail.unindexed(), !indexed);
                    tail.push(b" ");
                    assert!(!tail.unindexed());
                }
            }
        }
    }

    fn inspect_documents(indexed: bool) -> StreamSummary {
        let mut wire = Vec::new();
        let mut output = Encoder::new(&mut wire).unwrap();
        output.record(Record::Header(Box::new(state()))).unwrap();
        output.record(collection("first", false, false)).unwrap();
        output.record(collection("second", indexed, true)).unwrap();
        for number in 0..128 {
            let document = Document {
                id: format!("{}{number:06}", "x".repeat(NAME as usize - 6)),
                version: 1,
                body: serde_json::json!({"title":"record"}),
            };
            kasumi_types::validate_name(&document.id).unwrap();
            output
                .record(Record::Document(
                    "first".into(),
                    OwnedDocument::Pending(Arc::new(document)),
                ))
                .unwrap();
        }
        output.finish().unwrap();
        let mut streamed = StreamInspector::new();
        for part in wire.chunks(1) {
            streamed.push(part).unwrap();
        }
        let layout = streamed.finish().unwrap();
        assert_eq!(layout, inspect(&mut wire.as_slice()).unwrap());
        assert_eq!(
            layout,
            visit::<anyhow::Error>(&mut wire.as_slice(), |_, _| Ok(())).unwrap()
        );
        layout
    }

    #[test]
    fn every_collection_must_qualify_and_legacy_classes_keep_their_charge() {
        assert!(kasumi_types::validate_name(&"x".repeat(NAME as usize + 1)).is_err());
        let mut layout = inspect_documents(false);
        let original = layout.kinds[3].records * ORIGINAL;
        let compact = resident_bytes(&layout).unwrap();
        assert!(compact >= layout.kinds[3].records * SLOT);
        assert!(compact < original);
        let mut unknown = layout;
        unknown.unindexed_collections = 0;
        assert_eq!(resident_bytes(&unknown), Some(original));
        assert_eq!(shared_bytes(&unknown), Some(0));
        assert!(shared_bytes(&layout).unwrap() >= layout.kinds[3].records * SLOT);
        assert_eq!(
            unknown.materialization_workspace().unwrap()
                - layout.materialization_workspace().unwrap(),
            3 * (original - compact) + 2 * shared_bytes(&layout).unwrap()
        );
        assert_eq!(
            unknown.document_workspace().unwrap(),
            layout.document_workspace().unwrap()
        );
        assert_eq!(
            unknown.index_workspace().unwrap(),
            layout.index_workspace().unwrap()
        );
        let indexed = inspect_documents(true);
        assert_eq!(resident_bytes(&indexed), Some(original));
        assert_eq!(shared_bytes(&indexed), Some(0));
        layout.add(4, 1).unwrap();
        assert_eq!(shared_bytes(&layout), Some(0));
        assert_eq!(resident_bytes(&layout), Some(original));
    }

    #[test]
    fn sparse_collections_keep_their_root_and_model_allowance() {
        let mut layout = StreamSummary::empty();
        for _ in 0..8 {
            layout.add(2, 256).unwrap();
            layout.unindexed_collection().unwrap();
        }
        assert_eq!(resident_bytes(&layout), Some(0));
        for count in 1..=8 {
            layout.add(3, 128).unwrap();
            let quote = resident_bytes(&layout).unwrap();
            assert!(quote >= count * (SLOT + COLLECTION));
            assert!(quote > count * ORIGINAL);
        }
    }

    // Admission regression only. Use the real bookkeeping, audit pool,
    // protected headroom and disk metadata costs inside the same cap.
    fn check_restore_handoff(layout: &StreamSummary, limit: u64) {
        use crate::admission::{AdmissionConfig, NodeAdmission};
        use kasumi_types::AuditRetentionBudget;
        let root = kasumi_store::test_utils::private_tempdir().unwrap();
        let (mut persistent, mut scratch) =
            crate::test_utils::fixture_disk_configs(root.path()).unwrap();
        persistent.max_bytes = 48 << 30;
        persistent.max_open_files = 256;
        persistent.max_open_directories = 128;
        persistent.max_persistent_files = 32768;
        persistent.max_persistent_subdirectories = 4096;
        persistent.max_depth = 64;
        persistent.max_name_bytes = 255;
        scratch.max_bytes = limit;
        let metadata =
            crate::test_utils::isolated_disk_metadata_bytes(&persistent, &scratch).unwrap();
        let node = NodeAdmission::with_fixed_memory(
            AdmissionConfig {
                max_inflight_bytes: Some(limit),
                ..Default::default()
            },
            15 << 29,
            0,
        )
        .unwrap();
        let _disks = node.reserve_resident(metadata).unwrap();
        let _service = node
            .reserve_resident(AuditRetentionBudget::MAINTENANCE_BYTES)
            .unwrap();
        let _audit = crate::audit_maintenance::NodeAuditMaintenance::install(&node).unwrap();
        let replay = node
            .reserve_waiting(crate::backup_verify::REPLAY_BYTES as u64, None)
            .unwrap();
        let work = node
            .reserve(layout.index_workspace().unwrap(), None)
            .unwrap();
        let target = layout.materialization_workspace().unwrap();
        let duplicated = target + 2 * shared_bytes(layout).unwrap();
        assert!(work.handoff_workspace(&node, duplicated).is_err());
        work.handoff_workspace(&node, target)
            .unwrap_or_else(|error| {
                panic!(
                    "handoff of {target} bytes with {metadata} disk bytes and {:?}: {error}",
                    node.snapshot()
                );
            });
        assert!(node.snapshot().reserved_bytes <= limit);
        drop(work);
        drop(replay);

        // A separate follower install, with the very same disk, service
        // and audit costs. Keep an earlier reader alive and charge a new
        // application source independently of both workflow phases. The
        // source acquisition also enforces the governor's cache floor.
        let baseline = node.snapshot().reserved_bytes;
        let previous = node.reserve_waiting(4 << 20, None).unwrap();
        let mut receiver = node.reserve(64 << 20, None).unwrap();
        let peak = layout.install_workspace().unwrap();
        assert!(peak >= target);
        assert!(
            peak >= layout.materialization_resident_workspace().unwrap()
                + install_compaction(layout).unwrap()
        );
        assert!(peak < target + shared_bytes(layout).unwrap());
        receiver.reserve_additional(peak - (64 << 20)).unwrap();
        let selected = node
            .reserve_application_source(32 << 20)
            .unwrap_or_else(|error| {
                panic!(
                    "install {peak} with {metadata} disk bytes and {:?}: {error}",
                    node.snapshot()
                );
            });
        let users = (4 + 32) << 20;
        assert_eq!(node.snapshot().reserved_bytes, baseline + users + peak);
        assert!(node.snapshot().reserved_bytes <= limit);
        // The receiver cannot spend another live user's charge. Its own
        // retirement cannot refund either independent generation grant.
        assert!(node.reserve_waiting(limit - baseline - peak, None).is_err());
        drop(receiver);
        assert_eq!(node.snapshot().reserved_bytes, baseline + users);
        drop((previous, selected));
        assert_eq!(node.snapshot().reserved_bytes, baseline);
    }

    #[test]
    fn document_map_bound_scales_with_slots_and_checks_all_counts() {
        // Arithmetic only. This does not measure physical scratch or process memory.
        let mut layout = StreamSummary::empty();
        layout.add(0, 4096).unwrap();
        for _ in 0..2 {
            layout.add(2, 1024).unwrap();
            layout.unindexed_collection().unwrap();
        }
        let rows = 98_400;
        for _ in 0..rows {
            layout.add(3, 33 << 10).unwrap();
        }
        layout.record_work(3, 1 << 20).unwrap();
        let before_feed = layout.materialization_workspace().unwrap();
        for _ in 0..4096 {
            layout.add(10, 33 << 10).unwrap();
        }
        layout.record_work(10, 1 << 20).unwrap();
        let total = layout.materialization_workspace().unwrap();
        assert_eq!(total - before_feed, 4096 * 8192 * 3);
        assert!(total < rows * (32 << 10) / 4);
        assert!(rows * ORIGINAL * 3 > rows * (32 << 10) / 4);
        check_restore_handoff(&layout, rows * (32 << 10) / 4);

        let mut overflow = layout;
        overflow.kinds[3].records = u64::MAX;
        assert!(overflow.materialization_workspace().is_err());
        assert!(install_compaction(&overflow).is_none());
        assert!(overflow.install_workspace().is_err());
        overflow = layout;
        overflow.kinds[2].records = u64::MAX;
        overflow.unindexed_collections = u64::MAX;
        assert!(overflow.materialization_workspace().is_err());
        assert!(overflow.unindexed_collection().is_err());
    }
}
