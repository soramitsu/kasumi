//! Protected, bounded observations on the private administrative TLS listener.
//! These are local samples, not a distributed snapshot or authorization lease.
use crate::{administration::Administration, auth::Authenticator};
use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use kasumi_engine::{EncodedResponseFence, admission::AdmissionSnapshot};
use kasumi_store::TenantStore;
use kasumi_types::{Action, AuditRetentionBudget, Error, ErrorCode, RecoveryPhase};
use serde::Serialize;
use std::{
    fmt::Write,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
};
use uuid::Uuid;

const MAX_RESPONSE_BYTES: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub(crate) enum Lifecycle {
    Starting,
    Serving,
    Draining,
    Closed,
}

#[derive(Default, Clone, Copy, Serialize)]
pub(crate) struct RequestCounts {
    pub inflight: u64,
    pub returned_ok: u64,
    pub returned_denied: u64,
    pub returned_error: u64,
    pub cancelled: u64,
}

pub(crate) const BACKUP_OPERATIONS: [&str; 5] = ["create", "verify", "status", "abort", "cleanup"];
pub(crate) struct Telemetry {
    lifecycle: AtomicU8,
    backup: Mutex<[RequestCounts; 5]>,
    #[cfg(test)]
    pub release_gate: tokio::sync::Mutex<Option<crate::rpc::AuditReleaseGate>>,
}
impl Telemetry {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            lifecycle: AtomicU8::new(Lifecycle::Starting as u8),
            backup: Mutex::new([RequestCounts::default(); 5]),
            #[cfg(test)]
            release_gate: tokio::sync::Mutex::new(None),
        })
    }
    pub(crate) fn lifecycle(&self) -> Lifecycle {
        match self.lifecycle.load(Ordering::Acquire) {
            0 => Lifecycle::Starting,
            1 => Lifecycle::Serving,
            2 => Lifecycle::Draining,
            _ => Lifecycle::Closed,
        }
    }
    pub(crate) fn set_lifecycle(&self, state: Lifecycle) {
        let previous = self.lifecycle.swap(state as u8, Ordering::AcqRel);
        if previous != state as u8 {
            tracing::info!(event = "node_lifecycle", state = ?state, "node serving state changed");
        }
    }
    pub(crate) async fn backup_request<T>(
        self: &Arc<Self>,
        operation: usize,
        future: impl std::future::Future<Output = Result<T, tonic::Status>>,
    ) -> Result<T, tonic::Status> {
        let mut guard = RequestGuard {
            telemetry: self.clone(),
            operation,
            completed: false,
        };
        {
            let mut counters = self.backup.lock().unwrap_or_else(|p| p.into_inner());
            counters[operation].inflight += 1;
        }
        let result = future.await;
        {
            let mut counters = self.backup.lock().unwrap_or_else(|p| p.into_inner());
            let counts = &mut counters[operation];
            counts.inflight -= 1;
            let value = match &result {
                Ok(_) => &mut counts.returned_ok,
                Err(error)
                    if matches!(
                        error.code(),
                        tonic::Code::Unauthenticated | tonic::Code::PermissionDenied
                    ) =>
                {
                    &mut counts.returned_denied
                }
                Err(_) => &mut counts.returned_error,
            };
            *value = value.saturating_add(1);
            guard.completed = true;
        }
        result
    }
}
struct RequestGuard {
    telemetry: Arc<Telemetry>,
    operation: usize,
    completed: bool,
}
impl Drop for RequestGuard {
    fn drop(&mut self) {
        if !self.completed {
            let mut counters = self
                .telemetry
                .backup
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let counts = &mut counters[self.operation];
            counts.inflight -= 1;
            counts.cancelled = counts.cancelled.saturating_add(1);
        }
    }
}

