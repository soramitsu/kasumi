mod exhausted_quota {
    use super::*;
    use kasumi_client::proto as wire;
    use kasumi_private_evidence::{
        AppendOutcome, CustodyBackend, CustodyError, CustodySnapshot, EvidenceIdentity,
        PrivateEvidenceCustody, collection_definitions,
    };
    use kasumi_types::{DocumentKey, ErrorCode, MutationReceipt, MutationReceiptScope};
    use std::{sync::Mutex, time::Duration};

    const BATCHES: usize = 65;
    const OLD_SUCCESSORS: usize = 64;
    const TIMEOUT: Duration = Duration::from_secs(60);
    const MANIFESTS: &str = "evidence_manifests";
    const CHUNKS: &str = "evidence_chunks";

    #[derive(Default)]
    struct Calls {
        resolves: usize,
        snapshots: usize,
        mutations: Vec<MutationBatch>,
    }

    // Loop the generated gRPC client back through the real server's router.
    // Every release passes authentication, receipt verification and strict read
    // auditing against a private database on disk. The fixture needs no socket.
    #[derive(Clone)]
    struct Loopback {
        client: wire::kasumi_data_client::KasumiDataClient<Router>,
        token: String,
        calls: Arc<Mutex<Calls>>,
    }

    impl Loopback {
        fn new(fixture: &Fixture) -> Self {
            // The shared fixture models an external JWKS cache with a 300 s
            // refresh. Issue this longer disk workload a temporary local
            // credential so authentication never needs an external issuer.
            let signer_file = fixture._dir.path().join("incident-signer.json");
            crate::local_auth::initialize_signer(&signer_file).unwrap();
            let mut config = fixture.auth.config().clone();
            config.source = crate::auth::AuthKeySource::Local {
                signer_file: signer_file.clone(),
            };
            let issuer = crate::local_auth::LocalCredentials::open(
                fixture.audit_store.clone(),
                signer_file,
                config.issuer.clone(),
                config.audience.clone(),
            )
            .unwrap();
            let token = issuer
                .create(
                    kasumi_types::CreateCredential {
                        family_id: uuid::Uuid::new_v4(),
                        principal: "person".into(),
                        tenant: "tenant-a".into(),
                        resource: kasumi_types::CredentialResource::Database {
                            incarnation: fixture.incarnation,
                        },
                        scopes: [Action::Read, Action::Write].into(),
                        lifetime_seconds: 3600,
                        client_certificate_sha256: None,
                        audience: kasumi_types::CredentialAudience::Native,
                    },
                    "fixture",
                )
                .unwrap()
                .token;
            let auth = Authenticator::new(config).unwrap();
            auth.install_local_credentials(issuer).unwrap();
            auth.install_audit(fixture.audit.clone()).unwrap();
            let data = NativeData::new(fixture.registry.clone(), auth);
            let router = tonic::service::Routes::new(data.service()).into_axum_router();
            Self {
                client: wire::kasumi_data_client::KasumiDataClient::new(router),
                token: format!("Bearer {token}"),
                calls: Default::default(),
            }
        }

        fn log_rpc_failure(method: &str, status: &tonic::Status) {
            let database_code = serde_json::from_slice::<kasumi_types::Error>(status.details())
                .ok()
                .map(|error| error.code);
            eprintln!(
                "incident loopback {method} failed: {:?}, database {database_code:?}",
                status.code()
            );
        }

        fn take_calls(&self) -> Calls {
            std::mem::take(&mut *self.calls.lock().unwrap())
        }

        fn custody(&self, scope: &MutationReceiptScope) -> PrivateEvidenceCustody<Self> {
            PrivateEvidenceCustody::new(
                self.clone(),
                MANIFESTS.into(),
                CHUNKS.into(),
                scope.clone(),
                4096,
            )
            .unwrap()
        }
    }

    #[async_trait::async_trait]
    impl CustodyBackend for Loopback {
        async fn mutate(
            &mut self,
            batch: &MutationBatch,
            _: Duration,
        ) -> anyhow::Result<WriteReceipt> {
            self.calls.lock().unwrap().mutations.push(batch.clone());
            let reply = self
                .client
                .mutate(native(
                    wire::MutateRequest {
                        batch_json: serde_json::to_vec(batch)?,
                    },
                    &self.token,
                ))
                .await?
                .into_inner();
            Ok(kasumi_client::verify_submitted_mutation_receipt(
                batch, reply,
            )?)
        }

        async fn resolve(
            &mut self,
            scope: &MutationReceiptScope,
            batch: &MutationBatch,
            _: Duration,
        ) -> anyhow::Result<Option<MutationReceipt>> {
            self.calls.lock().unwrap().resolves += 1;
            let reply = self
                .client
                .receipt(native(
                    wire::ReceiptRequest {
                        idempotency_key: batch.idempotency_key.clone(),
                    },
                    &self.token,
                ))
                .await
                .inspect_err(|status| Self::log_rpc_failure("Receipt", status))?
                .into_inner();
            Ok(kasumi_client::verify_mutation_receipt(scope, batch, reply)?)
        }

        async fn read_records(
            &mut self,
            collection: &str,
            ids: &[String],
            _: Duration,
        ) -> anyhow::Result<CustodySnapshot> {
            self.calls.lock().unwrap().snapshots += 1;
            let request = kasumi_types::ReadSnapshotRequest {
                documents: ids
                    .iter()
                    .map(|id| DocumentKey {
                        collection: collection.to_owned(),
                        id: id.clone(),
                    })
                    .collect(),
                queries: vec![],
                time_bounds: None,
            };
            let reply = self
                .client
                .read_snapshot(native(
                    wire::ReadSnapshotRequest {
                        request_json: serde_json::to_vec(&request)?,
                    },
                    &self.token,
                ))
                .await
                .inspect_err(|status| Self::log_rpc_failure("ReadSnapshot", status))?
                .into_inner();
            let snapshot: kasumi_types::SnapshotReadResponse =
                serde_json::from_slice(&reply.response_json)?;
            assert!(
                snapshot
                    .documents
                    .iter()
                    .map(|row| &row.key)
                    .eq(&request.documents)
            );
            Ok(CustodySnapshot {
                policy_epoch: snapshot.policy_epoch,
                documents: snapshot
                    .documents
                    .into_iter()
                    .map(|row| row.document)
                    .collect(),
            })
        }
    }

    fn legacy_key(original: &MutationBatch, attempt: usize) -> MutationBatch {
        let mut batch = original.clone();
        if attempt > 0 {
            batch.idempotency_key = format!(
                "private-evidence/quota-retry/{}/{attempt}",
                original.digest().unwrap()
            );
        }
        batch
    }

    // Reproduce the branch taken by 6a953e5::put_batch on a fully retained
    // refusal chain. Each lookup goes through the authenticated Receipt RPC.
    // A missing, committed, or differently refused key invalidates this fixture.
    async fn exhausted_legacy_call(
        backend: &mut Loopback,
        identity: &EvidenceIdentity,
        original: &MutationBatch,
    ) -> kasumi_private_evidence::Result<()> {
        for attempt in 0..=OLD_SUCCESSORS {
            let batch = legacy_key(original, attempt);
            let receipt = backend
                .resolve(&identity.scope, &batch, TIMEOUT)
                .await?
                .unwrap();
            assert_eq!(receipt.outcome.unwrap_err().code, ErrorCode::QuotaExceeded);
            if attempt == 0 {
                for op in &original.operations {
                    let (collection, id) = op.target();
                    let readback = backend
                        .read_records(collection, &[id.to_owned()], TIMEOUT)
                        .await?;
                    assert_eq!(readback.documents, [None]);
                }
            }
        }
        Err(CustodyError::RetryLimitReached)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn exhausted_private_evidence_quota_recovers_after_limit_raise() {
        let fixture = Fixture::new().await;
        let scope = receipt_scope(&fixture);
        let context = RequestContext {
            authorization: kasumi_types::RequestAuthorization::service_identity(),
            principal: scope.principal.clone(),
            tenant: scope.tenant.clone(),
            scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
            request_id: "quota-recovery-fixture".into(),
        };
        for definition in collection_definitions(MANIFESTS, CHUNKS).unwrap() {
            assert!(definition.strict_read_audit);
            fixture
                .db
                .administer(context.clone(), Operation::CreateCollection(definition))
                .await
                .unwrap();
        }
        let limits = fixture.db.engine().generation().unwrap().limits().clone();
        let mut exhausted = limits.clone();
        exhausted.max_logical_bytes = 1024;
        fixture
            .db
            .administer(context.clone(), Operation::SetLimits(exhausted))
            .await
            .unwrap();
        let old_epoch = fixture.db.engine().generation().unwrap().policy_epoch();

        let mut backend = Loopback::new(&fixture);
        let mut histories = Vec::new();
        for owner in 0..BATCHES {
            let evidence = EvidenceIdentity::new(
                scope.clone(),
                format!("{owner:064x}"),
                "retail_stage".into(),
            )
            .unwrap();
            let payload = vec![owner as u8; 1024];
            let result = backend
                .custody(&scope)
                .append_many(&[(evidence.clone(), &payload)], TIMEOUT)
                .await;
            assert!(matches!(result, Err(CustodyError::Rejected)), "{result:?}");
            let mut submitted = backend.take_calls().mutations;
            assert_eq!(submitted.len(), 1);
            histories.push((evidence, payload, submitted.pop().unwrap()));
        }

        // Seed known old-version keys directly through the database's normal
        // mutation path. Each owner dispatches its successors in order. Avoid
        // replaying the same quadratic lookup fanout just to arrange the state.
        for (group_index, group) in histories.chunks(8).enumerate() {
            let mut seed = tokio::task::JoinSet::new();
            for (_, _, original) in group {
                let db = fixture.db.clone();
                let context = context.clone();
                let original = original.clone();
                seed.spawn(async move {
                    for attempt in 1..=OLD_SUCCESSORS {
                        let error = db
                            .mutate(context.clone(), legacy_key(&original, attempt))
                            .await
                            .unwrap_err();
                        assert_eq!(error.code, ErrorCode::QuotaExceeded, "{error}");
                    }
                });
            }
            while let Some(result) = seed.join_next().await {
                result.unwrap();
            }
            eprintln!(
                "seeded {}/{} exhausted original batches",
                group_index * 8 + group.len(),
                BATCHES
            );
        }
        let refused = (BATCHES * (OLD_SUCCESSORS + 1)) as u64;
        {
            let generation = fixture.db.engine().generation().unwrap();
            assert_eq!(generation.policy_epoch(), old_epoch);
            assert_eq!(generation.mutation_receipt_count(), refused);
            assert_eq!(generation.document_count(), 0);
        }
        fixture
            .db
            .administer(context, Operation::SetLimits(limits))
            .await
            .unwrap();
        assert_eq!(
            fixture.db.engine().generation().unwrap().policy_epoch(),
            old_epoch + 1
        );

        let (evidence, _, original) = &histories[0];
        assert!(matches!(
            exhausted_legacy_call(&mut backend, evidence, original).await,
            Err(CustodyError::RetryLimitReached)
        ));
        let legacy = backend.take_calls();
        eprintln!(
            "legacy exhausted put_batch reference: {} resolves, {} document readbacks, {} mutations",
            legacy.resolves,
            legacy.snapshots,
            legacy.mutations.len()
        );
        assert_eq!(
            (legacy.resolves, legacy.snapshots),
            (65, original.operations.len())
        );
        assert!(legacy.mutations.is_empty());

        let mut peak_resolves = 0;
        let mut peak_snapshots = 0;
        for (index, (evidence, payload, original)) in histories.into_iter().enumerate() {
            backend.take_calls();
            let components = [(evidence.clone(), payload.as_slice())];
            assert_eq!(
                backend
                    .custody(&scope)
                    .append_many(&components, TIMEOUT)
                    .await
                    .unwrap(),
                [AppendOutcome::Recovered]
            );
            let calls = backend.take_calls();
            peak_resolves = peak_resolves.max(calls.resolves);
            peak_snapshots = peak_snapshots.max(calls.snapshots);
            assert!(calls.resolves <= 3, "{} receipt RPCs", calls.resolves);
            assert!(calls.snapshots <= 5, "{} snapshot RPCs", calls.snapshots);
            assert_eq!(calls.mutations.len(), 1);
            let successor = &calls.mutations[0];
            assert_ne!(successor.idempotency_key, original.idempotency_key);
            assert_eq!(successor.operations, original.operations);
            let mut observer = backend.clone();
            let committed = observer
                .resolve(&scope, successor, TIMEOUT)
                .await
                .unwrap()
                .unwrap();
            assert!(committed.outcome.is_ok());
            let first = backend
                .custody(&scope)
                .read(&evidence, TIMEOUT)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(first.identity, evidence);
            assert_eq!(first.bytes, payload);
            backend.take_calls();
            // A fresh client must return the original through the deterministic
            // manifest/chunk targets without issuing a mutation or receipt RPC.
            assert_eq!(
                backend
                    .custody(&scope)
                    .append_many(&components, TIMEOUT)
                    .await
                    .unwrap(),
                [AppendOutcome::AlreadyPresent]
            );
            let replay = backend.take_calls();
            assert_eq!((replay.resolves, replay.snapshots), (0, 2));
            assert!(replay.mutations.is_empty());
            assert_eq!(
                backend
                    .custody(&scope)
                    .read(&evidence, TIMEOUT)
                    .await
                    .unwrap()
                    .unwrap(),
                first
            );
            assert_eq!(
                observer.resolve(&scope, successor, TIMEOUT).await.unwrap(),
                Some(committed)
            );
            let completed = index + 1;
            if completed % 8 == 0 || completed == BATCHES {
                eprintln!("recovered and replayed {completed}/{BATCHES} exhausted originals");
            }
        }
        {
            let generation = fixture.db.engine().generation().unwrap();
            assert_eq!(generation.document_count(), 2 * BATCHES as u64);
            assert_eq!(
                generation.mutation_receipt_count(),
                refused + BATCHES as u64
            );
        }
        eprintln!(
            "{BATCHES} originals recovered, at most {peak_resolves} resolves and {peak_snapshots} document snapshot RPCs per grouped append, replay issued zero mutations"
        );
        fixture.close().await;
    }
}
