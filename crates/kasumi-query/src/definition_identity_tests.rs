//! Regression and opt-in timing coverage for the installed write path.
use super::*;
use crate::source_test_utils::{
    FixtureChanges, FixtureRecords, ResidentSource, pending, pending_document, query_memory,
};
use serde_json::json;
use std::convert::Infallible;

fn collection(schema_bytes: usize) -> CollectionState {
    let mut schema = json!({
        "type": "object", "required": ["key"],
        "properties": {"key": {"type": "string"}}
    });
    if schema_bytes > 0 {
        schema["description"] = json!("");
        schema["description"] =
            json!("x".repeat(schema_bytes - serde_json::to_vec(&schema).unwrap().len()));
    }
    CollectionState {
        definition: Arc::new(CollectionDefinition {
            name: "docs".into(),
            write_mode: CollectionWriteMode::Mutable,
            retention_class: CollectionRetentionClass::Operational,
            strict_read_audit: false,
            schema,
            indexes: vec![IndexDefinition {
                name: "key".into(),
                fields: vec![IndexField {
                    path: "/key".into(),
                    kind: ScalarType::String,
                }],
                unique: true,
                text: None,
            }],
        }),
        data_epoch: 1,
        documents: (0..64)
            .map(|n| {
                let id = format!("doc-{n}");
                (
                    id.clone(),
                    pending(Document {
                        id,
                        version: 1,
                        body: json!({"key": format!("key-{n}")}),
                    }),
                )
            })
            .collect(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    }
}

fn installed(collection: &CollectionState) -> QueryIndexes {
    QueryIndexes::build_installed_with_residency(
        [FixtureRecords { collection }],
        TextResidency::Resident,
    )
    .unwrap()
}

fn change(previous: &CollectionState, body: Value) -> CollectionState {
    let mut next = previous.clone();
    next.data_epoch += 1;
    next.documents.insert(
        "doc-0".into(),
        pending(Document {
            id: "doc-0".into(),
            version: next.data_epoch,
            body,
        }),
    );
    next
}

fn write(
    indexes: &QueryIndexes,
    previous: &CollectionState,
    next: &CollectionState,
    changed: &BTreeSet<String>,
) -> Result<QueryIndexes> {
    indexes
        .schema_validator(&next.definition)?
        .validate_document(
            &next.definition,
            &pending_document(&next.documents["doc-0"]).body,
        )?;
    let delta = || FixtureChanges {
        previous,
        next,
        changed,
        indexes,
    };
    indexes
        .validate_unique_changes([delta()])
        .map_err(ReadFailure::into_query_error)?;
    indexes
        .update::<FixtureRecords<'_>, _>([IndexUpdate::Delta(delta())])
        .map_err(ReadFailure::into_query_error)
}

fn check_output(actual: &QueryIndexes, expected: &QueryIndexes, next: &CollectionState) {
    assert_eq!(
        actual.structured_layout_sha256(),
        expected.structured_layout_sha256()
    );
    assert_eq!(
        actual.collections["docs"].schema_sha256,
        expected.collections["docs"].schema_sha256
    );
    // Compare the entire directory, including keys unrelated to the mutation.
    assert!(
        actual
            .visit_structured_changes::<Infallible>(expected, |_, _, _| Ok(false))
            .unwrap()
    );
    let query = |indexes: &QueryIndexes| {
        indexes
            .execute(
                &ResidentSource {
                    collection: next,
                    indexes,
                },
                &QueryRequest::new("docs").filter(Filter::new().eq("/key", "new")),
                &Limits::default(),
                &mut query_memory(),
            )
            .unwrap()
    };
    let response = query(actual);
    assert_eq!(response, query(expected));
    assert_eq!(response.rows.len(), 1);
    assert_eq!(response.rows[0].id, "doc-0");
}

#[test]
fn installed_writes_preserve_checks_and_digest_identity() {
    let old = collection(128 * 1024);
    let indexes = installed(&old);
    let reference = QueryIndexes::build([FixtureRecords { collection: &old }]).unwrap();
    let changed = BTreeSet::from(["doc-0".into()]);
    let next = change(&old, json!({"key":"new"}));
    let before = validation::schema_digest_count();
    let updated = write(&indexes, &old, &next, &changed).unwrap();
    assert_eq!(validation::schema_digest_count(), before);
    assert!(
        updated.collections["docs"]
            .validator
            .matches(&next.definition)
    );
    check_output(&updated, &installed(&next), &next);
    for (body, code) in [
        (json!({}), ErrorCode::SchemaViolation),
        (json!({"key":"key-1"}), ErrorCode::Conflict),
    ] {
        let invalid = change(&old, body);
        let error = write(&indexes, &old, &invalid, &changed).unwrap_err();
        assert_eq!(error.code, code);
        assert_eq!(
            error,
            write(&reference, &old, &invalid, &changed).unwrap_err()
        );
    }
}

#[test]
fn snapshot_validator_recognizes_only_its_original_arc() {
    let mut rows = collection(0);
    Arc::make_mut(&mut rows.definition).indexes.clear();
    let mut snapshot = SnapshotIndexBuilder::for_installed_rows();
    snapshot.add_collection(&rows.definition).unwrap();
    for document in rows.documents.values() {
        snapshot
            .add_document("docs", pending_document(document))
            .unwrap();
    }
    let indexes = snapshot
        .finish_installed::<Error>(
            TextResidency::Directory,
            &BTreeMap::from([("docs".into(), rows.clone())]),
            || Ok(()),
        )
        .unwrap();
    let before = validation::schema_digest_count();
    indexes.schema_validator(&rows.definition).unwrap();
    assert_eq!(validation::schema_digest_count(), before);
    indexes
        .schema_validator(&(*rows.definition).clone())
        .unwrap();
    assert_eq!(validation::schema_digest_count(), before + 1);
    assert_eq!(
        indexes.structured_layout_sha256(),
        installed(&rows).structured_layout_sha256()
    );
}

#[test]
fn replacement_rebinds_only_the_new_validated_owner() {
    let old = collection(0);
    let indexes = installed(&old);
    let mut next = old.clone();
    Arc::make_mut(&mut next.definition).schema["properties"]["key"]["minLength"] = json!(3);
    let replaced = indexes
        .update::<_, FixtureChanges<'_>>([IndexUpdate::Replace {
            previous: &old,
            source: FixtureRecords { collection: &next },
        }])
        .unwrap();
    let rebuilt = QueryIndexes::default()
        .update::<_, FixtureChanges<'_>>([IndexUpdate::Rebuild(FixtureRecords {
            collection: &next,
        })])
        .unwrap();
    for new in [&replaced, &rebuilt] {
        let before = validation::schema_digest_count();
        assert_eq!(
            new.validate_document(&next.definition, &json!({"key":"a"}))
                .unwrap_err()
                .code,
            ErrorCode::SchemaViolation
        );
        assert_eq!(validation::schema_digest_count(), before);
        new.validate_document(&old.definition, &json!({"key":"a"}))
            .unwrap();
        assert_eq!(validation::schema_digest_count(), before + 1);
        assert_ne!(
            new.structured_layout_sha256(),
            indexes.structured_layout_sha256()
        );
        assert_eq!(
            new.structured_layout_sha256(),
            installed(&next).structured_layout_sha256()
        );
    }
    // A change outside the schema still invalidates the old delta owner.
    let mut other = old.clone();
    Arc::make_mut(&mut other.definition).strict_read_audit = true;
    let changed = BTreeSet::from(["doc-0".into()]);
    let bad = || FixtureChanges {
        previous: &other,
        next: &other,
        changed: &changed,
        indexes: &indexes,
    };
    let error = indexes
        .validate_unique_changes([bad()])
        .unwrap_err()
        .into_query_error();
    assert_eq!(error.code, ErrorCode::Corruption);
    assert_eq!(
        indexes
            .update::<FixtureRecords<'_>, _>([IndexUpdate::Delta(bad())])
            .unwrap_err()
            .into_query_error(),
        error
    );
}

