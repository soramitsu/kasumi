use super::*;
use kasumi_store::{
    NodeReadPhase, NodeStore, StorageAccess, StorageCensusDisposition, TenantPointReadFailure,
    test_utils::LocalKeyProvider,
};

struct Installation {
    storage: crate::test_utils::FixtureStorage,
    node: NodeStore,
    stores: Arc<TenantStorageSet>,
    audit: Arc<SecurityAudit>,
    access: StorageAccess,
    incarnation: uuid::Uuid,
    directory: tempfile::TempDir,
}
impl Installation {
    async fn new() -> crate::test_fixture_failure::FixtureResult<Self> {
        Self::with_node_budget(None).await
    }

    async fn with_node_budget(
        node_budget: Option<u64>,
    ) -> crate::test_fixture_failure::FixtureResult<Self> {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let (persistent_config, scratch_config) =
            crate::test_utils::fixture_disk_configs(directory.path())?;
        // The positive installation admits its actual fixed owners and all
        // mandatory floors separately from the declared workload allowance.
        let mut config = super::existing_replicated_tests::replica_budget::planned_config(
            &persistent_config,
            &scratch_config,
        )?;
        if let Some(budget) = node_budget {
            config.high_water_bytes = Some(budget);
            config.max_inflight_bytes = Some(budget);
        }
        let admission = crate::admission::NodeAdmission::with_fixed_memory(
            config,
            node_budget.unwrap_or(2 << 30),
            0,
        )?;
        let storage = crate::test_utils::FixtureStorage::with_admission(
            &persistent_config,
            &scratch_config,
            admission.clone(),
        )?;
        let node = storage.create_new(
            directory.path().join("persistent/node.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )?;
        let incarnation = uuid::Uuid::new_v4();
        let access = StorageAccess::standalone(uuid::Uuid::new_v4(), "tenant", incarnation)?;
        let stores = TenantStorageSet::initialize_catalogs(
            node.clone(),
            "tenant".into(),
            Arc::new(LocalKeyProvider::new([21; 32])),
            Arc::new(LocalKeyProvider::new([22; 32])),
            access.clone(),
        )
        .await?;
        // Like a production installer, select the audit placement before any open.
        crate::test_utils::install_local_replica_audit_placement(stores.application())?;
        let audit_store = TenantStore::initialize_catalog(
            node.clone(),
            crate::SECURITY_TENANT.into(),
            Arc::new(LocalKeyProvider::new([23; 32])),
            StorageAccess::security_audit(),
        )
        .await?;
        let audit = SecurityAudit::initialize(audit_store, Default::default(), admission)?;
        Ok(Self {
            directory,
            storage,
            node,
            stores,
            audit,
            access,
            incarnation,
        })
    }
    async fn shutdown(&self) {
        self.stores.shutdown().await.unwrap();
        self.audit.shutdown().await.unwrap();
        self.node.shutdown().await.unwrap();
    }
    async fn reopen(self) -> crate::test_fixture_failure::FixtureResult<Self> {
        self.shutdown().await;
        let Self {
            directory,
            storage,
            node,
            stores,
            audit,
            access,
            incarnation,
        } = self;
        drop(stores);
        drop(audit);
        drop(node);
        let node = storage.open_existing(
            directory.path().join("persistent/node.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )?;
        let stores = TenantStorageSet::open_existing(
            node.clone(),
            "tenant".into(),
            Arc::new(LocalKeyProvider::new([21; 32])),
            Arc::new(LocalKeyProvider::new([22; 32])),
            access.clone(),
        )
        .await?;
        crate::test_utils::install_local_replica_audit_placement(stores.application())?;
        let audit_store = TenantStore::open_existing(
            node.clone(),
            crate::SECURITY_TENANT.into(),
            Arc::new(LocalKeyProvider::new([23; 32])),
            StorageAccess::security_audit(),
        )
        .await?;
        let audit =
            SecurityAudit::open(audit_store, Default::default(), storage.admission.clone())?;
        Ok(Self {
            directory,
            storage,
            node,
            stores,
            audit,
            access,
            incarnation,
        })
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    fn seed_bootstrap(&self) -> crate::test_fixture_failure::FixtureResult<()> {
        bind_deployment(&self.stores, b"local-v1")?;
        Ok(persist_new(&self.stores, &self.image()?)?)
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    fn image(&self) -> crate::test_fixture_failure::FixtureResult<SnapshotImage> {
        let engine = TenantEngine::new(
            "tenant".into(),
            self.incarnation.to_string(),
            policy(),
            Limits::default(),
        )?;
        Ok(engine.logical_snapshot(self.node.scratch_disk())?)
    }
    fn first_publish(
        &self,
        image: &SnapshotImage,
        manifest_bytes: impl AsRef<[u8]>,
        custody_digest: &str,
        first_chunk: Option<Vec<u8>>,
    ) -> anyhow::Result<()> {
        bind_deployment(&self.stores, b"local-v1")?;
        let mut reader = image.reader();
        let chunks = image.len().div_ceil(CHUNK as u64);
        for index in 0..chunks {
            let mut chunk =
                vec![0; (image.len() - index * CHUNK as u64).min(CHUNK as u64) as usize];
            reader.read_exact(&mut chunk)?;
            if index == 0 {
                chunk = first_chunk.clone().unwrap_or(chunk);
            }
            self.stores.application().write_batch(&[WriteOp::put(
                NS,
                index.to_be_bytes(),
                chunk,
            )])?;
        }
        let [node_id, group] = kasumi_raft::initial_storage_identity(
            1,
            &format!(
                "{}/{}",
                self.stores.application().tenant(),
                self.incarnation
            ),
        )?;
        let manifest_bytes = manifest_bytes.as_ref();
        let _manifest_copy = self
            .stores
            .application()
            .plaintext_memory_owner()
            .clone()
            .reserve_installed(
                (NS.len() + b"manifest".len() + manifest_bytes.len()) as u64
                    + 3 * kasumi_store::DiskMemoryLease::token_allocation_bytes::<u8>()?,
            )?;
        self.stores.write_batch(
            &[WriteOp::put(NS, b"manifest", manifest_bytes)],
            &[
                WriteOp::put(
                    "raft.meta",
                    b"application_bootstrap_sha256",
                    serde_json::to_vec(custody_digest)?,
                ),
                node_id,
                group,
            ],
        )
    }
}

fn manifest_for(image: &SnapshotImage) -> ApplicationBootstrapManifest {
    ApplicationBootstrapManifest {
        format: 2,
        bytes: image.len(),
        chunks: image.len().div_ceil(CHUNK as u64),
        digest: image.sha256().to_owned(),
    }
}

fn assert_bounded_read_failure<T, E: Into<crate::SnapshotFailure>>(
    result: std::result::Result<T, E>,
) {
    let error = match result {
        Ok(_) => panic!("oversized first publication passed a bounded read"),
        Err(error) => error.into(),
    };
    let crate::SnapshotFailure::Source(error) = error else {
        panic!("bounded read lost its original registered ordinary diagnostic: {error:?}")
    };
    let failure = error
        .downcast::<TenantPointReadFailure>()
        .expect("bounded read failure must retain its registered child");
    assert_eq!(failure.stage(), "record bytes");
    let reader = failure.into_reader();
    assert_eq!(reader.phase(), NodeReadPhase::Failed);
    assert_eq!(reader.finish(), NodeReadPhase::Finished);
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
}

async fn reject_existing_local_without_repair(
    fixture: &Installation,
) -> crate::test_fixture_failure::FixtureResult<()> {
    let before = retained(&fixture.stores)?;
    assert!(
        open_existing_local(
            fixture.stores.clone(),
            fixture.audit.clone(),
            fixture.incarnation
        )
        .await
        .is_err()
    );
    assert_eq!(retained(&fixture.stores)?, before);
    Ok(())
}

fn policy() -> Policy {
    Policy {
        grants: vec![Grant {
            principal: "owner".into(),
            collection: None,
            actions: BTreeSet::from([Action::Admin, Action::Read, Action::Write]),
        }],
        strict_read_audit: false,
    }
}

fn retained(
    stores: &TenantStorageSet,
) -> anyhow::Result<Vec<Option<kasumi_store::PlaintextValue>>> {
    let mut values = Vec::new();
    let first_chunk = 0u64.to_be_bytes();
    for store in [stores.application(), stores.custody().store()] {
        for (namespace, key) in [
            ("engine.deployment", b"mode".as_slice()),
            (NS, b"manifest"),
            (NS, first_chunk.as_slice()),
            ("raft.meta", b"application_bootstrap_sha256"),
            ("raft.meta", b"node_id"),
        ] {
            values.push(store.get(namespace, key)?);
        }
    }
    Ok(values)
}

fn assert_rejected<T, E: Into<crate::SnapshotFailure>>(result: std::result::Result<T, E>) {
    let error = match result {
        Ok(_) => panic!("corrupt bootstrap row was accepted"),
        Err(error) => error.into(),
    };
    assert!(
        error.creation().is_none(),
        "logical rejection changed to creation failure: {error:?}"
    );
    if let crate::SnapshotFailure::Source(error) = error
        && let Ok(failure) = error.downcast::<kasumi_store::TenantPointReadFailure>()
    {
        assert_eq!(failure.stage(), "record bytes");
        let reader = failure.into_reader();
        assert_eq!(reader.finish(), kasumi_store::NodeReadPhase::Finished);
        assert_eq!(
            reader.retire(),
            kasumi_store::StorageCensusDisposition::Retired
        );
    }
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn bootstrap_manifest_rejects_alternate_and_oversized_rows_without_repair()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Installation::new().await?;
    fixture.seed_bootstrap()?;
    let store = fixture.stores.application();
    let canonical = store
        .get_bounded(NS, b"manifest", MAX_BOOTSTRAP_MANIFEST_BYTES)?
        .expect("current bootstrap manifest");
    let manifest = ApplicationBootstrapManifest::decode(&canonical)?;
    assert_eq!(persisted_bootstrap_digest(store)?, manifest.digest);
    assert!(load(store)?.is_some());
    let expected_workspace = recovery_workspace_bytes(&fixture.stores)?;
    assert!(expected_workspace >= manifest.bytes);
    assert!(load(store)?.is_some());
    assert_eq!(
        recovery_workspace_bytes(&fixture.stores)?,
        expected_workspace
    );
    fixture.shutdown().await;

    let reordered = format!(
        r#"{{"digest":{},"chunks":{},"bytes":{},"format":{}}}"#,
        serde_json::to_string(&manifest.digest)?,
        manifest.chunks,
        manifest.bytes,
        manifest.format
    )
    .into_bytes();
    let padded = kasumi_store::test_utils::FixturePlaintextCopy::with_suffix(
        fixture.stores.application(),
        canonical.as_bytes(),
        b" ",
    )?;
    let oversized = kasumi_store::test_utils::FixturePlaintextCopy::resized(
        fixture.stores.application(),
        canonical.as_bytes(),
        MAX_BOOTSTRAP_MANIFEST_BYTES + 1,
        b' ',
    )?;
    for altered in [
        reordered.as_slice(),
        padded.as_bytes(),
        oversized.as_bytes(),
    ] {
        let fixture = Installation::new().await?;
        let image = fixture.image()?;
        let store = fixture.stores.application();
        fixture.first_publish(&image, altered, image.sha256(), None)?;
        if altered.len() > MAX_BOOTSTRAP_MANIFEST_BYTES {
            assert_bounded_read_failure(read_current_manifest(store));
            assert_bounded_read_failure(persisted_bootstrap_digest(store));
            assert_bounded_read_failure(load(store));
            assert_bounded_read_failure(recovery_workspace_bytes(&fixture.stores));
        } else {
            assert_rejected(read_current_manifest(store));
            assert_rejected(persisted_bootstrap_digest(store));
            assert_rejected(load(store));
            assert_rejected(recovery_workspace_bytes(&fixture.stores));
        }
        assert_eq!(store.get(NS, b"manifest")?.as_deref(), Some(altered));
        drop(image);
        fixture.shutdown().await;
    }
    let oversized_fixture = Installation::new().await?;
    let image = oversized_fixture.image()?;
    let oversized_chunk = vec![0; CHUNK + 1];
    oversized_fixture.first_publish(
        &image,
        serde_json::to_vec(&manifest_for(&image))?,
        image.sha256(),
        Some(oversized_chunk.clone()),
    )?;
    let first_chunk = 0u64.to_be_bytes();
    assert_bounded_read_failure(load(oversized_fixture.stores.application()));
    assert_eq!(
        oversized_fixture
            .stores
            .application()
            .get(NS, &first_chunk)?
            .as_deref(),
        Some(oversized_chunk.as_slice())
    );
    drop(image);
    oversized_fixture.shutdown().await;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn existing_local_requires_both_local_bindings_and_an_initialized_bootstrap()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Installation::new().await?;
    let before = retained(&fixture.stores)?;
    let missing = open_existing_local(
        fixture.stores.clone(),
        fixture.audit.clone(),
        fixture.incarnation,
    )
    .await
    .err()
    .expect("missing deployment binding must reject");
    let original = missing
        .operation_error()
        .expect("native-free corruption error");
    assert_eq!(original.code, ErrorCode::Corruption);
    assert_eq!(
        original.message,
        "required deployment binding is absent or differs"
    );
    // A live facade can no longer manufacture one-sided or divergent first
    // installation. These attempts must leave the pristine pair untouched.
    let app = WriteOp::put("engine.deployment", b"mode", b"local-v1");
    let custody = WriteOp::put("engine.deployment", b"mode", b"replicated-v1");
    assert!(
        fixture
            .stores
            .write_batch(std::slice::from_ref(&app), &[])
            .is_err()
    );
    assert!(
        fixture
            .stores
            .write_batch(&[], std::slice::from_ref(&app))
            .is_err()
    );
    assert!(fixture.stores.write_batch(&[app], &[custody]).is_err());
    assert_eq!(retained(&fixture.stores)?, before);
    assert!(load(fixture.stores.application())?.is_none());
    fixture.shutdown().await;

    let fixture = Installation::new().await?;
    bind_deployment(&fixture.stores, b"local-v1")?;
    let before = retained(&fixture.stores)?;
    assert!(
        open_existing_local(
            fixture.stores.clone(),
            fixture.audit.clone(),
            fixture.incarnation
        )
        .await
        .is_err()
    );
    assert_eq!(retained(&fixture.stores)?, before);
    assert!(load(fixture.stores.application())?.is_none());
    fixture.shutdown().await;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn existing_local_rejects_corrupt_manifest_body_and_custody_commitment_without_repair()
-> crate::test_fixture_failure::FixtureResult<()> {
    for invalid_format in [false, true] {
        let fixture = Installation::new().await?;
        let image = fixture.image()?;
        let malformed = if invalid_format {
            let mut wrong = manifest_for(&image);
            wrong.format = 99;
            serde_json::to_vec(&wrong)?
        } else {
            b"not-json".to_vec()
        };
        fixture.first_publish(&image, malformed, image.sha256(), None)?;
        reject_existing_local_without_repair(&fixture).await?;
        drop(image);
        fixture.shutdown().await;
    }

    let fixture = Installation::new().await?;
    let image = fixture.image()?;
    let mut reader = image.reader();
    let mut corrupt_chunk = vec![0; image.len().min(CHUNK as u64) as usize];
    reader.read_exact(&mut corrupt_chunk)?;
    corrupt_chunk[0] ^= 1;
    drop(reader);
    fixture.first_publish(
        &image,
        serde_json::to_vec(&manifest_for(&image))?,
        image.sha256(),
        Some(corrupt_chunk),
    )?;
    reject_existing_local_without_repair(&fixture).await?;
    drop(image);
    fixture.shutdown().await;

    let fixture = Installation::new().await?;
    let image = fixture.image()?;
    fixture.first_publish(
        &image,
        serde_json::to_vec(&manifest_for(&image))?,
        "wrong",
        None,
    )?;
    reject_existing_local_without_repair(&fixture).await?;
    drop(image);
    fixture.shutdown().await;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn authenticated_bootstrap_cannot_change_the_standalone_catalog_incarnation()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Installation::new().await?;
    bind_deployment(&fixture.stores, b"local-v1")?;
    let wrong = TenantEngine::new(
        "tenant".into(),
        uuid::Uuid::new_v4().to_string(),
        policy(),
        Limits::default(),
    )?;
    persist_new(
        &fixture.stores,
        &wrong.logical_snapshot(fixture.node.scratch_disk())?,
    )?;
    let before = retained(&fixture.stores)?;
    assert!(
        open_existing_local(
            fixture.stores.clone(),
            fixture.audit.clone(),
            fixture.incarnation
        )
        .await
        .is_err()
    );
    assert_eq!(retained(&fixture.stores)?, before);
    fixture.shutdown().await;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn installed_engine_generation_rejects_closed_original_store()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Installation::new().await?;
    let image = fixture.image()?;
    let engine = TenantEngine::from_bootstrap("tenant", &image)?;
    engine.install_storage_access(fixture.stores.application())?;
    assert!(Arc::ptr_eq(
        engine.snapshot_store.get().unwrap(),
        fixture.stores.application()
    ));
    let retained = engine.generation()?;
    assert_eq!(retained.tenant(), "tenant");
    assert_eq!(retained.incarnation(), fixture.incarnation.to_string());
    assert_eq!(retained.revision(), 0);
    assert!(engine.snapshot_bytes()? > 0);

    // No Database or asynchronous seal monitor exists for this Engine. Its
    // independent standalone capability stays valid after the real Store closes.
    fixture.stores.application().seal();
    let denied = fixture.stores.application().check_access().unwrap_err();
    assert!(denied.is::<kasumi_store::KeyAccessDenied>());
    assert_eq!(denied.chain().count(), 1);
    fixture.access.check()?;
    assert_eq!(engine.generation().err().unwrap().code, ErrorCode::Sealed);
    assert_eq!(engine.snapshot_bytes().unwrap_err().code, ErrorCode::Sealed);
    // This acquisition holds apply_lock before checking the original Store.
    // The denied path must return without recursively entering Engine::seal.
    let denied_restore = engine.restore_candidate(&image).unwrap_err();
    assert!(denied_restore.creation().is_none());
    assert!(denied_restore.source_error().is_none());
    assert_eq!(
        denied_restore.operation_error().unwrap().code,
        ErrorCode::Sealed
    );

    drop(retained);
    drop(engine);
    drop(image);
    fixture.shutdown().await;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn empty_local_reopens_without_an_election_noop_or_revision_change()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Installation::new().await?;
    let database = open_local_with_incarnation(
        fixture.stores.clone(),
        policy(),
        Limits::default(),
        fixture.audit.clone(),
        fixture.incarnation,
    )
    .await?;
    let revision = database.engine().generation()?.state.revision;
    assert_eq!(revision, 0);
    assert!(database.raft_group().try_raft().is_none());
    database.shutdown().await?;
    drop(database);
    let fixture = fixture.reopen().await?;
    let database = open_existing_local(
        fixture.stores.clone(),
        fixture.audit.clone(),
        fixture.incarnation,
    )
    .await?;
    assert!(database.raft_group().try_raft().is_none());
    assert_eq!(database.engine().generation()?.state.revision, revision);
    assert!(
        database
            .raft_group()
            .linearizable_barrier()
            .await?
            .is_some()
    );
    database.shutdown().await?;
    drop(database);
    fixture.shutdown().await;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn existing_local_reopens_the_same_committed_standalone_after_complete_shutdown()
-> crate::test_fixture_failure::FixtureResult<()> {
    use anyhow::Context as _;
    let fixture = Installation::new().await?;
    let database = open_local_with_incarnation(
        fixture.stores.clone(),
        policy(),
        Limits::default(),
        fixture.audit.clone(),
        fixture.incarnation,
    )
    .await
    .map_err(
        |original| crate::test_fixture_failure::FixtureFailure::SnapshotContext {
            context: "local reopen fixture: initial Database startup",
            original,
        },
    )?;
    assert!(database.raft_group().is_local());
    assert!(database.raft_group().try_raft().is_none());
    let context = RequestContext {
        authorization: RequestAuthorization::service_identity(),
        tenant: "tenant".into(),
        principal: "owner".into(),
        scopes: BTreeSet::from([Action::Admin, Action::Read, Action::Write]),
        request_id: "strict-reopen".into(),
    };
    database
        .administer(
            context.clone(),
            Operation::CreateCollection(CollectionDefinition {
                name: "retained".into(),
                write_mode: CollectionWriteMode::Mutable,
                retention_class: CollectionRetentionClass::Operational,
                schema: serde_json::json!({"type":"object"}),
                indexes: vec![],
                strict_read_audit: false,
            }),
        )
        .await
        .context("local reopen fixture: create retained collection")?;
    let mutation =
        MutationBatch::new().upsert("retained", "durable", serde_json::json!({"value": 7}));
    let receipt = database.mutate(context.clone(), mutation.clone()).await?;
    assert_eq!(
        database
            .get(&context, "retained", "durable")
            .await?
            .expect("local journal committed the document")
            .body,
        serde_json::json!({"value": 7})
    );
    let destination = kasumi_store::FilesystemBackupDestination::new(
        fixture.directory.path().join("persistent/backups"),
        32 << 20,
        fixture.storage.persistent.clone(),
    )?;
    let backup = database
        .backup_checkpoint(context.clone(), &destination, uuid::Uuid::new_v4())
        .await?;
    database
        .verify_backup_checkpoint(context.clone(), &destination, backup.backup_id())
        .await?;
    let expected_revision = database.engine().generation()?.state.revision;
    database.shutdown().await?;
    drop(database);
    fixture.shutdown().await;
    let Installation {
        directory,
        storage,
        node,
        stores,
        audit,
        access,
        incarnation,
    } = fixture;
    drop(stores);
    drop(audit);
    drop(node);
    let node = storage.open_existing(
        directory.path().join("persistent/node.kv"),
        kasumi_store::test_utils::NODE_STORE_ID,
    )?;
    let stores = TenantStorageSet::open_existing(
        node.clone(),
        "tenant".into(),
        Arc::new(LocalKeyProvider::new([21; 32])),
        Arc::new(LocalKeyProvider::new([22; 32])),
        access,
    )
    .await?;
    crate::test_utils::install_local_replica_audit_placement(stores.application())?;
    let audit_store = TenantStore::open_existing(
        node,
        crate::SECURITY_TENANT.into(),
        Arc::new(LocalKeyProvider::new([23; 32])),
        StorageAccess::security_audit(),
    )
    .await?;
    let audit = SecurityAudit::open(audit_store, Default::default(), storage.admission.clone())?;
    let reopened = open_existing_local(stores.clone(), audit.clone(), incarnation)
        .await
        .map_err(
            |original| crate::test_fixture_failure::FixtureFailure::SnapshotContext {
                context: "local reopen fixture: existing Database startup",
                original,
            },
        )?;
    assert!(reopened.raft_group().is_local());
    assert!(reopened.raft_group().try_raft().is_none());
    let generation = reopened.engine().generation()?;
    assert_eq!(generation.state.incarnation, incarnation.to_string());
    assert_eq!(generation.state.revision, expected_revision);
    assert!(generation.state.collections.contains_key("retained"));
    drop(generation);
    assert_eq!(
        reopened
            .get(&context, "retained", "durable")
            .await?
            .expect("local journal replay restored the document")
            .body,
        serde_json::json!({"value": 7})
    );
    assert_eq!(reopened.mutate(context.clone(), mutation).await?, receipt);
    reopened
        .verify_backup_checkpoint(context, &destination, backup.backup_id())
        .await?;
    reopened.shutdown().await?;
    drop(reopened);
    stores.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn existing_control_requires_the_non_nil_configured_incarnation_before_startup()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Installation::new().await?;
    let stores = TenantStorageSet::initialize_catalogs(
        fixture.node.clone(),
        "__kasumi_control".into(),
        Arc::new(LocalKeyProvider::new([24; 32])),
        Arc::new(LocalKeyProvider::new([25; 32])),
        StorageAccess::node_control(),
    )
    .await?;
    let actual = uuid::Uuid::new_v4();
    bind_deployment(&stores, b"local-v1")?;
    let engine = TenantEngine::new(
        "__kasumi_control".into(),
        actual.to_string(),
        policy(),
        Limits::default(),
    )?;
    persist_new(
        &stores,
        &engine.logical_snapshot(fixture.node.scratch_disk())?,
    )?;
    let before = retained(&stores)?;
    for (expected, message) in [
        (uuid::Uuid::nil(), "nil local incarnation"),
        (
            uuid::Uuid::new_v4(),
            "local incarnation differs from installed identity",
        ),
    ] {
        let error = open_existing_local(stores.clone(), fixture.audit.clone(), expected)
            .await
            .err()
            .expect("mismatched Control identity must fail");
        assert!(error.to_string().contains(message));
        assert_eq!(retained(&stores)?, before);
    }
    stores.shutdown().await.unwrap();
    fixture.shutdown().await;
    Ok(())
}

/// Persist 128 MiB of document payloads, close the node and reopen it with
/// competing reservations held. The old four-times-wire reservation is refused
/// on this same memory ledger throughout the successful reopen.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "explicit original tenant disk and memory capacity fixture"]
async fn original_reopen_streams_persisted_documents_under_continuing_pressure()
-> crate::test_fixture_failure::FixtureResult<()> {
    pressure_reopen(256, 512 << 10, 1, None).await
}

/// Retain the measured tenant's document count and approximate logical size
/// under its 2 GiB logical / 3 GiB snapshot / 16 GiB node budgets.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "explicit large on-disk original tenant recovery run"]
async fn original_reopen_at_measured_tenant_size_and_a_hundred_concurrent_writes()
-> crate::test_fixture_failure::FixtureResult<()> {
    pressure_reopen(133_649, 14_424, 128, Some(2_400_000_000)).await
}

async fn pressure_reopen(
    rows: usize,
    payload_bytes: usize,
    batch_size: usize,
    remaining_budget: Option<u64>,
) -> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Installation::with_node_budget(Some(16 << 30)).await?;
    let limits = Limits {
        max_logical_bytes: 2 << 30,
        max_snapshot_bytes: 3 << 30,
        history: HistoryLimits {
            max_feed_events: batch_size,
            ..Default::default()
        },
        ..Default::default()
    };
    let database = open_local_with_incarnation(
        fixture.stores.clone(),
        policy(),
        limits,
        fixture.audit.clone(),
        fixture.incarnation,
    )
    .await?;
    let context = RequestContext {
        authorization: RequestAuthorization::service_identity(),
        tenant: "tenant".into(),
        principal: "owner".into(),
        scopes: BTreeSet::from([Action::Admin, Action::Read, Action::Write]),
        request_id: "retained-pressure-fixture".into(),
    };
    database
        .administer(
            context.clone(),
            Operation::CreateCollection(CollectionDefinition {
                name: "docs".into(),
                write_mode: CollectionWriteMode::Mutable,
                retention_class: CollectionRetentionClass::Operational,
                schema: serde_json::json!({"type":"object"}),
                indexes: vec![],
                strict_read_audit: remaining_budget.is_some(),
            }),
        )
        .await?;
    let payload = "a".repeat(payload_bytes);
    for start in (0..rows).step_by(batch_size) {
        let mut batch = MutationBatch::new();
        for row in start..(start + batch_size).min(rows) {
            batch = batch.upsert(
                "docs",
                format!("owner-{row}"),
                serde_json::json!({"owner":row,"proof":payload}),
            );
        }
        database.mutate(context.clone(), batch).await?;
        if start != 0 && start.is_multiple_of(16_384) {
            eprintln!("persisted {start}/{rows} synthetic rows");
        }
    }
    let logical_bytes = database.engine().generation()?.state.logical_bytes;
    if remaining_budget.is_some() {
        assert!(
            (1_900_000_000..=2_147_483_648).contains(&logical_bytes),
            "logical bytes {logical_bytes}"
        );
    }
    database.raft_group().snapshot().await?;
    database
        .raft_group()
        .fixture_local_snapshot_settled()
        .await?;
    let revision = database.engine().generation()?.state.revision;
    database.shutdown().await?;
    drop(database);
    let fixture = fixture.reopen().await?;
    let admission = fixture.audit.admission();
    let legacy = recovery_workspace_bytes(&fixture.stores)?;
    let snapshot_bytes = kasumi_raft::recovery_snapshot_bytes(&fixture.stores)?;
    assert!(
        snapshot_bytes > 120 << 20,
        "fixture snapshot {snapshot_bytes}"
    );
    let mut low = 0;
    let mut high = admission.snapshot().high_water_bytes;
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if admission.reserve(mid, None).is_ok() {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let leave = remaining_budget.unwrap_or_else(|| legacy.checked_sub(32 << 20).unwrap());
    let held_bytes = low
        .checked_sub(leave)
        .expect("fixture can retain its competitor");
    let held = admission.reserve_waiting(held_bytes, None)?;
    assert_eq!(
        admission.reserve(legacy, None).err().unwrap().code,
        ErrorCode::ResourceExhausted
    );
    let workspace = OriginalRecoveryWorkspace::reserve(&fixture.stores, admission)?;
    assert!(workspace.metered_image.is_some());
    eprintln!(
        "admitted original reopen rows={rows} logical_bytes={logical_bytes} snapshot_bytes={snapshot_bytes} legacy={legacy} headroom={leave} held={held_bytes}"
    );
    let reopened = open_existing_local(
        fixture.stores.clone(),
        fixture.audit.clone(),
        (fixture.incarnation, &workspace),
    )
    .await?;
    assert_eq!(reopened.engine().generation()?.state.revision, revision);
    drop(workspace);
    for row in [0, rows / 2, rows - 1] {
        let document = reopened
            .get(&context, "docs", &format!("owner-{row}"))
            .await?
            .expect("retained owner");
        assert_eq!(
            document.body,
            serde_json::json!({"owner":row,"proof":payload})
        );
    }
    eprintln!("restored original tenant revision={revision} retained_reads=3");
    if remaining_budget.is_some() {
        let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(100));
        // One tenant session admits four concurrent DATA operations. Each
        // caller releases its permit before the separate, strictly audited read.
        let stage_operations = Arc::new(tokio::sync::Semaphore::new(4));
        let started = std::time::Instant::now();
        let mut workers = tokio::task::JoinSet::new();
        for owner in 0..100 {
            let db = reopened.clone();
            let context = context.clone();
            let barrier = barrier.clone();
            let operations = stage_operations.clone();
            workers.spawn(async move {
                let key = format!("new-owner-{owner}");
                barrier.wait().await;
                let permit = operations.acquire().await.unwrap();
                db.mutate(
                    context.clone(),
                    MutationBatch::new().upsert("docs", &key, serde_json::json!({"owner":owner})),
                )
                .await?;
                drop(permit);
                let permit = operations.acquire().await.unwrap();
                let doc = db.get(&context, "docs", &key).await?;
                drop(permit);
                assert_eq!(
                    doc.expect("committed owner").body,
                    serde_json::json!({"owner":owner})
                );
                Ok::<_, kasumi_types::Error>(())
            });
        }
        let mut completed = 0;
        let mut refused = 0;
        let result = tokio::time::timeout(std::time::Duration::from_secs(90), async {
            while let Some(result) = workers.join_next().await {
                match result {
                    Ok(Ok(())) => completed += 1,
                    failure => {
                        refused += 1;
                        eprintln!("owner write or read refused: {failure:?}");
                    }
                }
            }
        })
        .await;
        eprintln!(
            "strict_read_audit=true stage_data_limit=4 native writes_and_reads={completed}/100 refusals={refused} elapsed={:?}",
            started.elapsed()
        );
        assert!(result.is_ok());
        assert_eq!(completed, 100);
    }
    drop(held);
    reopened.shutdown().await?;
    drop(reopened);
    fixture.shutdown().await;
    Ok(())
}

/// Every published document object, by namespace and key.
fn document_objects(
    stores: &TenantStorageSet,
) -> anyhow::Result<BTreeSet<(&'static str, Vec<u8>)>> {
    let mut objects = BTreeSet::new();
    let view = stores.application().read_view()?;
    for namespace in [crate::document_store::BODIES, crate::document_store::BLOBS] {
        view.visit(namespace, 32 << 20, |key, _| {
            objects.insert((namespace, key.to_vec()));
            Ok(())
        })?;
    }
    view.close()?;
    Ok(objects)
}

/// A standalone reopen reads its snapshot's documents from the objects its
/// store already published: each document reads back, and the objects only a
/// replaced version named are swept while every other object stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn a_standalone_reopen_serves_its_snapshot_documents_and_sweeps_replaced_objects()
-> crate::test_fixture_failure::FixtureResult<()> {
    use anyhow::Context as _;
    let fixture = Installation::new().await?;
    // The feed keeps one event, so a snapshot names only current versions.
    let limits = Limits {
        history: kasumi_types::HistoryLimits {
            max_feed_events: 1,
            ..Default::default()
        },
        ..Default::default()
    };
    let database = open_local_with_incarnation(
        fixture.stores.clone(),
        policy(),
        limits,
        fixture.audit.clone(),
        fixture.incarnation,
    )
    .await?;
    let context = RequestContext {
        authorization: RequestAuthorization::service_identity(),
        tenant: "tenant".into(),
        principal: "owner".into(),
        scopes: BTreeSet::from([Action::Admin, Action::Read, Action::Write]),
        request_id: "document-reopen".into(),
    };
    database
        .administer(
            context.clone(),
            Operation::CreateCollection(CollectionDefinition {
                name: "docs".into(),
                write_mode: CollectionWriteMode::Mutable,
                retention_class: CollectionRetentionClass::Operational,
                schema: serde_json::json!({"type": "object"}),
                indexes: vec![],
                strict_read_audit: false,
            }),
        )
        .await?;
    // Hex proofs this long are stored as separate chunk objects.
    let proof = |seed: u8| {
        hex::encode(
            (0..70_013u32)
                .map(|index| (index % 251) as u8 ^ seed)
                .collect::<Vec<_>>(),
        )
    };
    let put = |id: &str, seed: u8| {
        MutationBatch::new().upsert("docs", id, serde_json::json!({"proof": proof(seed)}))
    };
    database.mutate(context.clone(), put("replaced", 1)).await?;
    let replaced = document_objects(&fixture.stores)?;
    assert!(!replaced.is_empty());
    // A periodic snapshot covers the current versions; anything after it is
    // replayed.
    let group = database.raft_group().clone();
    group.fixture_local_snapshot_interval(2).await?;
    let before = group.metrics().snapshot;
    for (id, seed) in [("replaced", 2), ("kept", 3)] {
        database.mutate(context.clone(), put(id, seed)).await?;
        group.fixture_local_snapshot_settled().await?;
    }
    assert!(
        group.metrics().snapshot > before,
        "no periodic snapshot was published"
    );
    let published = document_objects(&fixture.stores)?;
    database.shutdown().await?;
    drop(group);
    drop(database);

    let fixture = fixture.reopen().await?;
    let reopened = open_existing_local(
        fixture.stores.clone(),
        fixture.audit.clone(),
        fixture.incarnation,
    )
    .await
    .map_err(
        |original| crate::test_fixture_failure::FixtureFailure::SnapshotContext {
            context: "document reopen",
            original,
        },
    )?;
    for (id, seed) in [("replaced", 2), ("kept", 3)] {
        assert_eq!(
            reopened
                .get(&context, "docs", id)
                .await?
                .context("reopen lost a document")?
                .body,
            serde_json::json!({"proof": proof(seed)})
        );
    }
    let kept = document_objects(&fixture.stores)?;
    assert!(kept.is_subset(&published));
    assert_eq!(
        published
            .difference(&kept)
            .cloned()
            .collect::<BTreeSet<_>>(),
        replaced
    );
    reopened.shutdown().await?;
    drop(reopened);
    fixture.shutdown().await;
    Ok(())
}
