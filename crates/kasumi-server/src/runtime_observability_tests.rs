use super::*;
use crate::{
    observability::{Lifecycle, Telemetry},
    runtime_storage_fixtures::LIVENESS,
    standalone::ClientProfile,
};
use kasumi_client::KasumiAdminClient;
use kasumi_store::private_files;
use kasumi_types::*;
use uuid::Uuid;

use crate::observability::test_evidence::observed_reply;

fn http(profile: &ClientProfile, identity: bool) -> reqwest::Client {
    http_with_timeout(profile, identity, Duration::from_secs(15))
}
fn http_with_timeout(
    profile: &ClientProfile,
    identity: bool,
    timeout: Duration,
) -> reqwest::Client {
    let identity = identity.then(|| profile.identity.load().unwrap());
    crate::tls::fixture_client(
        &private_files::read(&profile.server_ca, 1 << 20).unwrap(),
        identity.as_ref(),
    )
    .timeout(timeout)
    .build()
    .unwrap()
}
async fn gate(telemetry: &Arc<Telemetry>) -> crate::rpc::AuditReleaseGate {
    let gate = crate::rpc::AuditReleaseGate {
        entered: Arc::new(tokio::sync::Notify::new()),
        release: Arc::new(tokio::sync::Notify::new()),
    };
    *telemetry.release_gate.lock().await = Some(gate.clone());
    gate
}
async fn entered(gate: &crate::rpc::AuditReleaseGate) {
    tokio::time::timeout(LIVENESS, gate.entered.notified())
        .await
        .unwrap();
}
fn request(
    client: &reqwest::Client,
    endpoint: &str,
    token: &str,
) -> tokio::task::JoinHandle<reqwest::Response> {
    let request = client.get(endpoint).bearer_auth(token);
    tokio::spawn(async move { request.send().await.unwrap() })
}
fn ready_wait_summary(body: &[u8]) -> serde_json::Value {
    if body.len() > (1 << 20) {
        serde_json::json!({"body": "oversized"})
    } else if let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) {
        let coverage = &value["readiness_coverage"];
        let disk = &value["persistent_disk"];
        serde_json::json!({
            "body": "json",
            "ready": value["ready"].as_bool(),
            "lifecycle": value["lifecycle"].as_str().filter(|value| {
                matches!(*value, "starting" | "serving" | "draining" | "closed")
            }),
            "admission": {
                "sample_usable": value["admission"]["sample_usable"].as_bool(),
                "pressured": value["admission"]["pressured"].as_bool(),
            },
            "persistent_disk": {
                "phase": disk["phase"].as_str().filter(|value| {
                    matches!(*value, "Open" | "Paused" | "Failed")
                }),
                "pending_bytes": disk["pending_bytes"].as_u64(),
                "filesystem_pending_bytes": disk["filesystem_pending_bytes"].as_u64(),
                "filesystem_min_free_bytes": disk["filesystem_min_free_bytes"].as_u64(),
                "filesystem_available_bytes": disk["filesystem_available_bytes"].as_u64(),
                "filesystem_admission_ready": disk["filesystem_admission_ready"].as_bool(),
            },
            "service_audit": {
                "persistence_failed": value["service_audit"]["persistence_failed"].as_bool(),
            },
            "standalone_recovery_pending": value["standalone_recovery_pending"].as_bool(),
            "readiness_coverage": {
                "membership_epoch": {
                    "topology_version": coverage["membership_epoch"]["topology_version"].as_u64(),
                    "installed_routes": coverage["membership_epoch"]["installed_routes"].as_u64(),
                    "actual_membership": coverage["membership_epoch"]["actual_membership"].as_u64(),
                },
                "expected_groups": coverage["expected_groups"].as_u64(),
                "examined_groups": coverage["examined_groups"].as_u64(),
                "healthy_groups": coverage["healthy_groups"].as_u64(),
                "complete": coverage["complete"].as_bool(),
                "fresh": coverage["fresh"].as_bool(),
                "oldest_probe_age_seconds": coverage["oldest_probe_age_seconds"].as_f64(),
                "detail_limit": coverage["detail_limit"].as_u64(),
            },
        })
    } else if body == b"protected node observation unavailable\n" {
        serde_json::json!({"body": "protected_withheld"})
    } else {
        serde_json::json!({"body": "non_json"})
    }
}
async fn record_ready_503(mut response: reqwest::Response, last_503: &mut serde_json::Value) {
    *last_503 = serde_json::json!({"body": "pending"});
    let mut body = Vec::new();
    let mut oversized = false;
    let mut body_read_failed = false;
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(_) => {
                body_read_failed = true;
                break;
            }
        };
        if body.len().saturating_add(chunk.len()) > (1 << 20) {
            oversized = true;
            break;
        }
        body.extend_from_slice(&chunk);
    }
    *last_503 = if oversized {
        serde_json::json!({"body": "oversized"})
    } else if body_read_failed {
        serde_json::json!({"body": "read_failed"})
    } else {
        ready_wait_summary(&body)
    };
}
async fn ready_response(
    client: &reqwest::Client,
    endpoint: &str,
    token: &str,
    phase: &'static str,
) -> reqwest::Response {
    let mut last_503 = serde_json::Value::Null;
    tokio::time::timeout(LIVENESS, async {
        loop {
            let response = client
                .get(endpoint)
                .bearer_auth(token)
                .send()
                .await
                .unwrap();
            if response.status().as_u16() == 200 {
                return response;
            }
            assert_eq!(response.status().as_u16(), 503);
            record_ready_503(response, &mut last_503).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("readiness wait timed out: phase={phase} last_503={last_503}"))
}
/// A withheld result: the generic body for an unauthenticated caller or a
/// 401 other than expiry, else the coarse reason class.
async fn withheld(
    request: tokio::task::JoinHandle<reqwest::Response>,
    status: u16,
    reason: Option<&str>,
) {
    let response = request.await.unwrap();
    assert_eq!(response.status().as_u16(), status);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert!(response.headers().get("www-authenticate").is_none());
    let body = response.text().await.unwrap();
    match reason {
        None => assert_eq!(body, "protected node observation unavailable\n"),
        Some(reason) => assert_eq!(
            serde_json::from_str::<serde_json::Value>(&body).unwrap()["reason"],
            reason,
            "{body}"
        ),
    }
}
/// A 401 caused by the bearer credential's own expiry names it.
async fn expired(response: reqwest::Response) {
    assert_eq!(response.status().as_u16(), 401);
    assert_eq!(
        response.headers()["www-authenticate"],
        "Bearer error=\"invalid_token\", error_description=\"the access token expired\""
    );
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["error"], "credential_expired");
}

/// The first ready observation whose node database status was published.
async fn published_storage(
    client: &reqwest::Client,
    endpoint: &str,
    token: &str,
) -> serde_json::Value {
    tokio::time::timeout(LIVENESS, async {
        loop {
            let response = client
                .get(endpoint)
                .bearer_auth(token)
                .send()
                .await
                .unwrap();
            let status = response.status().as_u16();
            let body = response.text().await.unwrap();
            if status == 200
                && let Ok(value) = serde_json::from_str::<serde_json::Value>(&body)
                && !value["storage"].is_null()
            {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the node worker publishes its database status")
}
fn gauge(text: &str, name: &str) -> f64 {
    text.lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("missing {name}"))
        .parse()
        .unwrap()
}
/// Every headroom gauge is exactly the floor margin the reservation checks
/// compare requests with, from the same sample as its inputs: the tightest
/// persistent filesystem, each persistent filesystem, and scratch.
fn assert_floor_headroom(text: &str) {
    for disk in ["persistent_disk", "scratch_disk"] {
        let available = gauge(text, &format!("kasumi_{disk}_filesystem_available_bytes"));
        let pending = gauge(text, &format!("kasumi_{disk}_filesystem_pending_bytes"));
        let min_free = gauge(text, &format!("kasumi_{disk}_filesystem_min_free_bytes"));
        assert_eq!(
            gauge(text, &format!("kasumi_{disk}_headroom_bytes")),
            available - pending - min_free,
            "{disk}"
        );
    }
    let devices: Vec<&str> = text
        .lines()
        .filter_map(|line| {
            line.strip_prefix("kasumi_persistent_filesystem_headroom_bytes{filesystem=\"")?
                .split_once('"')
                .map(|(device, _)| device)
        })
        .collect();
    assert!(!devices.is_empty());
    for device in devices {
        let value = |name: &str| {
            gauge(
                text,
                &format!("kasumi_persistent_filesystem_{name}{{filesystem=\"{device}\"}}"),
            )
        };
        assert_eq!(
            value("headroom_bytes"),
            value("available_bytes") - value("pending_bytes") - value("min_free_bytes"),
            "filesystem {device}"
        );
    }
    // The unlabelled gauges describe the tightest filesystem.
    let tightest = gauge(text, "kasumi_persistent_disk_filesystem_device");
    assert_eq!(
        gauge(
            text,
            &format!("kasumi_persistent_filesystem_headroom_bytes{{filesystem=\"{tightest}\"}}")
        ),
        gauge(text, "kasumi_persistent_disk_headroom_bytes")
    );
}
/// One successful metrics scrape.
async fn scrape(client: &reqwest::Client, endpoint: &str, token: &str) -> String {
    let response = client
        .get(endpoint)
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body = response.text().await.unwrap();
    assert_eq!(status, 200, "{body}");
    body
}
/// Every series a Prometheus body carries, without values.
fn families(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.rsplit_once(' ').unwrap().0.to_owned())
        .collect()
}

async fn unavailable_tenant_ready(
    client: &reqwest::Client,
    endpoint: &str,
    token: &str,
    management: &Arc<crate::administration::Administration>,
) -> serde_json::Value {
    let mut last_status = None;
    let mut last_observation = serde_json::Value::Null;
    tokio::time::timeout(LIVENESS, async {
        loop {
            let response = client
                .get(endpoint)
                .bearer_auth(token)
                .send()
                .await
                .unwrap();
            let status = response.status().as_u16();
            assert!(matches!(status, 200 | 503));
            last_status = Some(status);
            last_observation = serde_json::json!({"body": "pending"});
            let body = response.text().await.unwrap();
            last_observation = ready_wait_summary(body.as_bytes());
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&body) {
                if value["readiness_coverage"]["complete"] == true
                    && value["readiness_coverage"]["fresh"] == true
                    && value["readiness_coverage"]["healthy_groups"] == 1
                    && value["groups"].as_array().is_some_and(|groups| {
                        groups.iter().any(|group| {
                            group["tenant"] == "tenant-a" && group["store_available"] == false
                        })
                    })
                {
                    assert_eq!(status, 200);
                    assert_eq!(value["ready"], true);
                    assert_eq!(value["readiness_coverage"]["expected_groups"], 2);
                    assert_eq!(value["readiness_coverage"]["examined_groups"], 2);
                    return value;
                }
            } else {
                assert_eq!(status, 503);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        let current_coverage = match management.readiness_epoch() {
            Ok(epoch) => serde_json::to_value(
                management
                    .readiness
                    .snapshot(epoch, tokio::time::Instant::now())
                    .status,
            )
            .unwrap(),
            Err(_) => serde_json::json!({"state": "epoch_unavailable"}),
        };
        panic!(
            "sealed tenant readiness timed out: last_status={last_status:?} last_observation={last_observation} current_coverage={current_coverage}"
        );
    })
}

async fn unavailable_tenant_metrics(
    client: &reqwest::Client,
    endpoint: &str,
    token: &str,
) -> String {
    tokio::time::timeout(LIVENESS, async {
        loop {
            let response = client
                .get(endpoint)
                .bearer_auth(token)
                .send()
                .await
                .unwrap();
            let status = response.status().as_u16();
            let body = response.text().await.unwrap();
            if status == 200 {
                if body.contains("kasumi_readiness_coverage_complete 1\n")
                    && body.contains("kasumi_readiness_coverage_fresh 1\n")
                    && body.contains("kasumi_readiness_groups_expected 2\n")
                    && body.contains("kasumi_readiness_groups_examined 2\n")
                    && body.contains("kasumi_readiness_groups_healthy 1\n")
                    && body.contains("kasumi_local_group_store_available{tenant=\"tenant-a\"} 0\n")
                {
                    assert!(body.contains("kasumi_ready 1\n"));
                    return body;
                }
            } else {
                assert_eq!(status, 503);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap()
}

#[test]
fn protected_observability_tls_reports_actual_state_and_fences_release() {
    // The installed TLS, Raft and archive-worker fixture exceeds libtest's
    // default stack while retaining its async request and response owners.
    std::thread::Builder::new()
        .name("protected observability TLS fixture".into())
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(Box::pin(
                    protected_observability_tls_reports_actual_state_and_fences_release_impl(),
                ));
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn protected_observability_tls_reports_actual_state_and_fences_release_impl() {
    let directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let (installation, storage) = crate::runtime_storage_fixtures::initialize_standalone(
        &directory.path().join("kasumi"),
        "tenant-a",
    )
    .await
    .unwrap();
    let mut config = RuntimeConfig::load(&installation.configuration).unwrap();
    let mut control = ClientProfile::load(&installation.control_profile).unwrap();
    let mut tenant = ClientProfile::load(&installation.tenant_profile).unwrap();
    let listeners = (0..3)
        .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
        .collect::<Vec<_>>();
    config.mcp.listen = listeners[0].local_addr().unwrap();
    config.native.listen = listeners[1].local_addr().unwrap();
    config.admin.listen = listeners[2].local_addr().unwrap();
    config.mcp.protocol = crate::mcp::McpConfig::new(format!(
        "https://localhost:{}/mcp",
        config.mcp.listen.port()
    ))
    .unwrap();
    for profile in [&mut control, &mut tenant] {
        profile.mcp_endpoint = config.mcp.protocol.public_url.clone();
        profile.native_endpoint = format!("https://localhost:{}", config.native.listen.port());
        profile.administrative_members.get_mut(&1).unwrap().endpoint =
            format!("https://localhost:{}", config.admin.listen.port());
    }
    crate::standalone::configure_test_topology(&config, storage.clone()).await;
    drop(listeners);
    let runtime = NodeRuntime::open_using_storage(
        config.clone(),
        crate::runtime::file_secret,
        storage.clone(),
    )
    .await
    .unwrap();
    let telemetry = runtime.telemetry.clone();
    let management = runtime.administration.as_ref().unwrap().clone();
    let registry = runtime.registry.clone();
    assert_eq!(telemetry.lifecycle(), Lifecycle::Starting);
    let database = runtime.control.as_ref().unwrap().database.clone();
    let tenant_database = runtime.tenants[0].database.clone();
    let application = runtime.tenants[0].store.clone();
    let (stop, shutdown) = watch::channel(false);
    let serving = tokio::spawn(runtime.serve(shutdown));
    let mut admin = KasumiAdminClient::connect(&control.connection(true).unwrap())
        .await
        .unwrap();
    let operator = control.bearer().unwrap();
    let client = http(&control, true);
    let metrics = format!(
        "{}/metrics",
        control.administrative_member().unwrap().endpoint
    );
    let ready = format!(
        "{}/ready",
        control.administrative_member().unwrap().endpoint
    );
    let health = format!(
        "{}/health",
        control.administrative_member().unwrap().endpoint
    );
    let recovery = format!(
        "{}/recovery/{}",
        control.administrative_member().unwrap().endpoint,
        Uuid::new_v4()
    );
    let malformed_recovery = format!(
        "{}/recovery/not-a-uuid",
        control.administrative_member().unwrap().endpoint
    );
    let no_identity = http(&control, false);
    assert!(
        no_identity
            .get(&metrics)
            .bearer_auth(&*operator)
            .send()
            .await
            .is_err()
    );
    assert_eq!(
        client.get(&metrics).send().await.unwrap().status().as_u16(),
        401
    );
    assert_eq!(
        // The tenant's token is bound to its own certificate: authenticated
        // from there, then refused as no Control credential.
        http(&tenant, true)
            .get(&metrics)
            .bearer_auth(&*tenant.bearer().unwrap())
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        client
            .get(&metrics)
            .bearer_auth(&*operator)
            .header("authorization", "Bearer duplicate")
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        401
    );
    let response = ready_response(&client, &ready, &operator, "initial_serving").await;
    assert_eq!(response.headers()["cache-control"], "no-store");
    let value: serde_json::Value =
        serde_json::from_slice(&observed_reply("initial-ready", response).await).unwrap();
    assert_eq!(value["ready"], true);
    assert!(
        no_identity
            .get(&recovery)
            .bearer_auth(&*operator)
            .send()
            .await
            .is_err()
    );
    assert_eq!(
        client
            .get(&recovery)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        401
    );
    assert_eq!(
        // The tenant's token is bound to its own certificate: authenticated
        // from there, then refused as no Control credential.
        http(&tenant, true)
            .get(&recovery)
            .bearer_auth(&*tenant.bearer().unwrap())
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        client
            .get(&malformed_recovery)
            .bearer_auth(&*operator)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        400
    );
    // Standalone has no three-voter Control quorum for a durable recovery read.
    let unavailable = client
        .get(&recovery)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    assert_eq!(unavailable.status().as_u16(), 503);
    assert_eq!(unavailable.headers()["cache-control"], "no-store");
    assert_eq!(
        unavailable.json::<serde_json::Value>().await.unwrap()["reason"],
        "control_quorum"
    );
    assert_eq!(value["readiness_coverage"]["expected_groups"], 2);
    assert_eq!(value["readiness_coverage"]["examined_groups"], 2);
    assert_eq!(value["readiness_coverage"]["healthy_groups"], 2);
    assert_eq!(value["readiness_coverage"]["complete"], true);
    assert_eq!(value["readiness_coverage"]["fresh"], true);
    assert_eq!(value["readiness_coverage"]["detail_limit"], 128);
    assert_eq!(value["standalone_recovery_pending"], false);
    assert_eq!(value["backup_requests"]["create"]["inflight"], 0);
    assert_eq!(
        value["backup_sessions"],
        serde_json::json!({
            "claimed_without_terminal": 0, "completed": 0, "aborted": 0,
            "last_binding_revision": 0,
        })
    );
    assert_eq!(
        value["service_audit"]["retention"]["archive_backlog_bytes"],
        0
    );
    let tenant_group = value["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["tenant"] == "tenant-a")
        .unwrap();
    assert_eq!(tenant_group["retention"]["archive_backlog_bytes"], 0);
    assert_eq!(tenant_group["audit_maintenance"]["failures"], 0);
    assert_eq!(tenant_group["audit_maintenance"]["committed_segments"], 0);
    // The node's shared database is reported once; groups that share it
    // carry no copy of their own.
    let value = published_storage(&client, &ready, &operator).await;
    let storage = &value["storage"];
    let expected = application.storage_maintenance_status().unwrap();
    assert!(storage["measured"].is_boolean(), "{storage}");
    assert_eq!(storage["compaction_cycle"], expected.cycle);
    assert_eq!(storage["compaction_phase"], expected.phase.as_str());
    assert_eq!(
        storage["compaction_baseline_bytes"],
        expected.baseline_bytes
    );
    assert_eq!(storage["compaction_trigger_bytes"], expected.trigger_bytes);
    assert_eq!(storage["garbage_files"], 0);
    // The shared node database reports its pins against the shared registry.
    assert_eq!(storage["snapshot_pin_limit"], expected.snapshot_pin_limit);
    assert_eq!(
        expected.snapshot_pin_limit,
        kasumi_store::SHARED_NODE_SNAPSHOT_PINS as u64
    );
    assert!(storage["snapshot_pins"].as_u64().is_some(), "{storage}");
    assert_eq!(storage["reclaim_invalidations_total"], 0);
    assert_eq!(storage["rejected_deferrals_total"], 0);
    assert!(storage["status_age_seconds"].as_f64().unwrap() >= 0.0);
    if storage["census_age_seconds"].is_number() {
        assert!(storage["segment_files"].as_u64().unwrap() >= 1, "{storage}");
        assert!(storage["arena_bytes"].as_u64().is_some(), "{storage}");
    } else {
        assert!(storage["segment_files"].is_null(), "{storage}");
    }
    for field in [
        "evacuation_surveyed_segments",
        "evacuation_kept_segments",
        "evacuation_kept_garbage_bytes",
        "evacuation_survey_fallbacks_total",
    ] {
        assert!(storage[field].is_u64(), "{storage}");
    }
    assert!(
        value["groups"]
            .as_array()
            .unwrap()
            .iter()
            .all(|group| { group["storage_dedicated"] == false && group["storage"].is_null() })
    );
    let tenant_group = value["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["tenant"] == "tenant-a")
        .unwrap();
    assert_eq!(tenant_group["figures_age_seconds"], 0.0);
    assert!(
        value["groups"]
            .as_array()
            .unwrap()
            .iter()
            .all(|group| group["capacity"]["logical_budget_bytes"].as_u64().unwrap() > 0)
    );
    assert!(
        value["groups"]
            .as_array()
            .unwrap()
            .iter()
            .all(|group| group["quorum"] == true && group["authority_remaining_seconds"].is_null())
    );
    let response = client
        .get(&metrics)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    let text = String::from_utf8(observed_reply("initial-metrics", response).await).unwrap();
    assert!(text.contains("kasumi_ready 1\n") && text.contains("kasumi_service_audit_hot_bytes "));
    assert!(text.contains("kasumi_local_group_audit_hot_bytes{tenant=\"tenant-a\"}"));
    assert!(text.contains("kasumi_service_audit_archive_backlog_bytes 0\n"));
    assert!(
        text.contains("kasumi_local_group_audit_archive_backlog_bytes{tenant=\"tenant-a\"} 0\n")
    );
    assert!(
        text.contains(
            "kasumi_local_group_audit_maintenance_failures_total{tenant=\"tenant-a\"} 0\n"
        )
    );
    assert!(text.contains(
        "kasumi_local_group_audit_maintenance_committed_segments_total{tenant=\"tenant-a\"} 0\n"
    ));
    for line in [
        "kasumi_storage_measured ",
        "kasumi_storage_garbage_files 0\n",
        "kasumi_storage_compaction_cycle ",
        "kasumi_storage_compaction_baseline_bytes ",
        "kasumi_storage_compaction_trigger_bytes ",
        "kasumi_storage_snapshot_retained_bytes ",
        "kasumi_storage_status_age_seconds ",
        "kasumi_storage_census_age_seconds ",
        "kasumi_storage_reclaimed_files_total ",
        "kasumi_storage_reclaimed_bytes_total ",
        "kasumi_storage_relocated_bytes_total ",
        "kasumi_storage_evacuation_surveyed_segments ",
        "kasumi_storage_evacuation_kept_segments ",
        "kasumi_storage_evacuation_kept_garbage_bytes ",
        "kasumi_storage_evacuation_survey_fallbacks_total 0\n",
        "# TYPE kasumi_storage_evacuation_survey_fallbacks_total counter\n",
        "kasumi_storage_reclaim_invalidations_total 0\n",
        "kasumi_storage_maintenance_deferrals_total{class=\"capacity\"} ",
        "kasumi_storage_maintenance_deferrals_total{class=\"rejected\"} 0\n",
        "# TYPE kasumi_storage_reclaimed_files_total counter\n",
        "# TYPE kasumi_storage_maintenance_steps_total counter\n",
        "kasumi_storage_maintenance_steps_total ",
        "kasumi_storage_maintenance_busy_total ",
        // Tenant initialization commits while the worker warms the cache,
        // and a commit can replace an unfinished warm attempt: any count.
        "# TYPE kasumi_storage_warm_restarts_total counter\n",
        "kasumi_storage_warm_restarts_total ",
        "# TYPE kasumi_storage_maintenance_database_seconds_total counter\n",
        "kasumi_storage_maintenance_database_seconds_total ",
        "kasumi_storage_warm_database_seconds_total ",
        "kasumi_storage_worker_longest_iteration_seconds ",
        "kasumi_storage_worker_paced_delays_total ",
        "# TYPE kasumi_storage_worker_paced_delay_seconds_total counter\n",
        "kasumi_storage_worker_paced_delay_seconds_total ",
        "kasumi_storage_foreground_active ",
        "kasumi_storage_maintenance_urgent 0\n",
        "kasumi_storage_background_write_units_total ",
        "kasumi_storage_background_write_database_seconds_total ",
        "kasumi_storage_background_write_longest_seconds ",
        "kasumi_storage_background_write_paced_delay_seconds_total ",
        "kasumi_local_group_storage_dedicated{tenant=\"tenant-a\"} 0\n",
        "kasumi_local_group_figures_age_seconds{tenant=\"tenant-a\"} 0\n",
    ] {
        assert!(text.contains(line), "missing {line:?}");
    }
    // Shared figures are not repeated under tenant labels.
    assert!(!text.contains("kasumi_local_group_storage_compaction_cycle"));
    // Exactly one compaction phase is current.
    let current_phases = ["idle", "evacuating", "reclaiming", "packing"]
        .iter()
        .filter(|phase| {
            text.contains(&format!(
                "kasumi_storage_compaction_phase{{phase=\"{phase}\"}} 1\n"
            ))
        })
        .count();
    assert_eq!(current_phases, 1);
    assert_floor_headroom(&text);
    // The node-wide persistent disk gauges are unchanged.
    assert!(text.contains("kasumi_persistent_disk_charged_bytes "));
    assert!(text.contains("kasumi_persistent_disk_files "));
    assert!(
        !text.contains("authority_remaining_seconds")
            && !text.contains("backup_sessions_completed")
    );
    assert!(!text.contains(&*operator) && !text.contains("administrator"));

    // Force a real tenant archive through the installed worker, then observe
    // its process counter through both protected surfaces.
    let context = crate::standalone::offline_context(&tenant_database).unwrap();
    let mut limits = tenant_database
        .engine()
        .generation()
        .unwrap()
        .limits()
        .clone();
    limits.audit_retention.hot_bytes = 128 << 10;
    tenant_database
        .administer(context.clone(), Operation::SetLimits(limits))
        .await
        .unwrap();
    for index in 0..50 {
        let revision = tenant_database.engine().generation().unwrap().revision();
        let command = Command {
            context: context.clone(),
            timestamp_ms: 1_000,
            operation: Operation::Audit(AuditEvent {
                event_id: format!("observability-{index}:{}", "x".repeat(2_000)),
                principal: context.principal.clone(),
                action: "read".into(),
                request_id: context.request_id.clone(),
                timestamp_ms: 1_000,
                data_revision: Some(revision),
                outcome: "authorized_release".into(),
                collection: None,
            }),
        };
        let response = tenant_database
            .raft_group()
            .write(kasumi_raft::ApplicationProposal::generated(
                serde_json::to_vec(&command).unwrap(),
            ))
            .await
            .unwrap();
        serde_json::from_slice::<kasumi_types::Result<WriteReceipt>>(&response)
            .unwrap()
            .unwrap();
    }
    tokio::time::timeout(Duration::from_secs(30), async {
        while tenant_database
            .audit_maintenance_status()
            .unwrap()
            .committed_segments
            == 0
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let value: serde_json::Value =
        ready_response(&client, &ready, &operator, "audit_archive_committed")
            .await
            .json()
            .await
            .unwrap();
    let tenant_group = value["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["tenant"] == "tenant-a")
        .unwrap();
    assert!(
        tenant_group["audit_maintenance"]["committed_segments"]
            .as_u64()
            .unwrap()
            > 0
    );
    let response = client
        .get(&metrics)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let text = response.text().await.unwrap();
    let committed = text
        .lines()
        .find_map(|line| {
            line.strip_prefix(
                "kasumi_local_group_audit_maintenance_committed_segments_total{tenant=\"tenant-a\"} ",
            )
        })
        .unwrap()
        .parse::<u64>()
        .unwrap();
    assert!(committed > 0);

    let response = client
        .get(&health)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    observed_reply("health", response).await;

    // Standalone execution rejects Raft membership operations without changing
    // its readiness epoch or invalidating a held healthy response.
    let original = management.readiness_epoch().unwrap();
    let hold = gate(&telemetry).await;
    let pending = request(&client, &ready, &operator);
    entered(&hold).await;
    assert!(database.raft_group().try_raft().is_none());
    assert!(
        database
            .raft_group()
            .add_learner(2, kasumi_raft::BasicNode::new("127.0.0.1:9"))
            .await
            .is_err()
    );
    let changed = management.readiness_epoch().unwrap();
    assert_eq!(changed, original);
    hold.release.notify_one();
    let response = pending.await.unwrap();
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap()["ready"],
        true
    );

    // A complete quorum probe cannot certify a different committed voter set.
    let group = database.raft_group();
    assert!(
        !group
            .readiness_probe(1, Some(BTreeSet::from([2])))
            .await
            .unwrap()
    );

    // Reinstalling the same physical route still invalidates the original
    // response; a newer successful sweep must not repair an older release token.
    let hold = gate(&telemetry).await;
    let pending = request(&client, &ready, &operator);
    entered(&hold).await;
    let removed = registry.remove("tenant-a").unwrap().unwrap();
    registry.insert(removed).unwrap();
    ready_response(&client, &ready, &operator, "route_reinstalled").await;
    hold.release.notify_one();
    withheld(pending, 503, Some("coverage_stale")).await;

    // Listener authentication rejects this before the backup adapter is entered.
    let denied = admin
        .verify_backup_checkpoint(
            "bad-token",
            &VerifyBackupCheckpoint {
                destination: "local".into(),
                backup_id: Uuid::new_v4(),
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&denied, kasumi_client::ClientError::Transport(status) if status.code() == tonic::Code::Unauthenticated),
        "{denied:?}"
    );
    let text = client
        .get(&metrics)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(text.contains(
        "kasumi_backup_requests_total{operation=\"verify\",outcome=\"returned_denied\"} 0\n"
    ));

    let create = |seconds, principal: &str, scopes| CreateCredential {
        family_id: Uuid::new_v4(),
        principal: principal.into(),
        tenant: CONTROL_TENANT.into(),
        resource: control.resource.clone(),
        scopes,
        lifetime_seconds: seconds,
        // Presented over the Control profile's own connection.
        client_certificate_sha256: Some(hex::encode(
            control.identity.load().unwrap().certificate_pin(),
        )),
        audience: Default::default(),
    };
    let reader = admin
        .create_credential(
            &operator,
            &create(3600, "administrator", BTreeSet::from([Action::Read])),
        )
        .await
        .unwrap();
    // An authenticated credential without Admin reaches the adapter and counts
    // its actual denied response, without claiming a permanent backup outcome.
    let denied = admin
        .verify_backup_checkpoint(
            &reader.token,
            &VerifyBackupCheckpoint {
                destination: "local".into(),
                backup_id: Uuid::new_v4(),
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&denied, kasumi_client::ClientError::Transport(status) if status.code() == tonic::Code::PermissionDenied),
        "{denied:?}"
    );
    let text = client
        .get(&metrics)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(text.contains(
        "kasumi_backup_requests_total{operation=\"verify\",outcome=\"returned_denied\"} 1\n"
    ));
    assert_eq!(
        client
            .get(&ready)
            .bearer_auth(&reader.token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );

    let revoked = admin
        .create_credential(
            &operator,
            &create(3600, "administrator", BTreeSet::from([Action::Admin])),
        )
        .await
        .unwrap();
    let hold = gate(&telemetry).await;
    let pending = request(&client, &metrics, &revoked.token);
    entered(&hold).await;
    admin
        .revoke_credential(
            &operator,
            &CredentialReference {
                family_id: revoked.family_id,
            },
        )
        .await
        .unwrap();
    hold.release.notify_one();
    withheld(pending, 401, None).await;

    // Issuance has whole-second times: a renewal made k seconds after the
    // creation second outlives the original by k seconds, and must itself be
    // made before the original expires. Renew halfway through the lifetime,
    // so that a loaded machine has as long for the renewal as for the request
    // that follows the original's expiry. The held request outlives the
    // ordinary client timeout, so it has a client of its own.
    const SHORT_LIFETIME_SECONDS: u64 = 30;
    let hold = gate(&telemetry).await;
    let credential_clock = kasumi_clock::EpochClock::system().unwrap();
    let creation_started_at_ms = credential_clock.now_ms().unwrap();
    let short = admin
        .create_credential(
            &operator,
            &create(
                SHORT_LIFETIME_SECONDS,
                "administrator",
                BTreeSet::from([Action::Admin]),
            ),
        )
        .await
        .unwrap();
    let created_at_ms = credential_clock.now_ms().unwrap();
    println!(
        "credential timing: creation_started_at_ms={creation_started_at_ms} created_at_ms={created_at_ms} original_expires_at_ms={}",
        short.expires_at_ms
    );
    let pending = request(
        &http_with_timeout(&control, true, LIVENESS),
        &metrics,
        &short.token,
    );
    entered(&hold).await;
    let entered_at_ms = credential_clock.now_ms().unwrap();
    let renewal_boundary_ms = short
        .expires_at_ms
        .checked_sub(SHORT_LIFETIME_SECONDS * 1_000)
        .unwrap()
        .checked_add(SHORT_LIFETIME_SECONDS * 1_000 / 2)
        .unwrap();
    println!(
        "credential timing: entered_at_ms={entered_at_ms} next_issuance_boundary_ms={renewal_boundary_ms}"
    );
    if entered_at_ms < renewal_boundary_ms {
        tokio::time::sleep(Duration::from_millis(renewal_boundary_ms - entered_at_ms)).await;
    }
    let renewal_started_at_ms = credential_clock.now_ms().unwrap();
    println!("credential timing: renewal_started_at_ms={renewal_started_at_ms}");
    assert!(
        renewal_started_at_ms < short.expires_at_ms,
        "original credential expired before renewal: now_ms={renewal_started_at_ms} original_expires_at_ms={}",
        short.expires_at_ms
    );
    let renewed = admin
        .renew_credential(
            &short.token,
            &RenewCredential {
                family_id: short.family_id,
                renewal_id: Uuid::new_v4(),
            },
        )
        .await;
    let renewal_returned_at_ms = credential_clock.now_ms().unwrap();
    println!(
        "credential timing: renewal_returned_at_ms={renewal_returned_at_ms} renewal_succeeded={}",
        renewed.is_ok()
    );
    let renewed = renewed.unwrap();
    assert!(renewed.expires_at_ms > short.expires_at_ms);
    let now = kasumi_clock::EpochClock::system()
        .unwrap()
        .now_ms()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(
        short.expires_at_ms.saturating_sub(now) + 50,
    ))
    .await;
    let release_at_ms = credential_clock.now_ms().unwrap();
    println!(
        "credential timing: release_at_ms={release_at_ms} original_expires_at_ms={} renewed_expires_at_ms={}",
        short.expires_at_ms, renewed.expires_at_ms
    );
    hold.release.notify_one();
    // The original credential expired while its response was held.
    expired(pending.await.unwrap()).await;
    assert_eq!(
        client
            .get(&ready)
            .bearer_auth(&renewed.token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        200
    );

    let hold = gate(&telemetry).await;
    let pending = request(&client, &metrics, &operator);
    entered(&hold).await;
    telemetry.set_lifecycle(Lifecycle::Draining);
    hold.release.notify_one();
    withheld(pending, 503, Some("lifecycle")).await;
    assert_eq!(
        client
            .get(&ready)
            .bearer_auth(&*operator)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        503
    );
    telemetry.set_lifecycle(Lifecycle::Serving);

    // An already encoded observation must not survive closure of a data store.
    let tenant_incarnation = tenant_database
        .engine()
        .generation()
        .unwrap()
        .incarnation()
        .to_owned();
    // Retain the actual installed owner while observing closure. Reconciliation
    // waits on its normal management gate; the readiness worker keeps probing.
    let management_hold =
        tokio::time::timeout(Duration::from_secs(10), management.test_hold_management())
            .await
            .unwrap()
            .unwrap();
    let hold = gate(&telemetry).await;
    let pending = request(&client, &metrics, &operator);
    entered(&hold).await;
    application.seal();
    let denied = application.check_access().unwrap_err();
    assert!(denied.is::<kasumi_store::KeyAccessDenied>());
    assert_eq!(denied.chain().count(), 1);
    assert_eq!(
        crate::logging::failure_classes(&denied),
        ["key_access_denied"]
    );
    assert_eq!(
        tenant_database.check_serving().unwrap_err().code,
        ErrorCode::Sealed
    );
    assert_eq!(
        tenant_database.engine().generation().err().unwrap().code,
        ErrorCode::Sealed
    );
    assert!(Arc::ptr_eq(
        &management.test_generation("tenant-a", &tenant_incarnation),
        &tenant_database
    ));
    assert!(
        registry
            .installed_generation("tenant-a", &Uuid::new_v4().to_string())
            .unwrap()
            .is_none()
    );
    hold.release.notify_one();
    withheld(pending, 503, Some("store_closed")).await;
    // A new complete sweep diagnoses the sealed installed tenant without
    // making the healthy node services unready. Require its fresh negative
    // observation; the earlier response retaining that store stays withheld.
    let value = unavailable_tenant_ready(&client, &ready, &operator, &management).await;
    let data = value["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["tenant"] == "tenant-a")
        .unwrap();
    // Its last observed figures stay, with their age, instead of vanishing.
    assert_eq!(data["store_available"], false);
    assert!(
        data["figures_age_seconds"].as_f64().unwrap() > 0.0,
        "{data}"
    );
    assert!(data["retention"]["hot_bytes"].is_u64(), "{data}");
    assert!(
        data["audit_maintenance"]["committed_segments"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(data["capacity"]["logical_budget_bytes"].is_u64(), "{data}");
    let text = unavailable_tenant_metrics(&client, &metrics, &operator).await;
    assert!(
        text.contains(
            "kasumi_local_group_audit_maintenance_failures_total{tenant=\"tenant-a\"} 0\n"
        )
    );
    assert!(text.contains(
        "kasumi_local_group_audit_maintenance_committed_segments_total{tenant=\"tenant-a\"} "
    ));
    // Keep the sealed tenant installed through the following sweep and
    // protected HTTP observation. Reconciliation legitimately detaches it
    // and advances installed_routes as soon as we release the gate. The
    // Control topology change and readiness probes run independently.

    // A committed roster larger than the diagnostic page cannot get a complete
    // coverage certificate from groups that have never been installed here.
    let plane = kasumi_engine::control::ControlPlane::new(database.clone()).unwrap();
    let context = configured_control_context(config.hosted_control().unwrap()).unwrap();
    let mut topology = plane.topology(&context).await.unwrap().unwrap();
    for index in 0..129 {
        topology.topology.tenants.insert(
            format!("missing-{index:03}"),
            kasumi_engine::control::TenantRoute {
                incarnation: Uuid::new_v4().to_string(),
                mode: kasumi_engine::control::DeploymentMode::Local,
                voters: BTreeSet::from([1]),
            },
        );
    }
    plane
        .replace_topology(
            context,
            topology.topology,
            Precondition::Version(topology.version),
            "readiness-whole-coverage".into(),
        )
        .await
        .unwrap();
    let missing_epoch = management.readiness_epoch().unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match management.test_readiness_sweep().await {
                Err("generation_unavailable") => break,
                Err("probe_admission" | "epoch_changed") => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Ok(()) => panic!("missing installed groups obtained complete readiness coverage"),
                Err(class) => panic!("unexpected readiness sweep failure: {class}"),
            }
        }
    })
    .await
    .unwrap();
    let coverage = management.readiness.snapshot(
        management.readiness_epoch().unwrap(),
        tokio::time::Instant::now(),
    );
    assert_eq!(coverage.status.membership_epoch, missing_epoch);
    assert!(!coverage.status.complete && !coverage.status.fresh);
    if let Some(expected) = coverage.status.expected_groups {
        assert_eq!(expected, 131);
    }
    assert!(coverage.status.examined_groups < 131);
    assert!(
        coverage
            .roster
            .is_some_and(|roster| roster.groups.len() <= 128)
    );
    assert!(!coverage.status.ready());
    assert!(coverage.token.is_none());
    let response = client
        .get(&ready)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 503);
    let body = response.text().await.unwrap();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&body)
        && value.get("reason").is_none()
    {
        assert_eq!(value["ready"], false);
        assert_eq!(value["readiness_coverage"]["complete"], false);
        assert_eq!(value["readiness_coverage"]["fresh"], false);
        assert_eq!(
            value["readiness_coverage"]["membership_epoch"],
            serde_json::to_value(missing_epoch).unwrap()
        );
    } else {
        assert_eq!(body, "protected node observation unavailable\n");
    }

    // Check the epoch even if observation withheld the entire body.
    assert_eq!(management.readiness_epoch().unwrap(), missing_epoch);
    assert!(Arc::ptr_eq(
        &management.test_generation("tenant-a", &tenant_incarnation),
        &tenant_database
    ));
    // A negative observation with no coverage token is also bound to
    // its epoch. Detach the exact route between encoding and release.
    let hold = gate(&telemetry).await;
    let pending = request(&client, &ready, &operator);
    entered(&hold).await;
    assert_eq!(management.readiness_epoch().unwrap(), missing_epoch);
    let removed = registry.remove("tenant-a").unwrap().unwrap();
    assert!(Arc::ptr_eq(&removed, &tenant_database));
    assert_eq!(
        management.readiness_epoch().unwrap(),
        crate::readiness::Epoch {
            installed_routes: missing_epoch.installed_routes + 1,
            ..missing_epoch
        }
    );
    hold.release.notify_one();
    withheld(pending, 503, Some("coverage_stale")).await;
    drop(removed);
    drop(management_hold);

    let hold = gate(&telemetry).await;
    let pending = request(&client, &metrics, &operator);
    entered(&hold).await;
    let original = configured_control_context(config.hosted_control().unwrap()).unwrap();
    let changed = database
        .administer(
            original.clone(),
            Operation::SetPolicy(Policy {
                grants: vec![Grant {
                    principal: "replacement-administrator".into(),
                    collection: None,
                    actions: BTreeSet::from([Action::Admin]),
                }],
                strict_read_audit: false,
            }),
        )
        .await;
    if let Err(error) = changed {
        assert_eq!(error.code, ErrorCode::UnknownOutcome, "{error:?}");
        eprintln!("observability policy revocation returned {error:?}");
        // This write revokes its own caller. Resolve the original effect on the
        // Control leader before releasing the already-authorized metrics request.
        let mut replacement = original.clone();
        replacement.principal = "replacement-administrator".into();
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            loop {
                database.raft_group().linearizable_barrier().await.unwrap();
                if database
                    .engine()
                    .authorize(&replacement, None, Action::Admin)
                    .is_ok()
                    && database
                        .engine()
                        .authorize(&original, None, Action::Admin)
                        .is_err_and(|denied| denied.code == ErrorCode::Forbidden)
                {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("unresolved original policy revocation: {error:?}"));
    }
    hold.release.notify_one();
    withheld(pending, 403, Some("forbidden")).await;
    let last_epoch = management.readiness_epoch().unwrap();
    stop.send(true).unwrap();
    serving.await.unwrap().unwrap();
    assert_eq!(telemetry.lifecycle(), Lifecycle::Closed);
    let drained = management
        .readiness
        .snapshot(last_epoch, tokio::time::Instant::now());
    assert!(!drained.status.complete && drained.token.is_none());
}

#[test]
fn protected_tls_reports_real_archive_outage_and_due_backlog() {
    std::thread::Builder::new()
        .name("protected archive outage observation".into())
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(Box::pin(protected_archive_outage_and_due_backlog()));
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn protected_archive_outage_and_due_backlog() {
    let directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let root = directory.path().join("archive-outage");
    let storage = crate::runtime_storage_fixtures::standalone_storage(
        &root,
        kasumi_engine::admission::AdmissionConfig::default(),
    )
    .unwrap();
    // The installed S3 destination keeps its exact namespace binding, but a
    // missing credential bundle makes actual external publication fail before
    // a prune proposal. This does not fail or replace the local NodeDisk.
    let missing_credentials = directory.path().join("missing-s3-credentials.json");
    assert!(!missing_credentials.exists());
    let installation = crate::standalone::initialize_with_storage_and_tenant_archive(
        &root,
        "tenant-a",
        storage.clone(),
        crate::audit_destination::AuditDestinationConfig::S3 {
            endpoint: "https://localhost:1".into(),
            region: "test".into(),
            bucket: "tenant-audit".into(),
            prefix: "outage".into(),
            credentials_file: missing_credentials,
            ca_certificate: None,
        },
    )
    .await
    .unwrap();
    let mut config = RuntimeConfig::load(&installation.configuration).unwrap();
    let mut control = ClientProfile::load(&installation.control_profile).unwrap();
    let mut tenant = ClientProfile::load(&installation.tenant_profile).unwrap();
    let listeners = (0..3)
        .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
        .collect::<Vec<_>>();
    config.mcp.listen = listeners[0].local_addr().unwrap();
    config.native.listen = listeners[1].local_addr().unwrap();
    config.admin.listen = listeners[2].local_addr().unwrap();
    config.mcp.protocol = crate::mcp::McpConfig::new(format!(
        "https://localhost:{}/mcp",
        config.mcp.listen.port()
    ))
    .unwrap();
    for profile in [&mut control, &mut tenant] {
        profile.mcp_endpoint = config.mcp.protocol.public_url.clone();
        profile.native_endpoint = format!("https://localhost:{}", config.native.listen.port());
        profile.administrative_members.get_mut(&1).unwrap().endpoint =
            format!("https://localhost:{}", config.admin.listen.port());
    }
    crate::standalone::configure_test_topology(&config, storage.clone()).await;
    drop(listeners);
    let runtime = NodeRuntime::open_using_storage(config, crate::runtime::file_secret, storage)
        .await
        .unwrap();
    let tenant_database = runtime.tenants[0].database.clone();
    let (stop, shutdown) = watch::channel(false);
    let serving = tokio::spawn(runtime.serve(shutdown));
    let client = http(&control, true);
    let operator = control.bearer().unwrap();
    let ready = format!(
        "{}/ready",
        control.administrative_member().unwrap().endpoint
    );
    let metrics = format!(
        "{}/metrics",
        control.administrative_member().unwrap().endpoint
    );
    assert_eq!(
        // The tenant's token is bound to its own certificate: authenticated
        // from there, then refused as no Control credential.
        http(&tenant, true)
            .get(&metrics)
            .bearer_auth(&*tenant.bearer().unwrap())
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );

    let context = crate::standalone::offline_context(&tenant_database).unwrap();
    let mut limits = tenant_database
        .engine()
        .generation()
        .unwrap()
        .limits()
        .clone();
    limits.audit_retention.hot_bytes = 128 << 10;
    tenant_database
        .administer(context.clone(), Operation::SetLimits(limits))
        .await
        .unwrap();
    for index in 0..50 {
        let revision = tenant_database.engine().generation().unwrap().revision();
        let command = Command {
            context: context.clone(),
            timestamp_ms: 1_000,
            operation: Operation::Audit(AuditEvent {
                event_id: format!("outage-{index}:{}", "x".repeat(2_000)),
                principal: context.principal.clone(),
                action: "read".into(),
                request_id: context.request_id.clone(),
                timestamp_ms: 1_000,
                data_revision: Some(revision),
                outcome: "authorized_release".into(),
                collection: None,
            }),
        };
        let response = tenant_database
            .raft_group()
            .write(kasumi_raft::ApplicationProposal::generated(
                serde_json::to_vec(&command).unwrap(),
            ))
            .await
            .unwrap();
        serde_json::from_slice::<kasumi_types::Result<WriteReceipt>>(&response)
            .unwrap()
            .unwrap();
    }
    let before = tenant_database.engine().generation().unwrap();
    assert!(before.audit_retention().hot_bytes >= before.limits().audit_retention.starts_at());
    assert_eq!(before.audit_retention().archive_segments, 0);
    tokio::time::timeout(Duration::from_secs(10), async {
        while tenant_database.audit_maintenance_status().unwrap().failures == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let after = tenant_database.engine().generation().unwrap();
    assert_eq!(after.revision(), before.revision());
    assert_eq!(after.audit_retention(), before.audit_retention());
    drop(after);
    drop(before);

    let response = ready_response(&client, &ready, &operator, "archive_outage").await;
    let value: serde_json::Value =
        serde_json::from_slice(&observed_reply("archive-outage", response).await).unwrap();
    assert_eq!(value["ready"], true);
    let group = value["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["tenant"] == "tenant-a")
        .unwrap();
    let due = group["retention"]["archive_backlog_bytes"]
        .as_u64()
        .unwrap();
    let hot = group["retention"]["hot_bytes"].as_u64().unwrap();
    let target = group["retention"]["hot_budget_bytes"].as_u64().unwrap() / 2;
    assert!(due > 0);
    assert_eq!(due, hot - target);
    let failures = group["audit_maintenance"]["failures"].as_u64().unwrap();
    assert!(failures > 0);
    assert_eq!(group["audit_maintenance"]["committed_segments"], 0);
    let service_due = value["service_audit"]["retention"]["archive_backlog_bytes"]
        .as_u64()
        .unwrap();

    let response = client
        .get(&metrics)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let text = String::from_utf8(observed_reply("archive-outage-metrics", response).await).unwrap();
    assert!(text.contains("kasumi_ready 1\n"));
    assert!(text.contains(&format!(
        "kasumi_local_group_audit_archive_backlog_bytes{{tenant=\"tenant-a\"}} {due}\n"
    )));
    let reported_failures = text
        .lines()
        .find_map(|line| {
            line.strip_prefix(
                "kasumi_local_group_audit_maintenance_failures_total{tenant=\"tenant-a\"} ",
            )
        })
        .unwrap()
        .parse::<u64>()
        .unwrap();
    assert!(reported_failures >= failures);
    assert!(text.contains(&format!(
        "kasumi_service_audit_archive_backlog_bytes {service_due}\n"
    )));

    stop.send(true).unwrap();
    tokio::time::timeout(Duration::from_secs(30), serving)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[test]
fn protected_tls_certifies_all_129_installed_healthy_groups_and_rejects_raft_membership() {
    std::thread::Builder::new()
        .name("129 installed readiness groups".into())
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(Box::pin(installed_healthy_group_coverage()));
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn installed_healthy_group_coverage() {
    // Keep this real 129-group deployment from competing with a separate
    // replicated cluster's durable votes and time-bounded recovery grants.
    let _cluster = lifecycle_tests::LIFECYCLE_GATE.lock().await;
    const TENANTS: usize = 128;
    const GROUPS: usize = TENANTS + 1; // Control is a separately probed group.
    let started = std::time::Instant::now();
    let phase = |name| {
        eprintln!(
            "129-group readiness: phase={name} elapsed_ms={}",
            started.elapsed().as_millis(),
        );
    };
    phase("initialize");
    let directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let root = directory.path().join("many-healthy-groups");
    // The generic one-tenant fixture resolves to at most 512 MiB of work
    // capacity. This installed 129-group case uses the example installation's
    // explicit 2 GiB total and one retained snapshot-startup slot per actual
    // Control/tenant group. Other host, operation and file limits are unchanged.
    let storage = crate::runtime_storage_fixtures::standalone_storage(
        &root,
        kasumi_engine::admission::AdmissionConfig {
            max_inflight_bytes: Some(2 << 30),
            max_snapshot_startups: GROUPS,
            ..Default::default()
        },
    )
    .unwrap();
    let installation =
        crate::standalone::initialize_many_with_storage(&root, TENANTS, storage.clone())
            .await
            .unwrap();
    phase("initialized");
    let mut config = RuntimeConfig::load(&installation.configuration).unwrap();
    assert_eq!(config.tenants.len(), TENANTS);
    let mut control = ClientProfile::load(&installation.control_profile).unwrap();
    let listeners = (0..3)
        .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
        .collect::<Vec<_>>();
    config.mcp.listen = listeners[0].local_addr().unwrap();
    config.native.listen = listeners[1].local_addr().unwrap();
    config.admin.listen = listeners[2].local_addr().unwrap();
    config.mcp.protocol = crate::mcp::McpConfig::new(format!(
        "https://localhost:{}/mcp",
        config.mcp.listen.port()
    ))
    .unwrap();
    control.mcp_endpoint = config.mcp.protocol.public_url.clone();
    control.native_endpoint = format!("https://localhost:{}", config.native.listen.port());
    control.administrative_members.get_mut(&1).unwrap().endpoint =
        format!("https://localhost:{}", config.admin.listen.port());
    crate::standalone::configure_test_topology(&config, storage.clone()).await;
    phase("topology-configured");
    drop(listeners);

    let memory = storage.memory().clone();
    let policy = storage.policy().clone();
    let runtime = NodeRuntime::open_using_storage(
        config.clone(),
        crate::runtime::file_secret,
        storage,
    )
    .await
    .unwrap_or_else(|error| {
        panic!(
            "installed 129-group runtime open failed: {error:?}; policy={policy:?}; admission={:?}",
            memory.snapshot()
        )
    });
    phase("runtime-opened");
    assert_eq!(runtime.tenants.len(), TENANTS);
    let management = runtime.administration.as_ref().unwrap().clone();
    let telemetry = runtime.telemetry.clone();
    let registry = runtime.registry.clone();
    let last = runtime
        .tenants
        .iter()
        .find(|tenant| tenant.store.tenant() == "healthy-127")
        .unwrap();
    let last_store = last.store.clone();
    let last = last.database.clone();
    let (stop, shutdown) = watch::channel(false);
    let serving = tokio::spawn(runtime.serve(shutdown));
    let sweep_wait_started = tokio::time::Instant::now();
    let client = http(&control, true);
    let operator = control.bearer().unwrap();
    let endpoint = control.administrative_member().unwrap().endpoint.clone();
    let ready = format!("{endpoint}/ready");
    let metrics = format!("{endpoint}/metrics");

    async fn healthy(
        client: &reqwest::Client,
        ready: &str,
        operator: &str,
        management: &Arc<crate::administration::Administration>,
        label: &str,
    ) -> serde_json::Value {
        let mut last_503 = serde_json::Value::Null;
        let response = tokio::time::timeout(Duration::from_secs(120), async {
            loop {
                let epoch = management.readiness_epoch().unwrap();
                let coverage = management
                    .readiness
                    .snapshot(epoch, tokio::time::Instant::now());
                if coverage.status.ready() {
                    match client.get(ready).bearer_auth(operator).send().await {
                        Ok(response) if response.status().as_u16() == 200 => break response,
                        Ok(response) => {
                            assert_eq!(response.status().as_u16(), 503);
                            record_ready_503(response, &mut last_503).await;
                        }
                        Err(_) => {} // Listener startup is owned by the serving task.
                    }
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap_or_else(|_| {
            let status = management.readiness.snapshot(
                management.readiness_epoch().unwrap(),
                tokio::time::Instant::now(),
            );
            panic!(
                "installed 129-group readiness timed out: {} last_503={last_503}",
                serde_json::to_string(&status.status).unwrap()
            )
        });
        assert_eq!(response.headers()["cache-control"], "no-store");
        let body = observed_reply(label, response).await;
        assert!(
            body.len() <= (1 << 20),
            "diagnostic response exceeded 1 MiB"
        );
        serde_json::from_slice(&body).unwrap()
    }

    let value = healthy(&client, &ready, &operator, &management, "healthy-129").await;
    phase("first-healthy-certificate");
    // Serving reconciliation publishes committed routes before readiness can
    // certify them; an opened runtime intentionally has no data routes yet.
    for tenant in &config.tenants {
        assert!(
            registry
                .installed_generation(&tenant.tenant, tenant.incarnation.as_deref().unwrap())
                .unwrap()
                .is_some(),
            "installed route absent after healthy certificate: {}",
            tenant.tenant
        );
    }
    eprintln!(
        "installed healthy coverage: groups={GROUPS}, wait_ms={}, oldest_probe_age_s={}, admission_reserved_bytes={}, admission_resident_bytes={}, persistent_charged_bytes={}",
        sweep_wait_started.elapsed().as_millis(),
        value["readiness_coverage"]["oldest_probe_age_seconds"],
        value["admission"]["reserved_bytes"],
        value["admission"]["resident_bytes"],
        value["persistent_disk"]["charged_bytes"],
    );
    assert_eq!(value["ready"], true);
    assert_eq!(value["readiness_coverage"]["expected_groups"], GROUPS);
    assert_eq!(value["readiness_coverage"]["examined_groups"], GROUPS);
    assert_eq!(value["readiness_coverage"]["healthy_groups"], GROUPS);
    assert_eq!(value["readiness_coverage"]["complete"], true);
    assert_eq!(value["readiness_coverage"]["fresh"], true);
    assert_eq!(value["readiness_coverage"]["detail_limit"], 128);
    assert!(
        value["readiness_coverage"]["oldest_probe_age_seconds"]
            .as_f64()
            .unwrap()
            < 30.0
    );
    let details = value["groups"].as_array().unwrap();
    assert_eq!(details.len(), 128);
    assert!(!details.iter().any(|group| group["tenant"] == "healthy-127"));
    assert!(
        details
            .iter()
            .all(|group| group["store_available"] == true && group["quorum"] == true)
    );
    assert_eq!(value["admission"]["sample_usable"], true);
    assert_eq!(value["admission"]["pressured"], false);
    assert!(
        value["admission"]["reserved_bytes"].as_u64().unwrap()
            <= value["admission"]["high_water_bytes"].as_u64().unwrap()
    );
    assert!(
        value["persistent_disk"]["charged_bytes"].as_u64().unwrap()
            <= value["persistent_disk"]["max_bytes"].as_u64().unwrap()
    );
    let response = client
        .get(&metrics)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    let text = String::from_utf8(observed_reply("metrics-129", response).await).unwrap();
    for expected in [
        "kasumi_ready 1\n",
        "kasumi_readiness_groups_expected 129\n",
        "kasumi_readiness_groups_examined 129\n",
        "kasumi_readiness_groups_healthy 129\n",
        "kasumi_local_group_details 128\n",
    ] {
        assert!(text.contains(expected), "metric absent: {expected}");
    }

    // A standalone group outside the diagnostic page also rejects Raft
    // membership changes while preserving the complete readiness certificate.
    let original = management.readiness_epoch().unwrap();
    let hold = gate(&telemetry).await;
    let pending = request(&client, &ready, &operator);
    entered(&hold).await;
    let held_coverage = management
        .readiness
        .snapshot(original, tokio::time::Instant::now());
    assert!(
        held_coverage.status.ready() && held_coverage.token.is_some(),
        "held response did not start with a fresh complete healthy certificate"
    );
    assert!(last.raft_group().try_raft().is_none());
    assert!(
        last.raft_group()
            .add_learner(2, kasumi_raft::BasicNode::new("127.0.0.1:9"))
            .await
            .is_err()
    );
    let changed = management.readiness_epoch().unwrap();
    assert_eq!(changed, original);
    hold.release.notify_one();
    let response = pending.await.unwrap();
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap()["ready"],
        true
    );
    let refreshed = healthy(
        &client,
        &ready,
        &operator,
        &management,
        "after-rejected-membership",
    )
    .await;
    assert_eq!(refreshed["ready"], true);
    assert_eq!(
        refreshed["readiness_coverage"]["membership_epoch"],
        serde_json::to_value(changed).unwrap()
    );
    assert_eq!(
        refreshed["readiness_coverage"]["covered_epoch"],
        serde_json::to_value(changed).unwrap()
    );
    assert_eq!(refreshed["readiness_coverage"]["expected_groups"], GROUPS);
    assert_eq!(refreshed["readiness_coverage"]["examined_groups"], GROUPS);
    assert_eq!(refreshed["readiness_coverage"]["healthy_groups"], GROUPS);
    assert_eq!(refreshed["readiness_coverage"]["complete"], true);
    assert_eq!(refreshed["readiness_coverage"]["fresh"], true);
    phase("membership-rejected");

    // The only unhealthy installed group is beyond the bounded detail page.
    // Its fresh negative probe counts toward complete whole-node coverage.
    // Keep that exact owner installed while the readiness worker observes it;
    // otherwise reconciliation can replace it before the complete sweep ends.
    let management_hold =
        tokio::time::timeout(Duration::from_secs(10), management.test_hold_management())
            .await
            .unwrap()
            .unwrap();
    last_store.seal();
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let epoch = management.readiness_epoch().unwrap();
            let coverage = management
                .readiness
                .snapshot(epoch, tokio::time::Instant::now());
            if coverage.status.complete
                && coverage.status.fresh
                && coverage.status.healthy_groups == GROUPS - 1
            {
                assert_eq!(coverage.status.expected_groups, Some(GROUPS));
                assert_eq!(coverage.status.examined_groups, GROUPS);
                assert_eq!(coverage.probes.len(), 128);
                assert!(coverage.probes.values().all(|probe| probe.quorum));
                assert!(coverage.status.ready() && coverage.token.is_some());
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    let response = client
        .get(&ready)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let failed: serde_json::Value =
        serde_json::from_slice(&observed_reply("negative-group-129", response).await).unwrap();
    assert_eq!(failed["ready"], true);
    assert_eq!(failed["readiness_coverage"]["expected_groups"], GROUPS);
    assert_eq!(failed["readiness_coverage"]["examined_groups"], GROUPS);
    assert_eq!(failed["readiness_coverage"]["healthy_groups"], GROUPS - 1);
    assert_eq!(failed["readiness_coverage"]["complete"], true);
    assert_eq!(failed["readiness_coverage"]["fresh"], true);
    assert_eq!(failed["groups"].as_array().unwrap().len(), 128);
    phase("sealed-group-certified");
    drop(management_hold);
    stop.send(true).unwrap();
    serving.await.unwrap().unwrap();
    phase("shutdown-complete");
}

#[test]
fn generated_standalone_profile_leaves_its_payload_free_at_idle() {
    // The same installed TLS, Raft and archive-worker stack as the protected
    // observability fixture, so the same stack allowance.
    std::thread::Builder::new()
        .name("generated standalone profile".into())
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(Box::pin(generated_standalone_profile_idle_budget()));
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn generated_standalone_profile_idle_budget() {
    let directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let root = directory.path().join("kasumi");
    let directory_policy = kasumi_store::DirectoryPolicy::fixture();
    let file_allocation_policy = kasumi_store::FileAllocationPolicy::fixture();
    // `kasumid init` sizes the process core from the disks it will own. Use
    // that policy and those disk caps on a fresh core: fixture storage would
    // add its disk metadata to the total instead of charging the payload.
    let (persistent, scratch) =
        crate::standalone::installation_disks(&root, directory_policy, file_allocation_policy)
            .unwrap();
    let policy = generated_admission(&persistent, &scratch).unwrap();
    let total = policy.max_inflight_bytes.unwrap();
    let storage =
        crate::runtime_memory::RuntimeStorage::isolated_installation(policy.clone()).unwrap();
    let installation = crate::standalone::initialize_with_storage(
        &root,
        "tenant-a",
        directory_policy,
        file_allocation_policy,
        crate::standalone::StandaloneNetwork::fixture(),
        crate::standalone::local_audit_placements("tenant-a"),
        storage.clone(),
    )
    .await
    .unwrap();
    let mut config = RuntimeConfig::load(&installation.configuration).unwrap();
    assert_eq!(config.admission, policy);
    assert_eq!(config.persistent_disk, persistent);
    assert_eq!(config.scratch_disk, scratch);
    let mut control = ClientProfile::load(&installation.control_profile).unwrap();
    let listeners = (0..3)
        .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
        .collect::<Vec<_>>();
    config.mcp.listen = listeners[0].local_addr().unwrap();
    config.native.listen = listeners[1].local_addr().unwrap();
    config.admin.listen = listeners[2].local_addr().unwrap();
    config.mcp.protocol = crate::mcp::McpConfig::new(format!(
        "https://localhost:{}/mcp",
        config.mcp.listen.port()
    ))
    .unwrap();
    control.mcp_endpoint = config.mcp.protocol.public_url.clone();
    control.native_endpoint = format!("https://localhost:{}", config.native.listen.port());
    control.administrative_members.get_mut(&1).unwrap().endpoint =
        format!("https://localhost:{}", config.admin.listen.port());
    crate::standalone::configure_test_topology(&config, storage.clone()).await;
    drop(listeners);
    let runtime = NodeRuntime::open_using_storage(
        config.clone(),
        crate::runtime::file_secret,
        storage.clone(),
    )
    .await
    .unwrap();
    let (stop, shutdown) = watch::channel(false);
    let serving = tokio::spawn(runtime.serve(shutdown));
    let client = http(&control, true);
    let operator = control.bearer().unwrap();
    let ready = format!(
        "{}/ready",
        control.administrative_member().unwrap().endpoint
    );
    // Read the idle runtime's own report several times: background workers
    // take and return small leases between samples.
    let mut least_free = u64::MAX;
    let mut disk = serde_json::Value::Null;
    for _ in 0..8 {
        let value: serde_json::Value = ready_response(&client, &ready, &operator, "generated_idle")
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(value["ready"], true);
        assert_eq!(value["admission"]["sample_usable"], true);
        assert_eq!(value["admission"]["pressured"], false);
        let reserved = value["admission"]["reserved_bytes"].as_u64().unwrap();
        least_free = least_free.min(total.checked_sub(reserved).unwrap());
        disk = value["persistent_disk"].clone();
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    eprintln!(
        "generated standalone idle: total={total} least_free={least_free} payload={GENERATED_PAYLOAD_BYTES} persistent_files={} persistent_directories={} open_files={} open_directories={}",
        disk["persistent_files"],
        disk["persistent_directories"],
        disk["open_files"],
        disk["open_directories"],
    );
    assert!(
        least_free >= GENERATED_PAYLOAD_BYTES,
        "a fresh generated installation leaves {least_free} of {total} bytes free at idle, less than its {GENERATED_PAYLOAD_BYTES}-byte payload"
    );
    stop.send(true).unwrap();
    serving.await.unwrap().unwrap();
}

#[test]
fn standalone_daemon_stops_when_its_control_plane_closes() {
    // Same installed stack and stack allowance as the generated profile above.
    std::thread::Builder::new()
        .name("standalone control closure".into())
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(Box::pin(standalone_control_closure_stops_daemon()));
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn standalone_control_closure_stops_daemon() {
    let directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let root = directory.path().join("kasumi");
    let directory_policy = kasumi_store::DirectoryPolicy::fixture();
    let file_allocation_policy = kasumi_store::FileAllocationPolicy::fixture();
    let (persistent, scratch) =
        crate::standalone::installation_disks(&root, directory_policy, file_allocation_policy)
            .unwrap();
    let policy = generated_admission(&persistent, &scratch).unwrap();
    let storage = crate::runtime_memory::RuntimeStorage::isolated_installation(policy).unwrap();
    let installation = crate::standalone::initialize_with_storage(
        &root,
        "tenant-a",
        directory_policy,
        file_allocation_policy,
        crate::standalone::StandaloneNetwork::fixture(),
        crate::standalone::local_audit_placements("tenant-a"),
        storage.clone(),
    )
    .await
    .unwrap();
    let mut config = RuntimeConfig::load(&installation.configuration).unwrap();
    let mut control = ClientProfile::load(&installation.control_profile).unwrap();
    let listeners = (0..3)
        .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
        .collect::<Vec<_>>();
    config.mcp.listen = listeners[0].local_addr().unwrap();
    config.native.listen = listeners[1].local_addr().unwrap();
    config.admin.listen = listeners[2].local_addr().unwrap();
    config.mcp.protocol = crate::mcp::McpConfig::new(format!(
        "https://localhost:{}/mcp",
        config.mcp.listen.port()
    ))
    .unwrap();
    control.mcp_endpoint = config.mcp.protocol.public_url.clone();
    control.native_endpoint = format!("https://localhost:{}", config.native.listen.port());
    control.administrative_members.get_mut(&1).unwrap().endpoint =
        format!("https://localhost:{}", config.admin.listen.port());
    crate::standalone::configure_test_topology(&config, storage.clone()).await;
    drop(listeners);
    let runtime = NodeRuntime::open_using_storage(
        config.clone(),
        crate::runtime::file_secret,
        storage.clone(),
    )
    .await
    .unwrap();
    let management = runtime.administration.as_ref().unwrap().clone();
    let control_store = runtime.control.as_ref().unwrap().store.clone();
    let (_stop, shutdown) = watch::channel(false);
    let mut serving = tokio::spawn(runtime.serve(shutdown));
    let client = http(&control, true);
    let operator = control.bearer().unwrap();
    let ready = format!(
        "{}/ready",
        control.administrative_member().unwrap().endpoint
    );
    let value: serde_json::Value = ready_response(&client, &ready, &operator, "control_closure")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(value["ready"], true);
    assert!(management.control_closure().is_none());

    // A sealed key lease is one of the fences the control plane never
    // recovers from in process. Serving must end with an error (a non-zero
    // daemon exit) instead of retrying reconciliation forever.
    control_store.seal();
    assert_eq!(management.control_closure().unwrap().0, "key_lease_sealed");
    let error = tokio::time::timeout(Duration::from_secs(30), &mut serving)
        .await
        .expect("daemon kept serving after its control plane closed")
        .unwrap()
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("control plane closed"),
        "unexpected serving failure: {error:#}"
    );
}

#[test]
fn protected_metrics_keep_every_family_through_pressure_maintenance_and_closure() {
    std::thread::Builder::new()
        .name("protected metrics pressure fixture".into())
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(Box::pin(protected_metrics_under_pressure()));
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn protected_metrics_under_pressure() {
    let directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let (installation, storage) = crate::runtime_storage_fixtures::initialize_standalone(
        &directory.path().join("kasumi"),
        "tenant-a",
    )
    .await
    .unwrap();
    let mut config = RuntimeConfig::load(&installation.configuration).unwrap();
    let mut control = ClientProfile::load(&installation.control_profile).unwrap();
    let mut tenant = ClientProfile::load(&installation.tenant_profile).unwrap();
    let listeners = (0..3)
        .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
        .collect::<Vec<_>>();
    config.mcp.listen = listeners[0].local_addr().unwrap();
    config.native.listen = listeners[1].local_addr().unwrap();
    config.admin.listen = listeners[2].local_addr().unwrap();
    config.mcp.protocol = crate::mcp::McpConfig::new(format!(
        "https://localhost:{}/mcp",
        config.mcp.listen.port()
    ))
    .unwrap();
    for profile in [&mut control, &mut tenant] {
        profile.mcp_endpoint = config.mcp.protocol.public_url.clone();
        profile.native_endpoint = format!("https://localhost:{}", config.native.listen.port());
        profile.administrative_members.get_mut(&1).unwrap().endpoint =
            format!("https://localhost:{}", config.admin.listen.port());
    }
    crate::standalone::configure_test_topology(&config, storage.clone()).await;
    drop(listeners);
    let runtime = NodeRuntime::open_using_storage(
        config.clone(),
        crate::runtime::file_secret,
        storage.clone(),
    )
    .await
    .unwrap();
    let management = runtime.administration.as_ref().unwrap().clone();
    let application = runtime.tenants[0].store.clone();
    let (stop, shutdown) = watch::channel(false);
    let serving = tokio::spawn(runtime.serve(shutdown));
    let mut admin = KasumiAdminClient::connect(&control.connection(true).unwrap())
        .await
        .unwrap();
    let operator = control.bearer().unwrap();
    let client = http(&control, true);
    let endpoint = control.administrative_member().unwrap().endpoint.clone();
    let metrics = format!("{endpoint}/metrics");
    let ready = format!("{endpoint}/ready");
    let compaction = format!("{endpoint}/maintenance/compaction");
    ready_response(&client, &ready, &operator, "initial_serving").await;
    published_storage(&client, &ready, &operator).await;
    let baseline = scrape(&client, &metrics, &operator).await;
    let expected = families(&baseline);
    assert!(expected.contains("kasumi_storage_segment_bytes"));
    assert!(expected.contains("kasumi_local_group_quorum{tenant=\"tenant-a\"}"));
    assert!(expected.contains("kasumi_persistent_disk_headroom_bytes"));
    assert!(expected.contains("kasumi_admission_memory_headroom_bytes"));
    assert!(expected.contains(
        "kasumi_persistent_disk_capacity_refusals_total{check=\"persistent_filesystem_floor\"}"
    ));
    assert_floor_headroom(&baseline);
    assert_eq!(
        gauge(&baseline, "kasumi_admission_memory_used_bytes"),
        gauge(&baseline, "kasumi_process_resident_memory_bytes")
            + gauge(&baseline, "kasumi_admission_reserved_bytes")
    );

    // Exhaust request admission: every operation slot is taken, so the old
    // per-scrape workspace quote is refused. The scrape keeps its own slot.
    let admission = management.admission().clone();
    let mut held = Vec::new();
    while let Ok(reservation) = admission.reserve(1, None) {
        held.push(reservation);
        assert!(held.len() <= 4096, "operation admission never refused");
    }
    assert!(
        admission
            .reserve(crate::observability::OBSERVATION_SLOT_BYTES, None)
            .is_err()
    );
    let pressured = scrape(&client, &metrics, &operator).await;
    assert_eq!(families(&pressured), expected);
    drop(held);

    // Every read and write begin and every database call takes the node
    // opening's state (a read begin holds it while its snapshot waits for the
    // database's core lock); the observation copies the worker's published
    // status instead.
    let node = management.node_for_enrollment_test();
    let (entered, held_step) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        node.hold_maintenance_state_for_test(|| {
            entered.send(()).unwrap();
            // Never outlive a stuck observer: release on our own deadline.
            let _ = released.recv_timeout(LIVENESS);
        })
    });
    held_step.recv_timeout(LIVENESS).unwrap();
    let started = std::time::Instant::now();
    let observed = management.local_observation().await.unwrap();
    let waited = started.elapsed();
    release.send(()).unwrap();
    holder.join().unwrap();
    // The step stays held until this observation returns, or until the
    // holder's own deadline: an observation that waited for the step took
    // that long. Half of it allows for a loaded machine.
    assert!(waited < LIVENESS / 2, "observation waited {waited:?}");
    assert!(observed.storage.is_some());
    assert!(
        observed
            .groups
            .iter()
            .any(|group| group.tenant == "tenant-a" && group.store_available)
    );

    // An authorized request resets backoff and starts a cycle at the next
    // step; every scrape during it carries the same families.
    let node = management.node_for_enrollment_test();
    let before = node.storage_maintenance_status().unwrap();
    assert_eq!(
        // The tenant's token is bound to its own certificate: authenticated
        // from there, then refused as no Control credential.
        http(&tenant, true)
            .post(&compaction)
            .bearer_auth(&*tenant.bearer().unwrap())
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );
    let response = client
        .post(&compaction)
        .bearer_auth(&*operator)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "accepted": 1,
            "refused": 0,
            "databases": [{"database": "node", "accepted": true}],
        })
    );
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let status = node.storage_maintenance_status().unwrap();
            if status.cycle > before.cycle
                || status.requested
                || status.phase != kasumi_store::StorageCompactionPhase::Idle
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the request reached the node database");
    for _ in 0..20 {
        assert_eq!(
            families(&scrape(&client, &metrics, &operator).await),
            expected
        );
    }

    // A bearer whose own expiry passed is told so; others stay generic.
    let short = admin
        .create_credential(
            &operator,
            &CreateCredential {
                family_id: Uuid::new_v4(),
                principal: "administrator".into(),
                tenant: CONTROL_TENANT.into(),
                resource: control.resource.clone(),
                scopes: BTreeSet::from([Action::Admin]),
                lifetime_seconds: 2,
                // Presented over the Control profile's own connection.
                client_certificate_sha256: Some(hex::encode(
                    control.identity.load().unwrap().certificate_pin(),
                )),
                audience: Default::default(),
            },
        )
        .await
        .unwrap();
    let now = kasumi_clock::EpochClock::system()
        .unwrap()
        .now_ms()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(
        short.expires_at_ms.saturating_sub(now) + 100,
    ))
    .await;
    expired(
        client
            .get(&metrics)
            .bearer_auth(&short.token)
            .send()
            .await
            .unwrap(),
    )
    .await;
    let invalid = client
        .get(&metrics)
        .bearer_auth("not-a-token")
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status().as_u16(), 401);
    assert!(invalid.headers().get("www-authenticate").is_none());
    assert_eq!(
        invalid.text().await.unwrap(),
        "protected node observation unavailable\n"
    );

    // A closed store reports store_available 0 and ages its last figures
    // under the same families.
    let management_hold =
        tokio::time::timeout(Duration::from_secs(10), management.test_hold_management())
            .await
            .unwrap()
            .unwrap();
    application.seal();
    let closed = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let body = scrape(&client, &metrics, &operator).await;
            if body.contains("kasumi_local_group_store_available{tenant=\"tenant-a\"} 0\n") {
                return body;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(families(&closed), expected);
    assert!(
        gauge(
            &closed,
            "kasumi_local_group_figures_age_seconds{tenant=\"tenant-a\"}"
        ) >= 0.0
    );
    assert!(
        !gauge(&closed, "kasumi_local_group_documents{tenant=\"tenant-a\"}").is_nan(),
        "a closed store keeps its last figures"
    );
    drop(management_hold);
    stop.send(true).unwrap();
    serving.await.unwrap().unwrap();
}