#[test]
fn expired_and_separately_allocated_definitions_cannot_reuse_identity() {
    let mut old = collection(0);
    let indexes = installed(&old);
    let owner = &indexes.collections["docs"].validator.definition;
    assert_eq!(Arc::strong_count(&old.definition), 1);
    assert!(Arc::get_mut(&mut old.definition).is_none());
    let mut separate = change(&old, json!({"key":"new"}));
    separate.definition = Arc::new((*old.definition).clone());
    let before = validation::schema_digest_count();
    let updated = write(&indexes, &old, &separate, &BTreeSet::from(["doc-0".into()])).unwrap();
    assert_eq!(validation::schema_digest_count(), before + 1);
    assert!(
        !updated.collections["docs"]
            .validator
            .matches(&separate.definition)
    );
    // Arc::make_mut disassociates every weak observer, even with one strong
    // owner. The original allocation stays reserved until the last weak drops.
    Arc::make_mut(&mut old.definition).schema = json!(false);
    assert!(owner.upgrade().is_none());
    assert_ne!(owner.as_ptr(), Arc::as_ptr(&old.definition));
    assert_eq!(
        indexes
            .validate_document(&old.definition, &json!({"key":"a"}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    Arc::make_mut(&mut old.definition).schema = json!({"description":"x".repeat(256 * 1024)});
    assert_eq!(
        indexes
            .schema_validator(&old.definition)
            .err()
            .unwrap()
            .message,
        "schema exceeds 256 KiB"
    );
}

struct Detached<'a> {
    owner: SourceIdentity<'a>,
    records: FixtureRecords<'a>,
}

impl CollectionRecords for Detached<'_> {
    type Failure = Infallible;
    fn identity(&self) -> SourceIdentity<'_> {
        self.owner
    }
    fn definition(&self) -> &CollectionDefinition {
        self.records.definition()
    }
    fn visit_records(
        &self,
        lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        self.records.visit_records(lend)
    }
}

