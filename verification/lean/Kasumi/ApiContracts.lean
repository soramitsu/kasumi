import Kasumi.AdminExchange
import Kasumi.AdminRead
import Kasumi.AdminWrite
import Kasumi.AuditApi
import Kasumi.AuthorityApi
import Kasumi.AuthorityLease
import Kasumi.BackupApi
import Kasumi.BatchWriteApi
import Kasumi.CapacityApi
import Kasumi.Collections
import Kasumi.ControlSignerApi
import Kasumi.CredentialsApi
import Kasumi.CustodyApi
import Kasumi.Get
import Kasumi.HistoryApi
import Kasumi.LifecycleApi
import Kasumi.ManagementApi
import Kasumi.Mcp
import Kasumi.MutationExchange
import Kasumi.Native
import Kasumi.PrivateAdminApi
import Kasumi.QueryApi
import Kasumi.ReceiptApi
import Kasumi.RecoveryApi
import Kasumi.SchemaHistoryApi
import Kasumi.SdkReadExchange
import Kasumi.SdkReceiptExchange
import Kasumi.SnapshotApi
import Kasumi.SnapshotReadApi
import Kasumi.StagedApi
import Kasumi.StagedFinalize
import Kasumi.TargetApi

/-! An index of command-specific results. The declarations have different
contracts and assumptions. Membership proves coverage of the index only.
Audit.lean checks that each referenced declaration is a kernel-checked theorem. -/
namespace Kasumi.ApiContracts

