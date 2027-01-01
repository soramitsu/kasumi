use super::*;
use anyhow::Context as _;
use kasumi_raft::InProcessRouter;
use kasumi_store::{NodeStore, test_utils::LocalKeyProvider};
use std::time::Duration;

#[path = "bootstrap_replica_budget.rs"]
pub(super) mod replica_budget;

const NODE_STORE_ID: uuid::Uuid = uuid::Uuid::from_u128(0xa1f9_93e5_2727_480a_9e7c_6e39_eb51_5f01);

struct Replica {
    storage: crate::test_utils::FixtureStorage,
    node: NodeStore,
    stores: Arc<TenantStorageSet>,
    audit: Arc<SecurityAudit>,
    directory: tempfile::TempDir,
}
impl Replica {
    async fn new() -> crate::test_fixture_failure::FixtureResult<Self> {
        Self::with_config(replica_budget::planned_config).await
    }
    async fn with_config(
        config: impl FnOnce(
            &kasumi_store::NodeDiskConfig,
            &kasumi_store::ScratchDiskConfig,
        ) -> anyhow::Result<crate::admission::AdmissionConfig>,
    ) -> crate::test_fixture_failure::FixtureResult<Self> {
        Self::with_scratch_limit(config, None).await
    }
    async fn with_scratch_limit(
        config: impl FnOnce(
            &kasumi_store::NodeDiskConfig,
            &kasumi_store::ScratchDiskConfig,
        ) -> anyhow::Result<crate::admission::AdmissionConfig>,
        scratch_bytes: Option<u64>,
    ) -> crate::test_fixture_failure::FixtureResult<Self> {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let (persistent_config, mut scratch_config) =
            crate::test_utils::fixture_disk_configs(directory.path())?;
        if let Some(bytes) = scratch_bytes {
            scratch_config.max_bytes = bytes;
        }
        let config = config(&persistent_config, &scratch_config)?;
        let admission = crate::admission::NodeAdmission::with_fixed_memory(config, 2 << 30, 0)?;
        let storage = crate::test_utils::FixtureStorage::with_admission(
            &persistent_config,
            &scratch_config,
            admission.clone(),
        )?;
        let node =
            storage.create_new(directory.path().join("persistent/node.kv"), NODE_STORE_ID)?;
        let stores = TenantStorageSet::initialize_catalogs_fixture(
            node.clone(),
            "replica".into(),
            Arc::new(LocalKeyProvider::new([31; 32])),
            Arc::new(LocalKeyProvider::new([32; 32])),
        )
        .await?;
        // Like a production installer, select the audit placement before any open.
        crate::test_utils::install_fixture_audit_placement(stores.application())?;
        let audit = Self::audit(node.clone(), false, storage.admission.clone()).await?;
        Ok(Self {
            directory,
            storage,
            node,
            stores,
            audit,
        })
    }
    async fn existing(
        (directory, storage): (tempfile::TempDir, crate::test_utils::FixtureStorage),
    ) -> crate::test_fixture_failure::FixtureResult<Self> {
        let node =
            storage.open_existing(directory.path().join("persistent/node.kv"), NODE_STORE_ID)?;
        let stores = TenantStorageSet::open_existing_fixture(
            node.clone(),
            "replica".into(),
            Arc::new(LocalKeyProvider::new([31; 32])),
            Arc::new(LocalKeyProvider::new([32; 32])),
        )
        .await?;
        crate::test_utils::install_fixture_audit_placement(stores.application())?;
        let audit = Self::audit(node.clone(), true, storage.admission.clone()).await?;
        Ok(Self {
            directory,
            storage,
            node,
            stores,
            audit,
        })
    }
    async fn audit(
        node: NodeStore,
        existing: bool,
        admission: Arc<crate::admission::NodeAdmission>,
    ) -> anyhow::Result<Arc<SecurityAudit>> {
        let provider = Arc::new(LocalKeyProvider::new([33; 32]));
        let store = if existing {
            TenantStore::open_existing_fixture(node, crate::SECURITY_TENANT.into(), provider)
                .await?
        } else {
            TenantStore::initialize_catalog_fixture(node, crate::SECURITY_TENANT.into(), provider)
                .await?
        };
        if existing {
            SecurityAudit::open(store, Default::default(), admission)
        } else {
            SecurityAudit::initialize(store, Default::default(), admission)
        }
    }
    async fn close(self) -> (tempfile::TempDir, crate::test_utils::FixtureStorage) {
        self.stores.shutdown().await.unwrap();
        self.audit.shutdown().await.unwrap();
        self.node.shutdown().await.unwrap();
        let Self {
            directory,
            storage,
            stores,
            audit,
            node,
        } = self;
        drop(stores);
        drop(audit);
        drop(node);
        (directory, storage)
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    fn seed(
        &self,
        installed: &ReplicatedBootstrap,
        actual_incarnation: &str,
    ) -> crate::test_fixture_failure::FixtureResult<()> {
        bind_deployment(
            &self.stores,
            &serde_json::to_vec(&("replicated", installed))?,
        )?;
        Ok(persist_new(
            &self.stores,
            &self.image(installed, actual_incarnation)?,
        )?)
    }
    #[allow(
        clippy::result_large_err,
        reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
    )]
    fn image(
        &self,
        installed: &ReplicatedBootstrap,
        actual_incarnation: &str,
    ) -> crate::test_fixture_failure::FixtureResult<SnapshotImage> {
        let engine = TenantEngine::new(
            "replica".into(),
            actual_incarnation.into(),
            installed.initial_policy.clone(),
            installed.initial_limits.clone(),
        )?;
        Ok(engine.logical_snapshot(self.node.scratch_disk())?)
    }
    fn first_publish_image(
        &self,
        image: &SnapshotImage,
        manifest_bytes: Vec<u8>,
        custody_digest: &str,
        incarnation: &str,
        first_chunk: Option<Vec<u8>>,
        omit_first_chunk: bool,
    ) -> anyhow::Result<()> {
        let mut reader = image.reader();
        let chunks = image.len().div_ceil(CHUNK as u64);
        for index in 0..chunks {
            let mut chunk =
                vec![0; (image.len() - index * CHUNK as u64).min(CHUNK as u64) as usize];
            reader.read_exact(&mut chunk)?;
            if index == 0 {
                if omit_first_chunk {
                    continue;
                }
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
            &format!("{}/{}", self.stores.application().tenant(), incarnation),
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
    async fn reject(
        &self,
        node_id: u64,
        expected_incarnation: uuid::Uuid,
        expected: &str,
    ) -> crate::test_fixture_failure::FixtureResult<()> {
        let before = retained(&self.stores)?;
        let error = open_existing_replicated(
            node_id,
            self.stores.clone(),
            expected_incarnation,
            Arc::new(InProcessRouter::default()),
            raft_config(),
            self.audit.clone(),
        )
        .await
        .err()
        .expect("invalid existing replica must fail");
        assert!(format!("{error:#}").contains(expected), "{error:#}");
        assert_eq!(retained(&self.stores)?, before);
        Ok(())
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

async fn reject_first_installed_descriptor(
    installed: &ReplicatedBootstrap,
    bytes: &[u8],
    diagnostic: &str,
) -> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    fixture.stores.write_batch(
        &[WriteOp::put("engine.deployment", b"mode", bytes)],
        &[WriteOp::put("engine.deployment", b"mode", bytes)],
    )?;
    let image = fixture.image(installed, &installed.incarnation)?;
    persist_new(&fixture.stores, &image)?;
    fixture
        .reject(
            1,
            uuid::Uuid::parse_str(&installed.incarnation).map_err(anyhow::Error::from)?,
            diagnostic,
        )
        .await?;
    drop(image);
    drop(fixture.close().await);
    Ok(())
}

#[test]
fn lifecycle_byte_budget_decodes_old_and_current_replicated_bindings() -> anyhow::Result<()> {
    let mut deployment = bootstrap();
    let default = deployment.initial_limits.max_lifecycle_intent_bytes;
    let old = serde_json::to_string(&("replicated", &deployment))?;
    assert!(!old.contains("max_lifecycle_intent_bytes"));
    assert_eq!(
        decode_current_replicated_deployment(old.as_bytes())?
            .initial_limits
            .max_lifecycle_intent_bytes,
        default
    );
    deployment.initial_limits.max_lifecycle_intent_bytes = default + 1;
    let current = serde_json::to_string(&("replicated", &deployment))?;
    assert_eq!(
        decode_current_replicated_deployment(current.as_bytes())?
            .initial_limits
            .max_lifecycle_intent_bytes,
        default + 1
    );
    let field = format!(r#""max_lifecycle_intent_bytes":{},"#, default + 1);
    assert_eq!(current.matches(&field).count(), 1);
    for malformed in [
        current.replace(&field, &format!("{field}{field}")),
        current.replace(
            &field,
            &format!(r#""max_lifecycle_intent_bytes":{default},"#),
        ),
        current.replace(&field, r#""max_lifecycle_intent_bytes":"1","#),
        current.replace(&field, r#""max_lifecycle_intent_bytes":0,"#),
    ] {
        assert!(decode_current_replicated_deployment(malformed.as_bytes()).is_err());
    }
    Ok(())
}

fn bootstrap() -> ReplicatedBootstrap {
    ReplicatedBootstrap {
        genesis: crate::ReplicatedGenesis::Application,
        incarnation: uuid::Uuid::new_v4().to_string(),
        initial_policy: Policy {
            grants: vec![Grant {
                principal: "owner".into(),
                collection: None,
                actions: BTreeSet::from([Action::Admin]),
            }],
            strict_read_audit: false,
        },
        initial_limits: Limits::default(),
        voters: (1..=3)
            .map(|id| {
                (
                    id,
                    ReplicaPlacement {
                        address: format!("replica-{id}"),
                        failure_domain: format!("zone-{id}"),
                    },
                )
            })
            .collect(),
    }
}
fn raft_config() -> Config {
    Config {
        election_timeout_min: 200,
        election_timeout_max: 400,
        heartbeat_interval: 50,
        ..Default::default()
    }
}
fn retained(stores: &TenantStorageSet) -> anyhow::Result<String> {
    let mut digest = Sha256::new();
    for (index, store) in [stores.application(), stores.custody().store()]
        .into_iter()
        .enumerate()
    {
        digest.update((index as u64).to_be_bytes());
        for namespace in [
            NS,
            "engine.deployment",
            "engine.audit.placement",
            "raft.meta",
            "raft.headers",
        ] {
            digest.update(namespace.as_bytes());
            store.visit(namespace, 16 << 20, |key, value| {
                digest.update((key.len() as u64).to_be_bytes());
                digest.update(key);
                digest.update((value.len() as u64).to_be_bytes());
                digest.update(value);
                Ok(())
            })?;
        }
    }
    Ok(hex::encode(digest.finalize()))
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn installed_raft_identity_uses_the_bootstrap_view_generation()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    let custody = fixture.stores.custody().store();
    fixture.stores.write_batch(
        &[],
        &[
            WriteOp::put("raft.meta", b"node_id", b"1"),
            WriteOp::put("raft.meta", b"group", b"\"replica/first\""),
        ],
    )?;
    let view = fixture.stores.read_view()?;
    assert!(
        custody
            .write_batch(&[
                WriteOp::put("raft.meta", b"node_id", b"2"),
                WriteOp::put("raft.meta", b"group", b"\"replica/second\""),
            ])
            .is_err()
    );
    assert_eq!(
        kasumi_raft::ControlLog::installed_identity_at(&view)?,
        Some((1, "replica/first".into()))
    );
    drop(view);
    assert_eq!(
        kasumi_raft::ControlLog::installed_identity_at(&fixture.stores.read_view()?)?,
        Some((1, "replica/first".into()))
    );
    drop(fixture.close().await);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn physical_a_to_b_generation_keeps_pinned_bootstrap_and_reopens_only_b()
-> crate::test_fixture_failure::FixtureResult<()> {
    use kasumi_store::test_utils::inject_authenticated_rows_below_facade;

    let fixture = Replica::new().await?;
    let installed_a = bootstrap();
    fixture.seed(&installed_a, &installed_a.incarnation)?;
    let old = fixture.stores.read_view()?;
    let image_a = load_at(&old, fixture.node.scratch_disk())?.expect("A image");
    validate_bootstrap_control_at(&old, &image_a)?;
    assert_eq!(
        kasumi_raft::ControlLog::installed_identity_at(&old)?,
        Some((1, format!("replica/{}", installed_a.incarnation)))
    );

    let mut installed_b = bootstrap();
    installed_b.initial_limits.max_lifecycle_intent_bytes += 1;
    let image_b = fixture.image(&installed_b, &installed_b.incarnation)?;
    assert_ne!(image_a.sha256(), image_b.sha256());
    let binding_b = serde_json::to_vec(&("replicated", &installed_b))?;
    let mut application_b = vec![WriteOp::put(
        "engine.deployment",
        b"mode",
        binding_b.clone(),
    )];
    let mut reader = image_b.reader();
    for index in 0..image_b.len().div_ceil(CHUNK as u64) {
        let mut chunk = vec![0; (image_b.len() - index * CHUNK as u64).min(CHUNK as u64) as usize];
        reader.read_exact(&mut chunk)?;
        application_b.push(WriteOp::put(NS, index.to_be_bytes(), chunk));
    }
    application_b.push(WriteOp::put(
        NS,
        b"manifest",
        serde_json::to_vec(&manifest_for(&image_b))?,
    ));
    let custody_b = [
        WriteOp::put("engine.deployment", b"mode", binding_b),
        WriteOp::put(
            "raft.meta",
            b"application_bootstrap_sha256",
            serde_json::to_vec(image_b.sha256())?,
        ),
        WriteOp::put("raft.meta", b"node_id", serde_json::to_vec(&2_u64)?),
        WriteOp::put(
            "raft.meta",
            b"group",
            serde_json::to_vec(&format!("replica/{}", installed_b.incarnation))?,
        ),
    ];
    assert!(
        fixture
            .stores
            .write_batch(&application_b, &custody_b)
            .is_err()
    );
    inject_authenticated_rows_below_facade(&fixture.stores, &application_b, &custody_b)?;

    // The old view still sees only A, including its independently encrypted
    // descriptor, manifest/chunks, digest, and Raft node/group rows.
    assert_eq!(
        installed_replicated_bootstrap(
            &old,
            uuid::Uuid::parse_str(&installed_a.incarnation).map_err(anyhow::Error::from)?
        )?
        .0
        .incarnation,
        installed_a.incarnation
    );
    let pinned_image = load_at(&old, fixture.node.scratch_disk())?.expect("pinned A image");
    assert_eq!(pinned_image.sha256(), image_a.sha256());
    validate_bootstrap_control_at(&old, &pinned_image)?;
    assert_eq!(
        kasumi_raft::ControlLog::installed_identity_at(&old)?,
        Some((1, format!("replica/{}", installed_a.incarnation)))
    );
    let newer = fixture.stores.read_view()?;
    assert_eq!(
        installed_replicated_bootstrap(
            &newer,
            uuid::Uuid::parse_str(&installed_b.incarnation).map_err(anyhow::Error::from)?
        )?
        .0
        .incarnation,
        installed_b.incarnation
    );
    let new_image = load_at(&newer, fixture.node.scratch_disk())?.expect("B image");
    assert_eq!(new_image.sha256(), image_b.sha256());
    validate_bootstrap_control_at(&newer, &new_image)?;
    assert_eq!(
        kasumi_raft::ControlLog::installed_identity_at(&newer)?,
        Some((2, format!("replica/{}", installed_b.incarnation)))
    );
    drop((old, newer, image_a, image_b, pinned_image, new_image));

    let reopened = Replica::existing(fixture.close().await).await?;
    reopened
        .reject(
            1,
            uuid::Uuid::parse_str(&installed_a.incarnation).map_err(anyhow::Error::from)?,
            "installed replicated genesis differs from expected incarnation",
        )
        .await?;
    let opened = open_existing_replicated(
        2,
        reopened.stores.clone(),
        uuid::Uuid::parse_str(&installed_b.incarnation).map_err(anyhow::Error::from)?,
        Arc::new(InProcessRouter::default()),
        raft_config(),
        reopened.audit.clone(),
    )
    .await?;
    assert_eq!(opened.bootstrap.incarnation, installed_b.incarnation);
    assert_eq!(opened.database.raft_group().raft().metrics().borrow().id, 2);
    opened.database.shutdown().await?;
    drop(opened.database);
    drop(reopened.close().await);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn one_sided_physical_identity_fault_after_pin_rejects_existing_reopen()
-> crate::test_fixture_failure::FixtureResult<()> {
    use kasumi_store::test_utils::inject_authenticated_rows_below_facade;

    for case in 0..3 {
        let fixture = Replica::new().await?;
        let installed = bootstrap();
        fixture.seed(&installed, &installed.incarnation)?;
        let old = fixture.stores.read_view()?;
        let image = load_at(&old, fixture.node.scratch_disk())?.expect("installed image");
        let expected_identity = Some((1, format!("replica/{}", installed.incarnation)));
        let (application_fault, custody_fault, diagnostic) = match case {
            0 => (
                vec![],
                vec![WriteOp::put(
                    "raft.meta",
                    b"node_id",
                    serde_json::to_vec(&2_u64)?,
                )],
                "consensus identity differs",
            ),
            1 => (
                vec![],
                vec![WriteOp::delete("raft.meta", b"group")],
                "installed consensus identity is incomplete",
            ),
            _ => (
                vec![],
                vec![WriteOp::put(
                    "raft.meta",
                    b"application_bootstrap_sha256",
                    serde_json::to_vec("wrong")?,
                )],
                "application bootstrap/control identity differs",
            ),
        };
        assert!(
            fixture
                .stores
                .write_batch(&application_fault, &custody_fault)
                .is_err()
        );
        inject_authenticated_rows_below_facade(
            &fixture.stores,
            &application_fault,
            &custody_fault,
        )?;

        let old_image = load_at(&old, fixture.node.scratch_disk())?.expect("pinned A image");
        assert_eq!(old_image.sha256(), image.sha256());
        validate_bootstrap_control_at(&old, &old_image)?;
        assert_eq!(
            kasumi_raft::ControlLog::installed_identity_at(&old)?,
            expected_identity
        );
        let current = fixture.stores.read_view()?;
        if case == 1 {
            assert!(kasumi_raft::ControlLog::installed_identity_at(&current).is_err());
        } else if case == 0 {
            assert_eq!(
                kasumi_raft::ControlLog::installed_identity_at(&current)?,
                Some((2, format!("replica/{}", installed.incarnation)))
            );
        } else {
            assert!(validate_bootstrap_control_at(&current, &image).is_err());
        }
        drop((old, current, old_image, image));
        let reopened = Replica::existing(fixture.close().await).await?;
        reopened
            .reject(
                1,
                uuid::Uuid::parse_str(&installed.incarnation).map_err(anyhow::Error::from)?,
                diagnostic,
            )
            .await?;
        drop(reopened.close().await);
    }
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn existing_replica_never_creates_missing_bootstrap_or_changes_consensus_identity()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    let installed = bootstrap();
    fixture
        .reject(
            1,
            uuid::Uuid::parse_str(&installed.incarnation).map_err(anyhow::Error::from)?,
            "required deployment binding",
        )
        .await?;
    bind_deployment(
        &fixture.stores,
        &serde_json::to_vec(&("replicated", &installed))?,
    )?;
    fixture
        .reject(
            1,
            uuid::Uuid::parse_str(&installed.incarnation).map_err(anyhow::Error::from)?,
            "replicated bootstrap is not initialized",
        )
        .await?;
    fixture.seed(&installed, &installed.incarnation)?;
    assert_eq!(
        kasumi_raft::ControlLog::installed_identity_at(&fixture.stores.read_view()?)?,
        Some((1, format!("replica/{}", installed.incarnation)))
    );
    assert!(
        fixture
            .stores
            .write_batch(&[], &[WriteOp::put("raft.meta", b"node_id", b"1")])
            .is_err()
    );
    fixture.stores.write_batch(
        &[],
        &[
            WriteOp::put("raft.meta", b"node_id", b"1"),
            WriteOp::put(
                "raft.meta",
                b"group",
                serde_json::to_vec(&format!("replica/{}", installed.incarnation))?,
            ),
        ],
    )?;
    fixture
        .reject(
            2,
            uuid::Uuid::parse_str(&installed.incarnation).map_err(anyhow::Error::from)?,
            "consensus identity differs",
        )
        .await?;
    assert!(
        fixture
            .stores
            .custody()
            .store()
            .write_batch(&[WriteOp::put("raft.meta", b"group", b"\"another/group\"",)])
            .is_err()
    );
    drop(fixture.close().await);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn existing_replica_rejects_corrupt_manifest_body_and_authenticated_incarnation()
-> crate::test_fixture_failure::FixtureResult<()> {
    let installed = bootstrap();
    let expected = uuid::Uuid::parse_str(&installed.incarnation).map_err(anyhow::Error::from)?;
    for case in 0..5 {
        let fixture = Replica::new().await?;
        let binding = serde_json::to_vec(&("replicated", &installed))?;
        bind_deployment(&fixture.stores, &binding)?;
        let image = fixture.image(&installed, &installed.incarnation)?;
        let mut manifest = manifest_for(&image);
        if case == 0 {
            manifest.format = 99;
        }
        let manifest_bytes = if case == 1 {
            b"{".to_vec()
        } else {
            serde_json::to_vec(&manifest)?
        };
        let mut first_chunk = None;
        if case == 3 {
            let mut reader = image.reader();
            let mut corrupt = vec![0; image.len().min(CHUNK as u64) as usize];
            reader.read_exact(&mut corrupt)?;
            corrupt[0] ^= 1;
            first_chunk = Some(corrupt);
        }
        fixture.first_publish_image(
            &image,
            manifest_bytes,
            if case == 4 { "wrong" } else { image.sha256() },
            &installed.incarnation,
            first_chunk,
            case == 2,
        )?;
        let diagnostic = match case {
            0 => "invalid bootstrap manifest",
            1 => "EOF",
            2 => "incomplete bootstrap",
            3 => "bootstrap digest mismatch",
            4 => "bootstrap/control identity differs",
            _ => unreachable!(),
        };
        fixture.reject(1, expected, diagnostic).await?;
        drop(image);
        drop(fixture.close().await);
    }
    let fixture = Replica::new().await?;
    fixture.seed(&installed, &uuid::Uuid::new_v4().to_string())?;
    fixture
        .reject(1, expected, "replicated incarnation differs from bootstrap")
        .await?;
    drop(fixture.close().await);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn paired_bootstrap_guard_rejects_orphan_divergence_and_reader_rejects_alternate_bytes()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    let descriptor = bootstrap();
    let expected = uuid::Uuid::parse_str(&descriptor.incarnation).map_err(anyhow::Error::from)?;
    let binding = serde_json::to_vec(&("replicated", &descriptor))?;
    let pristine = retained(&fixture.stores)?;
    // One-sided initial publication is forbidden by the writable facade.
    assert!(
        fixture
            .stores
            .custody()
            .store()
            .write_batch(&[WriteOp::put(
                "engine.deployment",
                b"mode",
                binding.as_slice()
            )])
            .is_err()
    );
    assert!(
        fixture
            .stores
            .application()
            .write_batch(&[WriteOp::put(
                "engine.deployment",
                b"mode",
                binding.as_slice()
            )])
            .is_err()
    );
    assert!(
        fixture
            .stores
            .write_batch(
                &[WriteOp::put(
                    "engine.deployment",
                    b"mode",
                    binding.as_slice()
                )],
                &[WriteOp::put("engine.deployment", b"mode", b"local-v1")],
            )
            .is_err()
    );
    assert_eq!(retained(&fixture.stores)?, pristine);
    drop(fixture.close().await);

    let fixture = Replica::new().await?;
    let mut alternate = binding.clone();
    alternate.push(b' ');
    fixture.stores.write_batch(
        &[WriteOp::put(
            "engine.deployment",
            b"mode",
            alternate.as_slice(),
        )],
        &[WriteOp::put(
            "engine.deployment",
            b"mode",
            alternate.as_slice(),
        )],
    )?;
    let noncanonical = retained(&fixture.stores)?;
    let error = match installed_replicated_bootstrap(&fixture.stores.read_view()?, expected) {
        Ok(_) => panic!("equal alternate bytes must fail"),
        Err(error) => error,
    };
    assert!(format!("{error:#}").contains("trailing deployment bytes"));
    assert_eq!(retained(&fixture.stores)?, noncanonical);
    drop(fixture.close().await);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn existing_replica_validates_authenticated_genesis_tag_domains_and_descriptor()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    let installed = bootstrap();
    let expected = uuid::Uuid::parse_str(&installed.incarnation).map_err(anyhow::Error::from)?;
    fixture.seed(&installed, &installed.incarnation)?;
    fixture
        .reject(1, uuid::Uuid::nil(), "nil expected replicated incarnation")
        .await?;
    fixture
        .reject(1, uuid::Uuid::new_v4(), "differs from expected incarnation")
        .await?;
    let binding = serde_json::to_vec(&("replicated", &installed))?;
    let (restored, restored_binding) =
        installed_replicated_bootstrap(&fixture.stores.read_view()?, expected)?;
    assert_eq!(serde_json::to_vec(&("replicated", &restored))?, binding);
    assert_eq!(restored_binding.as_bytes(), binding);
    // An installed descriptor cannot be changed through a live custody
    // facade. A physically altered copy needs a separate offline fault test.
    assert!(
        fixture
            .stores
            .custody()
            .store()
            .write_batch(&[WriteOp::put("engine.deployment", b"mode", b"other")])
            .is_err()
    );
    assert!(
        fixture
            .stores
            .custody()
            .store()
            .write_batch(&[WriteOp::delete("engine.deployment", b"mode")])
            .is_err()
    );
    drop(fixture.close().await);

    reject_first_installed_descriptor(
        &installed,
        &serde_json::to_vec(&("local", &installed))?,
        "unsupported deployment field or enum",
    )
    .await?;
    reject_first_installed_descriptor(&installed, b"{", "unexpected deployment token").await?;
    let canonical = std::str::from_utf8(&binding).map_err(anyhow::Error::from)?;
    reject_first_installed_descriptor(
        &installed,
        canonical.replace("\"1\":", "\"01\":").as_bytes(),
        "invalid numeric map key",
    )
    .await?;

    for field in 0..5 {
        let mut invalid = installed.clone();
        let diagnostic = match field {
            0 => {
                invalid.incarnation = uuid::Uuid::nil().to_string();
                "nil replicated incarnation"
            }
            1 => {
                invalid.voters.remove(&3);
                "exactly three initial voters"
            }
            2 => {
                invalid.voters.get_mut(&2).unwrap().failure_domain = "zone-1".into();
                "independent failure domains"
            }
            3 => {
                invalid.initial_policy.grants.clear();
                "tenant needs an administrator"
            }
            4 => {
                invalid.initial_limits.history.max_feed_events = 0;
                "invalid history resource limits"
            }
            _ => unreachable!(),
        };
        reject_first_installed_descriptor(
            &installed,
            &serde_json::to_vec(&("replicated", &invalid))?,
            diagnostic,
        )
        .await?;
    }
    let mut whitespace = binding.clone();
    whitespace.push(b' ');
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&whitespace)?,
        serde_json::from_slice::<serde_json::Value>(&binding)?
    );
    reject_first_installed_descriptor(&installed, &whitespace, "trailing deployment bytes").await?;
    let mut altered = installed.clone();
    altered.initial_policy.strict_read_audit = !altered.initial_policy.strict_read_audit;
    reject_first_installed_descriptor(
        &installed,
        &serde_json::to_vec(&("replicated", &altered))?,
        "initial policy differs from bootstrap image",
    )
    .await?;
    altered = installed.clone();
    altered.initial_limits.max_documents += 1;
    reject_first_installed_descriptor(
        &installed,
        &serde_json::to_vec(&("replicated", &altered))?,
        "initial limits differ from bootstrap image",
    )
    .await?;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn target_deployment_requires_paired_current_writer_bytes()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    let installed = bootstrap();
    let binding = serde_json::to_vec(&("replicated", &installed))?;
    bind_deployment(&fixture.stores, &binding)?;
    let decoded = decode_current_target_deployment(&fixture.stores)?;
    assert_eq!(serde_json::to_vec(&("replicated", &decoded))?, binding);

    let mut alternate = binding.clone();
    alternate.push(b' ');
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&alternate)?,
        serde_json::from_slice::<serde_json::Value>(&binding)?
    );
    let before = retained(&fixture.stores)?;
    assert!(
        fixture
            .stores
            .application()
            .write_batch(&[WriteOp::put(
                "engine.deployment",
                b"mode",
                alternate.as_slice()
            )])
            .is_err()
    );
    assert!(
        fixture
            .stores
            .write_batch(
                &[WriteOp::put(
                    "engine.deployment",
                    b"mode",
                    alternate.as_slice()
                )],
                &[WriteOp::put(
                    "engine.deployment",
                    b"mode",
                    binding.as_slice()
                )],
            )
            .is_err()
    );
    assert_eq!(retained(&fixture.stores)?, before);
    drop(fixture.close().await);

    let fixture = Replica::new().await?;
    fixture.stores.write_batch(
        &[WriteOp::put(
            "engine.deployment",
            b"mode",
            alternate.as_slice(),
        )],
        &[WriteOp::put(
            "engine.deployment",
            b"mode",
            alternate.as_slice(),
        )],
    )?;
    let before = retained(&fixture.stores)?;
    let Err(error) = decode_current_target_deployment(&fixture.stores) else {
        panic!("target reader accepted equivalent alternate deployment bytes");
    };
    assert!(
        format!("{error:#}").contains("trailing deployment bytes"),
        "{error:#}"
    );
    assert_eq!(retained(&fixture.stores)?, before);
    drop(fixture.close().await);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn target_deployment_accepts_valid_writer_bytes_above_legacy_cap()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    let mut installed = bootstrap();
    installed
        .initial_policy
        .grants
        .extend((0..4095).map(|id| Grant {
            principal: format!("member-{id:04}-{}", "x".repeat(128)),
            collection: None,
            actions: BTreeSet::from([Action::Read]),
        }));
    installed.validate()?;
    let binding = serde_json::to_vec(&("replicated", &installed))?;
    assert!(binding.len() > 256 << 10);
    assert!(binding.len() <= kasumi_store::MAX_DEPLOYMENT_BINDING_BYTES);
    bind_deployment(&fixture.stores, &binding)?;
    let decoded = decode_current_target_deployment(&fixture.stores)?;
    assert_eq!(serde_json::to_vec(&("replicated", &decoded))?, binding);
    drop(fixture.close().await);
    Ok(())
}

async fn leader(nodes: &BTreeMap<u64, Arc<Database>>) -> anyhow::Result<u64> {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            for (&id, node) in nodes {
                // Release the metrics read lock before awaiting a barrier;
                // the Raft worker may need to publish metrics to make progress.
                let current_leader = node.raft_group().raft().metrics().borrow().current_leader;
                if current_leader == Some(id)
                    && matches!(
                        tokio::time::timeout(
                            Duration::from_millis(200),
                            node.raft_group().linearizable_barrier()
                        )
                        .await,
                        Ok(Ok(_))
                    )
                {
                    return id;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .with_context(|| {
        let observations: Vec<_> = nodes
            .iter()
            .map(|(id, node)| {
                let metrics = node.raft_group().raft().metrics().borrow().clone();
                let retained = crate::test_utils::retained_apply_diagnostic(node.raft_group());
                format!(
                    "node {id}: running={:?}; {metrics}; retained_apply={retained:?}",
                    metrics.running_state
                )
            })
            .collect();
        format!("linearizable leader barrier did not complete; {observations:?}")
    })
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn initialize_replicated_keeps_custody_binding_before_membership()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    let installed = bootstrap();
    let router = Arc::new(InProcessRouter::default());
    let database = fixtures::open_fixture_replicated(
        1,
        fixture.stores.clone(),
        &installed,
        router,
        raft_config(),
        fixture.audit.clone(),
    )
    .await?;
    assert!(!database.raft_group().raft().is_initialized().await?);
    let before = retained(&fixture.stores)?;
    assert!(
        fixture
            .stores
            .custody()
            .store()
            .write_batch(&[WriteOp::delete("engine.deployment", b"mode")])
            .is_err()
    );
    assert_eq!(retained(&fixture.stores)?, before);
    assert!(!database.raft_group().raft().is_initialized().await?);
    initialize_replicated(&database, &installed).await?;
    assert!(database.raft_group().raft().is_initialized().await?);
    database.shutdown().await?;
    drop(database);
    drop(fixture.close().await);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn existing_replicas_replay_committed_state_and_membership_after_full_close()
-> crate::test_fixture_failure::FixtureResult<()> {
    use anyhow::Context as _;

    // Observe actual vote collectors and engine decisions across runtime tasks.
    // Keep raw command/append payload tracing outside this fixed diagnostic set.
    if std::env::var_os("KASUMI_TEST_REPLICA_TRACE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
        tracing_subscriber::registry()
            .with(tracing_subscriber::filter::filter_fn(|metadata| {
                let target = metadata.target();
                (target == "openraft::core::raft_core" && *metadata.level() <= tracing::Level::WARN)
                    || (target == "openraft::engine::engine_impl"
                        && *metadata.level() <= tracing::Level::INFO)
                    || (metadata.is_span()
                        && (target == "openraft::core::raft_core"
                            || target == "openraft::engine::engine_impl")
                        && matches!(
                            metadata.name(),
                            "spawn_parallel_vote_requests"
                                | "send_vote_req"
                                | "vote_round_collector"
                                | "handle_vote_request"
                                | "elect"
                                | "handle_vote_req"
                                | "handle_vote_resp"
                        ))
            }))
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .without_time()
                    .with_span_events(
                        tracing_subscriber::fmt::format::FmtSpan::NEW
                            | tracing_subscriber::fmt::format::FmtSpan::CLOSE,
                    )
                    .with_writer(std::io::stderr),
            )
            .try_init()
            .expect("replica vote diagnostics require the test's sole global subscriber");
    }

    let installed = bootstrap();
    let group = format!("replica/{}", installed.incarnation);
    let router = Arc::new(InProcessRouter::default());
    let mut fixtures = BTreeMap::new();
    let mut nodes = BTreeMap::new();
    for id in 1..=4 {
        let fixture = Replica::new().await.inspect_err(|original| {
            eprintln!("create initial replica {id} fixture: {original:#}")
        })?;
        let database = fixtures::open_fixture_replicated(
            id,
            fixture.stores.clone(),
            &installed,
            router.clone(),
            raft_config(),
            fixture.audit.clone(),
        )
        .await
        .inspect_err(|original| eprintln!("open initial replica {id}: {original:#}"))?;
        router.register(group.clone(), id, database.raft_group().raft().clone());
        nodes.insert(id, database);
        fixtures.insert(id, fixture);
    }
    initialize_replicated(&nodes[&1], &installed)
        .await
        .context("initialize original replicated membership")?;
    let first = leader(&nodes)
        .await
        .context("elect initial leader with a successful linearizable barrier")?;
    // A second campaign between the joint and uniform writes leaves a
    // legitimate joint configuration. This fixture needs a completed
    // replacement before shutdown. Keep the elected leader's heartbeats
    // and all four replicas' real vote and replication paths active.
    let campaigns = crate::test_utils::FollowerElectionTimers::hold(nodes.values(), first);
    nodes[&first]
        .administer(
            RequestContext {
                authorization: RequestAuthorization::service_identity(),
                tenant: "replica".into(),
                principal: "owner".into(),
                scopes: BTreeSet::from([Action::Admin]),
                request_id: "strict-replica".into(),
            },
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
        .context("commit retained collection on initial leader")?;
    let collection_generation = nodes[&first].engine().generation()?;
    let collection_revision = collection_generation.state.revision;
    let revision_base = collection_generation.state.revision_base;
    let retained_collection =
        serde_json::to_vec(&collection_generation.state.collections["retained"])?;
    drop(collection_generation);
    nodes[&first]
        .raft_group()
        .add_learner(4, BasicNode::new("relocated-4"))
        .await
        .context("add relocated replica 4 as learner")?;
    let membership_leader = leader(&nodes)
        .await
        .context("select current leader after relocated learner catch-up")?;
    // Keep the current leader in the replacement voter set, avoiding an
    // intentionally ambiguous leader-removal response in this reopen fixture.
    let removed = (1..=3).find(|id| *id != membership_leader).unwrap();
    let voters = (1..=4).filter(|id| *id != removed).collect::<BTreeSet<_>>();
    let membership_before = nodes[&membership_leader]
        .raft_group()
        .raft()
        .metrics()
        .borrow()
        .membership_config
        .clone();
    nodes[&membership_leader]
        .raft_group()
        .change_membership(voters.clone())
        .await
        .with_context(|| {
            let observations = nodes
                .iter()
                .map(|(id, node)| {
                    let metrics = node.raft_group().raft().metrics().borrow().clone();
                    format!(
                        "node {id}: leader={:?}; last_log={:?}; last_applied={:?}; membership={:?}",
                        metrics.current_leader,
                        metrics.last_log_index,
                        metrics.last_applied,
                        metrics.membership_config
                    )
                })
                .collect::<Vec<_>>();
            format!(
                "commit replacement voter membership at current leader {membership_leader}; before={membership_before:?}; actual observations={observations:?}"
            )
        })?;
    let membership_log = (*nodes[&membership_leader]
        .raft_group()
        .raft()
        .metrics()
        .borrow()
        .membership_config
        .log_id())
    .context("committed replacement membership has no log position")?;
    let revision = revision_base
        .checked_add(membership_log.index)
        .context("replacement membership revision overflow")?;
    assert!(revision > collection_revision);
    // Blank and membership entries publish their own exact Engine revision.
    // The collection remains unchanged while the metadata cursor advances.
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if voters.iter().all(|id| {
                let node = &nodes[id];
                node.engine()
                    .generation()
                    .is_ok_and(|generation| {
                        generation.state.revision == revision
                            && generation.state.collections.get("retained").is_some_and(|collection| {
                                serde_json::to_vec(collection).is_ok_and(|bytes| bytes == retained_collection)
                            })
                    })
                    && {
                        let metrics = node.raft_group().metrics();
                        *metrics.membership_config.log_id() == Some(membership_log)
                            && metrics.membership_config.membership().get_joint_config().as_slice()
                                == std::slice::from_ref(&voters)
                    }
            }) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .with_context(|| {
        let observations = nodes
            .iter()
            .map(|(id, node)| {
                let metrics = node.raft_group().raft().metrics().borrow().clone();
                let retained = crate::test_utils::retained_apply_diagnostic(node.raft_group());
                let actual_revision = node.engine().generation().map(|g| g.state.revision);
                format!(
                    "node {id}: running={:?}; {metrics}; engine_revision={actual_revision:?}; expected_revision={revision}; retained_apply={retained:?}",
                    metrics.running_state
                )
            })
            .collect::<Vec<_>>();
        format!(
            "wait for replacement voters to apply collection revision and membership; observations={observations:?}"
        )
    })?;
    drop(campaigns);
    let mut closed_positions = BTreeMap::new();
    for (&id, node) in &nodes {
        router.unregister(&group, id);
        node.shutdown()
            .await
            .with_context(|| format!("shut down original replica {id}"))?;
        // A still-running peer can commit a later blank entry during sequential
        // shutdown. Compare recovery with each actual final applied position.
        let position = node
            .raft_group()
            .raft()
            .metrics()
            .borrow()
            .last_applied
            .context("closed replica has no applied position")?;
        if voters.contains(&id) {
            assert!(position >= membership_log);
        }
        closed_positions.insert(id, position);
    }
    nodes.clear();
    let mut directories = BTreeMap::new();
    for (id, fixture) in fixtures {
        directories.insert(id, fixture.close().await);
    }
    let mut reopened = BTreeMap::new();
    for (id, directory) in directories {
        if id == removed {
            drop(directory);
            continue;
        }
        let fixture = Replica::existing(directory).await.inspect_err(|original| {
            eprintln!("reopen replica {id} storage fixture: {original:#}")
        })?;
        let pinned = fixture.stores.read_view()?;
        let installed_identity = Some((id, group.clone()));
        assert_eq!(
            kasumi_raft::ControlLog::installed_identity_at(&pinned)?,
            installed_identity
        );
        let custody = fixture.stores.custody().store();
        assert!(
            custody
                .write_batch(&[WriteOp::put(
                    "raft.meta",
                    b"node_id",
                    serde_json::to_vec(&(id + 10))?,
                )])
                .is_err()
        );
        assert!(
            custody
                .write_batch(&[WriteOp::put(
                    "raft.meta",
                    b"group",
                    serde_json::to_vec(&format!("{group}/other"))?,
                )])
                .is_err()
        );
        assert_eq!(
            kasumi_raft::ControlLog::installed_identity_at(&fixture.stores.read_view()?)?,
            installed_identity
        );
        drop(pinned);
        let opened = open_existing_replicated(
            id,
            fixture.stores.clone(),
            uuid::Uuid::parse_str(&installed.incarnation).map_err(anyhow::Error::from)?,
            router.clone(),
            raft_config(),
            fixture.audit.clone(),
        )
        .await
        .inspect_err(|original| {
            eprintln!("open existing replicated database {id}: {original:#}")
        })?;
        assert_eq!(
            serde_json::to_vec(&opened.bootstrap)?,
            serde_json::to_vec(&installed)?
        );
        let binding = serde_json::to_vec(&("replicated", &installed))?;
        require_deployment(&fixture.stores, &binding)?;
        assert_eq!(opened.verified_binding(), binding);
        assert_eq!(
            opened.verified_snapshot_sha256(),
            persisted_bootstrap_digest_at(&fixture.stores.read_view()?)?
        );
        let database = opened.database;
        assert_eq!(database.raft_group().raft().metrics().borrow().id, id);
        // This is a no-op for recovered membership, even at an original voter.
        initialize_replicated(&database, &opened.bootstrap)
            .await
            .with_context(|| format!("verify recovered replica {id} initialization is a no-op"))?;
        let generation = database.engine().generation()?;
        assert_eq!(generation.state.incarnation, installed.incarnation);
        assert_eq!(
            generation.state.revision,
            revision_base
                .checked_add(closed_positions[&id].index)
                .context("closed replica revision overflow")?
        );
        assert_eq!(
            serde_json::to_vec(&generation.state.collections["retained"])?,
            retained_collection
        );
        let metrics = database.raft_group().raft().metrics().borrow().clone();
        assert_eq!(metrics.last_applied, Some(closed_positions[&id]));
        assert_eq!(*metrics.membership_config.log_id(), Some(membership_log));
        assert_eq!(
            metrics
                .membership_config
                .membership()
                .get_joint_config()
                .as_slice(),
            std::slice::from_ref(&voters)
        );
        assert_eq!(
            metrics
                .membership_config
                .membership()
                .voter_ids()
                .collect::<Vec<_>>(),
            voters.iter().copied().collect::<Vec<_>>()
        );
        assert_eq!(
            metrics
                .membership_config
                .membership()
                .get_node(&4)
                .unwrap()
                .addr,
            "relocated-4"
        );
        router.register(group.clone(), id, database.raft_group().raft().clone());
        nodes.insert(id, database);
        reopened.insert(id, fixture);
    }
    leader(&nodes)
        .await
        .context("elect reopened leader with a successful linearizable barrier")?;
    for (&id, node) in &nodes {
        router.unregister(&group, id);
        node.shutdown()
            .await
            .with_context(|| format!("shut down reopened replica {id}"))?;
    }
    nodes.clear();
    for (_, fixture) in reopened {
        drop(fixture.close().await);
    }
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn legacy_replica_total_refuses_maintenance_without_consuming_existing_owners()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::with_config(replica_budget::legacy_invalid_config).await?;
    let quiescent = fixture.audit.quiescent_jobs_for_test().await;
    let before = fixture.storage.admission.snapshot();
    let error = crate::audit_maintenance::NodeAuditMaintenance::install(&fixture.storage.admission)
        .err()
        .expect("legacy total has no room for constructor bookkeeping beyond its four floors");
    assert_eq!(error.code, ErrorCode::ResourceExhausted);
    assert!(error.message.contains("maintenance headroom unavailable"));
    let after = fixture.storage.admission.snapshot();
    assert_eq!(after.reserved_bytes, before.reserved_bytes);
    assert_eq!(after.live_reservations, before.live_reservations);
    // Refusal dropped only its uninstalled escrow; the real prior security
    // audit and physical stores still complete their normal close paths.
    drop(quiescent);
    drop(fixture.close().await);
    Ok(())
}

/// The fixture's whole 2 GiB is ordinary workload, so a restored bootstrap can
/// be admitted, metered or refused by its own size.
fn restored_budget(
    persistent: &kasumi_store::NodeDiskConfig,
    scratch: &kasumi_store::ScratchDiskConfig,
) -> anyhow::Result<crate::admission::AdmissionConfig> {
    let mut config = replica_budget::planned_config(persistent, scratch)?;
    config.high_water_bytes = Some(2 << 30);
    config.max_inflight_bytes = Some(2 << 30);
    Ok(config)
}

fn native_readers(stores: &TenantStorageSet) -> usize {
    let disk = stores.application().scratch_disk();
    disk.memory().storage_census().snapshot().readers
}

/// Neither the scratch disk nor one detached copy can hold this target image.
/// It is read in place, and every refusal returns the native reader it pinned.
#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "The fixture preserves the original storage failure."
)]
async fn target_load_pins_its_image_and_settles_it_on_every_refusal()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::with_scratch_limit(restored_budget, Some(1 << 20)).await?;
    let stores = &fixture.stores;
    let disk = stores.application().scratch_disk();
    let installed = bootstrap();
    let first = vec![0x76; CHUNK];
    let last = [0x21, 0x42];
    let manifest = ApplicationBootstrapManifest {
        format: 2,
        bytes: CHUNK as u64 + 2,
        chunks: 2,
        digest: hex::encode(
            Sha256::new()
                .chain_update(&first)
                .chain_update(last)
                .finalize(),
        ),
    };
    bind_deployment(stores, &serde_json::to_vec(&("replicated", &installed))?)?;
    fixture.first_publish_image(
        &fixture.image(&installed, &installed.incarnation)?,
        serde_json::to_vec(&manifest)?,
        &manifest.digest,
        &installed.incarnation,
        Some(first),
        false,
    )?;
    stores
        .application()
        .write_batch(&[WriteOp::put(NS, 1u64.to_be_bytes(), last)])?;
    let workspace = OriginalRecoveryWorkspace::reserve_checked(
        stores,
        fixture.audit.admission(),
        None,
        &|| Ok(()),
    )?;
    let before = disk.snapshot();
    let readers = native_readers(stores);
    let image = target_serving::load_target(stores, &workspace, &|| Ok(()))?;
    assert_eq!(image.sha256(), manifest.digest);
    assert!(native_readers(stores) > readers);
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert_eq!(disk.snapshot().live_files, before.live_files);
    image.close()?;
    assert_eq!(native_readers(stores), readers);

    // The caller's own stop ends the read inside the image.
    let token = kasumi_query::QueryCancellation::default();
    let checks = std::cell::Cell::new(0);
    let stopped = target_serving::load_target(stores, &workspace, &|| {
        checks.set(checks.get() + 1);
        if checks.get() == 2 {
            token.cancel();
        }
        Ok(token.check()?)
    })
    .unwrap_err();
    assert_eq!(checks.get(), 2);
    assert_eq!(
        stopped.operation_error().expect("original stop").code,
        ErrorCode::ResourceExhausted
    );
    assert_eq!(native_readers(stores), readers);

    // Loading was allowed, but the request ended before the one-use
    // initialization write. A still-open store cannot authorize it alone.
    let late = kasumi_query::QueryCancellation::default();
    let pinned = target_serving::load_target(stores, &workspace, &|| Ok(late.check()?))?;
    let intent = || {
        stores
            .custody()
            .store()
            .get_bounded("target.lifecycle", b"initialize", 256 << 10)
    };
    assert!(intent()?.is_none());
    late.cancel();
    let stopped =
        target_quorum::persist_prepared_start(stores, fixture.audit.admission(), vec![1], &|| {
            Ok(late.check()?)
        })
        .unwrap_err();
    assert_eq!(
        stopped.downcast_ref::<Error>(),
        Some(&late.check().unwrap_err())
    );
    assert!(intent()?.is_none());
    let admission = fixture.audit.admission();
    let held = admission.reserve_waiting(
        super::existing_tests::ordinary_headroom(admission) - (32 << 20),
        None,
    )?;
    let refused =
        target_quorum::persist_prepared_start(stores, admission, vec![1], &|| Ok(())).unwrap_err();
    assert_eq!(
        refused.downcast_ref::<Error>().unwrap().code,
        ErrorCode::ResourceExhausted
    );
    drop(held);
    assert!(intent()?.is_none());
    pinned.close()?;
    assert_eq!(native_readers(stores), readers);

    // The image is complete and pinned before custody contradicts it.
    kasumi_store::test_utils::inject_authenticated_rows_below_facade(
        stores,
        &[],
        &[WriteOp::put(
            "raft.meta",
            b"application_bootstrap_sha256",
            serde_json::to_vec("0".repeat(64).as_str())?,
        )],
    )?;
    let refused = target_serving::load_target(stores, &workspace, &|| Ok(())).unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("application bootstrap/control identity differs"),
        "{refused:?}"
    );
    assert_eq!(native_readers(stores), readers);
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert_eq!(disk.snapshot().live_files, before.live_files);
    drop(workspace);
    drop(fixture.close().await);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "The fixture preserves the original storage failure."
)]
async fn refused_replicated_start_settles_its_owned_pin()
-> crate::test_fixture_failure::FixtureResult<()> {
    let fixture = Replica::new().await?;
    let stores = &fixture.stores;
    let installed = bootstrap();
    fixture.seed(&installed, &installed.incarnation)?;
    let manifest = read_current_manifest(stores.application())?.expect("seeded bootstrap");
    let readers = native_readers(stores);
    let pin = pin_local(stores.application(), &manifest, &|| Ok(()))?;
    // This engine was never decoded from the pinned image, so binding its
    // sources to that image must fail before any Raft group exists.
    let unrelated = Arc::new(TenantEngine::new(
        "replica".into(),
        installed.incarnation.clone(),
        installed.initial_policy.clone(),
        installed.initial_limits.clone(),
    )?);
    let refused = DatabaseConstruction::new(stores.clone(), fixture.audit.clone())?
        .start_replicated_with_image(
            unrelated,
            Cow::Owned(pin),
            1,
            format!("replica/{}", installed.incarnation),
            Arc::new(InProcessRouter::default()),
            kasumi_raft::RaftGroupConfig {
                raft: raft_config(),
                limits: kasumi_raft::RaftLimits::default(),
            },
        )
        .await
        .err()
        .expect("an unrelated engine cannot start from this image");
    assert!(
        refused
            .to_string()
            .contains("application source differs from authenticated bootstrap image"),
        "{refused:?}"
    );
    assert_eq!(native_readers(stores), readers);
    drop(fixture.close().await);
    Ok(())
}

/// A restored replicated bootstrap carries the whole corpus before its group
/// has any Raft snapshot. Its measured admission must fit where four times the
/// image does not, and the start must serve every document after the pin closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "The fixture preserves the original storage failure."
)]
async fn restored_replica_starts_from_its_pin_under_measured_admission()
-> crate::test_fixture_failure::FixtureResult<()> {
    use crate::snapshot_codec::{Encoder, Record};

    const ROWS: u64 = 160;
    // Enough scratch to construct this fixture, too little for three
    // detached copies. Exercise the same image selection as a target opener.
    let fixture = Replica::with_scratch_limit(restored_budget, Some(80 << 20)).await?;
    let stores = &fixture.stores;
    let store = stores.application();
    let installed = bootstrap();
    let seed = TenantEngine::new(
        "replica".into(),
        installed.incarnation.clone(),
        installed.initial_policy.clone(),
        installed.initial_limits.clone(),
    )?;
    let mut header = crate::snapshot_codec::metadata(&seed.generation()?.state);
    header.revision = ROWS;
    header.revision_base = ROWS;
    header.schema_epoch = 1;
    header.policy_epoch = 1;
    header.document_count = ROWS;
    let body = serde_json::json!({"proof": "a".repeat(256 << 10)});
    header.logical_bytes = ROWS * crate::accounting::encoded_len(&body)? as u64;
    let collection = CollectionState {
        definition: Arc::new(CollectionDefinition {
            name: "proofs".into(),
            write_mode: CollectionWriteMode::Mutable,
            retention_class: CollectionRetentionClass::Operational,
            schema: serde_json::json!({"type":"object"}),
            indexes: vec![],
            strict_read_audit: false,
        }),
        data_epoch: ROWS,
        documents: Default::default(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    };
    let image = SnapshotImage::capture(store.scratch_disk(), 64 << 20, |writer| {
        let mut encoder = Encoder::new(writer)?;
        encoder.record(Record::Header(Box::new(header)))?;
        encoder.record(Record::Collection("proofs".into(), collection))?;
        for ordinal in 1..=ROWS {
            encoder.record(Record::Document(
                "proofs".into(),
                OwnedDocument::Pending(Arc::new(Document {
                    id: format!("proof-{ordinal:04}"),
                    version: ordinal,
                    body: body.clone(),
                })),
            ))?;
        }
        encoder.finish()
    })?;
    let expected = crate::snapshot_codec::inspect(&mut image.reader())?
        .materialization_workspace()?
        + CHUNK as u64;
    let manifest = manifest_for(&image);
    bind_deployment(stores, &serde_json::to_vec(&("replicated", &installed))?)?;
    fixture.first_publish_image(
        &image,
        serde_json::to_vec(&manifest)?,
        &manifest.digest,
        &installed.incarnation,
        None,
        false,
    )?;
    drop(image);

    let admission = fixture.audit.admission();
    let full = recovery_workspace_bytes(stores)?;
    let _pool = crate::audit_maintenance::NodeAuditMaintenance::install(admission)?;
    let left = 132 << 20;
    assert!(expected < left && left < full);
    let headroom = super::existing_tests::ordinary_headroom(admission);
    let held = admission.reserve_waiting(headroom.checked_sub(left).unwrap(), None)?;
    assert_eq!(
        admission.reserve(full, None).err().unwrap().code,
        ErrorCode::ResourceExhausted
    );
    let token = kasumi_query::QueryCancellation::default();
    let workspace = OriginalRecoveryWorkspace::reserve_checked(
        stores,
        admission,
        Some(token.clone()),
        &|| Ok(token.check()?),
    )?;
    assert_eq!(
        workspace.metered_bootstrap.as_deref(),
        Some(manifest.digest.as_str())
    );
    let charge = workspace.reservation.observe_fixture_charge();
    assert_eq!(charge(), Some((expected, false)));
    let readers = native_readers(stores);
    let pin = target_serving::load_target(stores, &workspace, &|| Ok(token.check()?))?;
    assert!(pin.is_stored());
    assert!(native_readers(stores) > readers);
    // Exercise both inspection and the later independent canonical decode.
    // Each pass must propagate the same typed stop, then release its reader.
    for at in [2, pin.len().div_ceil(64 << 10) + 2] {
        let calls = std::sync::atomic::AtomicU64::new(0);
        let late = kasumi_query::QueryCancellation::default();
        let stopped = workspace
            .decode_bootstrap(store, &pin, &|| {
                if calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1 == at {
                    late.cancel();
                }
                Ok(late.check()?)
            })
            .err()
            .expect("cancelled decode");
        assert_eq!(stopped.operation_error(), Some(&late.check().unwrap_err()));
        assert_eq!(charge(), Some((expected, false)));
    }
    let engine = Arc::new(workspace.decode_bootstrap(store, &pin, &|| Ok(token.check()?))?);
    let retained = workspace
        .decode
        .as_ref()
        .expect("metered documents")
        .retained;
    assert!(retained > CHUNK as u64 && retained < expected);
    assert_eq!(charge(), Some((retained, false)));
    assert!(workspace.decode_bootstrap(store, &pin, &|| Ok(())).is_err());
    workspace.install(&engine, store)?;
    engine.install_storage_access(store)?;
    let database = DatabaseConstruction::new(stores.clone(), fixture.audit.clone())?
        .start_replicated_with_image(
            engine,
            Cow::Owned(pin),
            1,
            format!("replica/{}", installed.incarnation),
            Arc::new(InProcessRouter::default()),
            kasumi_raft::RaftGroupConfig {
                raft: raft_config(),
                limits: kasumi_raft::RaftLimits::default(),
            },
        )
        .await?;
    drop((workspace, held));
    assert_eq!(charge(), None);
    let generation = database.engine().generation()?;
    assert_eq!(generation.state.document_count, ROWS);
    for ordinal in [1, ROWS / 2, ROWS] {
        let id = format!("proof-{ordinal:04}");
        let document = crate::test_utils::fixture_document(&generation, "proofs", &id)?;
        assert_eq!(document.body, body);
    }
    drop(generation);
    database.shutdown().await?;
    drop(database);
    assert_eq!(native_readers(stores), readers);
    drop(fixture.close().await);
    Ok(())
}
