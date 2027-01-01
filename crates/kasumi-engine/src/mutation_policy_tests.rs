use super::*;
use serde_json::json;
use std::cell::Cell;

thread_local! {
    // Force the original authorize_state call for every item in this thread.
    pub(super) static FULL_SCAN: Cell<bool> = const { Cell::new(false) };
}

fn database_metadata(instance: u128, expires_at_ms: u64) -> RequestAuthorization {
    // Only the serialized credential is available during ordered replay.
    serde_json::from_value(json!({
        "kind": "credential",
        "resource": CredentialResource::Database { incarnation: uuid::Uuid::from_u128(instance) },
        "expires_at_ms": expires_at_ms,
    }))
    .unwrap()
}

struct Fixture {
    engine: TenantEngine,
    disk: Arc<kasumi_store::ScratchDisk>,
    _directory: tempfile::TempDir,
    caller: RequestContext,
    admin: RequestContext,
}

impl Fixture {
    fn new(grants: usize) -> Self {
        let mut caller =
            RequestContext::trusted("tenant", "worker-0000", [Action::Read, Action::Write]);
        caller.authorization = database_metadata(1, 1000);
        let admin = RequestContext::trusted("tenant", "operator", [Action::Admin]);
        let mut policy = Policy::default();
        policy.grants.push(Grant {
            principal: admin.principal.clone(),
            collection: None,
            actions: admin.scopes.clone(),
        });
        for i in 1..grants - 2 {
            policy.grants.push(Grant {
                principal: format!("worker-{i:04}"),
                collection: Some("invoices".into()),
                actions: BTreeSet::from([Action::Read]),
            });
        }
        for name in ["invoices", "orders"] {
            policy.grants.push(Grant {
                principal: caller.principal.clone(),
                collection: Some(name.into()),
                actions: caller.scopes.clone(),
            });
        }
        let directory = kasumi_store::test_utils::private_tempdir().unwrap();
        let fixture = Self {
            engine: TenantEngine::new(
                caller.tenant.clone(),
                uuid::Uuid::from_u128(1).to_string(),
                policy,
                Limits::default(),
            )
            .unwrap(),
            disk: kasumi_store::ScratchDisk::fixture(
                directory.path().join("scratch"),
                kasumi_store::test_utils::TestDiskMemory::new(64 << 20, 64),
            ),
            _directory: directory,
            caller,
            admin,
        };
        for name in ["invoices", "orders"] {
            fixture
                .apply(
                    &fixture.admin,
                    Operation::CreateCollection(CollectionDefinition {
                        name: name.into(),
                        schema: json!({"type":"object"}),
                        indexes: vec![],
                        strict_read_audit: false,
                        retention_class: CollectionRetentionClass::Operational,
                        write_mode: CollectionWriteMode::Mutable,
                    }),
                )
                .unwrap();
        }
        fixture
    }

    fn apply(&self, context: &RequestContext, operation: Operation) -> Result<WriteReceipt> {
        let revision = self.engine.generation().unwrap().state.revision + 1;
        self.engine
            .apply_command(
                &self.disk,
                revision,
                Command {
                    context: context.clone(),
                    timestamp_ms: revision,
                    operation,
                },
            )
            .unwrap()
    }

    fn request(
        &self,
        writes: usize,
        assertions: usize,
        alternating: bool,
    ) -> AdmitMutationCapacity {
        let generation = self.engine.generation().unwrap();
        let state = &generation.state;
        let name = |i: usize| {
            if alternating && i % 2 == 1 {
                "invoices"
            } else {
                "orders"
            }
        };
        let mut batch = MutationBatch::with_key("import").read_set([ReadAssertion::Snapshot {
            incarnation: state.incarnation.clone(),
            policy_epoch: state.policy_epoch,
            schema_epoch: state.schema_epoch,
        }]);
        for i in 0..writes {
            batch = batch.insert(name(i), format!("row-{i}"), json!({"value": i}));
        }
        for i in 1..assertions {
            batch.read_set.push(ReadAssertion::Document {
                collection: name(i).into(),
                id: format!("guard-{i}"),
                expected: ReadPrecondition::Absent,
            });
        }
        AdmitMutationCapacity {
            expected_incarnation: state.incarnation.clone(),
            batch,
        }
    }
}