#[derive(Serialize)]
pub(crate) struct RetentionObservation {
    pub next_sequence: u64,
    pub pruned_before: u64,
    pub hot_bytes: u64,
    pub archive_bytes: u64,
    pub archive_segments: u64,
    pub draining: bool,
    pub archive_backlog_bytes: u64,
    pub hot_budget_bytes: u64,
    pub archive_budget_bytes: u64,
}
/// Bytes above the drain target only when archive maintenance is due.
pub(crate) fn archive_backlog_bytes(
    hot_bytes: u64,
    budget: &AuditRetentionBudget,
    draining: bool,
    eligible: bool,
) -> u64 {
    if eligible && (draining || hot_bytes >= budget.starts_at()) {
        hot_bytes.saturating_sub(budget.drains_to())
    } else {
        0
    }
}
#[derive(Serialize)]
pub(crate) struct CapacityObservation {
    pub documents: u64,
    pub logical_bytes: u64,
    pub logical_budget_bytes: u64,
    pub mutation_receipts: u64,
    pub mutation_receipt_bytes: u64,
    pub mutation_receipt_budget_bytes: u64,
    pub snapshot_disk_budget_bytes: u64,
    pub permanent_staged_bytes: u64,
    pub reserved_staged_terminal_bytes: u64,
    pub permanent_staged_budget_bytes: u64,
    pub schema_activation_bytes: u64,
    pub schema_activation_budget_bytes: u64,
    pub retirement_bytes: u64,
    pub retirement_budget_bytes: u64,
}
/// One local group's retained `.kvseg`/`.kvdir` files and its persisted
/// compaction cycle. File figures come from the store's last completed census
/// and are `None` until one completes in the current process lifetime. The
/// `_total` counters are process-lifetime counts of the open store.
#[derive(Serialize)]
pub(crate) struct StorageObservation {
    pub measured: bool,
    pub segment_files: Option<u64>,
    pub segment_bytes: Option<u64>,
    pub arena_files: Option<u64>,
    pub arena_bytes: Option<u64>,
    pub garbage_files: u64,
    pub compaction_phase: &'static str,
    pub compaction_cycle: u64,
    pub compaction_baseline_bytes: u64,
    pub compaction_baseline_files: u64,
    pub compaction_trigger_bytes: u64,
    pub compaction_trigger_files: u64,
    pub snapshot_retained_files: u64,
    pub snapshot_retained_bytes: u64,
    pub reclaimed_files_total: u64,
    pub reclaimed_bytes_total: u64,
    pub relocated_bytes_total: u64,
    /// Of the evacuation this process last selected for: old segments with
    /// live values, those kept in place, and their estimated garbage.
    pub evacuation_surveyed_segments: u64,
    pub evacuation_kept_segments: u64,
    pub evacuation_kept_garbage_bytes: u64,
    /// Evacuations that kept every old segment, unsurveyed.
    pub evacuation_survey_fallbacks_total: u64,
    pub reclaim_invalidations_total: u64,
    pub capacity_deferrals_total: u64,
    pub rejected_deferrals_total: u64,
    /// `capacity` or `rejected` while the last maintenance step deferred.
    pub last_deferral: Option<&'static str>,
}
impl From<&kasumi_store::StorageMaintenanceStatus> for StorageObservation {
    fn from(status: &kasumi_store::StorageMaintenanceStatus) -> Self {
        let measured = |value| status.measured.then_some(value);
        Self {
            measured: status.measured,
            segment_files: measured(status.segment_files),
            segment_bytes: measured(status.segment_bytes),
            arena_files: measured(status.arena_files),
            arena_bytes: measured(status.arena_bytes),
            garbage_files: status.garbage_files,
            compaction_phase: status.phase.as_str(),
            compaction_cycle: status.cycle,
            compaction_baseline_bytes: status.baseline_bytes,
            compaction_baseline_files: status.baseline_files,
            compaction_trigger_bytes: status.trigger_bytes,
            compaction_trigger_files: status.trigger_files,
            snapshot_retained_files: status.snapshot_retained_files,
            snapshot_retained_bytes: status.snapshot_retained_bytes,
            reclaimed_files_total: status.reclaimed_files_total,
            reclaimed_bytes_total: status.reclaimed_bytes_total,
            relocated_bytes_total: status.relocated_bytes_total,
            evacuation_surveyed_segments: status.evacuation_surveyed_segments,
            evacuation_kept_segments: status.evacuation_kept_segments,
            evacuation_kept_garbage_bytes: status.evacuation_kept_garbage_bytes,
            evacuation_survey_fallbacks_total: status.evacuation_survey_fallbacks_total,
            reclaim_invalidations_total: status.reclaim_invalidations_total,
            capacity_deferrals_total: status.capacity_deferrals_total,
            rejected_deferrals_total: status.rejected_deferrals_total,
            last_deferral: status.last_deferral.map(|deferral| match deferral {
                kasumi_store::MaintenanceDeferral::Capacity => "capacity",
                kasumi_store::MaintenanceDeferral::Rejected(_) => "rejected",
            }),
        }
    }
}
#[derive(Serialize)]
pub(crate) struct GroupObservation {
    pub tenant: String,
    pub store_available: bool,
    pub routed: bool,
    pub quorum: Option<bool>,
    pub authority_required: bool,
    pub authority_remaining_seconds: Option<f64>,
    pub retention: Option<RetentionObservation>,
    pub audit_maintenance: Option<kasumi_engine::AuditMaintenanceStatus>,
    pub capacity: Option<CapacityObservation>,
    pub storage: Option<StorageObservation>,
}
pub(crate) struct LocalObservation {
    pub admission: AdmissionSnapshot,
    pub persistent_disk: kasumi_store::NodeDiskSnapshot,
    pub scratch_disk: kasumi_store::ScratchDiskSnapshot,
    pub coverage: crate::readiness::Status,
    pub coverage_token: Option<crate::readiness::Token>,
    pub groups: Vec<GroupObservation>,
    pub stores: Vec<Arc<TenantStore>>,
    pub standalone_recovery_pending: Option<bool>,
}
#[derive(Serialize)]
struct ServiceAuditObservation {
    retention: RetentionObservation,
    persistence_failed: bool,
    maintenance_failures: u64,
}
#[derive(Serialize)]
struct Observation {
    lifecycle: Lifecycle,
    ready: bool,
    admission: AdmissionSnapshot,
    persistent_disk: kasumi_store::NodeDiskSnapshot,
    scratch_disk: kasumi_store::ScratchDiskSnapshot,
    readiness_coverage: crate::readiness::Status,
    groups: Vec<GroupObservation>,
    service_audit: ServiceAuditObservation,
    standalone_recovery_pending: Option<bool>,
    credential_expires_at_ms: Option<u64>,
    backup_requests: std::collections::BTreeMap<&'static str, RequestCounts>,
}

