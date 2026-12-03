import Kasumi
import Lean.Util.CollectAxioms
import Lean.Util.Path
import Lean.Elab.Command

open Lean Elab Command

/- Inspect the compiled proof terms, including their transitive dependencies. -/
run_cmd do
  let env ← getEnv
  let allowed := [``propext, ``Classical.choice, ``Quot.sound]
  for path in ← System.FilePath.walkDir "Kasumi" do
    if path.extension == some "lean" then
      let mod ← moduleNameOfFileName path (some ".")
      unless (env.getModuleIdx? mod).isSome do
        throwError "Proof module {mod} is missing from the Kasumi library"

  -- Keep the published contracts present even if a file is emptied.
  let contracts := [
    ``Kasumi.UniqueIndex.staged_decision, ``Kasumi.UniqueIndex.swap, ``Kasumi.UniqueIndex.old_index_corrupt,
    ``Kasumi.UniqueOrdinary.ordinary_decision,
    ``Kasumi.CompoundUnique.staged_decision, ``Kasumi.CompoundUnique.ordinary_decision,
    ``Kasumi.CompoundUnique.read_key_exact, ``Kasumi.CompoundUnique.Width.fits_iff,
    ``Kasumi.CompoundUnique.check_refines, ``Kasumi.CompoundUnique.swap,
    ``Kasumi.TextPrefix.accepts_iff, ``Kasumi.TextPrefix.can_complete,
    ``Kasumi.TextPrefix.cancellation_exact, ``Kasumi.TextPrefix.document_matches,
    ``Kasumi.TextExpansion.exhausted_iff, ``Kasumi.TextExpansion.result,
    ``Kasumi.TextExpansion.member_iff_stream, ``Kasumi.TextExpansionPlan.prefix_slots,
    ``Kasumi.TextPostings.exact_budget, ``Kasumi.TextPostings.admits_iff, ``Kasumi.TextPostings.prefix_occurrences,
    ``Kasumi.TextPostings.repeated_work, ``Kasumi.TextPrefix.machine_bound,
    ``Kasumi.TextMatchesTerms.member_iff, ``Kasumi.PrefixDictionary.slot_order,
    ``Kasumi.TextMatches.directory_current, ``Kasumi.TextMatches.first_failure,
    ``Kasumi.TextMatches.lookup_exact, ``Kasumi.TextMatches.prefix_scores_exact,
    ``Kasumi.ScoredPrefixExchange.candidates_exact, ``Kasumi.ScoredPrefixExchange.page_exact,
    ``Kasumi.ScoredPrefixExchange.page_exists, ``Kasumi.ScoredPrefixExchange.native_page,
    ``Kasumi.PrefixDictionary.document_matches, ``Kasumi.PrefixExchange.exact_selection,
    ``Kasumi.PrefixExchange.has_page_iff, ``Kasumi.PrefixExchange.native_prefix, ``Kasumi.TextRank.compiled_before, ``Kasumi.TextRank.rank_order,
    ``Kasumi.QuerySdk.canonical, ``Kasumi.QuerySdk.scan_exchange, ``Kasumi.QuerySdk.initial_preflight,
    ``Kasumi.QuerySdk.rejects_nonfinite, ``Kasumi.QuerySdk.Rank.ranked_exchange, ``Kasumi.QuerySdk.Rank.pack_exists,
    ``Kasumi.UniqueLogical.final_keys_perm, ``Kasumi.RootRecovery.stale_predecessor,
    ``Kasumi.RootRecovery.restoration_required_iff,
    ``Kasumi.IngressExchange.every_rpc_unauthenticated, ``Kasumi.IngressExchange.oversize,
    ``Kasumi.RootRecovery.recover, ``Kasumi.RootRecovery.acknowledged_copies, ``Kasumi.RootRecovery.torn_first,
    ``Kasumi.SdkJsonEnvelope.sdk_response, ``Kasumi.SdkJsonEnvelope.response_registered,
    ``Kasumi.SdkRoutes.get_miss,
    ``Kasumi.QueryDecimal.plain_decimal, ``Kasumi.QueryDecimal.numeric_predicates, ``Kasumi.QueryDecimal.fractional_page,
    ``Kasumi.QueryEquality.guide_counterexamples, ``Kasumi.QueryEquality.published_schema,
    ``Kasumi.QueryEquality.delivered_error,
    ``Kasumi.SdkRoutes.compatible, ``Kasumi.SdkRoutes.dispatch,
    ``Kasumi.StagedFinalize.finalized_documents, ``Kasumi.TonicDispatch.missing_method,
    ``Kasumi.StagedFinalize.switches_receipt_only, ``Kasumi.StagedFinalize.finalize_batch,
    ``Kasumi.SdkReadExchange.literal_of_response, ``Kasumi.SdkReadExchange.get_miss,
    ``Kasumi.SdkReadExchange.get_document, ``Kasumi.SdkReadExchange.collections,
    ``Kasumi.StagedApi.begin_bad_name, ``Kasumi.StagedApi.append_first_bad_target,
    ``Kasumi.StagedApi.chunk_outer_bound_first,
    ``Kasumi.McpEnvelope.bounded_tool_result, ``Kasumi.McpEnvelope.every_tool_envelope,
    ``Kasumi.SeekContinuation.first_revision, ``Kasumi.SeekContinuation.changed_binding_expires,
    ``Kasumi.SeekContinuation.row_ahead_expires, ``Kasumi.SeekContinuation.sdk_revision,
    ``Kasumi.TonicDispatch.routes_to_implementation, ``Kasumi.TonicDispatch.routed_exchange,
    ``Kasumi.AdmissionMir.gate_exact, ``Kasumi.AdmissionMir.credential_refusal, ``Kasumi.AdmissionMir.equality_refused,
    ``Kasumi.AdminExchange.success, ``Kasumi.AdminExchange.pending_restore, ``Kasumi.AdminExchange.revoked_grant,
    ``Kasumi.AdminExchange.failed_response_fence, ``Kasumi.AdminExchange.lost_after_apply, ``Kasumi.AdminExchange.incomplete_publication,
    ``Kasumi.EmbeddedOpen.reopen_read_only, ``Kasumi.EmbeddedOpen.fresh_initialization, ``Kasumi.EmbeddedOpen.matching_installed,
    ``Kasumi.EmbeddedShutdown.retained_guard, ``Kasumi.EmbeddedShutdown.retry_preserves,
    ``Kasumi.RequestMerge.every_native_request, ``Kasumi.SdkPaging.query_all_matches_scan,
    ``Kasumi.SdkPaging.query_all_iff, ``Kasumi.SdkPaging.Pool.resume_affinity, ``Kasumi.SdkPaging.Pool.resumed_page,
    ``Kasumi.GrpcError.retry_changed_iff, ``Kasumi.GrpcError.exact_database_status, ``Kasumi.GrpcError.handler_refusal,
    ``Kasumi.AggregateApi.count_representable, ``Kasumi.AggregateApi.signed_rounding, ``Kasumi.AggregateApi.short_or_big,
    ``Kasumi.SharedGet.materialized, ``Kasumi.SharedGet.directory_miss,
    ``Kasumi.SdkReceiptExchange.resolution_committed, ``Kasumi.SdkReceiptExchange.resolution_rejected,
    ``Kasumi.SdkReceiptExchange.resolution_missing, ``Kasumi.SdkReceiptExchange.resolution_mismatch,
    ``Kasumi.ReceiptMir.accepted_receipt_targets, ``Kasumi.ReceiptMir.compiled_name_exact,
    ``Kasumi.ReceiptMir.compiled_target_exact, ``Kasumi.ReceiptMir.sdk_target_collection_exact,
    ``Kasumi.OrderedQueryApi.registered_sorted_projection, ``Kasumi.OrderedQueryApi.registered_sorted_full_rows,
    ``Kasumi.OrderedQueryApi.Heap.sorted, ``Kasumi.BatchWriteApi.complete_batch,
    ``Kasumi.MutationExchange.committed, ``Kasumi.MutationExchange.verify_writer_receipt,
    ``Kasumi.BatchWriteApi.published_batch, ``Kasumi.BatchWriteApi.rejected_batch,
    ``Kasumi.ApiExchange.every_rpc_exchange, ``Kasumi.ApiExchange.collections_exchange,
    ``Kasumi.ApiExchange.get_document, ``Kasumi.ApiExchange.get_directory_miss,
    ``Kasumi.MirApi.compiled_result_limit, ``Kasumi.MirApi.compiled_page_size, ``Kasumi.MirApi.compiled_aggregate,
    ``Kasumi.McpProtocol.discover_details, ``Kasumi.QueryProjection.exact_projected_page,
    ``Kasumi.ResponseWire.every_response_roundtrips, ``Kasumi.QuorumRead.released_rounds_share_voter,
    ``Kasumi.QuorumRead.applied_before_release,
    ``Kasumi.ApiContracts.native_inventory, ``Kasumi.ApiContracts.mcp_inventory,
    ``Kasumi.RecoveryHttp.observed_record, ``Kasumi.RecoveryHttp.auth_before_path,
    ``Kasumi.SnapshotReadApi.changed_point_blocks_later_mutation,
    ``Kasumi.BackupApi.verified_checkpoint, ``Kasumi.BackupApi.fresh_checkpoint, ``Kasumi.BackupApi.cleanup_receipt,
    ``Kasumi.StagedApi.finalize_single_put, ``Kasumi.StagedApi.stop_before_begin, ``Kasumi.StagedApi.permanent_replay,
    ``Kasumi.CapacityApi.exact_admission, ``Kasumi.CapacityApi.every_operation_is_complete,
    ``Kasumi.AuthorityApi.ordered_receipt_can_be_read_after_lost_ack, ``Kasumi.AuthorityApi.accepted_execution_status,
    ``Kasumi.AuditApi.status_capacity_agree, ``Kasumi.AuditApi.completed_prefix_idempotent, ``Kasumi.AuditApi.tenant_export_fence,
    ``Kasumi.HistoryApi.after_position, ``Kasumi.HistoryApi.scan_in_scope,
    ``Kasumi.HistoryApi.commitment_rows, ``Kasumi.HistoryApi.lineage_result,
    ``Kasumi.RequestWire.every_request_roundtrips, ``Kasumi.RequestWire.read_varint,
    ``Kasumi.LifecycleApi.status_installation_or_null, ``Kasumi.LifecycleApi.release_cannot_extend_deadline,
    ``Kasumi.LifecycleApi.fresh_completion_publishes_candidate,
    ``Kasumi.QueryApi.query_result, ``Kasumi.QueryApi.exact_page, ``Kasumi.QueryApi.window_matches,
    ``Kasumi.TargetApi.history_rpc, ``Kasumi.TargetApi.start_rpc, ``Kasumi.TargetApi.deletion_rpc,
    ``Kasumi.SnapshotApi.open_exact, ``Kasumi.SnapshotApi.close_idempotent, ``Kasumi.SnapshotApi.page_from_pinned_generation,
    ``Kasumi.CredentialsApi.fresh_issuance, ``Kasumi.CredentialsApi.exact_replay,
    ``Kasumi.CredentialsApi.recover_requires_latest, ``Kasumi.CredentialsApi.recovery_window_exact,
    ``Kasumi.AdminWrite.metadata_change_exact, ``Kasumi.AdminWrite.suspend_exact,
    ``Kasumi.AdminWrite.policy_exact, ``Kasumi.AdminWrite.limits_exact, ``Kasumi.AdminWrite.acknowledgement,
    ``Kasumi.RecoveryApi.status_after_stop, ``Kasumi.RecoveryApi.status_requires_sampled_authority,
    ``Kasumi.AuthorityLease.issued_exact, ``Kasumi.AuthorityLease.issued_lifetime, ``Kasumi.AuthorityLease.discovery_fenced,
    ``Kasumi.ApiEntry.all_registered_native_invalid, ``Kasumi.ApiEntry.all_registered_tools_invalid,
    ``Kasumi.ApiEntry.native_invalid, ``Kasumi.ApiEntry.native_oversize, ``Kasumi.ApiEntry.mcp_invalid,
    ``Kasumi.ApiEntry.discovery_exact, ``Kasumi.AdminRead.policy_read_exact, ``Kasumi.AdminRead.schema_readback,
    ``Kasumi.Collections.decoded_responses, ``Kasumi.Get.api_read, ``Kasumi.Get.missing_collection_wire,
    ``Kasumi.Durable.recovery_of_commit_prefix, ``Kasumi.Durable.acknowledged_recovers_new,
    ``Kasumi.Help.help_aliases_print, ``Kasumi.ManagementApi.successful_manage,
    ``Kasumi.ManagementApi.rotation_withheld, ``Kasumi.MutateApi.observed_no_second_write,
    ``Kasumi.MutateApi.single_api_result, ``Kasumi.Observation.compact_response, ``Kasumi.Observation.observed_stdout,
    ``Kasumi.ReceiptApi.retained_iff, ``Kasumi.ReceiptApi.retained_owner, ``Kasumi.ReceiptApi.missing_result,
    ``Kasumi.Admission.gate_exact, ``Kasumi.Atomic.fresh_atomic,
    ``Kasumi.Authority.parse_exact, ``Kasumi.Batch.ordinary_read_gate,
    ``Kasumi.Benchmark.network_mix_exact, ``Kasumi.Benchmark.compare_dispatch,
    ``Kasumi.Client.profile_route_iff, ``Kasumi.Client.uncertain_iff,
    ``Kasumi.Daemon.operator_grammar_correct, ``Kasumi.Daemon.dispatch_forms_exclusive,
    ``Kasumi.Management.prepare_is_exact, ``Kasumi.Management.acknowledgement_exact,
    ``Kasumi.Mcp.dispatch_exact, ``Kasumi.Mcp.scope_exact, ``Kasumi.MergePatch.document_correct,
    ``Kasumi.Mutation.execute_correct, ``Kasumi.Native.every_rpc_implemented,
    ``Kasumi.Native.admin_listener_iff, ``Kasumi.Ordered.guard_exact,
    ``Kasumi.Ordered.preparation_contract, ``Kasumi.Query.rows_page_correct,
    ``Kasumi.Publication.visibility_iff, ``Kasumi.Publication.installed_order,
    ``Kasumi.Replay.found_response, ``Kasumi.Replay.observation_effects,
    ``Kasumi.Transfer.raw_trailer_exact]
  let referenced := Kasumi.ApiContracts.native.map Prod.snd ++ Kasumi.ApiContracts.tools.map Prod.snd
  for contract in contracts ++ referenced do
    unless (env.find? contract).any (· matches .thmInfo _) do
      throwError "Expected a theorem for {contract}"
  let mut count := 0
  for (name, decl) in env.constants.toList do
    let some idx := env.getModuleIdxFor? name | continue
    if (`Kasumi).isPrefixOf env.header.moduleNames[idx.toNat]! then
      match decl with
      | .axiomInfo _ => throwError "Unexpected Kasumi axiom {name}"
      | .thmInfo _ =>
        for a in ← collectAxioms name do
          unless allowed.contains a do
            throwError "{name} depends on unexpected axiom {a}"
        count := count + 1
      | _ => pure ()
  if count == 0 then throwError "The proof library contains no theorems"
  logInfo m!"Checked axiom dependencies of {count} Kasumi theorem declarations."