#[test]
fn capacity_checks_each_grant_and_keeps_validation_order() {
    let fixture = Fixture::new(8);
    let mut state = fixture.engine.generation().unwrap().state.clone();
    let mut request = fixture.request(5, 6, true);
    request.batch.read_set.push(ReadAssertion::Collection {
        collection: "orders".into(),
        data_epoch: 0,
    });
    let admit = |state: &TenantState, request: &AdmitMutationCapacity| {
        let [reference, current] = [true, false].map(|full| {
            FULL_SCAN.set(full);
            admit_mutation_capacity(state, &fixture.caller, request)
        });
        assert_eq!(reference, current);
        current
    };
    assert_eq!(
        admit(&state, &request).unwrap().batch_digest,
        request.batch.digest().unwrap()
    );
    for action in [Action::Read, Action::Write] {
        let grant = &mut Arc::make_mut(&mut state.policy).grants[6];
        assert_eq!(grant.collection.as_deref(), Some("invoices"));
        grant.actions.remove(&action);
        assert_eq!(
            admit(&state, &request).unwrap_err().code,
            ErrorCode::Forbidden
        );
        Arc::make_mut(&mut state.policy).grants[6]
            .actions
            .insert(action);
    }

    let mut repeated = fixture.request(3, 4, false);
    Arc::make_mut(&mut state.policy).grants[7]
        .actions
        .remove(&Action::Read);
    assert_eq!(
        admit(&state, &repeated).unwrap_err().code,
        ErrorCode::Forbidden
    );
    repeated
        .batch
        .operations
        .push(repeated.batch.operations[1].clone());
    assert_eq!(
        admit(&state, &repeated).unwrap_err(),
        Error::new(
            ErrorCode::InvalidArgument,
            "future mutation repeats a target",
        )
    );
    repeated.batch.operations.pop();
    repeated.batch.operations[1] = Mutation::delete("orders", "", Precondition::Any);
    assert_eq!(
        admit(&state, &repeated).unwrap_err(),
        validate_name("").unwrap_err()
    );
}

#[test]
fn ordered_replay_rechecks_each_action_and_collection_before_receipt_lookup() {
    let fixture = Fixture::new(3);
    let caller = &fixture.caller;
    let mut request = fixture.request(4, 4, false);
    request.batch.read_set.push(ReadAssertion::Collection {
        collection: "invoices".into(),
        data_epoch: fixture.engine.generation().unwrap().state.collections["invoices"].data_epoch,
    });
    let operation = Operation::Mutate(request.batch.clone());
    let receipt = fixture.apply(caller, operation.clone()).unwrap();
    let before = fixture.engine.generation().unwrap();
    let policy = before.state.policy.as_ref().clone();
    let head = before.receipts.head().clone();
    drop(before);
    let denied = Error::new(ErrorCode::Forbidden, "operation access denied");
    for authorization in [
        database_metadata(2, 1000),
        database_metadata(1, receipt.revision + 2),
    ] {
        let mut other = caller.clone();
        other.authorization = authorization;
        assert_eq!(
            fixture.apply(&other, operation.clone()).unwrap_err().code,
            ErrorCode::Unauthorized
        );
    }
    let mut write_only = caller.clone();
    write_only.scopes.remove(&Action::Read);
    assert_eq!(
        fixture.apply(&write_only, operation.clone()).unwrap_err(),
        denied
    );

    for (index, action) in [(1, Action::Read), (2, Action::Write), (2, Action::Read)] {
        let mut revoked = policy.clone();
        revoked.grants[index].actions.remove(&action);
        fixture
            .apply(&fixture.admin, Operation::SetPolicy(revoked))
            .unwrap();
        assert_eq!(
            fixture.apply(caller, operation.clone()).unwrap_err(),
            denied
        );
        assert_eq!(fixture.engine.generation().unwrap().receipts.head(), &head);
    }
    fixture
        .apply(&fixture.admin, Operation::SetPolicy(policy))
        .unwrap();
    assert_eq!(fixture.apply(caller, operation).unwrap(), receipt);
    request.batch.operations[1] = Mutation::delete("orders", "", Precondition::Any);
    request.batch = request.batch.delete("restricted", "row");
    assert_eq!(
        fixture
            .apply(caller, Operation::Mutate(request.batch))
            .unwrap_err(),
        denied
    );
    assert_eq!(fixture.engine.generation().unwrap().receipts.head(), &head);
}