/// One durable Control operation, deliberately excluding request and dispatch inputs.
#[derive(Serialize)]
struct RecoveryStatusObservation {
    operation_id: Uuid,
    phase: RecoveryPhase,
    updated_revision: u64,
    phase_pending: bool,
    terminal: bool,
}

#[derive(Clone)]
struct Service {
    auth: Arc<Authenticator>,
    management: Arc<Administration>,
    telemetry: Arc<Telemetry>,
}
pub(crate) fn router(
    auth: Arc<Authenticator>,
    management: Arc<Administration>,
    telemetry: Arc<Telemetry>,
) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/recovery/{operation_id}", get(recovery_status))
        .with_state(Service {
            auth,
            management,
            telemetry,
        })
}
#[derive(Clone, Copy)]
enum Endpoint {
    Health,
    Ready,
    Metrics,
}
async fn health(State(service): State<Service>, request: axum::extract::Request) -> Response {
    service.response(request, Endpoint::Health).await
}
async fn ready(State(service): State<Service>, request: axum::extract::Request) -> Response {
    service.response(request, Endpoint::Ready).await
}
async fn metrics(State(service): State<Service>, request: axum::extract::Request) -> Response {
    service.response(request, Endpoint::Metrics).await
}
async fn recovery_status(
    State(service): State<Service>,
    request: axum::extract::Request,
) -> Response {
    match service.observe_recovery(request).await {
        Ok(response) => response,
        Err(error) => failure_response(error, true),
    }
}

fn error(code: ErrorCode) -> Error {
    Error::new(code, "protected node observation unavailable")
}
fn storage_error(_: anyhow::Error) -> Error {
    error(ErrorCode::Unavailable)
}
fn failure_response(error: Error, recovery_status: bool) -> Response {
    let status = match error.code {
        ErrorCode::Unauthorized => StatusCode::UNAUTHORIZED,
        ErrorCode::Forbidden => StatusCode::FORBIDDEN,
        ErrorCode::InvalidArgument if recovery_status => StatusCode::BAD_REQUEST,
        ErrorCode::NotFound if recovery_status => StatusCode::NOT_FOUND,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    };
    let mut response = (status, "protected node observation unavailable\n").into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        "no-store".parse().unwrap(),
    );
    response
}
fn bearer(headers: &HeaderMap) -> &str {
    let mut values = headers.get_all(axum::http::header::AUTHORIZATION).iter();
    let first = values.next().and_then(|v| v.to_str().ok()).unwrap_or("");
    if values.next().is_some() { "" } else { first }
}
struct Fence<'a> {
    control: kasumi_engine::ResponseFence<'a>,
    audit: Arc<kasumi_engine::SecurityAudit>,
    stores: Vec<Arc<TenantStore>>,
    telemetry: Arc<Telemetry>,
    lifecycle: Lifecycle,
    disk_was_ready: bool,
    management: Arc<Administration>,
    coverage_epoch: crate::readiness::Epoch,
    coverage_token: Option<crate::readiness::Token>,
    _workspace: kasumi_engine::admission::Reservation,
}
/// The exact status route needs no all-group readiness sample. Retain the
/// original Control response and audit-store owners through final encoding.
struct RecoveryFence<'a> {
    control: kasumi_engine::ResponseFence<'a>,
    audit: Arc<kasumi_engine::SecurityAudit>,
    telemetry: Arc<Telemetry>,
    _workspace: kasumi_engine::admission::Reservation,
}
impl EncodedResponseFence for RecoveryFence<'_> {
    fn check(&self) -> kasumi_types::Result<()> {
        if self.telemetry.lifecycle() != Lifecycle::Serving {
            return Err(error(ErrorCode::Unavailable));
        }
        self.audit.store().check_access().map_err(storage_error)?;
        self.control.check()
    }
}
impl EncodedResponseFence for Fence<'_> {
    fn check(&self) -> kasumi_types::Result<()> {
        if self.telemetry.lifecycle() != self.lifecycle {
            return Err(error(ErrorCode::Unavailable));
        }
        if self.disk_was_ready
            && !persistent_ready(&self.audit.store().persistent_disk().snapshot())
        {
            return Err(error(ErrorCode::Unavailable));
        }
        self.audit.store().check_access().map_err(storage_error)?;
        for store in &self.stores {
            store.check_access().map_err(storage_error)?;
        }
        self.control.check()?;
        let epoch = self.management.readiness_epoch().map_err(storage_error)?;
        if epoch != self.coverage_epoch
            || self.coverage_token.is_some_and(|token| {
                !self
                    .management
                    .readiness
                    .check(token, epoch, tokio::time::Instant::now())
            })
        {
            return Err(error(ErrorCode::Unavailable));
        }
        Ok(())
    }
}
fn persistent_ready(disk: &kasumi_store::NodeDiskSnapshot) -> bool {
    disk.phase == kasumi_store::NodeDiskPhase::Open
        && disk.filesystem_admission_ready
        && disk
            .filesystem_min_free_bytes
            .checked_add(disk.filesystem_pending_bytes)
            .zip(disk.filesystem_available_bytes)
            .is_some_and(|(required, available)| available >= required)
}

