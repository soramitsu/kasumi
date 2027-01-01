//! Exercise the real bridge against a disposable loopback installation.
use super::*;
use crate::{
    bridge::{Failure, Operation, Target},
    instances::{Identity, Instances},
};
use kasumi_client::{ClientProfile, Kasumi, KasumiAdminClient};
use kasumi_server::{
    audit_destination::TenantAuditPlacementConfig::LocalReplicaOnly,
    runtime::{CONTROL_TENANT, NodeRuntime, RuntimeConfig},
    standalone::{self, InitializedInstallation, StandaloneNetwork},
};
use kasumi_types::{MutationBatch, RenewCredential, SecurityEventKind};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::Path,
    time::{Duration, Instant},
};
use tokio::sync::watch;

fn replace(path: &Path, contents: &[u8]) {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap()).unwrap();
    file.write_all(contents).unwrap();
    file.persist(path).unwrap();
}

fn open(path: &Path) -> Identity {
    Instances::default().add(path).unwrap().identities[0].clone()
}

fn target(identity: &Identity) -> Target<'_> {
    Target {
        identity,
        node: None,
    }
}

async fn get(identity: &Identity) -> Result<Value, Failure> {
    target(identity)
        .run(
            Operation::GetDocument,
            &json!({"collection":"docs","id":"item"}),
        )
        .await
}

#[test]
fn stale_failure_does_not_evict_a_reopened_channel() {
    let data = DataChannel::default();
    let old = data.select([1; 32]);
    assert!(Arc::ptr_eq(&old, &data.select([1; 32])));
    let rotated = data.select([2; 32]);
    assert!(!Arc::ptr_eq(&old, &rotated));
    let current = data.select([1; 32]);
    assert!(!Arc::ptr_eq(&old, &current));
    data.discard(&old);
    assert!(Arc::ptr_eq(&current, &data.select([1; 32])));
    data.discard(&current);
    assert!(!Arc::ptr_eq(&current, &data.select([1; 32])));
}

#[test]
fn data_channel_rotation_and_revocation() -> Result<()> {
    run(false)
}

#[test]
#[ignore = "paired release benchmark with a disposable standalone server"]
fn bench_data_channel() -> Result<()> {
    run(true)
}

fn run(benchmark: bool) -> Result<()> {
    // The installed runtime's startup and shutdown futures need a large stack.
    std::thread::Builder::new()
        .stack_size(kasumi_server::process_runtime::DEBUG_STACK_BYTES)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .thread_stack_size(kasumi_server::process_runtime::DEBUG_STACK_BYTES)
                .build()?
                .block_on(Box::pin(fixture(benchmark)))
        })?
        .join()
        .unwrap()
}