/// cargo test --release --locked -p kasumi-engine --lib compare_mutation_policy_scans -- --ignored --nocapture --test-threads=1
#[test]
#[ignore = "paired release benchmark"]
fn compare_mutation_policy_scans() {
    use std::hint::black_box;
    use std::time::Instant;

    fn paired<T: PartialEq + std::fmt::Debug>(label: &str, expected: T, run: impl Fn() -> T) {
        let mut samples = [Vec::new(), Vec::new()];
        for round in 0..23 {
            for index in [round % 2, 1 - round % 2] {
                FULL_SCAN.set(index == 0);
                let start = Instant::now();
                let actual = black_box(run());
                let elapsed = start.elapsed();
                assert_eq!(actual, expected);
                if round >= 2 {
                    samples[index].push(elapsed);
                }
            }
        }
        FULL_SCAN.set(false);
        let [full, local] = samples.map(|mut times| {
            times.sort_unstable();
            times[times.len() / 2].as_secs_f64() * 1e6
        });
        eprintln!(
            "{label} median_wall_us full={full:.2} local={local:.2} speedup={:.2}x",
            full / local
        );
    }

    for (grants, writes, assertions, alternating) in [
        (3, 1, 1, false),
        (3, 256, 512, false),
        (3, 256, 512, true),
        (128, 256, 512, false),
        (1024, 256, 1, false),
        (1024, 1, 512, false),
        (1024, 256, 512, false),
        (1024, 256, 512, true),
    ] {
        let fixture = Fixture::new(grants);
        let request = fixture.request(writes, assertions, alternating);
        eprintln!(
            "grants={grants} writes={writes} assertions={assertions} alternating={alternating}"
        );
        {
            let generation = fixture.engine.generation().unwrap();
            let admit =
                || admit_mutation_capacity(&generation.state, &fixture.caller, &request).unwrap();
            paired("capacity", admit(), admit);
        }

        // Select a real receipt once. Prepare every replay against exactly that
        // generation, without publishing observations or accumulating audit rows.
        let operation = Operation::Mutate(request.batch);
        let original = fixture.apply(&fixture.caller, operation.clone()).unwrap();
        let owner = ApplyOwner::lock_validation(&fixture.engine).unwrap();
        let state = &owner.current().state;
        let command = Command {
            context: fixture.caller.clone(),
            timestamp_ms: state.revision + 1,
            operation,
        };
        let applied = crate::staged_terminal::AppliedIdentity {
            incarnation: state.incarnation.clone(),
            revision: state.revision + 1,
            timestamp_ms: command.timestamp_ms,
            command_sha256: staged_digest(&command).unwrap().0,
            origin: crate::staged_terminal::AppliedOrigin::Fixture,
        };
        let scope = ApplyScope::Fixture(fixture.disk.clone());
        paired("replay", original, || {
            fixture
                .engine
                .prepare_command_ordered(&owner, &command, &applied, &scope)
                .unwrap()
                .outcome
                .unwrap()
        });
    }
}