impl Service {
    async fn response(&self, request: axum::extract::Request, endpoint: Endpoint) -> Response {
        match self.observe(request, endpoint).await {
            Ok(response) => response,
            Err(error) => failure_response(error, false),
        }
    }
    /// Keep the same mTLS, bearer, Control identity and quorum authorization
    /// boundary for aggregate observations and exact recovery observations.
    async fn authorized_control(
        &self,
        request: axum::extract::Request,
    ) -> kasumi_types::Result<(kasumi_types::RequestContext, Arc<kasumi_engine::Database>)> {
        let authenticated_peer = request
            .extensions()
            .get::<crate::tls::AuthenticatedTlsPeer>()
            .is_some_and(|peer| peer.certificate_pin().is_some());
        let bearer = bearer(request.headers()).to_owned();
        drop(request);
        if !authenticated_peer {
            self.auth.anonymous_denial().await;
            return Err(error(ErrorCode::Unauthorized));
        }
        let context = self.auth.authenticate(&bearer).await?;
        self.auth
            .audit_result(
                &context,
                if context.tenant == crate::runtime::CONTROL_TENANT {
                    Ok(())
                } else {
                    Err(error(ErrorCode::Forbidden))
                },
            )
            .await?;
        let database = self
            .auth
            .audit_result(
                &context,
                self.management.authorized_database(&context).await,
            )
            .await?;
        Ok((context, database))
    }
    async fn observe_recovery(
        &self,
        request: axum::extract::Request,
    ) -> kasumi_types::Result<Response> {
        let path = request.uri().path().to_owned();
        let (context, database) = self.authorized_control(request).await?;
        // URI validation happens only after the protected authorization boundary.
        // The fixed-length UUID prevents unbounded parsing or path-derived output.
        let operation = path
            .as_str()
            .strip_prefix("/recovery/")
            .filter(|value| value.len() == 36)
            .and_then(|value| Uuid::parse_str(value).ok())
            .filter(|value| !value.is_nil())
            .ok_or_else(|| error(ErrorCode::InvalidArgument))?;
        let control = self
            .auth
            .audit_result(&context, database.response_fence(&context))
            .await?;
        let workspace = self
            .auth
            .audit_result(&context, self.management.security_audit_workspace())
            .await?;
        if self.telemetry.lifecycle() != Lifecycle::Serving {
            return Err(error(ErrorCode::Unavailable));
        }
        // This call performs the point-addressed current-quorum read, audit, and
        // first release check; it owns its bounded record reservation until return.
        let proof = self
            .auth
            .audit_result(
                &context,
                database.recovery_status(context.clone(), operation).await,
            )
            .await?;
        let record = proof.record();
        let status = RecoveryStatusObservation {
            operation_id: operation,
            phase: record.phase,
            updated_revision: record.updated_revision,
            phase_pending: record.pending_phase.is_some(),
            terminal: record.phase.terminal(),
        };
        let body = serde_json::to_string(&status).map_err(|_| error(ErrorCode::Unavailable))?;
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(error(ErrorCode::ResourceExhausted));
        }
        let response = (
            StatusCode::OK,
            [
                (axum::http::header::CONTENT_TYPE, "application/json"),
                (axum::http::header::CACHE_CONTROL, "no-store"),
            ],
            body,
        )
            .into_response();
        #[cfg(test)]
        let gate = self.telemetry.release_gate.lock().await.take();
        #[cfg(test)]
        if let Some(gate) = gate {
            gate.entered.notify_one();
            gate.release.notified().await;
        }
        // Recheck the original recovery proof after encoding or a held response.
        self.auth
            .audit_result(&context, proof.release().await)
            .await?;
        self.auth
            .audit_result(
                &context,
                database.engine().authorize(&context, None, Action::Admin),
            )
            .await?;
        crate::api::release_response(
            &self.auth,
            &context,
            RecoveryFence {
                control,
                audit: self.management.security_audit().clone(),
                telemetry: self.telemetry.clone(),
                _workspace: workspace,
            },
            response,
            false,
        )
        .await
    }
    async fn observe(
        &self,
        request: axum::extract::Request,
        endpoint: Endpoint,
    ) -> kasumi_types::Result<Response> {
        let (context, database) = self.authorized_control(request).await?;
        let control = self
            .auth
            .audit_result(&context, database.response_fence(&context))
            .await?;
        let workspace = self
            .auth
            .audit_result(&context, self.management.security_audit_workspace())
            .await?;
        let lifecycle = self.telemetry.lifecycle();
        let observed = self
            .auth
            .audit_result(
                &context,
                self.management
                    .local_observation()
                    .await
                    .map_err(storage_error),
            )
            .await?;
        let audit = self.management.security_audit().clone();
        let service_audit = self
            .auth
            .audit_result(&context, audit.status().map_err(storage_error))
            .await?;
        let ready = lifecycle == Lifecycle::Serving
            && observed.coverage.ready()
            && observed.coverage_token.is_some()
            && persistent_ready(&observed.persistent_disk)
            && observed.admission.sample_usable
            && !observed.admission.pressured
            && !service_audit.persistence_failed
            && observed.standalone_recovery_pending != Some(true);
        let coverage_epoch = observed.coverage.membership_epoch;
        let observation = Observation {
            lifecycle,
            ready,
            admission: observed.admission,
            persistent_disk: observed.persistent_disk,
            scratch_disk: observed.scratch_disk,
            readiness_coverage: observed.coverage,
            groups: observed.groups,
            service_audit: ServiceAuditObservation {
                retention: RetentionObservation {
                    next_sequence: service_audit.position.next_sequence,
                    pruned_before: service_audit.position.pruned_before,
                    hot_bytes: service_audit.position.hot_bytes,
                    archive_bytes: service_audit.archived_bytes,
                    archive_segments: service_audit.archive_segments,
                    draining: service_audit.draining,
                    archive_backlog_bytes: archive_backlog_bytes(
                        service_audit.position.hot_bytes,
                        &service_audit.budget,
                        service_audit.draining,
                        true,
                    ),
                    hot_budget_bytes: service_audit.budget.hot_bytes,
                    archive_budget_bytes: service_audit.budget.archive_bytes,
                },
                persistence_failed: service_audit.persistence_failed,
                maintenance_failures: service_audit.maintenance_failures,
            },
            standalone_recovery_pending: observed.standalone_recovery_pending,
            credential_expires_at_ms: context.authorization.expires_at_ms(),
            backup_requests: BACKUP_OPERATIONS
                .into_iter()
                .zip(
                    *self
                        .telemetry
                        .backup
                        .lock()
                        .unwrap_or_else(|p| p.into_inner()),
                )
                .collect(),
        };
        let body = match endpoint {
            Endpoint::Metrics => observation.prometheus(),
            _ => serde_json::to_string(&observation).map_err(|_| error(ErrorCode::Unavailable))?,
        };
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(error(ErrorCode::ResourceExhausted));
        }
        let code = match endpoint {
            Endpoint::Ready if !ready => StatusCode::SERVICE_UNAVAILABLE,
            Endpoint::Health if lifecycle != Lifecycle::Serving => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::OK,
        };
        let response = (
            code,
            [
                (
                    axum::http::header::CONTENT_TYPE,
                    if matches!(endpoint, Endpoint::Metrics) {
                        "text/plain; version=0.0.4; charset=utf-8"
                    } else {
                        "application/json"
                    },
                ),
                (axum::http::header::CACHE_CONTROL, "no-store"),
            ],
            body,
        )
            .into_response();
        #[cfg(test)]
        let gate = self.telemetry.release_gate.lock().await.take();
        #[cfg(test)]
        if let Some(gate) = gate {
            gate.entered.notify_one();
            gate.release.notified().await;
        }
        self.auth
            .audit_result(
                &context,
                database.engine().authorize(&context, None, Action::Admin),
            )
            .await?;
        crate::api::release_response(
            &self.auth,
            &context,
            Fence {
                control,
                audit,
                stores: observed.stores,
                telemetry: self.telemetry.clone(),
                lifecycle,
                disk_was_ready: ready,
                management: self.management.clone(),
                coverage_epoch,
                coverage_token: observed.coverage_token,
                _workspace: workspace,
            },
            response,
            false,
        )
        .await
    }
}