async fn fixture(benchmark: bool) -> Result<()> {
    let root = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()?;
    let bind = || TcpListener::bind("127.0.0.1:0");
    let sockets = [bind()?, bind()?, bind()?];
    let mcp_listen = sockets[0].local_addr()?;
    let files = standalone::initialize(
        &root.path().join("installation"),
        "default",
        serde_json::from_value(json!({"extent_bytes":10485760, "max_entries":32768}))?,
        serde_json::from_value(json!({"maximum_extra_extent_bytes":1048576}))?,
        StandaloneNetwork {
            mcp_listen,
            mcp_public_url: format!("https://localhost:{}/mcp", mcp_listen.port()),
            native_listen: sockets[1].local_addr()?,
            admin_listen: sockets[2].local_addr()?,
        },
        [
            (CONTROL_TENANT.into(), LocalReplicaOnly),
            ("default".into(), LocalReplicaOnly),
        ]
        .into(),
    )
    .await?;
    drop(sockets);
    let runtime = NodeRuntime::open(RuntimeConfig::load(&files.configuration)?).await?;
    let audit = runtime.security_audit().clone();
    let (stop, shutdown) = watch::channel(false);
    let mut serving = tokio::spawn(runtime.serve(shutdown));
    let startup = async {
        loop {
            if audit
                .export_page(None, 1024)
                .await?
                .records
                .iter()
                .any(|r| r.event.kind == SecurityEventKind::NodeStarted)
            {
                return anyhow::Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        result = &mut serving => anyhow::bail!("server stopped during startup: {result:?}"),
        result = tokio::time::timeout(Duration::from_secs(120), startup) => result??,
    }
    let operator = open(&files.operator_profile);
    target(&operator)
        .run(
            Operation::CreateCollection,
            &json!({
                "name":"docs","schema":{"type":"object"},
                "write_mode":"mutable","retention_class":"operational",
            }),
        )
        .await
        .unwrap();
    assert!(operator.data.current.lock().unwrap().is_none());
    let profile = ClientProfile::load(&files.tenant_profile)?;
    let body: Value = serde_json::from_str(r#"{"amount":12345678901234567890.123456789}"#)?;
    let sdk = Kasumi::from_profile(&files.tenant_profile).await?;
    sdk.client()
        .mutate(
            profile.bearer()?.as_str(),
            &MutationBatch::new().insert("docs", "item", body.clone()),
        )
        .await?;
    // Exercise both SDK connections before counting the console's handshakes.
    assert_eq!(sdk.get("docs", "item").await?.unwrap().body, body);
    drop(sdk);
    let handshakes = async || -> Result<usize> {
        let page = audit.export_page(None, 1024).await?;
        assert!(page.cursor().is_none());
        Ok(page
            .records
            .iter()
            .filter(|record| record.event.kind == SecurityEventKind::TransportAuthenticated)
            .count())
    };
    let reader = open(&files.tenant_profile);
    let clone = reader.clone();
    let query = json!({"collection":"docs"});
    let other = target(&clone);
    let before = handshakes().await?;
    let (found, page) = tokio::join!(get(&reader), other.run(Operation::Query, &query));
    let found = found.unwrap();
    let page = page.unwrap();
    assert_eq!(handshakes().await?, before + 1);
    assert_eq!(found["document"]["body"], body);
    assert_eq!(page["rows"][0]["body"], body);
    assert_eq!(page["cursor"], Value::Null);
    assert!(!Arc::ptr_eq(
        &reader.data,
        &open(&files.tenant_profile).data
    ));
    drop(clone);

    if benchmark {
        measure(&reader, &found, &page, handshakes).await?;
    } else {
        let before = handshakes().await?;
        assert_eq!(get(&reader).await.unwrap(), found);
        assert_eq!(handshakes().await?, before);
        rotation(&files, &reader, &profile, &found).await?;
        assert_eq!(get(&operator).await.unwrap(), found);
        // The first three reads used the same credential and connection.
        // The server settles the two later successes when it sees the close.
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let page = audit.export_page(None, 1024).await?;
                if page.records.iter().any(|r| {
                    r.event.kind == SecurityEventKind::AuthenticationRepeated { requests: 2 }
                        && r.event.principal.as_ref() == Some(&profile.principal)
                }) {
                    return anyhow::Ok(());
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await??;
    }
    drop(audit);
    drop(reader);
    stop.send(true)?;
    serving.await??;
    if !benchmark {
        // A cached channel whose server has gone away must fail this read.
        assert!(get(&operator).await.is_err());
        assert!(operator.data.current.lock().unwrap().is_none());
    }
    Ok(())
}

async fn rotation(
    files: &InitializedInstallation,
    reader: &Identity,
    profile: &ClientProfile,
    found: &Value,
) -> Result<()> {
    let operator = ClientProfile::load(&files.operator_profile)?;
    let original = fs::read(&files.tenant_profile)?;
    let token = profile.bearer()?;
    let current = || reader.data.current.lock().unwrap().clone().unwrap();
    for path in [
        &files.tenant_profile,
        &profile.bearer_file,
        &profile.identity.private_key,
        &profile.identity.certificate,
        &profile.server_ca,
    ] {
        let saved = path.with_extension("saved");
        fs::rename(path, &saved)?;
        assert_eq!(get(reader).await.unwrap_err().code, "UNREACHABLE");
        fs::rename(saved, path)?;
    }
    for path in [
        &files.tenant_profile,
        &profile.bearer_file,
        &profile.identity.private_key,
    ] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o644))?;
        assert_eq!(get(reader).await.unwrap_err().code, "UNREACHABLE");
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    replace(&profile.bearer_file, b"malformed\nprivate-token");
    let refusal = get(reader).await.unwrap_err();
    assert_eq!(refusal.code, "UNREACHABLE");
    assert!(!refusal.message.contains("private-token"));
    replace(&profile.bearer_file, token.as_bytes());

    // Well-formed but wrong private key, same leaf and file names.
    let key = &profile.identity.private_key;
    let saved = key.with_extension("saved");
    fs::rename(key, &saved)?;
    fs::copy(&operator.identity.private_key, key)?;
    assert_eq!(get(reader).await.unwrap_err().code, "UNREACHABLE");
    fs::rename(saved, key)?;

    let ca = fs::read(&profile.server_ca)?;
    // A different (valid) CA bundle or chain at the same path must miss,
    // even when the leaf, its key and the profile itself did not change.
    for path in [&profile.server_ca, &profile.identity.certificate] {
        let pem = fs::read(path)?;
        let before = current();
        replace(path, &[pem.as_slice(), &ca].concat());
        assert_eq!(&get(reader).await.unwrap(), found);
        assert!(!Arc::ptr_eq(&before, &current()));
        replace(path, &pem);
        assert_eq!(&get(reader).await.unwrap(), found);
    }
    replace(&profile.server_ca, b"invalid CA");
    assert_eq!(get(reader).await.unwrap_err().code, "UNREACHABLE");
    replace(&profile.server_ca, &ca);
    let mut changed = profile.clone();
    // Cancel during a stalled TLS handshake. No pending setup holds a lock
    // or publishes a channel into the next profile generation.
    let stalled = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    changed.native_endpoint = format!("https://{}", stalled.local_addr()?);
    replace(&files.tenant_profile, &serde_json::to_vec(&changed)?);
    tokio::select! {
        result = get(reader) => panic!("stalled handshake unexpectedly finished: {result:?}"),
        accepted = stalled.accept() => { accepted?; }
    }
    assert!(!current().channel.initialized());
    changed = profile.clone();
    changed.native_certificate_pin = "00".repeat(32);
    replace(&files.tenant_profile, &serde_json::to_vec(&changed)?);
    assert_eq!(get(reader).await.unwrap_err().code, "UNREACHABLE");
    replace(&files.tenant_profile, &original);
    assert_eq!(&get(reader).await.unwrap(), found);

    let second = current();

    let renewed = KasumiAdminClient::connect(&profile.connection(true)?)
        .await?
        .renew_credential(
            &token,
            &RenewCredential {
                family_id: profile.family_id,
                renewal_id: uuid::Uuid::new_v4(),
            },
        )
        .await?;
    replace(&profile.bearer_file, renewed.token.as_bytes());
    assert_eq!(&get(reader).await.unwrap(), found);
    assert!(!Arc::ptr_eq(&second, &current()));
    // Another family's real token cannot be used with this certificate.
    replace(&profile.bearer_file, operator.bearer()?.as_bytes());
    assert_eq!(get(reader).await.unwrap_err().code, "UNAUTHORIZED");
    replace(&profile.bearer_file, renewed.token.as_bytes());
    assert_eq!(&get(reader).await.unwrap(), found);

    let control = open(&files.control_profile);
    target(&control)
        .run(
            Operation::CredentialRevoke,
            &json!({"family_id":profile.family_id}),
        )
        .await
        .unwrap();
    assert!(control.data.current.lock().unwrap().is_none());
    let revoked = get(reader).await.unwrap_err();
    assert_eq!(revoked.code, "UNAUTHORIZED");
    assert!(revoked.outcome.is_none());
    assert!(reader.data.current.lock().unwrap().is_none());
    replace(&files.tenant_profile, &fs::read(&files.operator_profile)?);
    assert_eq!(&get(reader).await.unwrap(), found);
    Ok(())
}

async fn measure(
    reader: &Identity,
    found: &Value,
    page: &Value,
    handshakes: impl AsyncFn() -> Result<usize>,
) -> Result<()> {
    const PAIRS: usize = 7;
    const READS: usize = 12;
    let mut baseline = reader.clone();
    baseline.data = Arc::new(DataChannel {
        always_connect: true,
        ..Default::default()
    });
    let query = json!({"collection":"docs"});
    let mut times = [Vec::new(), Vec::new()];
    let mut before = handshakes().await?;
    for pair in 0..PAIRS {
        for variant in [pair % 2, 1 - pair % 2] {
            // Start both batches cold and charge the first handshake.
            reader.data.current.lock().unwrap().take();
            let identity = [&baseline, reader][variant];
            let mut answers = Vec::with_capacity(READS);
            let start = Instant::now();
            for i in 0..READS {
                let result = if i % 2 == 0 {
                    get(identity).await
                } else {
                    target(identity).run(Operation::Query, &query).await
                };
                answers.push(result.unwrap());
            }
            times[variant].push(start.elapsed().as_micros());
            let after = handshakes().await?;
            assert_eq!(after - before, [READS, 1][variant]);
            before = after;
            for (i, answer) in answers.iter().enumerate() {
                let expected = if i % 2 == 0 { found } else { page };
                assert_eq!(
                    serde_json::to_vec(answer).unwrap(),
                    serde_json::to_vec(expected).unwrap()
                );
            }
        }
    }
    for (label, mut batches) in ["fresh", "reuse"].into_iter().zip(times) {
        println!("{label} {READS} reads, batch us: {batches:?}");
        batches.sort_unstable();
        println!("{label} median batch us: {}", batches[PAIRS / 2]);
    }
    println!("verified {PAIRS} pairs with {READS} fresh vs 1 reused mTLS handshake per batch");
    Ok(())
}
