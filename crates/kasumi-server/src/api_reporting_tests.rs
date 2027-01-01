/// "Top five regions by total revenue" over one collection through every
/// supported client path: the embedded database (query and snapshot), the
/// native SDK (`KasumiClient`, the routing `KasumiClientPool` and its
/// snapshots, and the high-level `Kasumi` handle), `kasumictl query --json`,
/// and the MCP `kasumi_query` tool. Every path returns the same groups.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reporting_top_regions_by_revenue_agree_across_client_paths() {
    use kasumi_client::{
        ClientDecodeLimits, ClientProfile, ClientResources, JsonReadOptions, Kasumi, KasumiClient,
        KasumiClientConfig, KasumiClientPool, ProfileAuthorityEndpoint, ProfileTlsFiles,
        SnapshotReadOptions,
    };
    use kasumi_transport::{ClientAuthentication, TlsIdentity};
    use kasumi_types::{Precondition, QueryRequest, ReadSnapshotRequest};
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeMap, os::unix::fs::PermissionsExt, time::Duration};

    let fixture = Fixture::new().await;
    let context = RequestContext {
        authorization: kasumi_types::RequestAuthorization::service_identity(),
        principal: "person".into(),
        tenant: "tenant-a".into(),
        scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
        request_id: "reporting".into(),
    };
    fixture
        .db
        .administer(
            context.clone(),
            Operation::CreateCollection(CollectionDefinition {
                name: "invoices".into(),
                write_mode: kasumi_types::CollectionWriteMode::Mutable,
                retention_class: kasumi_types::CollectionRetentionClass::Operational,
                schema: json!({"type": "object"}),
                indexes: [
                    ("/status", ScalarType::String),
                    ("/region", ScalarType::String),
                    ("/amount", ScalarType::Number),
                ]
                .map(|(path, kind)| IndexDefinition {
                    name: path[1..].into(),
                    fields: vec![IndexField {
                        path: path.into(),
                        kind,
                    }],
                    unique: false,
                    text: None,
                })
                .into(),
                strict_read_audit: false,
            }),
        )
        .await
        .unwrap();
    // Exact sums rank beta (2^53 + 1) above alpha (2^53) and delta (100.3)
    // tied with gamma (0.1 + 0.2 + 100); floating point would reverse both.
    // Coast and north tie at 100.25, so the region order cuts north. Absent
    // and null regions are separate groups. Open invoices are not counted.
    let invoices = [
        r#"{"region":"beta","status":"paid","amount":9007199254740993}"#,
        r#"{"region":"alpha","status":"paid","amount":9007199254740992}"#,
        r#"{"region":"alpha","status":"open","amount":5}"#,
        r#"{"region":"gamma","status":"paid","amount":0.1}"#,
        r#"{"region":"gamma","status":"paid","amount":0.2}"#,
        r#"{"region":"gamma","status":"paid","amount":100}"#,
        r#"{"region":"delta","status":"paid","amount":100.3}"#,
        r#"{"region":"coast","status":"paid","amount":50}"#,
        r#"{"region":"coast","status":"paid","amount":50.25}"#,
        r#"{"region":"north","status":"paid","amount":100.25}"#,
        r#"{"region":"north","status":"paid","amount":null}"#,
        r#"{"region":"north","status":"paid"}"#,
        r#"{"status":"paid","amount":40}"#,
        r#"{"region":null,"status":"paid","amount":40}"#,
        r#"{"region":"west","status":"open","amount":1000000}"#,
    ];
    fixture
        .db
        .mutate(
            context.clone(),
            MutationBatch {
                idempotency_key: "reporting-seed".into(),
                read_set: vec![],
                operations: invoices
                    .iter()
                    .enumerate()
                    .map(|(n, body)| Mutation::Put {
                        collection: "invoices".into(),
                        id: format!("inv-{n:02}"),
                        expected: Precondition::Absent,
                        body: serde_json::from_str(body).unwrap(),
                    })
                    .collect(),
            },
        )
        .await
        .unwrap();
    let text = r#"{"collection":"invoices","filter":{"/status":"paid"},"group_by":["/region"],"aggregate":{"invoices":{"count":"*"},"revenue":{"sum":"/amount"}},"sort":["-/values/revenue","/group/region"],"limit":5}"#;
    let top_five: QueryRequest = serde_json::from_str(text).unwrap();
    // The same request built with the typed API.
    assert_eq!(
        top_five,
        QueryRequest::new("invoices")
            .filter(kasumi_types::Filter::new().eq("/status", "paid"))
            .group_by(["/region"])
            .aggregate("invoices", kasumi_types::Aggregation::count())
            .aggregate("revenue", kasumi_types::Aggregation::sum("/amount"))
            .sort_desc("/values/revenue")
            .sort_asc("/group/region")
            .limit(5)
    );
    let expected: Vec<Value> = [
        r#"{"group":{"region":"beta"},"values":{"invoices":1,"revenue":9007199254740993}}"#,
        r#"{"group":{"region":"alpha"},"values":{"invoices":1,"revenue":9007199254740992}}"#,
        r#"{"group":{"region":"delta"},"values":{"invoices":1,"revenue":100.3}}"#,
        r#"{"group":{"region":"gamma"},"values":{"invoices":3,"revenue":100.3}}"#,
        r#"{"group":{"region":"coast"},"values":{"invoices":2,"revenue":100.25}}"#,
    ]
    .map(|entry| serde_json::from_str(entry).unwrap())
    .into();
    // Without a limit every group returns, the absent region before null.
    let mut every_region = top_five.clone();
    every_region.limit = None;
    let mut all_expected = expected.clone();
    all_expected.extend(
        [
            r#"{"group":{"region":"north"},"values":{"invoices":3,"revenue":100.25}}"#,
            r#"{"group":{},"values":{"invoices":1,"revenue":40}}"#,
            r#"{"group":{"region":null},"values":{"invoices":1,"revenue":40}}"#,
        ]
        .map(|entry| serde_json::from_str::<Value>(entry).unwrap()),
    );
    let reports = [
        (top_five.clone(), expected.clone()),
        (every_region.clone(), all_expected.clone()),
    ];

    // Embedded.
    for (query, groups) in &reports {
        let response = fixture.db.query(&context, query.clone()).await.unwrap();
        assert_eq!(&response.aggregates, groups, "embedded {query:?}");
        assert!(response.rows.is_empty() && response.cursor.is_none());
    }
    let snapshot = fixture
        .db
        .read_snapshot(
            &context,
            ReadSnapshotRequest {
                documents: vec![],
                queries: vec![top_five.clone(), every_region.clone()],
                time_bounds: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(snapshot.queries[0].aggregates, expected);
    assert_eq!(snapshot.queries[1].aggregates, all_expected);
    drop(snapshot);

    // One TLS listener for the native SDK and the command-line client.
    let mut ca = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
    ];
    let ca_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
    let trusted = ca.self_signed(&ca_key).unwrap().pem().into_bytes();
    let issuer = rcgen::Issuer::new(ca, ca_key);
    let identity = || {
        let mut params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
        params.extended_key_usages = vec![
            rcgen::ExtendedKeyUsagePurpose::ClientAuth,
            rcgen::ExtendedKeyUsagePurpose::ServerAuth,
        ];
        params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
        let certificate = params.signed_by(&key, &issuer).unwrap();
        (certificate.pem(), key.serialize_pem())
    };
    let (server_certificate, server_key) = identity();
    let server =
        TlsIdentity::from_pem(server_certificate.as_bytes(), server_key.as_bytes()).unwrap();
    let (client_certificate, client_key) = identity();
    let client_identity =
        TlsIdentity::from_pem(client_certificate.as_bytes(), client_key.as_bytes()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!(
        "https://localhost:{}",
        listener.local_addr().unwrap().port()
    );
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let serving = tokio::spawn(crate::tls::serve_tls(
        listener,
        kasumi_transport::server_config(
            &server,
            ClientAuthentication::Required {
                trusted_ca_pem: &trusted,
            },
        )
        .unwrap(),
        tonic::service::Routes::new(fixture.data().service()).into_axum_router(),
        crate::tls::ListenerLimits::default(),
        fixture.audit.clone(),
        shutdown,
    ));
    let config = KasumiClientConfig {
        endpoint: endpoint.clone(),
        identity: client_identity,
        trusted_ca_pem: trusted.clone(),
        server_certificate_pins: BTreeSet::from([server.certificate_pin()]),
    };
    let token = fixture.token("person", "tenant-a", "kasumi:read kasumi:write");
    let bearer = token.strip_prefix("Bearer ").unwrap().to_owned();
    let limits = ClientDecodeLimits {
        max_request_bytes: 128 << 10,
        max_wire_bytes: 1 << 20,
        max_json_bytes: 1 << 20,
        max_depth: 32,
        max_nodes: 16_384,
        max_string_bytes: 4096,
        max_number_bytes: 512,
        max_rows: 16,
        max_decoded_bytes: 4 << 20,
    };
    let resources = ClientResources::new(limits.accounted_bytes().unwrap() * 4, 8).unwrap();
    let deadline = || tokio::time::Instant::now() + Duration::from_secs(30);
    let options = || JsonReadOptions {
        resources: resources.clone(),
        limits,
        deadline: deadline(),
    };

    // Native SDK: the low-level client, the routing pool and its snapshots.
    let mut data = tokio::time::timeout(Duration::from_secs(30), KasumiClient::connect(&config))
        .await
        .unwrap()
        .unwrap();
    let pool_bearer = bearer.clone();
    let source: Arc<dyn kasumi_transport::credentials::CredentialSource> =
        Arc::new(move || Ok(zeroize::Zeroizing::new(pool_bearer.clone())));
    let mut pool = KasumiClientPool::new(BTreeMap::from([(1, config.clone())]), source).unwrap();
    for (query, groups) in &reports {
        let response = data.query(&bearer, query, &options()).await.unwrap();
        assert_eq!(&response.aggregates, groups, "KasumiClient {query:?}");
        assert!(response.rows.is_empty() && response.cursor.is_none());
        drop(response);
        let routed = pool.query(query, &options()).await.unwrap();
        assert_eq!(
            &routed.response().aggregates,
            groups,
            "KasumiClientPool {query:?}"
        );
        drop(routed);
    }
    let snapshot_request = ReadSnapshotRequest {
        documents: vec![],
        queries: vec![top_five.clone(), every_region.clone()],
        time_bounds: None,
    };
    let snapshot_options = SnapshotReadOptions {
        resources: resources.clone(),
        limits,
        deadline: deadline(),
        expected_incarnation: fixture.incarnation,
    };
    for snapshot in [
        data.read_snapshot(&bearer, &snapshot_request, &snapshot_options)
            .await
            .unwrap(),
        pool.read_snapshot(&snapshot_request, &snapshot_options)
            .await
            .unwrap(),
    ] {
        assert_eq!(snapshot.queries[0].aggregates, expected);
        assert_eq!(snapshot.queries[1].aggregates, all_expected);
    }

    // The high-level handle.
    let handle_bearer = bearer.clone();
    let kasumi = Kasumi::connect(&config, move || {
        Ok(zeroize::Zeroizing::new(handle_bearer.clone()))
    })
    .await
    .unwrap();
    for (query, groups) in &reports {
        let page = kasumi.query(query).await.unwrap();
        assert_eq!(page.aggregates(), groups.as_slice(), "Kasumi {query:?}");
        assert!(page.rows().is_empty() && !page.has_more());
    }

    // kasumictl, through an installed profile pinned to this database.
    let write_private = |name: &str, bytes: &[u8]| {
        let path = fixture._dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        path
    };
    let pin = hex::encode(server.certificate_pin());
    let family_id = uuid::Uuid::new_v4();
    let profile = ClientProfile {
        format: 2,
        family_id,
        tenant: "tenant-a".into(),
        principal: "person".into(),
        resource: kasumi_types::CredentialResource::Database {
            incarnation: fixture.incarnation,
        },
        native_endpoint: endpoint.clone(),
        administrative_members: BTreeMap::from([(
            1,
            ProfileAuthorityEndpoint {
                endpoint: endpoint.clone(),
                certificate_pins: BTreeSet::from([pin.clone()]),
            },
        )]),
        mcp_endpoint: format!("{endpoint}/mcp"),
        identity: ProfileTlsFiles {
            certificate: write_private("client.crt", client_certificate.as_bytes()),
            private_key: write_private("client.key", client_key.as_bytes()),
        },
        server_ca: write_private("ca.crt", &trusted),
        native_certificate_pin: pin,
        bearer_file: write_private("bearer", bearer.as_bytes()),
    };
    let profile_bytes = serde_json::to_vec(&profile).unwrap();
    let profile_path = write_private("profile.json", &profile_bytes);
    let digest = hex::encode(Sha256::digest(&profile_bytes));
    for (query, groups) in &reports {
        let arguments: Vec<std::ffi::OsString> = [
            "--profile",
            profile_path.to_str().unwrap(),
            "--expect-profile-sha256",
            &digest,
            "--timeout-ms",
            "30000",
            "query",
            "--json",
            &serde_json::to_string(query).unwrap(),
        ]
        .into_iter()
        .map(Into::into)
        .collect();
        let mut out = Vec::new();
        let status = crate::data_cli::run(arguments, &mut out).await;
        let printed: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(status, 0, "{printed}");
        assert_eq!(
            &printed["result"]["aggregates"],
            &json!(groups),
            "kasumictl"
        );
        assert_eq!(printed["result"]["rows"], json!([]));
        assert_eq!(printed["result"]["more"], json!(false));
        // Exact totals keep their digits in the printed document.
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains(r#""revenue":9007199254740993"#)
        );
    }

    // MCP.
    let router = fixture.router();
    for (query, groups) in &reports {
        let (status, body) = post(
            &router,
            Some(&token),
            mcp_body(
                "tools/call",
                json!({"name": "kasumi_query", "arguments": query}),
            ),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_ne!(body["result"]["isError"], json!(true), "{body}");
        let content = &body["result"]["structuredContent"];
        assert_eq!(&content["aggregates"], &json!(groups), "MCP {query:?}");
        assert_eq!(content["rows"], json!([]));
    }

    // Every path refuses the same out-of-range group limits.
    let max = Limits::default().max_page_size;
    for limit in [0, max + 1] {
        let mut refused = top_five.clone();
        refused.limit = Some(limit);
        assert_eq!(
            fixture
                .db
                .query(&context, refused.clone())
                .await
                .unwrap_err()
                .code,
            ErrorCode::InvalidArgument
        );
        let (_, body) = post(
            &router,
            Some(&token),
            mcp_body(
                "tools/call",
                json!({"name": "kasumi_query", "arguments": refused}),
            ),
            &[],
        )
        .await;
        assert!(
            body["result"]["isError"] == json!(true) || !body["error"].is_null(),
            "{body}"
        );
        let error = data.query(&bearer, &refused, &options()).await.unwrap_err();
        if limit == 0 {
            // The server refuses it as every other path does.
            assert_eq!(error.code(), Some(ErrorCode::InvalidArgument), "{error}");
        } else {
            // Beyond this client's own group budget: refused before sending.
            assert_eq!(error.grpc_code(), Code::ResourceExhausted, "{error}");
        }
    }

    drop((data, pool, kasumi));
    stop.send(true).unwrap();
    tokio::time::timeout(Duration::from_secs(10), serving)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    fixture.close().await;
}

/// End-to-end cost of the grouped report over 10,000 invoices (the shape of
/// kasumi-query's `bench_grouped_reports` corpus at a fifth of its size, so
/// that every query of this unoptimized build fits the 5 s read deadline),
/// through the embedded database, the native SDK over TLS and MCP. Prints the
/// median wall time and the median process CPU per query; client and server
/// share this process, so the CPU includes both sides. A run refused at its
/// read deadline on a loaded host is repeated and counted. Run explicitly:
/// `<kasumi_server test binary> reporting_end_to_end_measurement --ignored --nocapture`
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "end-to-end measurement"]
async fn reporting_end_to_end_measurement() {
    use kasumi_client::{ClientDecodeLimits, ClientResources, JsonReadOptions, KasumiClient};
    use kasumi_transport::{ClientAuthentication, TlsIdentity};
    use kasumi_types::{Precondition, QueryRequest};
    use std::time::{Duration, Instant};

    fn process_cpu() -> Duration {
        // SAFETY: getrusage writes only the struct it is given.
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) }, 0);
        let time = |value: libc::timeval| {
            Duration::from_secs(value.tv_sec as u64) + Duration::from_micros(value.tv_usec as u64)
        };
        time(usage.ru_utime) + time(usage.ru_stime)
    }
    fn median(mut samples: Vec<Duration>) -> f64 {
        samples.sort();
        samples[samples.len() / 2].as_secs_f64() * 1000.0
    }

    const DOCUMENTS: usize = 10_000;
    let fixture = Fixture::new().await;
    let context = RequestContext {
        authorization: kasumi_types::RequestAuthorization::service_identity(),
        principal: "person".into(),
        tenant: "tenant-a".into(),
        scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
        request_id: "reporting-measurement".into(),
    };
    fixture
        .db
        .administer(
            context.clone(),
            Operation::CreateCollection(CollectionDefinition {
                name: "invoices".into(),
                write_mode: kasumi_types::CollectionWriteMode::Mutable,
                retention_class: kasumi_types::CollectionRetentionClass::Operational,
                schema: json!({"type": "object"}),
                indexes: [
                    ("/status", ScalarType::String),
                    ("/region", ScalarType::String),
                    ("/amount", ScalarType::Number),
                ]
                .map(|(path, kind)| IndexDefinition {
                    name: path[1..].into(),
                    fields: vec![IndexField {
                        path: path.into(),
                        kind,
                    }],
                    unique: false,
                    text: None,
                })
                .into(),
                strict_read_audit: false,
            }),
        )
        .await
        .unwrap();
    let statuses = ["open", "paid", "void", "draft", "late"];
    let started = Instant::now();
    // Full batches, eight in flight, so commits share their syncs. A write
    // that missed its deadline on this loaded host is resent unchanged under
    // the same key, as UNKNOWN_OUTCOME tells a client to.
    let mut resent = 0;
    let mut pending = tokio::task::JoinSet::new();
    for (batch, first) in (0..DOCUMENTS).step_by(250).enumerate() {
        let batch = MutationBatch {
            idempotency_key: format!("reporting-measurement-{batch}"),
            read_set: vec![],
            operations: (first..(first + 250).min(DOCUMENTS))
                .map(|i| Mutation::Put {
                    collection: "invoices".into(),
                    id: format!("inv-{i:06}"),
                    expected: Precondition::Absent,
                    body: json!({
                        "status": statuses[i % statuses.len()],
                        "region": format!("r{}", (i * 7) % 50),
                        "amount": (i * 7919) % 10_000,
                        "note": "x".repeat(120),
                    }),
                })
                .collect(),
        };
        let (db, context) = (fixture.db.clone(), context.clone());
        pending.spawn(async move {
            let mut attempts = 0;
            loop {
                match db.mutate(context.clone(), batch.clone()).await {
                    Ok(_) => return attempts,
                    Err(error) if error.code == ErrorCode::UnknownOutcome && attempts < 20 => {
                        attempts += 1;
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                    Err(error) => panic!("seed batch {}: {error:?}", batch.idempotency_key),
                }
            }
        });
        if pending.len() >= 8 {
            resent += pending.join_next().await.unwrap().unwrap();
        }
    }
    while let Some(attempts) = pending.join_next().await {
        resent += attempts.unwrap();
    }
    println!(
        "MEASURE seeded {DOCUMENTS} invoices in {:.1} s ({resent} batches resent after a missed deadline)",
        started.elapsed().as_secs_f64()
    );

    let mut ca = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
    ];
    let ca_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
    let trusted = ca.self_signed(&ca_key).unwrap().pem().into_bytes();
    let issuer = rcgen::Issuer::new(ca, ca_key);
    let identity = || {
        let mut params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
        params.extended_key_usages = vec![
            rcgen::ExtendedKeyUsagePurpose::ClientAuth,
            rcgen::ExtendedKeyUsagePurpose::ServerAuth,
        ];
        params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
        let certificate = params.signed_by(&key, &issuer).unwrap();
        TlsIdentity::from_pem(certificate.pem().as_bytes(), key.serialize_pem().as_bytes()).unwrap()
    };
    let server = identity();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!(
        "https://localhost:{}",
        listener.local_addr().unwrap().port()
    );
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let serving = tokio::spawn(crate::tls::serve_tls(
        listener,
        kasumi_transport::server_config(
            &server,
            ClientAuthentication::Required {
                trusted_ca_pem: &trusted,
            },
        )
        .unwrap(),
        tonic::service::Routes::new(fixture.data().service()).into_axum_router(),
        crate::tls::ListenerLimits::default(),
        fixture.audit.clone(),
        shutdown,
    ));
    let config = kasumi_client::KasumiClientConfig {
        endpoint,
        identity: identity(),
        trusted_ca_pem: trusted.clone(),
        server_certificate_pins: BTreeSet::from([server.certificate_pin()]),
    };
    let mut data = KasumiClient::connect(&config).await.unwrap();
    let limits = ClientDecodeLimits::default();
    let resources = ClientResources::new(limits.accounted_bytes().unwrap() * 2, 4).unwrap();
    let options = || JsonReadOptions {
        resources: resources.clone(),
        limits,
        deadline: tokio::time::Instant::now() + Duration::from_secs(60),
    };
    let router = fixture.router();

    // Background CPU of the idle fixture, to read the samples against.
    let idle = process_cpu();
    tokio::time::sleep(Duration::from_secs(2)).await;
    println!(
        "MEASURE idle fixture CPU {:.3} ms per second",
        (process_cpu() - idle).as_secs_f64() * 1000.0 / 2.0
    );
    let revenue = json!({"invoices": {"count": "*"}, "revenue": {"sum": "/amount"}});
    let report = |filter: Value, aggregate: &Value, sort: Value, limit: Option<usize>| {
        let mut query = json!({
            "collection": "invoices", "filter": filter, "group_by": ["/region"],
            "aggregate": aggregate, "sort": sort,
        });
        if let Some(limit) = limit {
            query["limit"] = json!(limit);
        }
        serde_json::from_value::<QueryRequest>(query).unwrap()
    };
    let top = json!(["-/values/revenue", "/group/region"]);
    let reports = [
        (
            "paid (2k): top 5 regions by revenue",
            report(json!({"/status": "paid"}), &revenue, top.clone(), Some(5)),
        ),
        (
            "all (10k): top 5 regions by revenue",
            report(json!({}), &revenue, top.clone(), Some(5)),
        ),
        (
            "all (10k): revenue by region, all groups",
            report(json!({}), &revenue, json!([]), None),
        ),
    ];
    // Refusals the loaded host can cause: a missed read deadline, or a read
    // barrier that reported the database unavailable for now.
    let deadline = |message: &str| message.ends_with("deadline exceeded");
    let transient = |error: &kasumi_types::Error| {
        error.code == ErrorCode::Unavailable || deadline(&error.message)
    };
    let mut refused = 0;
    let mut reasons = std::collections::BTreeSet::new();
    for (name, query) in &reports {
        // Access tokens live five minutes: issue one for each report.
        let token = fixture.token("person", "tenant-a", "kasumi:read kasumi:write");
        let bearer = token.strip_prefix("Bearer ").unwrap().to_owned();
        let embedded = loop {
            match fixture.db.query(&context, query.clone()).await {
                Err(error) if transient(&error) && refused < 50 => refused += 1,
                result => break result.unwrap(),
            }
        };
        let expected = embedded.aggregates.clone();
        let bytes = serde_json::to_vec(&embedded.aggregates).unwrap().len();
        drop(embedded);
        for path in ["embedded", "native SDK", "MCP"] {
            let mut wall = Vec::new();
            let mut cpu = Vec::new();
            let mut run = 0;
            // Nine runs, two of them warm-up: the whole measurement stays
            // within the five minutes after which this fixture's native and
            // MCP front ends stop admitting requests (embedded reads go on).
            while run < 9 {
                let (wall_start, cpu_start) = (Instant::now(), process_cpu());
                let groups: Option<Vec<Value>> = match path {
                    "embedded" => match fixture.db.query(&context, query.clone()).await {
                        Ok(response) => Some(response.aggregates.clone()),
                        Err(error) if transient(&error) => {
                            reasons.insert(format!("{path}: {error:?}"));
                            None
                        }
                        Err(error) => panic!("{path} {name}: {error:?}"),
                    },
                    "native SDK" => match data.query(&bearer, query, &options()).await {
                        Ok(response) => Some(response.aggregates.clone()),
                        // The client keeps only the server's code: a deadline
                        // is the one RESOURCE_EXHAUSTED this corpus can meet.
                        Err(error)
                            if error.is_transient()
                                || error.code() == Some(ErrorCode::ResourceExhausted) =>
                        {
                            reasons.insert(format!("{path}: {error} {error:?}"));
                            None
                        }
                        Err(error) => panic!("{path} {name}: {error}"),
                    },
                    _ => {
                        let (status, body) = post(
                            &router,
                            Some(&token),
                            mcp_body(
                                "tools/call",
                                json!({"name": "kasumi_query", "arguments": query}),
                            ),
                            &[],
                        )
                        .await;
                        assert_eq!(status, StatusCode::OK);
                        let content = &body["result"]["structuredContent"];
                        match content["error"]["message"].as_str() {
                            Some(message)
                                if deadline(message)
                                    || content["error"]["code"] == "UNAVAILABLE" =>
                            {
                                reasons.insert(format!("{path}: {}", content["error"]));
                                None
                            }
                            Some(_) => panic!("{path} {name}: {body}"),
                            None => {
                                Some(serde_json::from_value(content["aggregates"].clone()).unwrap())
                            }
                        }
                    }
                };
                let Some(groups) = groups else {
                    refused += 1;
                    assert!(refused < 200, "too many refused runs: {reasons:?}");
                    continue;
                };
                let (wall_end, cpu_end) = (Instant::now(), process_cpu());
                assert_eq!(groups, expected, "{path} {name}");
                // Two warm-up runs.
                if run >= 2 {
                    wall.push(wall_end - wall_start);
                    cpu.push(cpu_end - cpu_start);
                }
                run += 1;
            }
            println!(
                "MEASURE {name:<42} {path:<10} wall {:>8.2} ms  process CPU {:>8.2} ms  groups {} ({bytes} B)",
                median(wall),
                median(cpu),
                expected.len()
            );
        }
    }
    println!("MEASURE runs repeated after a transient refusal: {refused} {reasons:?}");
    drop(data);
    stop.send(true).unwrap();
    tokio::time::timeout(Duration::from_secs(10), serving)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    fixture.close().await;
}