impl Observation {
    fn prometheus(&self) -> String {
        let mut out = String::new();
        macro_rules! gauge {
            ($name:literal, $value:expr) => {
                writeln!(
                    out,
                    "# TYPE kasumi_{} gauge\nkasumi_{} {}",
                    $name, $name, $value
                )
                .unwrap();
            };
        }
        gauge!("ready", u8::from(self.ready));
        for (label, state) in [
            ("starting", Lifecycle::Starting),
            ("serving", Lifecycle::Serving),
            ("draining", Lifecycle::Draining),
            ("closed", Lifecycle::Closed),
        ] {
            writeln!(
                out,
                "kasumi_lifecycle{{state=\"{label}\"}} {}",
                u8::from(self.lifecycle == state)
            )
            .unwrap();
        }
        gauge!(
            "readiness_coverage_complete",
            u8::from(self.readiness_coverage.complete)
        );
        gauge!(
            "readiness_coverage_fresh",
            u8::from(self.readiness_coverage.fresh)
        );
        if let Some(expected) = self.readiness_coverage.expected_groups {
            gauge!("readiness_groups_expected", expected);
        }
        gauge!(
            "readiness_groups_examined",
            self.readiness_coverage.examined_groups
        );
        gauge!(
            "readiness_groups_healthy",
            self.readiness_coverage.healthy_groups
        );
        gauge!(
            "local_group_detail_limit",
            self.readiness_coverage.detail_limit
        );
        gauge!("local_group_details", self.groups.len());
        if let Some(age) = self.readiness_coverage.oldest_probe_age_seconds {
            gauge!("readiness_oldest_probe_age_seconds", age);
        }
        gauge!(
            "admission_sample_usable",
            u8::from(self.admission.sample_usable)
        );
        gauge!(
            "persistent_disk_admission_ready",
            u8::from(persistent_ready(&self.persistent_disk))
        );
        gauge!("persistent_disk_max_bytes", self.persistent_disk.max_bytes);
        gauge!(
            "persistent_disk_maintenance_reserve_bytes",
            self.persistent_disk.maintenance_reserve_bytes
        );
        gauge!(
            "persistent_disk_charged_bytes",
            self.persistent_disk.charged_bytes
        );
        gauge!(
            "persistent_disk_pending_bytes",
            self.persistent_disk.pending_bytes
        );
        gauge!(
            "persistent_disk_files",
            self.persistent_disk.persistent_files
        );
        gauge!(
            "persistent_disk_open_files",
            self.persistent_disk.open_files
        );
        gauge!(
            "persistent_disk_filesystem_pending_bytes",
            self.persistent_disk.filesystem_pending_bytes
        );
        gauge!(
            "persistent_disk_filesystem_min_free_bytes",
            self.persistent_disk.filesystem_min_free_bytes
        );
        if let Some(available) = self.persistent_disk.filesystem_available_bytes {
            gauge!("persistent_disk_filesystem_available_bytes", available);
        }
        if let Some(total) = self.persistent_disk.filesystem_total_bytes {
            gauge!("persistent_disk_filesystem_total_bytes", total);
        }
        if let Some(used) = self.persistent_disk.filesystem_used_bytes {
            gauge!("persistent_disk_filesystem_used_bytes", used);
        }
        gauge!("scratch_disk_max_bytes", self.scratch_disk.max_bytes);
        gauge!(
            "scratch_disk_min_free_bytes",
            self.scratch_disk.min_free_bytes
        );
        gauge!(
            "scratch_disk_native_cache_bytes",
            self.scratch_disk.native_cache_bytes
        );
        gauge!(
            "scratch_disk_charged_bytes",
            self.scratch_disk.charged_bytes
        );
        gauge!("scratch_disk_live_files", self.scratch_disk.live_files);
        gauge!(
            "scratch_disk_filesystem_pending_bytes",
            self.scratch_disk.filesystem_pending_bytes
        );
        if let Some(available) = self.scratch_disk.filesystem_available_bytes {
            gauge!("scratch_disk_filesystem_available_bytes", available);
        }
        if let Some(total) = self.scratch_disk.filesystem_total_bytes {
            gauge!("scratch_disk_filesystem_total_bytes", total);
        }
        if let Some(used) = self.scratch_disk.filesystem_used_bytes {
            gauge!("scratch_disk_filesystem_used_bytes", used);
        }
        gauge!("admission_reserved_bytes", self.admission.reserved_bytes);
        gauge!(
            "admission_inflight_operations",
            self.admission.inflight_operations
        );
        gauge!(
            "admission_high_water_bytes",
            self.admission.high_water_bytes
        );
        gauge!("admission_low_water_bytes", self.admission.low_water_bytes);
        if self.admission.sample_usable {
            gauge!(
                "process_resident_memory_bytes",
                self.admission.resident_bytes
            );
            gauge!("admission_pressured", u8::from(self.admission.pressured));
        }
        if let Some(expiry) = self.credential_expires_at_ms {
            gauge!(
                "scrape_credential_expires_timestamp_seconds",
                expiry as f64 / 1000.0
            );
        }
        if let Some(pending) = self.standalone_recovery_pending {
            gauge!("standalone_recovery_pending", u8::from(pending));
        }
        let audit = &self.service_audit.retention;
        gauge!("service_audit_hot_bytes", audit.hot_bytes);
        gauge!("service_audit_hot_budget_bytes", audit.hot_budget_bytes);
        gauge!(
            "service_audit_archive_budget_bytes",
            audit.archive_budget_bytes
        );
        gauge!("service_audit_archive_bytes", audit.archive_bytes);
        gauge!("service_audit_archive_segments", audit.archive_segments);
        gauge!("service_audit_next_sequence", audit.next_sequence);
        gauge!("service_audit_pruned_before", audit.pruned_before);
        gauge!("service_audit_draining", u8::from(audit.draining));
        gauge!(
            "service_audit_archive_backlog_bytes",
            audit.archive_backlog_bytes
        );
        gauge!(
            "service_audit_hot_bytes_above_drain_target",
            audit.hot_bytes.saturating_sub(audit.hot_budget_bytes / 2)
        );
        gauge!(
            "service_audit_persistence_failed",
            u8::from(self.service_audit.persistence_failed)
        );
        writeln!(out, "# TYPE kasumi_service_audit_maintenance_failures_total counter\nkasumi_service_audit_maintenance_failures_total {}", self.service_audit.maintenance_failures).unwrap();
        writeln!(out, "# TYPE kasumi_local_group_audit_maintenance_failures_total counter\n# TYPE kasumi_local_group_audit_maintenance_committed_segments_total counter").unwrap();
        writeln!(
            out,
            "# TYPE kasumi_local_group_storage_reclaimed_files_total counter\n\
             # TYPE kasumi_local_group_storage_reclaimed_bytes_total counter\n\
             # TYPE kasumi_local_group_storage_relocated_bytes_total counter\n\
             # TYPE kasumi_local_group_storage_evacuation_survey_fallbacks_total counter\n\
             # TYPE kasumi_local_group_storage_reclaim_invalidations_total counter\n\
             # TYPE kasumi_local_group_storage_maintenance_deferrals_total counter"
        )
        .unwrap();
        for group in &self.groups {
            let tenant = label(&group.tenant);
            macro_rules! group_gauge {
                ($name:literal, $value:expr) => {
                    writeln!(
                        out,
                        "kasumi_local_group_{}{{tenant=\"{}\"}} {}",
                        $name, tenant, $value
                    )
                    .unwrap();
                };
            }
            group_gauge!("store_available", u8::from(group.store_available));
            group_gauge!("routed", u8::from(group.routed));
            group_gauge!("authority_required", u8::from(group.authority_required));
            if let Some(quorum) = group.quorum {
                group_gauge!("quorum", u8::from(quorum));
            }
            if let Some(remaining) = group.authority_remaining_seconds {
                group_gauge!("authority_remaining_seconds", remaining);
            }
            if let Some(retention) = &group.retention {
                group_gauge!("audit_hot_bytes", retention.hot_bytes);
                group_gauge!("audit_archive_bytes", retention.archive_bytes);
                group_gauge!("audit_archive_segments", retention.archive_segments);
                group_gauge!("audit_hot_budget_bytes", retention.hot_budget_bytes);
                group_gauge!("audit_archive_budget_bytes", retention.archive_budget_bytes);
                group_gauge!("audit_next_sequence", retention.next_sequence);
                group_gauge!("audit_pruned_before", retention.pruned_before);
                group_gauge!("audit_draining", u8::from(retention.draining));
                group_gauge!(
                    "audit_archive_backlog_bytes",
                    retention.archive_backlog_bytes
                );
                group_gauge!(
                    "audit_hot_bytes_above_drain_target",
                    retention
                        .hot_bytes
                        .saturating_sub(retention.hot_budget_bytes / 2)
                );
            }
            if let Some(maintenance) = &group.audit_maintenance {
                writeln!(
                    out,
                    "kasumi_local_group_audit_maintenance_failures_total{{tenant=\"{tenant}\"}} {}",
                    maintenance.failures
                )
                .unwrap();
                writeln!(out, "kasumi_local_group_audit_maintenance_committed_segments_total{{tenant=\"{tenant}\"}} {}", maintenance.committed_segments).unwrap();
            }
            if let Some(capacity) = &group.capacity {
                group_gauge!("documents", capacity.documents);
                group_gauge!("logical_bytes", capacity.logical_bytes);
                group_gauge!("mutation_receipts", capacity.mutation_receipts);
                group_gauge!("mutation_receipt_bytes", capacity.mutation_receipt_bytes);
                group_gauge!("mutation_receipt_budget_bytes", capacity.mutation_receipt_budget_bytes);
                group_gauge!("logical_budget_bytes", capacity.logical_budget_bytes);
                group_gauge!(
                    "snapshot_disk_budget_bytes",
                    capacity.snapshot_disk_budget_bytes
                );
                group_gauge!("permanent_staged_bytes", capacity.permanent_staged_bytes);
                group_gauge!(
                    "reserved_staged_terminal_bytes",
                    capacity.reserved_staged_terminal_bytes
                );
                group_gauge!(
                    "permanent_staged_budget_bytes",
                    capacity.permanent_staged_budget_bytes
                );
                group_gauge!("schema_activation_bytes", capacity.schema_activation_bytes);
                group_gauge!(
                    "schema_activation_budget_bytes",
                    capacity.schema_activation_budget_bytes
                );
                group_gauge!("retirement_bytes", capacity.retirement_bytes);
                group_gauge!("retirement_budget_bytes", capacity.retirement_budget_bytes);
            }
            if let Some(storage) = &group.storage {
                group_gauge!("storage_measured", u8::from(storage.measured));
                if let Some(files) = storage.segment_files {
                    group_gauge!("storage_segment_files", files);
                }
                if let Some(bytes) = storage.segment_bytes {
                    group_gauge!("storage_segment_bytes", bytes);
                }
                if let Some(files) = storage.arena_files {
                    group_gauge!("storage_arena_files", files);
                }
                if let Some(bytes) = storage.arena_bytes {
                    group_gauge!("storage_arena_bytes", bytes);
                }
                group_gauge!("storage_garbage_files", storage.garbage_files);
                for phase in ["idle", "evacuating", "reclaiming", "packing"] {
                    writeln!(
                        out,
                        "kasumi_local_group_storage_compaction_phase{{tenant=\"{tenant}\",phase=\"{phase}\"}} {}",
                        u8::from(storage.compaction_phase == phase)
                    )
                    .unwrap();
                }
                group_gauge!("storage_compaction_cycle", storage.compaction_cycle);
                group_gauge!(
                    "storage_compaction_baseline_bytes",
                    storage.compaction_baseline_bytes
                );
                group_gauge!(
                    "storage_compaction_trigger_bytes",
                    storage.compaction_trigger_bytes
                );
                group_gauge!(
                    "storage_snapshot_retained_bytes",
                    storage.snapshot_retained_bytes
                );
                group_gauge!(
                    "storage_evacuation_surveyed_segments",
                    storage.evacuation_surveyed_segments
                );
                group_gauge!(
                    "storage_evacuation_kept_segments",
                    storage.evacuation_kept_segments
                );
                group_gauge!(
                    "storage_evacuation_kept_garbage_bytes",
                    storage.evacuation_kept_garbage_bytes
                );
                for (name, value) in [
                    ("reclaimed_files_total", storage.reclaimed_files_total),
                    ("reclaimed_bytes_total", storage.reclaimed_bytes_total),
                    ("relocated_bytes_total", storage.relocated_bytes_total),
                    (
                        "evacuation_survey_fallbacks_total",
                        storage.evacuation_survey_fallbacks_total,
                    ),
                    (
                        "reclaim_invalidations_total",
                        storage.reclaim_invalidations_total,
                    ),
                ] {
                    writeln!(
                        out,
                        "kasumi_local_group_storage_{name}{{tenant=\"{tenant}\"}} {value}"
                    )
                    .unwrap();
                }
                for (class, value) in [
                    ("capacity", storage.capacity_deferrals_total),
                    ("rejected", storage.rejected_deferrals_total),
                ] {
                    writeln!(
                        out,
                        "kasumi_local_group_storage_maintenance_deferrals_total{{tenant=\"{tenant}\",class=\"{class}\"}} {value}"
                    )
                    .unwrap();
                }
            }
        }
        writeln!(out, "# TYPE kasumi_backup_requests_total counter\n# TYPE kasumi_backup_requests_inflight gauge").unwrap();
        for (operation, counts) in &self.backup_requests {
            writeln!(
                out,
                "kasumi_backup_requests_inflight{{operation=\"{operation}\"}} {}",
                counts.inflight
            )
            .unwrap();
            for (outcome, count) in [
                ("returned_ok", counts.returned_ok),
                ("returned_denied", counts.returned_denied),
                ("returned_error", counts.returned_error),
                ("cancelled", counts.cancelled),
            ] {
                writeln!(out, "kasumi_backup_requests_total{{operation=\"{operation}\",outcome=\"{outcome}\"}} {count}").unwrap();
            }
        }
        out
    }
}
fn label(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_backlog_follows_start_drain_and_eligibility_boundaries() {
        let budget = AuditRetentionBudget::default();
        let start = budget.starts_at();
        let target = budget.drains_to();
        assert_eq!(archive_backlog_bytes(start - 1, &budget, false, true), 0);
        assert_eq!(
            archive_backlog_bytes(start, &budget, false, true),
            start - target
        );
        assert_eq!(
            archive_backlog_bytes(start - 1, &budget, true, true),
            start - 1 - target
        );
        assert_eq!(archive_backlog_bytes(target, &budget, true, true), 0);
        assert_eq!(archive_backlog_bytes(start, &budget, false, false), 0);
    }

    #[tokio::test]
    async fn cancelled_backup_request_releases_inflight_without_claiming_an_abort() {
        let telemetry = Telemetry::new();
        let another_installation = Telemetry::new();
        let counter = telemetry.clone();
        let (entered, waiting) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            counter
                .backup_request(0, async {
                    let _ = entered.send(());
                    std::future::pending::<Result<(), tonic::Status>>().await
                })
                .await
        });
        waiting.await.unwrap();
        assert_eq!(telemetry.backup.lock().unwrap()[0].inflight, 1);
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        let counts = telemetry.backup.lock().unwrap()[0];
        assert_eq!(counts.inflight, 0);
        assert_eq!(counts.cancelled, 1);
        assert_eq!(
            counts.returned_ok + counts.returned_denied + counts.returned_error,
            0
        );
        assert_eq!(another_installation.backup.lock().unwrap()[0].cancelled, 0);
        assert_eq!(label("a\\b\"c\nd"), "a\\\\b\\\"c\\nd");
    }
}