#[test]
fn detached_records_never_bind_an_unchecked_definition() {
    let rows = collection(0);
    let mut other = rows.clone();
    Arc::make_mut(&mut other.definition).schema = json!(false);
    for owner in [
        SourceIdentity::new(&other, "fixture", "incarnation", "docs"),
        SourceIdentity::new(&other.data_epoch, "fixture", "incarnation", "docs"),
    ] {
        let indexes = QueryIndexes::build_installed_with_residency(
            [Detached {
                owner,
                records: FixtureRecords { collection: &rows },
            }],
            TextResidency::Resident,
        )
        .unwrap();
        let before = validation::schema_digest_count();
        indexes
            .validate_document(&rows.definition, &json!({"key":"a"}))
            .unwrap();
        assert_eq!(
            indexes
                .validate_document(&other.definition, &json!({"key":"a"}))
                .unwrap_err()
                .code,
            ErrorCode::SchemaViolation
        );
        assert_eq!(validation::schema_digest_count(), before + 2);
    }
}

/// cargo test --release -p kasumi-query --lib bench_definition_identity -- --ignored --nocapture
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
#[ignore = "paired release-mode write timings"]
fn bench_definition_identity() {
    use std::{
        hint::black_box,
        time::{Duration, Instant},
    };

    // Separate CPU work from time waiting to run on a busy build host.
    fn thread_time() -> Duration {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: time is writable for the entire call.
        let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) };
        assert_eq!(status, 0);
        Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
    }

    for (schema_bytes, repetitions) in [(0, 10_000), (128 * 1024, 300)] {
        let old = collection(schema_bytes);
        let next = change(&old, json!({"key":"new"}));
        let changed = BTreeSet::from(["doc-0".into()]);
        // A unique field gives both builds the same resident posting and ID
        // layout. The standalone build runs the original three digest checks.
        let checked = QueryIndexes::build([FixtureRecords { collection: &old }]).unwrap();
        let bound = installed(&old);
        let run = |indexes| write(indexes, &old, &next, &changed).unwrap();
        let expected = installed(&next);
        for indexes in [&checked, &bound] {
            check_output(&run(indexes), &expected, &next);
            for _ in 0..20 {
                black_box(run(indexes));
            }
        }
        let mut samples = [Vec::new(), Vec::new()];
        for i in 0..9 {
            for side in [i % 2, 1 - i % 2] {
                let indexes = [&checked, &bound][side];
                let cpu = thread_time();
                let wall = Instant::now();
                for _ in 0..repetitions {
                    black_box(run(black_box(indexes)));
                }
                samples[side].push([thread_time() - cpu, wall.elapsed()]);
            }
        }
        for (clock, label) in ["cpu", "wall"].into_iter().enumerate() {
            let [baseline, optimized] = samples.each_mut().map(|times| {
                times.sort_unstable_by_key(|sample| sample[clock]);
                times[times.len() / 2][clock].as_secs_f64() * 1e9 / repetitions as f64
            });
            eprintln!(
                "schema_bytes={} writes_per_sample={repetitions} pairs=9 median_{label}_ns_per_write checked={baseline:.0} installed={optimized:.0} speedup={:.2}x outputs=equal",
                serde_json::to_vec(&old.definition.schema).unwrap().len(),
                baseline / optimized,
            );
        }
    }
}