abbrev Method := Native.Service × String
def native : List (Method × Lean.Name) := [
  ((.Admin, "abort_backup_session"), ``Kasumi.BackupApi.abort_submits_only_for_unpublished),
  ((.Admin, "abort_key_retirement"), ``Kasumi.PrivateAdminApi.Retirement.abort_replays_retained_decision),
  ((.Admin, "abort_retirement"), ``Kasumi.CustodyApi.abort_wins_if_first),
  ((.Admin, "activate_schema"), ``Kasumi.SchemaHistoryApi.deterministic_rollback),
  ((.Admin, "archive_history"), ``Kasumi.SchemaHistoryApi.Archive.prefix_relocated),
  ((.Admin, "backup_session_status"), ``Kasumi.BackupApi.status_from_control),
  ((.Admin, "cleanup_backup_session"), ``Kasumi.BackupApi.cleanup_receipt),
  ((.Admin, "confirm_backup_source"), ``Kasumi.PrivateAdminApi.source_access_requires_single_read),
  ((.Admin, "control_signer_maintenance"), ``Kasumi.ControlSignerApi.activation_consumes_original_stage),
  ((.Admin, "create_backup_checkpoint"), ``Kasumi.BackupApi.fresh_checkpoint),
  ((.Admin, "create_collection"), ``Kasumi.AdminWrite.metadata_change_exact),
  ((.Admin, "create_credential"), ``Kasumi.CredentialsApi.fresh_issuance),
  ((.Admin, "credential_status"), ``Kasumi.CredentialsApi.status_observes),
  ((.Admin, "exchange_backup_binding"), ``Kasumi.PrivateAdminApi.binding_observed_for_owner),
  ((.Admin, "execute_custody"), ``Kasumi.CustodyApi.accepted_invocation_loses_ack_but_receipt_is_recoverable),
  ((.Admin, "export_tenant_audit"), ``Kasumi.AuditApi.tenant_export_fence),
  ((.Admin, "key_retirement_status"), ``Kasumi.PrivateAdminApi.Retirement.status_belongs_to_requested_scope),
  ((.Admin, "manage"), ``Kasumi.ManagementApi.successful_manage),
  ((.Admin, "read_backup_inventory"), ``Kasumi.PrivateAdminApi.inventory_page_pinned),
  ((.Admin, "read_custody"), ``Kasumi.CustodyApi.read_custody_status),
  ((.Admin, "read_custody_receipt"), ``Kasumi.CustodyApi.exact_receipt_observation),
  ((.Admin, "read_data_member_catalog"), ``Kasumi.PrivateAdminApi.catalog_release_iff),
  ((.Admin, "read_key_retention"), ``Kasumi.PrivateAdminApi.complete_coverage_exactly_when_dependencies_reported),
  ((.Admin, "read_policy_limits"), ``Kasumi.AdminRead.policy_read_exact),
  ((.Admin, "read_schema"), ``Kasumi.AdminRead.schema_readback),
  ((.Admin, "recover_credential"), ``Kasumi.CredentialsApi.recover_requires_latest),
  ((.Admin, "renew_credential"), ``Kasumi.CredentialsApi.exact_replay),
  ((.Admin, "replace_collection"), ``Kasumi.AdminWrite.metadata_change_exact),
  ((.Admin, "retire_key_versions"), ``Kasumi.PrivateAdminApi.Retirement.submission_requires_complete_stable_unreferenced),
  ((.Admin, "retire_source"), ``Kasumi.CustodyApi.retirement_seals_source),
  ((.Admin, "retirement_status"), ``Kasumi.CustodyApi.status_requires_exact_digest),
  ((.Admin, "revoke_credential"), ``Kasumi.CredentialsApi.revoke_idempotent),
  ((.Admin, "schema_activation_status"), ``Kasumi.SchemaHistoryApi.status_with_current_reads),
  ((.Admin, "security_audit_archives"), ``Kasumi.AuditApi.archive_page_stays_in_snapshot),
  ((.Admin, "security_audit_capacity"), ``Kasumi.AuditApi.backlog_positive_iff),
  ((.Admin, "security_audit_export"), ``Kasumi.AuditApi.security_export_range),
  ((.Admin, "security_audit_prune"), ``Kasumi.AuditApi.completed_prefix_idempotent),
  ((.Admin, "security_audit_status"), ``Kasumi.AuditApi.status_capacity_agree),
  ((.Admin, "security_audit_verify"), ``Kasumi.AuditApi.security_verify_index),
  ((.Admin, "set_limits"), ``Kasumi.AdminWrite.limits_exact),
  ((.Admin, "set_policy"), ``Kasumi.AdminWrite.policy_exact),
  ((.Admin, "set_suspended"), ``Kasumi.AdminExchange.success),
  ((.Admin, "tenant_audit_capacity"), ``Kasumi.AuditApi.tenant_capacity_exact),
  ((.Admin, "tenant_audit_status"), ``Kasumi.AuditApi.tenant_identity_tail),
  ((.Admin, "verify_backup_checkpoint"), ``Kasumi.BackupApi.verified_checkpoint),
  ((.Admin, "verify_retirement_receipt"), ``Kasumi.CustodyApi.verify_reads_accepted_receipt),
  ((.Admin, "verify_tenant_audit"), ``Kasumi.AuditApi.tenant_verify_fence),
  ((.Authority, "acquire_lease"), ``Kasumi.AuthorityLease.issued_exact),
  ((.Authority, "acquire_lifecycle"), ``Kasumi.AuthorityApi.grant_limits_both_credentials),
  ((.Authority, "discover_lease"), ``Kasumi.AuthorityLease.discovery_fenced),
  ((.Authority, "execute"), ``Kasumi.AuthorityApi.ordered_receipt_can_be_read_after_lost_ack),
  ((.Authority, "execute_lifecycle"), ``Kasumi.AuthorityApi.register_first_intent),
  ((.Authority, "maintenance"), ``Kasumi.AuthorityApi.maintenance_can_cancel_prepared_only),
  ((.Authority, "observe_control_signer"), ``Kasumi.AuthorityApi.signer_credential_lifetime),
  ((.Authority, "read_issuer_stop"), ``Kasumi.AuthorityApi.submitter_observation_advances_only_on_original_stop),
  ((.Authority, "read_lifecycle_receipt"), ``Kasumi.AuthorityApi.lifecycle_receipt_for_key),
  ((.Authority, "receipt"), ``Kasumi.AuthorityApi.receipt_lookup),
  ((.Authority, "signer_coverage"), ``Kasumi.AuthorityApi.coverage_contacts_only_unacknowledged_resume),
  ((.Authority, "signer_maintenance"), ``Kasumi.AuthorityApi.previously_administered_signer_is_replayed),
  ((.Authority, "signing_maintenance"), ``Kasumi.AuthorityApi.signing_retirement_keeps_prior_key),
  ((.Authority, "verify_control_stop"), ``Kasumi.AuthorityApi.verify_control_stop_exact),
  ((.Authority, "verify_target_stop"), ``Kasumi.AuthorityApi.target_stop_drain_fence),
  ((.Data, "admit_mutation_capacity"), ``Kasumi.CapacityApi.exact_admission),
  ((.Data, "append_staged_chunk"), ``Kasumi.StagedApi.append_slot),
  ((.Data, "begin_staged_transaction"), ``Kasumi.StagedApi.begin_new),
  ((.Data, "close_snapshot_lease"), ``Kasumi.SnapshotApi.close_idempotent),
  ((.Data, "collections"), ``Kasumi.SdkReadExchange.collections),
  ((.Data, "finalize_staged_transaction"), ``Kasumi.StagedFinalize.finalize_batch),
  ((.Data, "get"), ``Kasumi.SdkReadExchange.get_document),
  ((.Data, "mutate"), ``Kasumi.MutationExchange.committed),
  ((.Data, "open_snapshot_lease"), ``Kasumi.SnapshotApi.open_exact),
  ((.Data, "query"), ``Kasumi.QueryApi.query_result),
  ((.Data, "read_change_feed"), ``Kasumi.HistoryApi.after_position),
  ((.Data, "read_restore_lineage"), ``Kasumi.HistoryApi.lineage_result),
  ((.Data, "read_snapshot"), ``Kasumi.SnapshotReadApi.bounded_witness),
  ((.Data, "read_snapshot_page"), ``Kasumi.SnapshotApi.page_from_pinned_generation),
  ((.Data, "receipt"), ``Kasumi.SdkReceiptExchange.resolution_committed),
  ((.Data, "scan_snapshot_page"), ``Kasumi.SnapshotApi.scan_bound),
  ((.Data, "staged_transaction_status"), ``Kasumi.StagedApi.status_of_selected),
  ((.Data, "stop_staged_transaction"), ``Kasumi.StagedApi.stop_before_begin),
  ((.LifecycleControl, "execute"), ``Kasumi.LifecycleApi.fresh_completion_publishes_candidate),
  ((.LifecycleControl, "observe_change"), ``Kasumi.LifecycleApi.signed_change_payload),
  ((.LifecycleControl, "observe_intent"), ``Kasumi.LifecycleApi.signed_intent_payload),
  ((.LifecycleControl, "observe_target_writer"), ``Kasumi.LifecycleApi.writer_projection_exact),
  ((.LifecycleControl, "observe_topology"), ``Kasumi.LifecycleApi.observed_route),
  ((.LifecycleControl, "read_status"), ``Kasumi.LifecycleApi.status_installation_or_null),
  ((.LifecycleControl, "release_topology"), ``Kasumi.LifecycleApi.release_cannot_extend_deadline),
  ((.RecoveryControl, "read_issuer_stop"), ``Kasumi.RecoveryApi.observations_match),
  ((.RecoveryControl, "read_phase"), ``Kasumi.RecoveryApi.phase_requires_callback_recheck),
  ((.RecoveryControl, "read_target_deletion"), ``Kasumi.RecoveryApi.observations_match),
  ((.RecoveryControl, "resume"), ``Kasumi.RecoveryApi.resume_budget_exact),
  ((.RecoveryControl, "start"), ``Kasumi.RecoveryApi.permanent_start_identity),
  ((.RecoveryControl, "status"), ``Kasumi.RecoveryApi.status_requires_sampled_authority),
  ((.RecoveryControl, "stop"), ``Kasumi.RecoveryApi.stop_update_exact),
  ((.TargetRecovery, "execute"), ``Kasumi.TargetApi.execute_ack_exact),
  ((.TargetRecovery, "read_deletion_status"), ``Kasumi.TargetApi.deletion_rpc),
  ((.TargetRecovery, "read_initial_membership_history"), ``Kasumi.TargetApi.history_rpc),
  ((.TargetRecovery, "read_initial_start"), ``Kasumi.TargetApi.start_rpc),
  ((.TargetRecovery, "refresh_target_writer"), ``Kasumi.TargetApi.refresh_receipt_exact)]

def tools : List (String × Lean.Name) := [
  ("kasumi_collections", ``Kasumi.Collections.decoded_responses),
  ("kasumi_get", ``Kasumi.Get.api_read),
  ("kasumi_mutate", ``Kasumi.BatchWriteApi.published_batch),
  ("kasumi_query", ``Kasumi.QueryApi.query_result),
  ("kasumi_receipt", ``Kasumi.ReceiptApi.retained_result)]

theorem native_inventory :
    (native.map Prod.fst).Perm (Native.protocol.map fun r => (r.service,r.method)) := by
  exact List.Perm.refl _
theorem mcp_inventory : (tools.map Prod.fst).Perm (Mcp.registered.map Prod.fst) := by decide

end Kasumi.ApiContracts
