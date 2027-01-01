//! Pure durable-phase fixtures for the coordinator's proof and causal checks.
//! Actual replicated/native dispatch and crash validation are separate gates.
use super::*;
use crate::target_completion_machine::tests as fixture;
use std::collections::BTreeSet;

fn retained(
    state: &mut TenantState,
    operation: &RecoveryRecord,
    id: Uuid,
    input: RecoveryDispatch,
    outcome: Option<RecoveryDispatchOutcome>,
    revision: u64,
) -> RecoveryPhaseRecord {
    let phase = match &input {
        RecoveryDispatch::ControlIntent(request) => match request.phase {
            LifecyclePhase::Materialize | LifecyclePhase::ResumeMaterialize => {
                RecoveryPhase::Materialize
            }
            LifecyclePhase::Initialize | LifecyclePhase::InspectInitialMembership => {
                RecoveryPhase::Initialize
            }
            _ => RecoveryPhase::Complete,
        },
        RecoveryDispatch::Target { request, .. } => match request.step {
            TargetRuntimeStep::Materialize(_) | TargetRuntimeStep::ResumeMaterialization(_) => {
                RecoveryPhase::Materialize
            }
            TargetRuntimeStep::Initialize(_)
            | TargetRuntimeStep::Start(TargetReplicaInput::Quorum(_))
            | TargetRuntimeStep::Start(TargetReplicaInput::InitialMembershipStatus(_))
            | TargetRuntimeStep::InspectInitialMembership(_) => RecoveryPhase::Initialize,
            _ => RecoveryPhase::Complete,
        },
        _ => RecoveryPhase::Complete,
    };
    let completion_scope = if phase != RecoveryPhase::Complete {
        None
    } else if matches!(&input, RecoveryDispatch::ControlIntent(request) if request.phase == LifecyclePhase::Complete && operation.completion_intent == Some(id))
    {
        attempts::scope(operation)
    } else {
        attempts::prepared_scope(state, operation, id, &input).unwrap()
    };
    let command_id = match &input {
        RecoveryDispatch::ControlIntent(request) => request.command_id,
        RecoveryDispatch::Target { request, .. } => request.command_id,
        _ => panic!("receiver fixture requires an installed Control intent"),
    };
    let authority = state
        .lifecycle_control
        .as_ref()
        .unwrap()
        .intents
        .get(&command_id)
        .expect("receiver fixture must retain the exact original Control intent");
    let input_sha256 = staged_digest(&input).unwrap().0;
    let committed_control = matches!(
        (&input, &outcome),
        (
            RecoveryDispatch::ControlIntent(_),
            Some(RecoveryDispatchOutcome::ControlIntent(_))
        )
    );
    let committed_initial_target = matches!(
        (&input, &outcome),
        (
            RecoveryDispatch::Target { request, .. },
            Some(RecoveryDispatchOutcome::Target(_))
        ) if matches!(
            request.step,
            TargetRuntimeStep::Start(TargetReplicaInput::Quorum(_))
                | TargetRuntimeStep::Initialize(_)
        )
    );
    let prepared_revision = if committed_control || committed_initial_target {
        revision.saturating_sub(1).max(1)
    } else {
        revision
    };
    let effect_attempts = if committed_control || committed_initial_target {
        BTreeMap::from([(
            if committed_control {
                RecoveryEffect::ControlIntent
            } else {
                RecoveryEffect::TargetCommand
            },
            RecoveryEffectAttempt {
                attempt_id: Uuid::new_v4(),
                input_sha256: input_sha256.clone(),
                admitted_at_ms: authority.accepted_at_ms,
                begun_revision: revision.max(2),
            },
        )])
    } else {
        BTreeMap::new()
    };
    let value = RecoveryPhaseRecord {
        operation_id: operation.request.operation_id,
        phase_id: id,
        sequence: revision,
        phase,
        completion_scope,
        previous_phase: None,
        input_sha256,
        input,
        principal: "operator".into(),
        admitted_at_ms: authority.accepted_at_ms,
        original_credential_expires_at_ms: authority.original_credential_expires_at_ms,
        prepared_revision,
        effect_attempts,
        activation_acceptance: None,
        resolved_revision: outcome.as_ref().map(|_| (revision + 1).max(3)),
        outcome,
    };
    value.validate().unwrap();
    state
        .recovery_control
        .phases
        .insert(id.to_string(), value.clone());
    value
}
fn control(state: &mut TenantState, operation: &RecoveryRecord, intent: LifecycleIntent) {
    state
        .lifecycle_control
        .as_mut()
        .map(std::sync::Arc::make_mut)
        .unwrap()
        .intents
        .insert(intent.request.command_id, intent.clone());
    retained(
        state,
        operation,
        intent.request.command_id,
        RecoveryDispatch::ControlIntent(Box::new(intent.request.clone())),
        Some(RecoveryDispatchOutcome::ControlIntent(Box::new(
            intent.clone(),
        ))),
        intent.revision - 1,
    );
}
fn fixture_state() -> (TenantState, RecoveryRecord, TargetCompletionAttempt) {
    let origin = fixture::origin();
    let attempt = fixture::attempt(&origin, None, 12, 1, 200, 500);
    let mut state = crate::TenantEngine::new(
        crate::control::CONTROL_TENANT.into(),
        origin.materialization.control_incarnation.to_string(),
        Policy {
            grants: vec![Grant {
                principal: "operator".into(),
                collection: None,
                actions: BTreeSet::from([Action::Admin]),
            }],
            strict_read_audit: false,
        },
        Limits::default(),
    )
    .unwrap()
    .generation()
    .unwrap()
    .state
    .clone();
    let partition = ControlAuthorityPartition {
        authority_id: Uuid::from_u128(901),
        manifest_sha256: origin.authority_manifest_sha256.clone(),
        partition: 0,
        signing_public_key: "33".repeat(32),
        maximum_lifetime_ms: 1000,
        drain_ms: 1000,
    };
    state.lifecycle_control = Some(std::sync::Arc::new(LifecycleControlState {
        installation: LifecycleInstallation {
            root: ControlSigningRoot {
                control_incarnation: origin.materialization.control_incarnation,
                public_key: "55".repeat(32),
            },
            generation: 1,
            partitions: BTreeMap::from([(
                origin.materialization.request.authority_partition.clone(),
                partition,
            )]),
            max_intents: 100,
            max_changes: 10,
            max_state_bytes: 8 << 20,
        },
        installation_command_id: Uuid::from_u128(902),
        installation_revision: 1,
        installation_policy_epoch: 1,
        installation_policy: state.policy.as_ref().clone(),
        retired: false,
        pending_change: None,
        intent_head: None,
        intent_source: Default::default(),
        pending_intent: None,
        intents: Default::default(),
        changes: Default::default(),
    }));
    let r = &origin.materialization.request;
    let request = RecoveryStart {
        operation_id: Uuid::from_u128(600),
        tenant: r.tenant.clone(),
        source_incarnation: r.source_incarnation,
        source_authority_epoch: r.source_authority_epoch,
        target_incarnation: r.target_incarnation,
        checkpoint: r.checkpoint.clone(),
        source_purpose_sha256: origin.input.source_purpose_sha256.clone(),
        source_mode: RecoverySourceMode::SourceUnavailable,
        installation_sha256: r.installation_sha256.clone(),
        expected_policy_epoch: 1,
        authority_policy_epoch: 1,
        authority_partition: r.authority_partition.clone(),
        dispatch_configuration_sha256: "99".repeat(32),
        target_nodes: r.target_nodes.clone(),
        materialization: origin.input.clone(),
        phase_timeout_ms: 1000,
    };
    let mut operation = RecoveryRecord {
        request_sha256: request.digest().unwrap(),
        request,
        original_principal: "operator".into(),
        created_revision: 1,
        updated_revision: 100,
        phase: RecoveryPhase::Complete,
        next_phase_sequence: 100,
        pending_phase: None,
        last_phase: None,
        issuer_preparation: None,
        current_intent: None,
        materialization_intent: Some(r.command_id),
        initialization: None,
        initialization_attempt: None,
        initialization_starts: BTreeMap::new(),
        completion_intent: Some(attempt.intent.request.command_id),
        completion_predecessor: None,
        completion_preparation_attempt: Some(Uuid::from_u128(610)),
        completion_preparation: None,
        completion_resolution_attempt: None,
        completion_terminal: None,
        completion_attempt: None,
        completion: None,
        retirement: None,
        source_fence: None,
        activation_attempt: None,
        activation: None,
        route_publication: None,
        stop_request: None,
        target_stop: None,
        voters: (1..=3)
            .map(|node| (node, RecoveryVoterProgress::default()))
            .collect(),
    };
    control(&mut state, &operation, origin.materialization.clone());
    control(&mut state, &operation, attempt.intent.clone());
    for (node, signed) in &attempt.input.quorum.materialized {
        let id = Uuid::from_u128(500 + u128::from(*node));
        retained(
            &mut state,
            &operation,
            id,
            RecoveryDispatch::Target {
                node_id: *node,
                request: Box::new(TargetRuntimeRequest {
                    tenant: r.tenant.clone(),
                    command_id: r.command_id,
                    not_after_ms: 500,
                    step: TargetRuntimeStep::Materialize(origin.input.clone()),
                }),
            },
            Some(RecoveryDispatchOutcome::Target(Box::new(
                TargetRuntimeResponse {
                    node_id: *node,
                    command_id: r.command_id,
                    outcome: TargetRuntimeOutcome::Materialized(Box::new(signed.clone())),
                },
            ))),
            5 + node,
        );
        operation.voters.get_mut(node).unwrap().materialization = Some(id);
    }
    let initialization = fixture::intent(
        &origin,
        LifecyclePhase::Initialize,
        attempt.input.quorum.digest().unwrap(),
        9,
        150,
        1000,
    );
    control(&mut state, &operation, initialization.clone());
    let initialized_id = Uuid::from_u128(609);
    let mut initialized = retained(
        &mut state,
        &operation,
        initialized_id,
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: r.tenant.clone(),
                command_id: initialization.request.command_id,
                not_after_ms: 500,
                step: TargetRuntimeStep::Initialize(attempt.input.quorum.clone()),
            }),
        },
        Some(RecoveryDispatchOutcome::Target(Box::new(
            TargetRuntimeResponse {
                node_id: 1,
                command_id: initialization.request.command_id,
                outcome: TargetRuntimeOutcome::Initialized {
                    origin_sha256: attempt.input.quorum.origin_sha256.clone(),
                },
            },
        ))),
        10,
    );
    initialized.phase = RecoveryPhase::Initialize;
    state
        .recovery_control
        .phases
        .insert(initialized_id.to_string(), initialized);
    operation.initialization = Some(initialized_id);
    let first = retained(
        &mut state,
        &operation,
        Uuid::from_u128(610),
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: r.tenant.clone(),
                command_id: attempt.intent.request.command_id,
                not_after_ms: 500,
                step: TargetRuntimeStep::PrepareComplete(attempt.input.clone()),
            }),
        },
        None,
        16,
    );
    operation.pending_phase = Some(first.phase_id);
    (state, operation, attempt)
}

mod recovery_route_preflight {
    use super::*;
    use crate::control::{ControlNode, ControlPlane, ControlTopology, DeploymentMode, TenantRoute};

    fn approved(request: &RecoveryStart) -> ControlTopology {
        ControlTopology {
            nodes: (1..=6)
                .map(|id| {
                    (
                        id,
                        ControlNode {
                            endpoint: format!("https://target-{id}:7400"),
                            failure_domain: format!("zone-{id}"),
                            certificate_pins: BTreeSet::from([format!("{id:064x}")]),
                        },
                    )
                })
                .collect(),
            tenants: BTreeMap::from([(
                request.tenant.clone(),
                TenantRoute {
                    incarnation: request.source_incarnation.to_string(),
                    mode: DeploymentMode::Replicated,
                    voters: BTreeSet::from([4, 5, 6]),
                },
            )]),
        }
    }

    fn install(state: &mut TenantState, topology: &ControlTopology, version: u64) {
        topology.validate().unwrap();
        let document = Document {
            id: route::DOCUMENT.into(),
            version,
            body: serde_json::to_value(topology).unwrap(),
        };
        state.collections.insert(
            route::COLLECTION.into(),
            CollectionState {
                definition: Arc::new(ControlPlane::topology_definition()),
                data_epoch: version,
                documents: [(
                    document.id.clone(),
                    Arc::new(DocumentSlot::Pending(Arc::new(document))),
                )]
                .into_iter()
                .collect(),
                archived_documents: Default::default(),
                archived_document_bytes: 0,
            },
        );
    }

    #[test]
    fn missing_or_substituted_approval_blocks_each_irreversible_phase() {
        let (mut state, mut operation, _) = fixture_state();
        operation.pending_phase = None;
        let approved = approved(&operation.request);
        for phase in [
            RecoveryPhase::RetireSource,
            RecoveryPhase::FenceSource,
            RecoveryPhase::Activate,
        ] {
            operation.phase = phase;
            for change in ["missing", "endpoint", "pin", "domain", "source"] {
                let mut changed = approved.clone();
                match change {
                    "missing" => {
                        changed.nodes.remove(&3);
                    }
                    "endpoint" => {
                        changed.nodes.get_mut(&3).unwrap().endpoint = "https://other:7400".into()
                    }
                    "pin" => {
                        changed.nodes.get_mut(&3).unwrap().certificate_pins =
                            BTreeSet::from(["ab".repeat(32)])
                    }
                    "domain" => changed.nodes.get_mut(&3).unwrap().failure_domain = "other".into(),
                    "source" => {
                        changed
                            .tenants
                            .get_mut(&operation.request.tenant)
                            .unwrap()
                            .incarnation = Uuid::new_v4().to_string()
                    }
                    _ => unreachable!(),
                }
                install(&mut state, &changed, 90);
                let failure = route::preflight(&state, &operation, None, |_| Ok(())).unwrap_err();
                assert!(
                    matches!(failure, ReadFailure::Query(error) if error.code == ErrorCode::Conflict),
                    "{phase:?} accepted {change}"
                );
            }
            install(&mut state, &approved, 91);
            let mut charged = None;
            route::preflight(&state, &operation, None, |bytes| {
                charged = Some(bytes);
                Ok(())
            })
            .unwrap();
            assert_eq!(charged, Some(route::workspace(&state).unwrap()));
        }
    }

    #[test]
    fn restarted_activation_rechecks_each_unbegun_effect_only() {
        let ledger = confirm_ledger();
        let mut state = ledger.state;
        let mut operation = ledger.operation;
        operation.phase = RecoveryPhase::Activate;
        operation.current_intent = Some(ledger.issuer_under.request.command_id);
        operation.pending_phase = Some(ledger.winner);
        operation.activation = None;
        let record = state
            .recovery_control
            .phases
            .get_mut(&ledger.winner.to_string())
            .unwrap();
        record.outcome = None;
        record.resolved_revision = None;
        let mut topology = approved(&operation.request);
        let check = |state: &TenantState, effect| {
            route::preflight_effect(state, &operation, ledger.winner, effect, None, |_| Ok(()))
        };
        let acceptance = RecoveryEffect::ActivationIntentAcceptance;
        install(&mut state, &topology, 89);
        check(&state, acceptance).unwrap();
        topology.nodes.remove(&3);
        install(&mut state, &topology, 90);
        assert!(matches!(check(&state, acceptance),
            Err(ReadFailure::Query(error)) if error.code == ErrorCode::Conflict));

        // Reopen with an already committed acceptance marker. Its exact
        // replay belongs to the reducer, but the separate issuer command
        // must still see current approval before it can get a ticket.
        let record = state
            .recovery_control
            .phases
            .get_mut(&ledger.winner.to_string())
            .unwrap();
        record.effect_attempts.insert(
            acceptance,
            RecoveryEffectAttempt {
                attempt_id: Uuid::new_v4(),
                input_sha256: record.input_sha256.clone(),
                admitted_at_ms: record.admitted_at_ms,
                begun_revision: record.prepared_revision + 1,
            },
        );
        check(&state, acceptance).unwrap();
        assert!(matches!(check(&state, RecoveryEffect::AuthorityCommand),
            Err(ReadFailure::Query(error)) if error.code == ErrorCode::Conflict));
        install(&mut state, &approved(&operation.request), 91);
        check(&state, RecoveryEffect::AuthorityCommand).unwrap();
    }

    #[test]
    fn post_activation_progress_and_stop_do_not_depend_on_current_approval() {
        let mut ledger = confirm_ledger();
        let retained = ledger.proof(1, &ledger.current);
        for node in 1..=3 {
            let step = if node == 1 {
                ledger.activate()
            } else {
                TargetRuntimeStep::ConfirmActivation(Box::new(retained.clone()))
            };
            ledger.dispatch(Uuid::new_v4(), node, 500, step, 80 + node * 2);
            ledger.resolve(TargetRuntimeOutcome::Activated(Box::new(
                ledger.proof(node, &ledger.current),
            )));
        }
        let mut operation = ledger.operation;
        operation.pending_phase = None;
        let mut state = ledger.state;
        let mut topology = approved(&operation.request);
        let removed = topology.nodes.remove(&3).unwrap();
        install(&mut state, &topology, 90);
        for phase in [
            RecoveryPhase::Confirm,
            RecoveryPhase::StopActivation,
            RecoveryPhase::StopTarget,
            RecoveryPhase::Cleanup,
        ] {
            operation.phase = phase;
            route::preflight(&state, &operation, None, |_| {
                panic!("unexpected route read")
            })
            .unwrap();
        }
        operation.phase = RecoveryPhase::Publish;
        assert!(matches!(route::next_input(&state, &operation, None),
            Err(ReadFailure::Query(error)) if error.message.contains("not approved")));
        topology.nodes.insert(3, removed);
        install(&mut state, &topology, 91);
        let publication = route::next_input(&state, &operation, None).unwrap();
        assert_eq!(publication.expected_topology_version, 91);
        assert_eq!(publication.target_voters, BTreeSet::from([1, 2, 3]));
        assert_eq!(
            activation::winner(&state, &operation)
                .unwrap()
                .command
                .command_id,
            ledger.winner
        );
    }
}

// These are deterministic reducer fixtures, not native process-crash evidence.
mod initial_membership_inspection_tests {
    use super::*;
    use crate::state::recovery::{self, initial_inspection as inspection};

    fn pending() -> (
        TenantState,
        RecoveryRecord,
        TargetInitialMembershipStatusInput,
    ) {
        let (mut state, mut operation, _) = fixture_state();
        let id = operation.initialization.take().unwrap();
        let mut initialize = phase(&state, &operation, id).unwrap().clone();
        let RecoveryDispatch::Target { request, .. } = &initialize.input else {
            unreachable!()
        };
        let command_id = request.command_id;
        let TargetRuntimeStep::Initialize(quorum) = &request.step else {
            unreachable!()
        };
        let quorum = quorum.clone();
        operation.phase = RecoveryPhase::Initialize;
        operation.current_intent = Some(command_id);
        operation.pending_phase = Some(id);
        operation.last_phase = Some(id);
        operation.initialization_attempt = Some(id);
        operation.completion_intent = None;
        operation.completion_preparation_attempt = None;
        for node in 1..=3 {
            let start_id = Uuid::from_u128(2000 + node as u128);
            let start = retained(
                &mut state,
                &operation,
                start_id,
                RecoveryDispatch::Target {
                    node_id: node,
                    request: Box::new(TargetRuntimeRequest {
                        tenant: operation.request.tenant.clone(),
                        command_id,
                        not_after_ms: 490,
                        step: TargetRuntimeStep::Start(TargetReplicaInput::Quorum(quorum.clone())),
                    }),
                },
                Some(RecoveryDispatchOutcome::Target(Box::new(
                    TargetRuntimeResponse {
                        node_id: node,
                        command_id,
                        outcome: TargetRuntimeOutcome::Started {
                            origin_sha256: quorum.origin_sha256.clone(),
                        },
                    },
                ))),
                20 + node,
            );
            operation.initialization_starts.insert(node, start_id);
            operation.voters.get_mut(&node).unwrap().started = Some(start_id);
            initialize.previous_phase = Some(start.phase_id);
        }
        initialize.sequence = 30;
        initialize.prepared_revision = 30;
        initialize
            .effect_attempts
            .get_mut(&RecoveryEffect::TargetCommand)
            .unwrap()
            .begun_revision = 31;
        initialize.outcome = None;
        initialize.resolved_revision = None;
        initialize.validate().unwrap();
        state
            .recovery_control
            .phases
            .insert(id.to_string(), initialize);
        let input = inspection::status_input(&state, &operation).unwrap();
        inspection::validate_progress(&state, &operation).unwrap();
        (state, operation, input)
    }

    fn association(
        input: &TargetInitialMembershipStatusInput,
        _current: &LifecycleIntent,
    ) -> SignedTargetInitializationAssociation {
        let association = TargetInitializationAssociation {
            control_root: ControlSigningRoot {
                control_incarnation: input.original_intent.control_incarnation,
                public_key: "55".repeat(32),
            },
            original_intent: input.original_intent.clone(),
            quorum: input.quorum.clone(),
            start: TargetInitialMembershipStatusInput::accepted_phase(&input.starts[&1]).unwrap(),
            initialize: input.initialize.clone(),
        };
        SignedTargetInitializationAssociation {
            signature: fixture::sign(
                &association,
                "kasumi.target-initialization-association.v1",
                1,
            ),
            association,
        }
    }
    fn associated() -> (
        TenantState,
        RecoveryRecord,
        LifecycleIntent,
        SignedTargetInitializationAssociation,
    ) {
        let (mut state, mut operation, input) = pending();
        let current = fixture::intent(
            &origin(&state, &operation).unwrap(),
            LifecyclePhase::InspectInitialMembership,
            input.digest().unwrap(),
            40,
            1000,
            3000,
        );
        control(&mut state, &operation, current.clone());
        operation.current_intent = Some(current.request.command_id);
        operation.pending_phase = None;
        for node in 1..=2 {
            let dispatch = inspection::next(&state, &operation, &current, 1100, 3000).unwrap();
            let record = retained(
                &mut state,
                &operation,
                Uuid::from_u128(2400 + node as u128),
                dispatch,
                Some(RecoveryDispatchOutcome::Target(Box::new(
                    TargetRuntimeResponse {
                        node_id: node,
                        command_id: current.request.command_id,
                        outcome: TargetRuntimeOutcome::Started {
                            origin_sha256: input.quorum.origin_sha256.clone(),
                        },
                    },
                ))),
                45 + node,
            );
            operation.voters.get_mut(&node).unwrap().started = Some(record.phase_id);
        }
        let signed = association(&input, &current);
        inspection::validate_progress(&state, &operation).unwrap();
        (state, operation, current, signed)
    }
    fn association_position(
        association: &SignedTargetInitializationAssociation,
    ) -> TargetInitialMembershipPosition {
        TargetInitialMembershipPosition {
            index: 0,
            term: 0,
            leader_node_id: 0,
            command_sha256: staged_digest(association).unwrap().0,
        }
    }

    fn authorization(state: &TenantState, now: u64) -> recovery::RecoveryAuthorization {
        recovery::RecoveryAuthorization {
            context: RequestContext {
                tenant: state.tenant.clone(),
                principal: "operator".into(),
                scopes: BTreeSet::from([Action::Admin]),
                request_id: "initial-inspection".into(),
                authorization: RequestAuthorization::service_identity(),
            },
            policy_epoch: state.policy_epoch,
            admitted_at_ms: now,
            expires_at_ms: 3000,
        }
    }

    #[test]
    fn initial_begin_effect_freezes_one_attempt_and_three_original_start_references() {
        let (mut state, mut operation, input) = pending();
        operation.initialization_attempt = None;
        operation.initialization_starts.clear();
        state
            .recovery_control
            .phases
            .get_mut(&input.initialize.phase_id.to_string())
            .unwrap()
            .effect_attempts
            .clear();
        state.recovery_control.operations.insert(
            operation.request.operation_id.to_string(),
            operation.clone(),
        );
        state.revision = 101;
        let attempt_id = Uuid::new_v4();
        let command = recovery::RecoveryCommand {
            authorization: authorization(&state, 200),
            mutation: recovery::RecoveryMutation::BeginEffect {
                operation_id: operation.request.operation_id,
                phase_id: input.initialize.phase_id,
                effect: RecoveryEffect::TargetCommand,
                attempt_id,
                expected_input_sha256: input.initialize.input_sha256.clone(),
            },
        };
        let marked = recovery::apply(&mut state, &command, None).unwrap();
        assert_eq!(
            marked.initialization_attempt,
            Some(input.initialize.phase_id)
        );
        for (node, original) in input.starts {
            assert_eq!(marked.initialization_starts[&node], original.phase_id);
        }
        let frozen = inspection::status_input(&state, &marked).unwrap();
        assert_eq!(frozen.identity().unwrap().attempt_id, attempt_id);
        let previous = state.recovery_control.clone();
        assert!(recovery::apply(&mut state, &command, None).is_err());
        assert_eq!(state.recovery_control, previous);
    }

    #[test]
    fn expired_begun_initialize_admits_only_exact_fresh_inspection() {
        let (state, operation, input) = pending();
        assert!(
            !inspection::may_inspect_pending(&state, &operation, &input.initialize, 499).unwrap()
        );
        assert!(
            inspection::may_inspect_pending(&state, &operation, &input.initialize, 500).unwrap()
        );
        for (now, kind, pass) in [
            (499, LifecyclePhase::InspectInitialMembership, false),
            (500, LifecyclePhase::Initialize, false),
            (500, LifecyclePhase::InspectInitialMembership, true),
        ] {
            let mut candidate = state.clone();
            candidate.revision = 101;
            candidate.recovery_control.operations.insert(
                operation.request.operation_id.to_string(),
                operation.clone(),
            );
            let id = Uuid::new_v4();
            let intent =
                recovery::expected_intent(&candidate, &operation, id, state.policy_epoch, kind)
                    .unwrap();
            let command = recovery::RecoveryCommand {
                authorization: authorization(&candidate, now),
                mutation: recovery::RecoveryMutation::Prepare {
                    operation_id: operation.request.operation_id,
                    phase_id: id,
                    expected_sequence: operation.next_phase_sequence,
                    expected_pending: operation.pending_phase,
                    input: Box::new(RecoveryDispatch::ControlIntent(Box::new(intent))),
                },
            };
            let result = recovery::apply(&mut candidate, &command, None);
            assert_eq!(result.is_ok(), pass, "{result:?}");
            assert_eq!(
                phase(&candidate, &operation, input.initialize.phase_id).unwrap(),
                &input.initialize
            );
            if pass {
                let continued = result.unwrap();
                assert_eq!(
                    continued.initialization_attempt,
                    operation.initialization_attempt
                );
                assert_eq!(
                    continued.initialization_starts,
                    operation.initialization_starts
                );
                assert_eq!(continued.pending_phase, Some(id));
            }
        }
    }

    #[test]
    fn expired_marked_initial_inspection_admits_only_fresh_inspection_of_same_original() {
        for startup in [true, false] {
            let (mut state, mut operation, input) = pending();
            let original = input.initialize.clone();
            let current = fixture::intent(
                &origin(&state, &operation).unwrap(),
                LifecyclePhase::InspectInitialMembership,
                input.digest().unwrap(),
                40,
                1000,
                3000,
            );
            control(&mut state, &operation, current.clone());
            operation.current_intent = Some(current.request.command_id);
            let step = if startup {
                TargetRuntimeStep::Start(TargetReplicaInput::InitialMembershipStatus(Box::new(
                    input.clone(),
                )))
            } else {
                TargetRuntimeStep::InspectInitialMembership(Box::new(input.clone()))
            };
            let pending_id = Uuid::new_v4();
            let mut marked = retained(
                &mut state,
                &operation,
                pending_id,
                RecoveryDispatch::Target {
                    node_id: 1,
                    request: Box::new(TargetRuntimeRequest {
                        tenant: operation.request.tenant.clone(),
                        command_id: current.request.command_id,
                        not_after_ms: 1500,
                        step,
                    }),
                },
                None,
                50,
            );
            marked.effect_attempts.insert(
                RecoveryEffect::TargetCommand,
                RecoveryEffectAttempt {
                    attempt_id: Uuid::new_v4(),
                    input_sha256: marked.input_sha256.clone(),
                    admitted_at_ms: 1100,
                    begun_revision: 51,
                },
            );
            marked.validate().unwrap();
            state
                .recovery_control
                .phases
                .insert(pending_id.to_string(), marked.clone());
            operation.pending_phase = Some(pending_id);
            operation.last_phase = Some(pending_id);
            state.revision = 101;
            state.recovery_control.operations.insert(
                operation.request.operation_id.to_string(),
                operation.clone(),
            );
            assert!(!inspection::may_inspect_pending(&state, &operation, &marked, 1499).unwrap());
            assert!(inspection::may_inspect_pending(&state, &operation, &marked, 1500).unwrap());
            for kind in [
                LifecyclePhase::Initialize,
                LifecyclePhase::InspectInitialMembership,
            ] {
                let mut candidate = state.clone();
                let phase_id = Uuid::new_v4();
                let intent = recovery::expected_intent(
                    &candidate,
                    &operation,
                    phase_id,
                    state.policy_epoch,
                    kind,
                )
                .unwrap();
                let command = recovery::RecoveryCommand {
                    authorization: authorization(&candidate, 1500),
                    mutation: recovery::RecoveryMutation::Prepare {
                        operation_id: operation.request.operation_id,
                        phase_id,
                        expected_sequence: operation.next_phase_sequence,
                        expected_pending: Some(pending_id),
                        input: Box::new(RecoveryDispatch::ControlIntent(Box::new(intent))),
                    },
                };
                let result = recovery::apply(&mut candidate, &command, None);
                assert_eq!(
                    result.is_ok(),
                    kind == LifecyclePhase::InspectInitialMembership,
                    "{result:?}"
                );
                assert_eq!(phase(&candidate, &operation, pending_id).unwrap(), &marked);
                assert_eq!(
                    phase(&candidate, &operation, original.phase_id).unwrap(),
                    &original
                );
            }
            let mut substituted = marked.clone();
            let RecoveryDispatch::Target { request, .. } = &mut substituted.input else {
                unreachable!()
            };
            let substituted_input = match &mut request.step {
                TargetRuntimeStep::Start(TargetReplicaInput::InitialMembershipStatus(input))
                | TargetRuntimeStep::InspectInitialMembership(input) => input,
                _ => unreachable!(),
            };
            substituted_input
                .initialize
                .effect_attempts
                .get_mut(&RecoveryEffect::TargetCommand)
                .unwrap()
                .attempt_id = Uuid::new_v4();
            substituted.input_sha256 = staged_digest(&substituted.input).unwrap().0;
            substituted
                .effect_attempts
                .get_mut(&RecoveryEffect::TargetCommand)
                .unwrap()
                .input_sha256 = substituted.input_sha256.clone();
            substituted.validate().unwrap();
            assert!(
                inspection::may_inspect_pending(&state, &operation, &substituted, 1500).is_err()
            );
        }
    }

    #[test]
    fn initial_inspection_starts_two_voters_and_resolves_original_by_typed_causal_link() {
        let (mut state, mut operation, input) = pending();
        let original = input.initialize.clone();
        let current = fixture::intent(
            &origin(&state, &operation).unwrap(),
            LifecyclePhase::InspectInitialMembership,
            input.digest().unwrap(),
            40,
            1000,
            3000,
        );
        control(&mut state, &operation, current.clone());
        operation.current_intent = Some(current.request.command_id);
        operation.pending_phase = None;
        for node in 1..=2 {
            let dispatch = inspection::next(&state, &operation, &current, 1100, 3000).unwrap();
            let RecoveryDispatch::Target { node_id, request } = &dispatch else {
                unreachable!()
            };
            assert_eq!(*node_id, node);
            assert!(matches!(
                request.step,
                TargetRuntimeStep::Start(TargetReplicaInput::InitialMembershipStatus(_))
            ));
            inspection::validate_step(&state, &operation, &current, node, request, true).unwrap();
            let response = TargetRuntimeResponse {
                node_id: node,
                command_id: current.request.command_id,
                outcome: TargetRuntimeOutcome::Started {
                    origin_sha256: input.quorum.origin_sha256.clone(),
                },
            };
            let started = retained(
                &mut state,
                &operation,
                Uuid::from_u128(2100 + node as u128),
                dispatch,
                Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
                45 + node,
            );
            inspection::validate_outcome(&state, &operation, &started, &response).unwrap();
            operation.voters.get_mut(&node).unwrap().started = Some(started.phase_id);
            assert_eq!(inspection::status_input(&state, &operation).unwrap(), input);
        }
        let association = association(&input, &current);
        let first = inspection::next(&state, &operation, &current, 1100, 3000).unwrap();
        let RecoveryDispatch::Target { node_id, request } = &first else {
            unreachable!()
        };
        assert_eq!(*node_id, 1);
        assert!(matches!(
            request.step,
            TargetRuntimeStep::InspectInitialMembership(_)
        ));
        inspection::validate_step(&state, &operation, &current, 2, request, true).unwrap();
        let dispatch = RecoveryDispatch::Target {
            node_id: 2,
            request: request.clone(),
        };
        let observation = TargetInitialMembershipStatusObservation {
            association_position: association_position(&association),
            association,
            input: input.clone(),
            status_intent: current.clone(),
            first_fact_sha256: "ab".repeat(32),
            first_log_index: 0,
            applied_log_index: 4,
            committed_log_index: 4,
            observer_node_id: 2,
            observed_term: 2,
        };
        let signed = SignedTargetInitialMembershipStatus {
            signature: fixture::sign(
                &observation,
                "kasumi.target-initial-membership-status-observation.v1",
                2,
            ),
            observation,
        };
        let response = TargetRuntimeResponse {
            node_id: 2,
            command_id: current.request.command_id,
            outcome: TargetRuntimeOutcome::InitialMembershipStatus(Box::new(signed)),
        };
        let observed = retained(
            &mut state,
            &operation,
            Uuid::from_u128(2200),
            dispatch,
            Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
            52,
        );
        inspection::validate_outcome(&state, &operation, &observed, &response).unwrap();
        state.revision = 53;
        inspection::resolve_original(&mut state, &operation, &observed).unwrap();
        operation.initialization = Some(observed.phase_id);
        quorum::established(&state, &operation).unwrap();
        let resolved = phase(&state, &operation, original.phase_id).unwrap();
        assert_eq!(resolved.input, original.input);
        assert_eq!(resolved.effect_attempts, original.effect_attempts);
        assert_eq!(
            resolved.original_credential_expires_at_ms,
            original.original_credential_expires_at_ms
        );
        assert_eq!(
            resolved.outcome,
            Some(RecoveryDispatchOutcome::InitialMembershipObserved {
                inspection_phase: observed.phase_id
            })
        );
        assert_eq!(inspection::status_input(&state, &operation).unwrap(), input);
        assert!(inspection::resolve_original(&mut state, &operation, &observed).is_err());
        let mut changed = state.clone();
        changed
            .recovery_control
            .phases
            .get_mut(&original.phase_id.to_string())
            .unwrap()
            .resolved_revision = Some(54);
        assert!(quorum::established(&changed, &operation).is_err());
    }

    #[test]
    fn initial_inspection_rejects_missing_or_substituted_original_evidence() {
        let (state, operation, input) = pending();
        for change in 0..4 {
            let mut changed = input.clone();
            match change {
                0 => {
                    changed.starts.remove(&3);
                }
                1 => {
                    changed.starts.get_mut(&1).unwrap().effect_attempts.clear();
                }
                2 => {
                    changed
                        .initialize
                        .effect_attempts
                        .get_mut(&RecoveryEffect::TargetCommand)
                        .unwrap()
                        .attempt_id = Uuid::new_v4();
                }
                _ => {
                    changed.initialize.input_sha256 = "cd".repeat(32);
                }
            }
            let current = fixture::intent(
                &origin(&state, &operation).unwrap(),
                LifecyclePhase::InspectInitialMembership,
                input.digest().unwrap(),
                40,
                1000,
                3000,
            );
            let request = TargetRuntimeRequest {
                tenant: operation.request.tenant.clone(),
                command_id: current.request.command_id,
                not_after_ms: 1500,
                step: TargetRuntimeStep::InspectInitialMembership(Box::new(changed)),
            };
            assert!(
                inspection::validate_step(&state, &operation, &current, 1, &request, false)
                    .is_err()
            );
        }
        assert!(
            serde_json::from_value::<SignedTargetInitialMembershipStatus>(
                serde_json::json!({"absent":true})
            )
            .is_err()
        );
        let original = state
            .lifecycle_control
            .as_ref()
            .unwrap()
            .intents
            .get(&input.original_intent.request.command_id)
            .unwrap();
        let RecoveryDispatch::Target { node_id, request } = &input.initialize.input else {
            unreachable!()
        };
        assert!(
            quorum::validate_quorum_step(
                &state,
                &operation,
                original,
                *node_id,
                &request.step,
                RecoveryPhase::Initialize,
                true
            )
            .is_err()
        );
    }

    #[test]
    fn initial_inspection_head_requires_current_explicit_history_fields() {
        let (mut state, operation, _) = pending();
        for field in ["initialization_attempt", "initialization_starts"] {
            let mut encoded = serde_json::to_value(&operation).unwrap();
            encoded.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<RecoveryRecord>(encoded).is_err());
        }
        state.recovery_control.operations.insert(
            operation.request.operation_id.to_string(),
            operation.clone(),
        );
        for substitute_starts in [false, true] {
            let mut incoming = state.clone();
            let changed = incoming
                .recovery_control
                .operations
                .get_mut(&operation.request.operation_id.to_string())
                .unwrap();
            if substitute_starts {
                changed.initialization_starts.insert(1, Uuid::new_v4());
            } else {
                changed.initialization_attempt = Some(Uuid::new_v4());
            }
            let rejected = recovery::validate_successor(&state, &incoming).unwrap_err();
            assert!(
                matches!(rejected.code, ErrorCode::Conflict | ErrorCode::Corruption),
                "{rejected}"
            );
        }
        let mut missing = operation;
        missing.initialization_starts.remove(&3);
        assert!(missing.validate().is_err());
    }

    #[test]
    fn initial_inspection_requires_two_started_original_members() {
        let (state, operation, current, _) = associated();
        let RecoveryDispatch::Target { request, .. } =
            inspection::next(&state, &operation, &current, 1100, 3000).unwrap()
        else {
            unreachable!()
        };
        inspection::validate_step(&state, &operation, &current, 2, &request, true).unwrap();
        for node in [3, 9] {
            assert!(
                inspection::validate_step(&state, &operation, &current, node, &request, true)
                    .is_err()
            );
        }
        let mut head = operation;
        head.voters.get_mut(&1).unwrap().started = None;
        assert!(inspection::validate_step(&state, &head, &current, 2, &request, true).is_err());
    }

    #[test]
    fn initial_inspection_rotates_read_only_routes_with_exact_original_packet_and_cap() {
        let (mut state, mut operation, current, _) = associated();
        let dispatch = inspection::next(&state, &operation, &current, 1100, 3000).unwrap();
        let mut pending = retained(
            &mut state,
            &operation,
            Uuid::from_u128(2500),
            dispatch,
            None,
            60,
        );
        pending.effect_attempts.insert(
            RecoveryEffect::TargetCommand,
            RecoveryEffectAttempt {
                attempt_id: Uuid::new_v4(),
                input_sha256: pending.input_sha256.clone(),
                admitted_at_ms: 1100,
                begun_revision: 61,
            },
        );
        state
            .recovery_control
            .phases
            .insert(pending.phase_id.to_string(), pending.clone());
        operation.pending_phase = Some(pending.phase_id);
        operation.last_phase = Some(pending.phase_id);
        operation.next_phase_sequence = pending.sequence + 1;
        state.revision = 100;
        state.recovery_control.operations.insert(
            operation.request.operation_id.to_string(),
            operation.clone(),
        );
        assert_eq!(
            inspection::retry_destination(&state, &operation, &pending, 1150).unwrap(),
            Some(2)
        );
        let RecoveryDispatch::Target { request, .. } = &pending.input else {
            unreachable!()
        };
        assert_eq!(
            inspection::retry_destination(&state, &operation, &pending, request.not_after_ms)
                .unwrap(),
            None
        );
        for change in 0..4 {
            let mut request = request.clone();
            let node_id = if change == 3 { 9 } else { 2 };
            if change == 1 {
                request.not_after_ms += 1;
            }
            if change == 2 {
                let TargetRuntimeStep::InspectInitialMembership(association) = &mut request.step
                else {
                    unreachable!()
                };
                association.initialize.input_sha256 = "cd".repeat(32);
            }
            let next = RecoveryDispatch::Target { node_id, request };
            let command = recovery::RecoveryCommand {
                authorization: authorization(&state, 1150),
                mutation: recovery::RecoveryMutation::Prepare {
                    operation_id: operation.request.operation_id,
                    phase_id: Uuid::new_v4(),
                    expected_sequence: operation.next_phase_sequence,
                    expected_pending: operation.pending_phase,
                    input: Box::new(next),
                },
            };
            let mut candidate = state.clone();
            let result = recovery::apply(&mut candidate, &command, None);
            assert_eq!(result.is_ok(), change == 0, "{change}: {result:?}");
            assert_eq!(
                phase(&candidate, &operation, pending.phase_id).unwrap(),
                &pending
            );
        }
    }

    #[test]
    fn committed_original_cause_rejects_wrong_signer_identity_and_commit_coverage() {
        let (state, operation, current, original) = associated();
        let input = inspection::status_input(&state, &operation).unwrap();
        for change in 0..8 {
            let mut cause = original.clone();
            match change {
                1 => {
                    cause.signature = fixture::sign(
                        &cause.association,
                        "kasumi.target-initialization-association.v1",
                        2,
                    )
                }
                2 => {
                    cause
                        .association
                        .start
                        .effect_attempts
                        .get_mut(&RecoveryEffect::TargetCommand)
                        .unwrap()
                        .attempt_id = Uuid::new_v4()
                }
                3 => {
                    cause
                        .association
                        .initialize
                        .effect_attempts
                        .get_mut(&RecoveryEffect::TargetCommand)
                        .unwrap()
                        .attempt_id = Uuid::new_v4()
                }
                4 => cause.association.control_root.public_key = "66".repeat(32),
                _ => {}
            }
            if (2..=4).contains(&change) {
                cause.signature = fixture::sign(
                    &cause.association,
                    "kasumi.target-initialization-association.v1",
                    1,
                );
            }
            let mut observation = TargetInitialMembershipStatusObservation {
                association_position: association_position(&cause),
                association: cause,
                input: input.clone(),
                status_intent: current.clone(),
                first_fact_sha256: "ab".repeat(32),
                first_log_index: 0,
                applied_log_index: 4,
                committed_log_index: 4,
                observer_node_id: 2,
                observed_term: 2,
            };
            match change {
                5 => observation.association_position.index = 5,
                6 => observation.association_position.command_sha256 = "cc".repeat(32),
                7 => observation.association_position.index = 1,
                _ => {}
            }
            let signed = SignedTargetInitialMembershipStatus {
                signature: fixture::sign(
                    &observation,
                    "kasumi.target-initial-membership-status-observation.v1",
                    2,
                ),
                observation,
            };
            let response = TargetRuntimeResponse {
                node_id: 2,
                command_id: current.request.command_id,
                outcome: TargetRuntimeOutcome::InitialMembershipStatus(Box::new(signed)),
            };
            let mut candidate = state.clone();
            let dispatch = RecoveryDispatch::Target {
                node_id: 2,
                request: Box::new(TargetRuntimeRequest {
                    tenant: operation.request.tenant.clone(),
                    command_id: current.request.command_id,
                    not_after_ms: 1500,
                    step: TargetRuntimeStep::InspectInitialMembership(Box::new(input.clone())),
                }),
            };
            let observed = retained(
                &mut candidate,
                &operation,
                Uuid::new_v4(),
                dispatch,
                Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
                60,
            );
            let result = inspection::validate_outcome(&candidate, &operation, &observed, &response);
            assert_eq!(result.is_ok(), change == 0, "{change}: {result:?}");
        }
        let retired = serde_json::json!({"InspectInitialAssociation": input});
        assert!(serde_json::from_value::<TargetRuntimeStep>(retired).is_err());
    }
}
fn observe(
    state: &mut TenantState,
    operation: &mut RecoveryRecord,
    attempt: &TargetCompletionAttempt,
) -> RecoveryPhaseRecord {
    let input = status_input(state, operation).unwrap();
    let intent = fixture::intent(
        &attempt.origin,
        LifecyclePhase::InspectCompletionAttempt,
        input.digest().unwrap(),
        20,
        1000,
        2000,
    );
    control(state, operation, intent.clone());
    let observation = TargetCompletionAttemptStatusObservation {
        input: input.clone(),
        status_intent: intent.clone(),
        attempt: attempt.clone(),
        observer_node_id: 1,
        observed_revision: 20,
        observed_term: 1,
    };
    let signed = SignedTargetCompletionAttemptStatus {
        signature: fixture::sign(
            &observation,
            "kasumi.target-completion-attempt-status-observation.v1",
            1,
        ),
        observation,
    };
    let response = TargetRuntimeResponse {
        node_id: 1,
        command_id: intent.request.command_id,
        outcome: TargetRuntimeOutcome::CompletionAttemptStatus(Box::new(signed)),
    };
    let observed = retained(
        state,
        operation,
        Uuid::from_u128(700),
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: operation.request.tenant.clone(),
                command_id: intent.request.command_id,
                not_after_ms: 1500,
                step: TargetRuntimeStep::InspectCompletionAttempt(Box::new(input)),
            }),
        },
        Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
        25,
    );
    validate_outcome(state, operation, &observed, &response).unwrap();
    state.revision = 26;
    resolve_prior(state, operation, &observed, &response).unwrap();
    operation.completion_preparation = Some(observed.phase_id);
    operation.current_intent = Some(intent.request.command_id);
    operation.pending_phase = None;
    observed
}
#[test]
fn lost_prepare_reply_and_expired_phase_require_persisted_positive_status_before_resolution() {
    let (mut state, mut operation, attempt) = fixture_state();
    let original = original(&state, &operation).unwrap().clone();
    assert!(original.outcome.is_none());
    assert!(resolution_input(&state, &operation).is_err());
    assert_eq!(
        fresh_phase(&state, &operation).unwrap(),
        LifecyclePhase::InspectCompletionAttempt
    );
    let observed = observe(&mut state, &mut operation, &attempt);
    assert_eq!(preparation(&state, &operation).unwrap(), &attempt);
    assert_eq!(
        status_input(&state, &operation)
            .unwrap()
            .original_dispatch_not_after_ms,
        500
    );
    let resolved = phase(&state, &operation, original.phase_id).unwrap();
    assert_eq!(resolved.input, original.input);
    assert_eq!(
        resolved.outcome,
        Some(RecoveryDispatchOutcome::PreparationObserved {
            status_phase: observed.phase_id
        })
    );
    assert_eq!(
        fresh_phase(&state, &operation).unwrap(),
        LifecyclePhase::ResolveComplete
    );

    let input = resolution_input(&state, &operation).unwrap();
    let intent = fixture::intent(
        &attempt.origin,
        LifecyclePhase::ResolveComplete,
        input.digest().unwrap(),
        30,
        1100,
        2000,
    );
    let request = TargetRuntimeRequest {
        tenant: operation.request.tenant.clone(),
        command_id: intent.request.command_id,
        not_after_ms: 1900,
        step: TargetRuntimeStep::ResolveComplete(Box::new(input)),
    };
    validate_step(&state, &operation, &intent, 1, &request, false).unwrap();
    let mut changed = state.clone();
    changed
        .recovery_control
        .phases
        .get_mut(&observed.phase_id.to_string())
        .unwrap()
        .resolved_revision = Some(30);
    assert!(validate_step(&changed, &operation, &intent, 1, &request, false).is_err());
    let mut changed = request;
    if let TargetRuntimeStep::ResolveComplete(input) = &mut changed.step {
        input.attempt.position.index += 1;
    }
    assert!(validate_step(&state, &operation, &intent, 1, &changed, false).is_err());
}
#[test]
fn absence_or_substituted_status_cannot_install_preparation_evidence() {
    let (mut state, mut operation, mut attempt) = fixture_state();
    assert!(preparation(&state, &operation).is_err());
    assert!(resolution_input(&state, &operation).is_err());
    let expected = status_input(&state, &operation).unwrap();
    attempt.dispatch_not_after_ms -= 1;
    assert!(expected.matches(&attempt).is_err());
    let (_, _, exact) = fixture_state();
    let observed = observe(&mut state, &mut operation, &exact);
    let mut original = original(&state, &operation).unwrap().clone();
    original.prepared_revision = observed.prepared_revision;
    assert!(validate_link(&state, &operation, &original, observed.phase_id, false).is_err());
}
fn sealed_fixture() -> (TenantState, RecoveryRecord, TargetCompletionAttempt) {
    let (mut state, mut operation, attempt) = fixture_state();
    observe(&mut state, &mut operation, &attempt);
    let input = resolution_input(&state, &operation).unwrap();
    let intent = fixture::intent(
        &attempt.origin,
        LifecyclePhase::ResolveComplete,
        input.digest().unwrap(),
        30,
        1100,
        2000,
    );
    control(&mut state, &operation, intent.clone());
    operation.current_intent = Some(intent.request.command_id);
    let fact = TargetCompletionResolutionFact {
        input: input.clone(),
        resolution_intent: intent.clone(),
        admitted_at_ms: 1101,
        dispatch_not_after_ms: 1900,
        revision: 14,
        position: TargetCommitPosition {
            index: 3,
            term: 1,
            leader_node_id: 1,
            command_sha256: "44".repeat(32),
        },
        terminal: TargetCompletionTerminal::Sealed,
    };
    fact.validate().unwrap();
    let observation = TargetCompletionResolutionObservation {
        fact,
        observation_intent: intent.clone(),
        observer_node_id: 1,
        observed_revision: 14,
        observed_term: 1,
    };
    let signed = SignedTargetCompletionResolution {
        signature: fixture::sign(
            &observation,
            "kasumi.resolved-target-completion-observation.v1",
            1,
        ),
        observation,
    };
    let response = TargetRuntimeResponse {
        command_id: intent.request.command_id,
        node_id: 1,
        outcome: TargetRuntimeOutcome::ResolvedCompletion(Box::new(signed)),
    };
    let id = Uuid::from_u128(800);
    let record = retained(
        &mut state,
        &operation,
        id,
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: operation.request.tenant.clone(),
                command_id: intent.request.command_id,
                not_after_ms: 1900,
                step: TargetRuntimeStep::ResolveComplete(Box::new(input)),
            }),
        },
        Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
        31,
    );
    operation.completion_resolution_attempt = Some(id);
    validate_outcome(&state, &operation, &record, &response).unwrap();
    operation.completion_terminal = Some(id);
    validate_progress(&state, &operation).unwrap();
    operation.pending_phase = None;
    operation.last_phase = Some(id);
    operation.next_phase_sequence = record.sequence + 1;
    operation.updated_revision = 32;
    state.revision = 32;
    state.recovery_control.operations.insert(
        operation.request.operation_id.to_string(),
        operation.clone(),
    );
    (state, operation, attempt)
}
#[test]
fn sealed_terminal_is_retained_distinctly_and_cannot_enter_activation_inspection() {
    let (state, mut operation, attempt) = sealed_fixture();
    assert_eq!(
        fresh_phase(&state, &operation).unwrap(),
        LifecyclePhase::Complete
    );
    assert_eq!(
        attempts::next_input(&state, &operation)
            .unwrap()
            .predecessor,
        Some(
            terminal(&state, &operation)
                .unwrap()
                .sealed_reference()
                .unwrap()
        )
    );
    assert!(
        validate_inspected_terminal(&state, &operation, &fixture::completion(&attempt)).is_err()
    );
    operation.activation_attempt = Some(Uuid::from_u128(900));
    assert!(validate_progress(&state, &operation).is_err());
}

#[test]
fn expired_unknown_resolver_uses_only_exact_positive_terminal_status() {
    for committed in [false, true] {
        let (mut state, mut operation, attempt) = fixture_state();
        observe(&mut state, &mut operation, &attempt);
        let input = resolution_input(&state, &operation).unwrap();
        let intent = fixture::intent(
            &attempt.origin,
            LifecyclePhase::ResolveComplete,
            input.digest().unwrap(),
            30,
            1100,
            2000,
        );
        control(&mut state, &operation, intent.clone());
        let resolver_id = Uuid::from_u128(850);
        let resolver = retained(
            &mut state,
            &operation,
            resolver_id,
            RecoveryDispatch::Target {
                node_id: 1,
                request: Box::new(TargetRuntimeRequest {
                    tenant: operation.request.tenant.clone(),
                    command_id: intent.request.command_id,
                    not_after_ms: 1900,
                    step: TargetRuntimeStep::ResolveComplete(Box::new(input.clone())),
                }),
            },
            None,
            31,
        );
        operation.completion_resolution_attempt = Some(resolver_id);
        operation.current_intent = Some(intent.request.command_id);
        assert_eq!(
            fresh_phase(&state, &operation).unwrap(),
            LifecyclePhase::InspectCompletionResolution
        );
        assert!(terminal(&state, &operation).is_err());
        let status_input = terminal_status_input(&state, &operation).unwrap();
        let status = fixture::intent(
            &attempt.origin,
            LifecyclePhase::InspectCompletionResolution,
            status_input.digest().unwrap(),
            40,
            2500,
            4000,
        );
        control(&mut state, &operation, status.clone());
        let fact = TargetCompletionResolutionFact {
            input,
            resolution_intent: intent,
            admitted_at_ms: 1101,
            dispatch_not_after_ms: 1900,
            revision: 14,
            position: TargetCommitPosition {
                index: 3,
                term: 1,
                leader_node_id: 1,
                command_sha256: "44".repeat(32),
            },
            terminal: if committed {
                TargetCompletionTerminal::Committed(Box::new(fixture::completion(&attempt)))
            } else {
                TargetCompletionTerminal::Sealed
            },
        };
        let observation = TargetCompletionTerminalStatusObservation {
            input: status_input.clone(),
            status_intent: status.clone(),
            fact: fact.clone(),
            observer_node_id: 1,
            observed_revision: 14,
            observed_term: 1,
        };
        let signed = SignedTargetCompletionTerminalStatus {
            signature: fixture::sign(
                &observation,
                "kasumi.target-completion-terminal-status-observation.v1",
                1,
            ),
            observation,
        };
        kasumi_serving::verify_target_completion_terminal_status(&status_input, &signed).unwrap();
        let response = TargetRuntimeResponse {
            command_id: status.request.command_id,
            node_id: 1,
            outcome: TargetRuntimeOutcome::CompletionTerminalStatus(Box::new(signed.clone())),
        };
        let status_id = Uuid::from_u128(860);
        let observed = retained(
            &mut state,
            &operation,
            status_id,
            RecoveryDispatch::Target {
                node_id: 1,
                request: Box::new(TargetRuntimeRequest {
                    tenant: operation.request.tenant.clone(),
                    command_id: status.request.command_id,
                    not_after_ms: 3500,
                    step: TargetRuntimeStep::InspectCompletionResolution(Box::new(
                        status_input.clone(),
                    )),
                }),
            },
            Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
            41,
        );
        validate_outcome(&state, &operation, &observed, &response).unwrap();
        state.revision = 42;
        resolve_resolver(&mut state, &operation, &observed).unwrap();
        let resolved = phase(&state, &operation, resolver_id).unwrap().clone();
        assert_eq!(resolved.input, resolver.input);
        assert_eq!(
            resolved.original_credential_expires_at_ms,
            resolver.original_credential_expires_at_ms
        );
        assert_eq!(
            resolved.outcome,
            Some(RecoveryDispatchOutcome::TerminalObserved {
                status_phase: status_id
            })
        );
        operation.completion_terminal = Some(status_id);
        validate_progress(&state, &operation).unwrap();
        assert_eq!(terminal(&state, &operation).unwrap(), &fact);
        if committed {
            assert_eq!(
                fresh_phase(&state, &operation).unwrap(),
                LifecyclePhase::InspectTarget
            );
            validate_inspected_terminal(&state, &operation, &fixture::completion(&attempt))
                .unwrap();
        } else {
            assert_eq!(
                fresh_phase(&state, &operation).unwrap(),
                LifecyclePhase::Complete
            );
            assert_eq!(
                attempts::next_input(&state, &operation)
                    .unwrap()
                    .predecessor,
                Some(fact.sealed_reference().unwrap())
            );
        }
        let mut changed = signed.clone();
        changed.observation.fact.dispatch_not_after_ms += 1;
        changed.signature = fixture::sign(
            &changed.observation,
            "kasumi.target-completion-terminal-status-observation.v1",
            1,
        );
        assert!(
            kasumi_serving::verify_target_completion_terminal_status(&status_input, &changed)
                .is_err()
        );
        let mut wrong_domain = signed;
        wrong_domain.signature = fixture::sign(
            &wrong_domain.observation,
            "kasumi.resolved-target-completion-observation.v1",
            1,
        );
        assert!(
            kasumi_serving::verify_target_completion_terminal_status(&status_input, &wrong_domain)
                .is_err()
        );
        let mut earlier = observed;
        earlier.prepared_revision = resolver.prepared_revision;
        state
            .recovery_control
            .phases
            .insert(status_id.to_string(), earlier);
        assert!(validate_resolver_link(&state, &operation, &resolved, status_id).is_err());
    }
}

#[test]
fn terminal_status_absence_or_new_resolver_identity_has_no_valid_evidence_form() {
    assert!(
        serde_json::from_value::<SignedTargetCompletionTerminalStatus>(
            serde_json::json!({"absent": true})
        )
        .is_err()
    );
    let (mut state, mut operation, attempt) = fixture_state();
    observe(&mut state, &mut operation, &attempt);
    assert!(terminal_status_input(&state, &operation).is_err());
    assert!(terminal(&state, &operation).is_err());
}

/// The first installed node has no startup response. Its original request stays
/// unknown while the other two installed nodes can start under the same intent.
#[test]
fn established_receiver_routes_around_unknown_start_without_unanimous_reopening() {
    let (mut state, mut operation, attempt) = fixture_state();
    let input = status_input(&state, &operation).unwrap();
    let current = fixture::intent(
        &attempt.origin,
        LifecyclePhase::InspectCompletionAttempt,
        input.digest().unwrap(),
        20,
        1000,
        2000,
    );
    control(&mut state, &operation, current.clone());
    operation.current_intent = Some(current.request.command_id);
    operation.pending_phase = None;
    let first = next(&state, &operation, &current, 1100, 2000).unwrap();
    let RecoveryDispatch::Target { node_id, request } = &first else {
        panic!("startup required");
    };
    assert_eq!(*node_id, 1);
    assert!(matches!(request.step, TargetRuntimeStep::Start(_)));
    let original_request = request.clone();
    let first_phase = retained(
        &mut state,
        &operation,
        Uuid::from_u128(920),
        first,
        None,
        21,
    );
    operation.voters.get_mut(&1).unwrap().start_attempt = Some(first_phase.phase_id);
    operation.last_phase = Some(first_phase.phase_id);
    operation.pending_phase = Some(first_phase.phase_id);
    assert_eq!(
        quorum::retry_destination(
            &state,
            &operation,
            current.request.command_id,
            1,
            &original_request.step
        )
        .unwrap(),
        2
    );
    let retry = RecoveryDispatch::Target {
        node_id: 2,
        request: original_request.clone(),
    };
    assert!(quorum::completion_route_retry(&first_phase, &retry, 1100));
    assert!(!quorum::completion_route_retry(
        &first_phase,
        &retry,
        original_request.not_after_ms
    ));
    for node in [2, 3] {
        let dispatch = if node == 2 {
            retry.clone()
        } else {
            let dispatch = next(&state, &operation, &current, 1100, 2000).unwrap();
            assert!(
                matches!(&dispatch, RecoveryDispatch::Target { node_id: 3, request }
                if matches!(request.step, TargetRuntimeStep::Start(_)))
            );
            dispatch
        };
        let response = TargetRuntimeResponse {
            node_id: node,
            command_id: current.request.command_id,
            outcome: TargetRuntimeOutcome::Started {
                origin_sha256: attempt.input.quorum.origin_sha256.clone(),
            },
        };
        let record = retained(
            &mut state,
            &operation,
            Uuid::from_u128(920 + u128::from(node)),
            dispatch,
            Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
            21 + node,
        );
        validate_outcome(&state, &operation, &record, &response).unwrap();
        let progress = operation.voters.get_mut(&node).unwrap();
        progress.start_attempt = Some(record.phase_id);
        progress.started = Some(record.phase_id);
        operation.last_phase = Some(record.phase_id);
        operation.pending_phase = None;
    }
    assert!(!quorum::all_started(&state, &operation, current.request.command_id).unwrap());
    let RecoveryDispatch::Target { node_id, request } =
        next(&state, &operation, &current, 1100, 2000).unwrap()
    else {
        panic!("positive receiver observation required");
    };
    assert_eq!(node_id, 2);
    assert!(matches!(
        request.step,
        TargetRuntimeStep::InspectCompletionAttempt(_)
    ));
    validate_step(&state, &operation, &current, node_id, &request, true).unwrap();
    assert!(validate_step(&state, &operation, &current, 1, &request, true).is_err());
    assert!(
        phase(&state, &operation, first_phase.phase_id)
            .unwrap()
            .outcome
            .is_none()
    );
    assert_eq!(
        quorum::retry_destination(
            &state,
            &operation,
            current.request.command_id,
            2,
            &request.step
        )
        .unwrap(),
        3
    );
    // Startup replies do not replace the required materialization proof or a
    // signed positive target observation; neither original outcome is invented.
    assert!(preparation(&state, &operation).is_err());
    operation.voters.get_mut(&1).unwrap().materialization = None;
    assert!(next(&state, &operation, &current, 1100, 2000).is_err());
}

#[test]
fn fresh_completion_inspection_starts_the_voter_missed_by_the_previous_majority() {
    let (mut state, mut operation, attempt) = fixture_state();
    let input = status_input(&state, &operation).unwrap();
    let previous = fixture::intent(
        &attempt.origin,
        LifecyclePhase::InspectCompletionAttempt,
        input.digest().unwrap(),
        20,
        1000,
        2000,
    );
    control(&mut state, &operation, previous.clone());
    operation.current_intent = Some(previous.request.command_id);
    operation.pending_phase = None;
    for node in [1, 2] {
        let dispatch = next(&state, &operation, &previous, 1100, 2000).unwrap();
        assert!(
            matches!(&dispatch, RecoveryDispatch::Target { node_id, request }
            if *node_id == node && matches!(request.step, TargetRuntimeStep::Start(_)))
        );
        let record = retained(
            &mut state,
            &operation,
            Uuid::from_u128(970 + u128::from(node)),
            dispatch,
            Some(RecoveryDispatchOutcome::Target(Box::new(
                TargetRuntimeResponse {
                    node_id: node,
                    command_id: previous.request.command_id,
                    outcome: TargetRuntimeOutcome::Started {
                        origin_sha256: attempt.input.quorum.origin_sha256.clone(),
                    },
                },
            ))),
            21 + node,
        );
        let voter = operation.voters.get_mut(&node).unwrap();
        voter.start_attempt = Some(record.phase_id);
        voter.started = Some(record.phase_id);
    }
    let fresh = fixture::intent(
        &attempt.origin,
        LifecyclePhase::InspectCompletionAttempt,
        input.digest().unwrap(),
        30,
        2001,
        3000,
    );
    control(&mut state, &operation, fresh.clone());
    operation.current_intent = Some(fresh.request.command_id);
    assert!(
        quorum::ready_nodes(&state, &operation, fresh.request.command_id)
            .unwrap()
            .is_empty()
    );
    let dispatch = next(&state, &operation, &fresh, 2100, 3000).unwrap();
    let RecoveryDispatch::Target { node_id, request } = dispatch else {
        panic!("a newly authorized startup is required");
    };
    assert_eq!(node_id, 3);
    assert_eq!(request.command_id, fresh.request.command_id);
    assert!(matches!(
        request.step,
        TargetRuntimeStep::Start(TargetReplicaInput::CompletionAttemptStatus(_))
    ));
    validate_step(&state, &operation, &fresh, node_id, &request, true).unwrap();
    assert!(preparation(&state, &operation).is_err());
}

#[test]
fn complete_mutation_retry_includes_initialized_leader_without_new_start() {
    let (mut state, mut operation, attempt) = fixture_state();
    let current = attempt.intent.clone();
    let original = TargetRuntimeRequest {
        tenant: operation.request.tenant.clone(),
        command_id: current.request.command_id,
        not_after_ms: attempt.dispatch_not_after_ms,
        step: TargetRuntimeStep::PrepareComplete(attempt.input.clone()),
    };
    for node in [1, 2] {
        let response = TargetRuntimeResponse {
            node_id: node,
            command_id: current.request.command_id,
            outcome: TargetRuntimeOutcome::Started {
                origin_sha256: attempt.input.quorum.origin_sha256.clone(),
            },
        };
        let started = retained(
            &mut state,
            &operation,
            Uuid::from_u128(940 + u128::from(node)),
            RecoveryDispatch::Target {
                node_id: node,
                request: Box::new(TargetRuntimeRequest {
                    step: TargetRuntimeStep::Start(TargetReplicaInput::Completion(
                        attempt.input.clone(),
                    )),
                    ..original.clone()
                }),
            },
            Some(RecoveryDispatchOutcome::Target(Box::new(response))),
            30 + node,
        );
        let progress = operation.voters.get_mut(&node).unwrap();
        progress.start_attempt = Some(started.phase_id);
        progress.started = Some(started.phase_id);
    }
    assert_eq!(
        quorum::ready_nodes(&state, &operation, current.request.command_id).unwrap(),
        vec![1, 2]
    );
    assert_eq!(
        quorum::retry_destination(
            &state,
            &operation,
            current.request.command_id,
            2,
            &original.step,
        )
        .unwrap(),
        3
    );
    validate_step(&state, &operation, &current, 3, &original, true).unwrap();
    assert!(
        quorum::require_eligible_observer(&state, &operation, current.request.command_id, 3)
            .is_err()
    );

    let mut missing_initialization = operation.clone();
    missing_initialization.initialization = None;
    assert!(
        validate_step(
            &state,
            &missing_initialization,
            &current,
            3,
            &original,
            true
        )
        .is_err()
    );
    assert!(
        quorum::retry_destination(
            &state,
            &missing_initialization,
            current.request.command_id,
            2,
            &original.step,
        )
        .is_err()
    );

    let mut missing_materialization = operation.clone();
    missing_materialization
        .voters
        .get_mut(&3)
        .unwrap()
        .materialization = None;
    assert!(
        validate_step(
            &state,
            &missing_materialization,
            &current,
            3,
            &original,
            true
        )
        .is_err()
    );
    let mut different_input = original.clone();
    let TargetRuntimeStep::PrepareComplete(input) = &mut different_input.step else {
        unreachable!()
    };
    input.quorum.origin_sha256 = "00".repeat(32);
    assert!(validate_step(&state, &operation, &current, 3, &different_input, true).is_err());
}

#[test]
fn complete_reducer_rejects_both_original_cap_substitutions_before_inserting_phase() {
    let (mut state, mut operation, attempt) = fixture_state();
    let original_id = operation.completion_preparation_attempt.unwrap();
    let mut original = phase(&state, &operation, original_id).unwrap().clone();
    let observation = TargetCompletionAttemptObservation {
        attempt: attempt.clone(),
        observer_node_id: 1,
        observed_revision: attempt.revision,
        observed_term: attempt.position.term,
    };
    original.outcome = Some(RecoveryDispatchOutcome::Target(Box::new(
        TargetRuntimeResponse {
            command_id: attempt.intent.request.command_id,
            node_id: 1,
            outcome: TargetRuntimeOutcome::PreparedCompletion(Box::new(
                SignedTargetCompletionAttempt {
                    signature: fixture::sign(
                        &observation,
                        "kasumi.prepared-target-completion-observation.v1",
                        1,
                    ),
                    observation,
                },
            )),
        },
    )));
    original.resolved_revision = Some(17);
    state
        .recovery_control
        .phases
        .insert(original_id.to_string(), original);
    operation.completion_preparation = Some(original_id);
    operation.pending_phase = None;
    operation.current_intent = Some(attempt.intent.request.command_id);
    let started = retained(
        &mut state,
        &operation,
        Uuid::from_u128(930),
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: operation.request.tenant.clone(),
                command_id: attempt.intent.request.command_id,
                not_after_ms: 500,
                step: TargetRuntimeStep::Start(TargetReplicaInput::Completion(
                    attempt.input.clone(),
                )),
            }),
        },
        Some(RecoveryDispatchOutcome::Target(Box::new(
            TargetRuntimeResponse {
                node_id: 1,
                command_id: attempt.intent.request.command_id,
                outcome: TargetRuntimeOutcome::Started {
                    origin_sha256: attempt.input.quorum.origin_sha256.clone(),
                },
            },
        ))),
        14,
    );
    operation.voters.get_mut(&1).unwrap().started = Some(started.phase_id);
    operation.voters.get_mut(&1).unwrap().start_attempt = Some(started.phase_id);
    state.revision = 101;
    state.recovery_control.operations.insert(
        operation.request.operation_id.to_string(),
        operation.clone(),
    );
    let context = RequestContext {
        tenant: state.tenant.clone(),
        principal: "operator".into(),
        scopes: BTreeSet::from([Action::Admin]),
        request_id: "cap-admission".into(),
        authorization: RequestAuthorization::service_identity(),
    };
    for cap in [
        attempt.dispatch_not_after_ms - 1,
        attempt.dispatch_not_after_ms + 1,
        attempt.dispatch_not_after_ms,
    ] {
        let mut candidate = state.clone();
        let id = Uuid::new_v4();
        let command = super::super::RecoveryCommand {
            authorization: super::super::RecoveryAuthorization {
                context: context.clone(),
                policy_epoch: state.policy_epoch,
                admitted_at_ms: 300,
                expires_at_ms: 2000,
            },
            mutation: super::super::RecoveryMutation::Prepare {
                operation_id: operation.request.operation_id,
                phase_id: id,
                expected_sequence: operation.next_phase_sequence,
                expected_pending: None,
                input: Box::new(RecoveryDispatch::Target {
                    node_id: 1,
                    request: Box::new(TargetRuntimeRequest {
                        tenant: operation.request.tenant.clone(),
                        command_id: attempt.intent.request.command_id,
                        not_after_ms: cap,
                        step: TargetRuntimeStep::Complete(attempt.input.clone()),
                    }),
                }),
            },
        };
        let applied = super::super::apply(&mut candidate, &command, None);
        if cap == attempt.dispatch_not_after_ms {
            assert!(applied.is_ok(), "{applied:?}");
            assert!(
                candidate
                    .recovery_control
                    .phases
                    .contains_key(&id.to_string())
            );
        } else {
            let kasumi_query::ReadFailure::Query(error) = applied.unwrap_err() else {
                panic!("expected deterministic original-deadline rejection");
            };
            assert_eq!(error.code, ErrorCode::Conflict);
            assert!(error.message.contains("original deadline"), "{error}");
            assert_eq!(candidate.recovery_control, state.recovery_control);
        }
    }
}

fn linked_birth(
    state: &mut TenantState,
    operation: &mut RecoveryRecord,
    revision: u64,
    admitted_at_ms: u64,
    cap: u64,
) -> (TargetCompletionAttempt, RecoveryPhaseRecord) {
    let input = attempts::next_input(state, operation).unwrap();
    let index = terminal(state, operation).unwrap().position.index + 1;
    let attempt = fixture::attempt(
        &origin(state, operation).unwrap(),
        input.predecessor.clone(),
        revision,
        index,
        admitted_at_ms,
        cap,
    );
    assert_eq!(attempt.input, input);
    let intent = attempt.intent.clone();
    state
        .lifecycle_control
        .as_mut()
        .map(std::sync::Arc::make_mut)
        .unwrap()
        .intents
        .insert(intent.request.command_id, intent.clone());
    let birth = retained(
        state,
        operation,
        intent.request.command_id,
        RecoveryDispatch::ControlIntent(Box::new(intent.request.clone())),
        Some(RecoveryDispatchOutcome::ControlIntent(Box::new(intent))),
        revision - 1,
    );
    attempts::install(state, operation, &birth).unwrap();
    operation.pending_phase = None;
    operation.last_phase = Some(birth.phase_id);
    operation.next_phase_sequence = birth.sequence + 1;
    operation.updated_revision = revision;
    state.revision = revision;
    state.recovery_control.operations.insert(
        operation.request.operation_id.to_string(),
        operation.clone(),
    );
    attempts::validate_history(state).unwrap();
    (attempt, birth)
}
fn linked_preparation(
    state: &mut TenantState,
    operation: &mut RecoveryRecord,
    attempt: &TargetCompletionAttempt,
) {
    let observation = TargetCompletionAttemptObservation {
        attempt: attempt.clone(),
        observer_node_id: 1,
        observed_revision: attempt.revision,
        observed_term: attempt.position.term,
    };
    let response = TargetRuntimeResponse {
        command_id: attempt.intent.request.command_id,
        node_id: 1,
        outcome: TargetRuntimeOutcome::PreparedCompletion(Box::new(
            SignedTargetCompletionAttempt {
                signature: fixture::sign(
                    &observation,
                    "kasumi.prepared-target-completion-observation.v1",
                    1,
                ),
                observation,
            },
        )),
    };
    let record = retained(
        state,
        operation,
        Uuid::from_u128(10_000 + u128::from(attempt.intent.revision)),
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: operation.request.tenant.clone(),
                command_id: attempt.intent.request.command_id,
                not_after_ms: attempt.dispatch_not_after_ms,
                step: TargetRuntimeStep::PrepareComplete(attempt.input.clone()),
            }),
        },
        Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
        attempt.intent.revision + 1,
    );
    operation.completion_preparation_attempt = Some(record.phase_id);
    operation.completion_preparation = Some(record.phase_id);
    validate_outcome(state, operation, &record, &response).unwrap();
    super::super::validate_frozen_input(state, operation, &record).unwrap();
    state.recovery_control.operations.insert(
        operation.request.operation_id.to_string(),
        operation.clone(),
    );
}
fn seal_linked(
    state: &mut TenantState,
    operation: &mut RecoveryRecord,
    attempt: &TargetCompletionAttempt,
    revision: u64,
    admitted_at_ms: u64,
) {
    let input = resolution_input(state, operation).unwrap();
    let intent = fixture::intent(
        &attempt.origin,
        LifecyclePhase::ResolveComplete,
        input.digest().unwrap(),
        revision,
        admitted_at_ms,
        admitted_at_ms + 900,
    );
    control(state, operation, intent.clone());
    operation.current_intent = Some(intent.request.command_id);
    let fact = TargetCompletionResolutionFact {
        input: input.clone(),
        resolution_intent: intent.clone(),
        admitted_at_ms: admitted_at_ms + 1,
        dispatch_not_after_ms: admitted_at_ms + 800,
        revision: attempt.revision + 1,
        position: TargetCommitPosition {
            index: attempt.position.index + 1,
            term: 1,
            leader_node_id: 1,
            command_sha256: "44".repeat(32),
        },
        terminal: TargetCompletionTerminal::Sealed,
    };
    fact.validate().unwrap();
    let observation = TargetCompletionResolutionObservation {
        fact,
        observation_intent: intent.clone(),
        observer_node_id: 1,
        observed_revision: attempt.revision + 1,
        observed_term: 1,
    };
    let response = TargetRuntimeResponse {
        command_id: intent.request.command_id,
        node_id: 1,
        outcome: TargetRuntimeOutcome::ResolvedCompletion(Box::new(
            SignedTargetCompletionResolution {
                signature: fixture::sign(
                    &observation,
                    "kasumi.resolved-target-completion-observation.v1",
                    1,
                ),
                observation,
            },
        )),
    };
    let record = retained(
        state,
        operation,
        Uuid::from_u128(20_000 + u128::from(revision)),
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: operation.request.tenant.clone(),
                command_id: intent.request.command_id,
                not_after_ms: admitted_at_ms + 800,
                step: TargetRuntimeStep::ResolveComplete(Box::new(input)),
            }),
        },
        Some(RecoveryDispatchOutcome::Target(Box::new(response.clone()))),
        revision + 1,
    );
    operation.completion_resolution_attempt = Some(record.phase_id);
    validate_outcome(state, operation, &record, &response).unwrap();
    operation.completion_terminal = Some(record.phase_id);
    operation.last_phase = Some(record.phase_id);
    operation.next_phase_sequence = record.sequence + 1;
    operation.updated_revision = revision + 2;
    state.revision = revision + 2;
    state.recovery_control.operations.insert(
        operation.request.operation_id.to_string(),
        operation.clone(),
    );
    validate_progress(state, operation).unwrap();
}

#[test]
fn sealed_completion_successor_preserves_exact_old_proof_context_and_rejects_replay() {
    let (mut state, mut operation, _) = sealed_fixture();
    let old = operation.clone();
    let before = state.clone();
    let old_phases = state.recovery_control.phases.clone();
    let predecessor = terminal(&state, &operation)
        .unwrap()
        .sealed_reference()
        .unwrap();
    let (next, birth) = linked_birth(&mut state, &mut operation, 100, 2100, 2500);
    assert_ne!(operation.completion_intent, old.completion_intent);
    assert_eq!(next.input.predecessor, Some(predecessor));
    assert_eq!(operation.completion_predecessor, old.completion_terminal);
    assert!(operation.completion_preparation_attempt.is_none());
    assert!(operation.completion_preparation.is_none());
    assert!(operation.completion_resolution_attempt.is_none());
    assert!(operation.completion_terminal.is_none());
    assert!(operation.completion_attempt.is_none());
    for (key, row) in old_phases.iter() {
        assert_eq!(state.recovery_control.phases.get(key), Some(row));
        if row.phase == RecoveryPhase::Complete {
            let view = attempts::for_phase(&state, &operation, row).unwrap();
            assert_eq!(view.completion_intent, old.completion_intent);
            super::super::validate_frozen_input(&state, &view, row).unwrap();
            if let Some(outcome) = &row.outcome {
                super::super::validate_outcome(&state, &view, row, outcome).unwrap();
            }
        }
    }
    super::super::validate_successor(&before, &state).unwrap();
    let immutable = state.recovery_control.clone();
    assert!(attempts::install(&mut state, &mut operation, &birth).is_err());
    assert_eq!(state.recovery_control, immutable);
    // A forged branch from an old in-memory cursor cannot archive it twice.
    let mut stale = old;
    assert!(attempts::install(&mut state, &mut stale, &birth).is_err());
    assert_eq!(state.recovery_control, immutable);
}

#[test]
fn completion_successor_requires_exact_positive_sealed_original_and_origin() {
    let (state, operation, _) = fixture_state();
    assert!(attempts::next_input(&state, &operation).is_err());
    let (state, operation, attempt) = sealed_fixture();
    for mutation in 0..4 {
        let mut changed = state.clone();
        let mut head = operation.clone();
        match mutation {
            0 => head.completion_terminal = None,
            1 => head.completion = head.completion_terminal,
            2 => {
                let row = changed
                    .recovery_control
                    .phases
                    .get_mut(&head.completion_terminal.unwrap().to_string())
                    .unwrap();
                let Some(RecoveryDispatchOutcome::Target(response)) = &mut row.outcome else {
                    panic!()
                };
                let TargetRuntimeOutcome::ResolvedCompletion(signed) = &mut response.outcome else {
                    panic!()
                };
                signed.observation.fact.terminal =
                    TargetCompletionTerminal::Committed(Box::new(fixture::completion(&attempt)));
            }
            3 => head.request.operation_id = Uuid::from_u128(777_777),
            _ => unreachable!(),
        }
        assert!(
            attempts::next_input(&changed, &head).is_err(),
            "mutation {mutation}"
        );
    }
    let (mut changed, mut head, _) = sealed_fixture();
    linked_birth(&mut changed, &mut head, 100, 2100, 2500);
    head.completion_predecessor = head.completion_preparation_attempt;
    // Removing the predecessor changes the original canonical completion digest.
    assert!(
        completion::validate_original_intent(
            &origin(&changed, &head).unwrap(),
            &completion::completion_input(&changed, &head).unwrap(),
            intent(&changed, &head, head.completion_intent.unwrap()).unwrap()
        )
        .is_err()
    );
    head.completion_predecessor = Some(Uuid::from_u128(610));
    assert!(attempts::predecessor(&changed, &head).is_err());
}

#[test]
fn closed_completion_snapshot_rejects_history_deletion_tamper_cursor_regression_and_phase_rewrite()
{
    let (mut state, mut operation, _) = sealed_fixture();
    let before = state.clone();
    let old_intent = operation.completion_intent.unwrap();
    linked_birth(&mut state, &mut operation, 100, 2100, 2500);
    for mutation in 0..5 {
        let mut changed = state.clone();
        match mutation {
            0 => {
                changed
                    .recovery_control
                    .completion_history
                    .remove(&old_intent.to_string());
            }
            1 => {
                changed
                    .recovery_control
                    .completion_history
                    .get_mut(&old_intent.to_string())
                    .unwrap()
                    .terminal = Uuid::from_u128(610);
            }
            2 => {
                changed
                    .recovery_control
                    .operations
                    .get_mut(&operation.request.operation_id.to_string())
                    .unwrap()
                    .completion_intent = Some(old_intent);
            }
            3 => {
                changed
                    .recovery_control
                    .operations
                    .get_mut(&operation.request.operation_id.to_string())
                    .unwrap()
                    .completion_predecessor = None;
            }
            4 => {
                changed
                    .recovery_control
                    .phases
                    .get_mut(&old_intent.to_string())
                    .unwrap()
                    .completion_scope
                    .as_mut()
                    .unwrap()
                    .predecessor = Some(Uuid::from_u128(800));
            }
            _ => unreachable!(),
        }
        assert!(
            super::super::validate_successor(&state, &changed).is_err(),
            "mutation {mutation}"
        );
        if mutation != 2 {
            assert!(
                attempts::validate_history(&changed).is_err()
                    || super::super::validate_successor(&before, &changed).is_err(),
                "mutation {mutation} must also be rejected when advancing from the old original"
            );
        }
    }
    let mut changed = state.clone();
    changed
        .recovery_control
        .completion_history
        .get_mut(&old_intent.to_string())
        .unwrap()
        .successor_intent = old_intent;
    assert!(attempts::validate_history(&changed).is_err());
}

#[test]
fn repeated_sealed_successors_keep_causal_chain_and_all_original_scopes() {
    let (mut state, mut operation, _) = sealed_fixture();
    let first = operation.completion_intent.unwrap();
    let (second, second_birth) = linked_birth(&mut state, &mut operation, 100, 2100, 2500);
    linked_preparation(&mut state, &mut operation, &second);
    seal_linked(&mut state, &mut operation, &second, 110, 3100);
    let before_third = state.clone();
    let (third, third_birth) = linked_birth(&mut state, &mut operation, 300, 5100, 5500);
    assert_eq!(state.recovery_control.completion_history.len(), 2);
    assert_ne!(third.input.predecessor, second.input.predecessor);
    super::super::validate_successor(&before_third, &state).unwrap();
    let mut chain = operation.completion_intent;
    for row in [
        &third_birth,
        &second_birth,
        phase(&state, &operation, first).unwrap(),
    ] {
        attempts::validate_chain_link(&state, &operation, row, &mut chain).unwrap();
    }
    assert_eq!(chain, None);
    let mut forked = operation.completion_intent;
    assert!(attempts::validate_chain_link(&state, &operation, &second_birth, &mut forked).is_err());
    linked_preparation(&mut state, &mut operation, &third);
    let fact = fixture::completion(&third);
    let observation = TargetCompletionObservation {
        observed_revision: fact.revision,
        observed_term: fact.term,
        observer_node_id: 1,
        fact,
    };
    let outcome = RecoveryDispatchOutcome::Target(Box::new(TargetRuntimeResponse {
        command_id: third.intent.request.command_id,
        node_id: 1,
        outcome: TargetRuntimeOutcome::Completed(Box::new(SignedTargetCompletion {
            signature: fixture::sign(&observation, "kasumi.completed-target-observation.v1", 1),
            observation,
        })),
    }));
    let completed = retained(
        &mut state,
        &operation,
        Uuid::from_u128(30_300),
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: operation.request.tenant.clone(),
                command_id: third.intent.request.command_id,
                not_after_ms: third.dispatch_not_after_ms,
                step: TargetRuntimeStep::Complete(third.input.clone()),
            }),
        },
        Some(outcome.clone()),
        303,
    );
    operation.completion_attempt = Some(completed.phase_id);
    super::super::validate_frozen_input(&state, &operation, &completed).unwrap();
    super::super::validate_outcome(&state, &operation, &completed, &outcome).unwrap();
    // Later global progress must not turn either old sealed context into an
    // activation. These point values test context selection, not native success.
    operation.completion = Some(Uuid::from_u128(900_001));
    operation.activation_attempt = Some(Uuid::from_u128(900_002));
    operation.activation = Some(Uuid::from_u128(900_003));
    for history in state.recovery_control.completion_history.values() {
        let row = phase(&state, &operation, history.terminal).unwrap();
        let view = attempts::for_phase(&state, &operation, row).unwrap();
        assert!(
            view.completion.is_none()
                && view.activation_attempt.is_none()
                && view.activation.is_none()
        );
        validate_progress(&state, &view).unwrap();
        super::super::validate_frozen_input(&state, &view, row).unwrap();
        super::super::validate_outcome(&state, &view, row, row.outcome.as_ref().unwrap()).unwrap();
    }
}

#[test]
fn pending_linked_birth_retains_exact_input_when_stop_clears_pending_without_commit() {
    let (mut state, mut operation, attempt) = sealed_fixture();
    let input = attempts::next_input(&state, &operation).unwrap();
    let intent = fixture::intent(
        &attempt.origin,
        LifecyclePhase::Complete,
        input.digest().unwrap(),
        100,
        2100,
        2600,
    );
    state
        .lifecycle_control
        .as_mut()
        .map(std::sync::Arc::make_mut)
        .unwrap()
        .intents
        .insert(intent.request.command_id, intent.clone());
    let pending = retained(
        &mut state,
        &operation,
        intent.request.command_id,
        RecoveryDispatch::ControlIntent(Box::new(intent.request.clone())),
        None,
        99,
    );
    // An unresolved dispatch is not a replicated Control commitment.
    state
        .lifecycle_control
        .as_mut()
        .map(std::sync::Arc::make_mut)
        .unwrap()
        .intents
        .remove(&intent.request.command_id);
    operation.pending_phase = Some(pending.phase_id);
    for stopped in [false, true] {
        if stopped {
            operation.pending_phase = None;
            operation.stop_request = Some(Uuid::from_u128(404_404));
            operation.phase = RecoveryPhase::StopTarget;
        }
        let view = attempts::for_phase(&state, &operation, &pending).unwrap();
        super::super::validate_frozen_input(&state, &view, &pending).unwrap();
        assert!(view.completion_intent.is_none());
        assert_eq!(view.completion_predecessor, operation.completion_terminal);
        assert!(state.recovery_control.completion_history.is_empty());
        assert_eq!(
            phase(&state, &operation, pending.phase_id).unwrap(),
            &pending
        );
    }
    let mut forged = pending.clone();
    forged.completion_scope.as_mut().unwrap().predecessor = None;
    assert!(attempts::for_phase(&state, &operation, &forged).is_err());
}

#[test]
fn linked_completion_history_roundtrips_in_native_stream_and_incremental_byte_accounting() {
    let scratch = crate::codec_fixture::ScratchScope::new(
        kasumi_store::test_utils::TestDiskMemory::new(64 << 20, 64),
    )
    .unwrap();
    let disk = &scratch.disk;
    fn image(
        disk: &Arc<kasumi_store::ScratchDisk>,
        state: &TenantState,
    ) -> kasumi_store::SnapshotImage {
        kasumi_store::SnapshotImage::capture(disk, 16 << 20, |writer| {
            crate::snapshot_codec::write(
                state,
                &crate::mutation_receipt::View::empty(&state.tenant, &state.incarnation)?,
                &crate::backup_binding::View::empty(&state.incarnation)?,
                &crate::staged_terminal::View::empty(&state.tenant, &state.incarnation)?,
                &crate::target_resolution::View::empty(&state.tenant, &state.incarnation)?,
                writer,
            )
        })
        .unwrap()
    }
    // These partial signed fixtures qualify codec/accounting and exact history
    // validation. Full coordinator snapshots require the native runtime gate.
    let (mut state, mut operation, _) = sealed_fixture();
    let before = state.clone();
    let old_accounting = crate::accounting::SnapshotAccounting::rebuild(&before).unwrap();
    linked_birth(&mut state, &mut operation, 100, 2100, 2500);
    let accounting = old_accounting
        .updated(&before, &state, &Default::default(), &Default::default())
        .unwrap();
    let source = image(disk, &state);
    assert_eq!(accounting.bytes(&state).unwrap() as u64, source.len());
    assert_eq!(
        accounting.bytes(&state).unwrap(),
        crate::accounting::SnapshotAccounting::rebuild(&state)
            .unwrap()
            .bytes(&state)
            .unwrap()
    );
    let decoded = crate::snapshot_codec::read(source.disk(), &mut source.reader()).unwrap();
    assert_eq!(decoded.state.recovery_control, state.recovery_control);
    attempts::validate_history(&decoded.state).unwrap();
    let indexed = crate::snapshot_index::StagedSnapshot::new(source, 64 << 20, || Ok(())).unwrap();
    assert_eq!(indexed.count(23).unwrap(), 1);
    let history = state
        .recovery_control
        .completion_history
        .values()
        .next()
        .unwrap();
    let Some(crate::snapshot_codec::Record::RecoveryCompletionHistory(key, actual)) = indexed
        .get(23, &history.scope.intent.to_string(), "")
        .unwrap()
    else {
        panic!("closed completion record absent from point index");
    };
    assert_eq!(key, history.scope.intent.to_string());
    assert_eq!(actual.as_ref(), history);
    // Removal is illegal recovery progression, but accounting must still measure
    // the exact changed map so quotas cannot omit or double-charge its bytes.
    let mut removed = state.clone();
    removed.recovery_control.completion_history.clear();
    let smaller = accounting
        .updated(&state, &removed, &Default::default(), &Default::default())
        .unwrap();
    assert_eq!(
        smaller.bytes(&removed).unwrap() as u64,
        image(disk, &removed).len()
    );
    assert!(smaller.bytes(&removed).unwrap() < accounting.bytes(&state).unwrap());
    assert!(super::super::validate_successor(&state, &removed).is_err());
}

#[test]
fn original_start_readers_follow_the_current_marked_dispatch_until_release() {
    let (mut state, mut operation, _) = fixture_state();
    // The reducer fixture builds its ledger directly on genesis. Model the
    // Control policy installation that the retained intents already reference.
    state.policy_epoch = state
        .lifecycle_control
        .as_ref()
        .unwrap()
        .installation_policy_epoch;
    let initialized = operation.initialization.take().unwrap();
    let original = state
        .recovery_control
        .phases
        .remove(&initialized.to_string())
        .unwrap();
    let RecoveryDispatch::Target { request, .. } = original.input else {
        unreachable!()
    };
    let TargetRuntimeStep::Initialize(quorum) = &request.step else {
        unreachable!()
    };
    let command = request.command_id;
    operation.phase = RecoveryPhase::Initialize;
    operation.current_intent = Some(command);
    let nodes = operation.request.target_nodes.clone();
    let first = &nodes[&1];

    // Voter one starts first, then needs to keep its live child through both
    // sibling Starts and its own eventual Initialize.
    for (sequence, node, initialize) in [(1, 1, false), (2, 2, false), (3, 3, false), (4, 1, true)]
    {
        let id = Uuid::from_u128(8600 + u128::from(sequence));
        let step = if initialize {
            TargetRuntimeStep::Initialize(quorum.clone())
        } else {
            TargetRuntimeStep::Start(TargetReplicaInput::Quorum(quorum.clone()))
        };
        let input = RecoveryDispatch::Target {
            node_id: node,
            request: Box::new(TargetRuntimeRequest {
                step,
                not_after_ms: if sequence == 1 { 450 } else { 500 },
                ..(*request).clone()
            }),
        };
        let mut active = retained(&mut state, &operation, id, input, None, 70 + sequence);
        operation.pending_phase = Some(id);
        let eligible = |generation: &TenantState,
                        head: &RecoveryRecord,
                        phase,
                        cmd,
                        reader: &kasumi_types::LifecycleNode,
                        pin: &str,
                        now| {
            quorum::current_replica_intent_reader(
                generation,
                head,
                phase,
                cmd,
                "operator",
                (&reader.principal, pin),
                || Ok(now),
            )
            .unwrap()
        };
        let read = |generation: &TenantState, head: &RecoveryRecord, now| {
            eligible(
                generation,
                head,
                id,
                command,
                first,
                &first.certificate_sha256,
                now,
            )
        };
        assert!(!read(&state, &operation, 160));
        active.effect_attempts.insert(
            RecoveryEffect::TargetCommand,
            RecoveryEffectAttempt {
                attempt_id: Uuid::new_v4(),
                input_sha256: active.input_sha256.clone(),
                admitted_at_ms: 155,
                begun_revision: active.prepared_revision + 1,
            },
        );
        state
            .recovery_control
            .phases
            .insert(id.to_string(), active.clone());
        for (reader_id, reader) in &nodes {
            assert_eq!(
                eligible(
                    &state,
                    &operation,
                    id,
                    command,
                    reader,
                    &reader.certificate_sha256,
                    160
                ),
                initialize || *reader_id <= node,
                "reader {reader_id} during dispatch {sequence}"
            );
        }
        assert!(!eligible(
            &state,
            &operation,
            id,
            command,
            first,
            &nodes[&2].certificate_sha256,
            160
        ));
        assert!(!eligible(
            &state,
            &operation,
            id,
            Uuid::new_v4(),
            first,
            &first.certificate_sha256,
            160
        ));
        assert!(!eligible(
            &state,
            &operation,
            Uuid::new_v4(),
            command,
            first,
            &first.certificate_sha256,
            160
        ));
        // Time is checked again on response release. During sibling dispatches
        // voter one's own earlier cap still wins.
        let cap = 450;
        assert!(read(&state, &operation, cap - 1));
        assert!(!read(&state, &operation, cap));
        assert!(
            !quorum::current_replica_intent_reader(
                &state,
                &operation,
                id,
                command,
                "other-operator",
                (&first.principal, &first.certificate_sha256),
                || Ok(160)
            )
            .unwrap()
        );
        let mut stale_policy = state.clone();
        stale_policy.policy_epoch += 1;
        assert!(!read(&stale_policy, &operation, 160));
        let mut stale_generation = state.clone();
        std::sync::Arc::make_mut(stale_generation.lifecycle_control.as_mut().unwrap())
            .installation
            .generation += 1;
        assert!(!read(&stale_generation, &operation, 160));
        let mut replaced = operation.clone();
        replaced.request.target_incarnation = Uuid::new_v4();
        assert!(!read(&state, &replaced, 160));
        let mut superseded = operation.clone();
        superseded.current_intent = Some(Uuid::new_v4());
        assert!(!read(&state, &superseded, 160));
        let mut stopping = operation.clone();
        stopping.stop_request = Some(Uuid::new_v4());
        assert!(!read(&state, &stopping, 160));
        for phase in [
            RecoveryPhase::StopTarget,
            RecoveryPhase::Stopped,
            RecoveryPhase::Finished,
        ] {
            stopping.phase = phase;
            assert!(!read(&state, &stopping, 160));
        }
        active.resolved_revision = Some(active.prepared_revision + 2);
        let outcome = if initialize {
            TargetRuntimeOutcome::Initialized {
                origin_sha256: quorum.origin_sha256.clone(),
            }
        } else {
            TargetRuntimeOutcome::Started {
                origin_sha256: quorum.origin_sha256.clone(),
            }
        };
        active.outcome = Some(RecoveryDispatchOutcome::Target(Box::new(
            TargetRuntimeResponse {
                command_id: command,
                node_id: node,
                outcome,
            },
        )));
        state.recovery_control.phases.insert(id.to_string(), active);
        assert!(!read(&state, &operation, 160));
        if !initialize {
            operation.voters.get_mut(&node).unwrap().started = Some(id);
        }
    }
}

/// The Confirm ledger after the committed issuer winner: the completed target,
/// the source fence, the winner and one current Activate intent. Target facts
/// carry real fixture signatures. This reader rule reads issuer receipts and
/// never verifies them, so their signatures are placeholders.
struct ConfirmLedger {
    state: TenantState,
    operation: RecoveryRecord,
    /// The intent that authorized the issuer activation; not current any more.
    issuer_under: LifecycleIntent,
    current: LifecycleIntent,
    quorum: TargetQuorumInput,
    winner: Uuid,
    winner_sha256: String,
    /// A competing issuer activation for the same target that is not the
    /// committed winner, with its signed receipt.
    rival: (AuthorityCommand, SignedAuthorityReceipt),
    completion: TargetCompletionFact,
    /// The trusted time of the sibling reads the helpers check.
    now: u64,
}

fn confirm_row(
    state: &mut TenantState,
    operation: &RecoveryRecord,
    id: Uuid,
    input: RecoveryDispatch,
    outcome: Option<RecoveryDispatchOutcome>,
    revision: u64,
    under: &LifecycleIntent,
) -> RecoveryPhaseRecord {
    let phase = match &input {
        RecoveryDispatch::Authority(command) => match command.action {
            AuthorityAction::Fence { .. } => RecoveryPhase::FenceSource,
            _ => RecoveryPhase::Activate,
        },
        RecoveryDispatch::Target { request, .. }
            if matches!(request.step, TargetRuntimeStep::Complete(_)) =>
        {
            RecoveryPhase::Complete
        }
        _ => RecoveryPhase::Confirm,
    };
    let value = RecoveryPhaseRecord {
        operation_id: operation.request.operation_id,
        phase_id: id,
        sequence: revision,
        phase,
        completion_scope: None,
        previous_phase: None,
        input_sha256: staged_digest(&input).unwrap().0,
        input,
        principal: "operator".into(),
        admitted_at_ms: under.accepted_at_ms,
        original_credential_expires_at_ms: under.original_credential_expires_at_ms,
        prepared_revision: revision,
        effect_attempts: BTreeMap::new(),
        activation_acceptance: None,
        resolved_revision: outcome.as_ref().map(|_| revision + 1),
        outcome,
    };
    state
        .recovery_control
        .phases
        .insert(id.to_string(), value.clone());
    value
}

fn confirm_intent(state: &mut TenantState, operation: &RecoveryRecord, intent: &LifecycleIntent) {
    state
        .lifecycle_control
        .as_mut()
        .map(std::sync::Arc::make_mut)
        .unwrap()
        .intents
        .insert(intent.request.command_id, intent.clone());
    confirm_row(
        state,
        operation,
        intent.request.command_id,
        RecoveryDispatch::ControlIntent(Box::new(intent.request.clone())),
        Some(RecoveryDispatchOutcome::ControlIntent(Box::new(
            intent.clone(),
        ))),
        intent.revision - 1,
        intent,
    );
}

fn confirm_ledger() -> ConfirmLedger {
    let (mut state, mut operation, attempt) = fixture_state();
    state.policy_epoch = state
        .lifecycle_control
        .as_ref()
        .unwrap()
        .installation_policy_epoch;
    let tenant = operation.request.tenant.clone();
    let completion = fixture::completion(&attempt);
    let observation = TargetCompletionObservation {
        observed_revision: completion.revision,
        observed_term: completion.term,
        observer_node_id: 1,
        fact: completion.clone(),
    };
    let completed = confirm_row(
        &mut state,
        &operation,
        Uuid::from_u128(8700),
        RecoveryDispatch::Target {
            node_id: 1,
            request: Box::new(TargetRuntimeRequest {
                tenant: tenant.clone(),
                command_id: attempt.intent.request.command_id,
                not_after_ms: attempt.dispatch_not_after_ms,
                step: TargetRuntimeStep::Complete(attempt.input.clone()),
            }),
        },
        Some(RecoveryDispatchOutcome::Target(Box::new(
            TargetRuntimeResponse {
                command_id: attempt.intent.request.command_id,
                node_id: 1,
                outcome: TargetRuntimeOutcome::Completed(Box::new(SignedTargetCompletion {
                    signature: fixture::sign(
                        &observation,
                        "kasumi.completed-target-observation.v1",
                        1,
                    ),
                    observation,
                })),
            },
        ))),
        20,
        &attempt.intent,
    );
    operation.completion = Some(completed.phase_id);
    let partition = state
        .lifecycle_control
        .as_ref()
        .unwrap()
        .installation
        .partitions[&operation.request.authority_partition]
        .clone();
    let issued = |command: &AuthorityCommand, revision: u64, outcome: AuthorityOutcome| {
        SignedAuthorityReceipt {
            receipt: AuthorityReceipt {
                authority_id: partition.authority_id,
                manifest_digest: partition.manifest_sha256.clone(),
                partition: partition.partition,
                command: command.clone(),
                command_digest: command.digest().unwrap(),
                principal: "issuer-admin".into(),
                term: 1,
                revision,
                admitted_at_ms: 250,
                outcome,
            },
            signature: kasumi_types::GenerationSignature {
                certificate: kasumi_types::SigningCertificate {
                    identity: kasumi_types::SigningGeneration {
                        domain: kasumi_types::SigningDomain {
                            authority_id: partition.authority_id,
                            partition: partition.partition,
                            manifest_sha256: partition.manifest_sha256.clone(),
                            root_public_key: partition.signing_public_key.clone(),
                            retirement_drain_ms: partition.drain_ms,
                        },
                        generation: 1,
                        public_key: "bb".repeat(32),
                    },
                    root_signature: "cc".repeat(64),
                },
                signature: "dd".repeat(64),
            },
        }
    };
    let fence = AuthorityCommand {
        tenant: tenant.clone(),
        command_id: Uuid::from_u128(8701),
        expected_policy_epoch: operation.request.authority_policy_epoch,
        not_after_ms: 500,
        action: AuthorityAction::Fence {
            incarnation: operation.request.source_incarnation,
            authority_epoch: operation.request.source_authority_epoch,
        },
    };
    let fenced = issued(
        &fence,
        11,
        AuthorityOutcome::Fenced {
            incarnation: operation.request.source_incarnation,
            authority_epoch: operation.request.source_authority_epoch,
        },
    );
    confirm_row(
        &mut state,
        &operation,
        fence.command_id,
        RecoveryDispatch::Authority(Box::new(fence.clone())),
        Some(RecoveryDispatchOutcome::Authority(Box::new(fenced))),
        22,
        &attempt.intent,
    );
    operation.source_fence = Some(fence.command_id);
    let input = activation::activation_input(&state, &operation)
        .unwrap()
        .digest()
        .unwrap();
    let issuer_under = fixture::intent(
        &attempt.origin,
        LifecyclePhase::Activate,
        input.clone(),
        30,
        300,
        1000,
    );
    confirm_intent(&mut state, &operation, &issuer_under);
    let command = AuthorityCommand {
        tenant,
        command_id: Uuid::from_u128(8702),
        expected_policy_epoch: operation.request.authority_policy_epoch,
        not_after_ms: 900,
        action: activation::action_for_intent(&state, &operation, &issuer_under).unwrap(),
    };
    let activated = issued(
        &command,
        12,
        AuthorityOutcome::Activated {
            target: crate::state::recovery::target(&operation.request),
            authority_epoch: operation.request.source_authority_epoch + 1,
        },
    );
    let winner_sha256 = activated.receipt.digest().unwrap();
    let rival = AuthorityCommand {
        command_id: Uuid::from_u128(8703),
        ..command.clone()
    };
    let rival_receipt = issued(
        &rival,
        13,
        AuthorityOutcome::Activated {
            target: crate::state::recovery::target(&operation.request),
            authority_epoch: operation.request.source_authority_epoch + 1,
        },
    );
    confirm_row(
        &mut state,
        &operation,
        command.command_id,
        RecoveryDispatch::Authority(Box::new(command.clone())),
        Some(RecoveryDispatchOutcome::Authority(Box::new(activated))),
        32,
        &issuer_under,
    );
    operation.activation_attempt = Some(command.command_id);
    operation.activation = Some(command.command_id);
    // The issuer winner clears its intent; Confirm commits a fresh one for the
    // same completed target and source fence.
    let current = fixture::intent(
        &attempt.origin,
        LifecyclePhase::Activate,
        input,
        40,
        350,
        1000,
    );
    confirm_intent(&mut state, &operation, &current);
    operation.phase = RecoveryPhase::Confirm;
    operation.pending_phase = None;
    operation.current_intent = Some(current.request.command_id);
    let quorum = quorum::quorum_input(&state, &operation).unwrap();
    assert_eq!(
        activation::winner(&state, &operation)
            .unwrap()
            .command
            .command_id,
        command.command_id
    );
    ConfirmLedger {
        state,
        operation,
        issuer_under,
        current,
        quorum,
        winner: command.command_id,
        winner_sha256,
        rival: (rival, rival_receipt),
        completion,
        now: 360,
    }
}

impl ConfirmLedger {
    fn start(&self) -> TargetRuntimeStep {
        TargetRuntimeStep::StartActivation {
            quorum: self.quorum.clone(),
            issuer_command_id: self.winner,
        }
    }
    fn activate(&self) -> TargetRuntimeStep {
        TargetRuntimeStep::Activate {
            quorum: self.quorum.clone(),
            issuer_command_id: self.winner,
        }
    }
    fn started(&self) -> TargetRuntimeOutcome {
        TargetRuntimeOutcome::Started {
            origin_sha256: self.quorum.origin_sha256.clone(),
        }
    }
    /// One voter's signed observation of a local activation under `intent`.
    fn proof(&self, observer: u64, intent: &LifecycleIntent) -> SignedTargetActivation {
        self.proof_with(observer, intent, |_| {})
    }
    /// [`Self::proof`] with an altered observation, validly signed by `observer`.
    fn proof_with(
        &self,
        observer: u64,
        intent: &LifecycleIntent,
        change: impl FnOnce(&mut TargetActivationObservation),
    ) -> SignedTargetActivation {
        let index = 3;
        let revision = self
            .completion
            .origin
            .materialization
            .request
            .checkpoint
            .revision
            + 1
            + index;
        let mut observation = TargetActivationObservation {
            completion: self.completion.clone(),
            activation: TargetActivationFact {
                position: TargetCommitPosition {
                    index,
                    term: 1,
                    leader_node_id: 1,
                    command_sha256: "e2".repeat(32),
                },
                intent: intent.clone(),
                issuer_receipt_sha256: self.winner_sha256.clone(),
                completion_sha256: self.completion.digest().unwrap(),
                admitted_at_ms: intent.accepted_at_ms + 1,
                revision,
            },
            observer_node_id: observer,
            observed_revision: revision,
            observed_term: 1,
        };
        change(&mut observation);
        SignedTargetActivation {
            signature: fixture::sign(
                &observation,
                "kasumi.activated-target-observation.v1",
                observer,
            ),
            observation,
        }
    }
    /// Prepare the next exact Confirm dispatch under the current intent.
    fn dispatch(
        &mut self,
        id: Uuid,
        node: u64,
        not_after_ms: u64,
        step: TargetRuntimeStep,
        revision: u64,
    ) {
        let command = self.operation.current_intent.unwrap();
        let under = intent(&self.state, &self.operation, command)
            .unwrap()
            .clone();
        confirm_row(
            &mut self.state,
            &self.operation,
            id,
            RecoveryDispatch::Target {
                node_id: node,
                request: Box::new(TargetRuntimeRequest {
                    tenant: self.operation.request.tenant.clone(),
                    command_id: command,
                    not_after_ms,
                    step,
                }),
            },
            None,
            revision,
            &under,
        );
        self.operation.pending_phase = Some(id);
    }
    /// Commit the pending dispatch's reply the way the reducer records it.
    fn resolve(&mut self, outcome: TargetRuntimeOutcome) {
        let id = self.operation.pending_phase.unwrap();
        let mut row = phase(&self.state, &self.operation, id).unwrap().clone();
        let RecoveryDispatch::Target { node_id, request } = &row.input else {
            unreachable!()
        };
        let (node, command) = (*node_id, request.command_id);
        let voter = self.operation.voters.get_mut(&node).unwrap();
        match &outcome {
            TargetRuntimeOutcome::Started { .. } => voter.started = Some(id),
            TargetRuntimeOutcome::Activated(_) => voter.confirmation = Some(id),
            _ => unreachable!(),
        }
        row.outcome = Some(RecoveryDispatchOutcome::Target(Box::new(
            TargetRuntimeResponse {
                command_id: command,
                node_id: node,
                outcome,
            },
        )));
        row.resolved_revision = Some(row.prepared_revision + 1);
        self.state
            .recovery_control
            .phases
            .insert(id.to_string(), row);
    }
    fn reads_in(
        &self,
        state: &TenantState,
        operation: &RecoveryRecord,
        reader: u64,
        now: u64,
    ) -> Result<bool> {
        let node = &self.operation.request.target_nodes[&reader];
        quorum::current_replica_intent_reader(
            state,
            operation,
            self.operation.pending_phase.unwrap(),
            self.current.request.command_id,
            "operator",
            (&node.principal, &node.certificate_sha256),
            || Ok(now),
        )
    }
    fn reads(&self, reader: u64, now: u64) -> bool {
        self.reads_in(&self.state, &self.operation, reader, now)
            .unwrap()
    }
    /// Replace the pending dispatch's step in a copy of the ledger.
    fn with_pending_step(&self, step: TargetRuntimeStep) -> TenantState {
        let mut state = self.state.clone();
        let id = self.operation.pending_phase.unwrap();
        let mut row = phase(&state, &self.operation, id).unwrap().clone();
        let RecoveryDispatch::Target { request, .. } = &mut row.input else {
            unreachable!()
        };
        request.step = step;
        row.input_sha256 = staged_digest(&row.input).unwrap().0;
        state.recovery_control.phases.insert(id.to_string(), row);
        state
    }
    /// Rewrite one voter's own resolved start in a copy of the ledger.
    fn with_start(
        &self,
        voter: u64,
        change: impl FnOnce(&mut RecoveryPhaseRecord, &mut TargetRuntimeRequest),
    ) -> TenantState {
        let mut state = self.state.clone();
        let id = self.operation.voters[&voter].started.unwrap();
        let mut row = phase(&state, &self.operation, id).unwrap().clone();
        let RecoveryDispatch::Target { request, .. } = &row.input else {
            unreachable!()
        };
        let mut request = (**request).clone();
        change(&mut row, &mut request);
        let RecoveryDispatch::Target { request: slot, .. } = &mut row.input else {
            unreachable!()
        };
        **slot = request;
        state.recovery_control.phases.insert(id.to_string(), row);
        state
    }
    /// A copy of the ledger in which Control retained `proof` as voter one's
    /// local activation and the pending confirmation carries that proof.
    fn retaining(&self, proof: &SignedTargetActivation) -> TenantState {
        let mut state = self.with_pending_step(TargetRuntimeStep::ConfirmActivation(Box::new(
            proof.clone(),
        )));
        let activated = self.operation.voters[&1].confirmation.unwrap();
        let mut row = phase(&state, &self.operation, activated).unwrap().clone();
        let Some(RecoveryDispatchOutcome::Target(reply)) = &mut row.outcome else {
            unreachable!()
        };
        reply.outcome = TargetRuntimeOutcome::Activated(Box::new(proof.clone()));
        state
            .recovery_control
            .phases
            .insert(activated.to_string(), row);
        assert_eq!(
            activation::local_proof(&state, &self.operation).unwrap(),
            Some(proof)
        );
        state
    }
    /// A copy of the ledger whose committed issuer winner is the rival
    /// activation, after the local activation was retained for the original one.
    fn with_rival_winner(&self) -> (TenantState, RecoveryRecord) {
        let mut state = self.state.clone();
        let mut operation = self.operation.clone();
        let (command, receipt) = &self.rival;
        confirm_row(
            &mut state,
            &operation,
            command.command_id,
            RecoveryDispatch::Authority(Box::new(command.clone())),
            Some(RecoveryDispatchOutcome::Authority(Box::new(
                receipt.clone(),
            ))),
            34,
            &self.issuer_under,
        );
        operation.activation_attempt = Some(command.command_id);
        operation.activation = Some(command.command_id);
        (state, operation)
    }
    /// The ledger refuses `reader`, either by answering no or by rejecting the
    /// pending dispatch outright.
    fn refused(&self, state: &TenantState, operation: &RecoveryRecord, reader: u64) -> bool {
        !matches!(self.reads_in(state, operation, reader, self.now), Ok(true))
    }
    /// Everything that must end a started sibling's read while the exact
    /// dispatch is still pending. `cap` is its earliest applicable deadline.
    fn assert_only_the_exact_current_sibling_reads(&self, sibling: u64, cap: u64) {
        let now = self.now;
        let state = &self.state;
        let operation = &self.operation;
        let pending = operation.pending_phase.unwrap();
        let command = self.current.request.command_id;
        let node = &operation.request.target_nodes[&sibling];
        let other = operation
            .request
            .target_nodes
            .values()
            .find(|other| other.node_id != sibling)
            .unwrap();
        let eligible = |pending, command, principal: &str, pin: &str| {
            quorum::current_replica_intent_reader(
                state,
                operation,
                pending,
                command,
                principal,
                (&node.principal, pin),
                || Ok(now),
            )
            .unwrap()
        };
        let pin = node.certificate_sha256.as_str();
        assert!(eligible(pending, command, "operator", pin));
        assert!(self.reads(sibling, cap - 1));
        assert!(!self.reads(sibling, cap));
        assert!(!eligible(
            pending,
            command,
            "operator",
            &other.certificate_sha256
        ));
        assert!(!eligible(pending, Uuid::new_v4(), "operator", pin));
        // The intent that authorized the issuer activation is not this phase.
        assert!(!eligible(
            pending,
            self.issuer_under.request.command_id,
            "operator",
            pin
        ));
        assert!(!eligible(Uuid::new_v4(), command, "operator", pin));
        assert!(!eligible(pending, command, "other-operator", pin));
        // Another principal presenting this voter's pin is not this voter.
        assert!(
            !quorum::current_replica_intent_reader(
                state,
                operation,
                pending,
                command,
                "operator",
                ("runtime-intruder", pin),
                || Ok(now),
            )
            .unwrap()
        );
        let read = |state: &TenantState, operation: &RecoveryRecord| {
            self.reads_in(state, operation, sibling, now).unwrap()
        };
        let mut stale_policy = state.clone();
        stale_policy.policy_epoch += 1;
        assert!(!read(&stale_policy, operation));
        let mut stale_generation = state.clone();
        std::sync::Arc::make_mut(stale_generation.lifecycle_control.as_mut().unwrap())
            .installation
            .generation += 1;
        assert!(!read(&stale_generation, operation));
        let mut retired = state.clone();
        std::sync::Arc::make_mut(retired.lifecycle_control.as_mut().unwrap()).retired = true;
        assert!(!read(&retired, operation));
        let mut replaced = operation.clone();
        replaced.request.target_incarnation = Uuid::new_v4();
        assert!(!read(state, &replaced));
        let mut superseded = operation.clone();
        superseded.current_intent = Some(self.issuer_under.request.command_id);
        assert!(!read(state, &superseded));
        let mut stopping = operation.clone();
        stopping.stop_request = Some(Uuid::new_v4());
        assert!(!read(state, &stopping));
        let mut elsewhere = operation.clone();
        for phase in [
            RecoveryPhase::Initialize,
            RecoveryPhase::Activate,
            RecoveryPhase::StopActivation,
            RecoveryPhase::Publish,
            RecoveryPhase::Finished,
        ] {
            elsewhere.phase = phase;
            assert!(!read(state, &elsewhere), "{phase:?}");
        }
        // The sibling's own start must be the exact one of this intent: the
        // same issuer winner, resolved before this dispatch was prepared.
        let forged = Uuid::new_v4();
        let another_winner = self.with_start(sibling, |_, request| {
            let TargetRuntimeStep::StartActivation {
                issuer_command_id, ..
            } = &mut request.step
            else {
                unreachable!()
            };
            *issuer_command_id = forged;
        });
        assert!(!read(&another_winner, operation));
        let another_quorum = self.with_start(sibling, |_, request| {
            let TargetRuntimeStep::StartActivation { quorum, .. } = &mut request.step else {
                unreachable!()
            };
            quorum.origin_sha256 = "ef".repeat(32);
        });
        assert!(!read(&another_quorum, operation));
        let another_intent = self.with_start(sibling, |_, request| {
            request.command_id = self.issuer_under.request.command_id;
        });
        assert!(!read(&another_intent, operation));
        let active = phase(state, operation, pending).unwrap().prepared_revision;
        let later = self.with_start(sibling, |row, _| {
            row.resolved_revision = Some(active + 1);
        });
        assert!(!read(&later, operation));
        let unresolved = self.with_start(sibling, |row, _| {
            row.outcome = None;
            row.resolved_revision = None;
        });
        assert!(!read(&unresolved, operation));
    }
}

/// A started Confirm voter keeps reading its intent through a sibling's
/// StartActivation and through the Activate that commits through its replica.
/// This is the ledger half of the rule; the server adds the live outbound call.
#[test]
fn started_confirm_voters_follow_each_live_start_and_activate_dispatch() {
    let mut ledger = confirm_ledger();
    let nodes = ledger.operation.request.target_nodes.clone();
    // Voters start in order, then voter one activates through the live quorum.
    for (sequence, node, activate) in [(1, 1, false), (2, 2, false), (3, 3, false), (4, 1, true)] {
        let id = Uuid::from_u128(8710 + u128::from(sequence));
        let step = if activate {
            ledger.activate()
        } else {
            ledger.start()
        };
        ledger.dispatch(
            id,
            node,
            if sequence == 1 { 450 } else { 500 },
            step,
            40 + 10 * sequence,
        );
        for reader in nodes.keys() {
            assert_eq!(
                ledger.reads(*reader, 360),
                activate || *reader < node,
                "reader {reader} during dispatch {sequence}"
            );
        }
        if sequence > 1 {
            // Voter one's own start expires first; voter two is bounded by its
            // own start and by the live dispatch.
            ledger.assert_only_the_exact_current_sibling_reads(1, 450);
            if activate {
                ledger.assert_only_the_exact_current_sibling_reads(2, 500);
            }
            // A dispatch for another issuer command or another quorum is not
            // the committed activation. No voter may renew through it.
            let rebuilt = |quorum: TargetQuorumInput, issuer_command_id: Uuid| {
                if activate {
                    TargetRuntimeStep::Activate {
                        quorum,
                        issuer_command_id,
                    }
                } else {
                    TargetRuntimeStep::StartActivation {
                        quorum,
                        issuer_command_id,
                    }
                }
            };
            let mut quorum = ledger.quorum.clone();
            quorum.origin_sha256 = "ef".repeat(32);
            for forged in [
                rebuilt(ledger.quorum.clone(), Uuid::new_v4()),
                rebuilt(quorum, ledger.winner),
            ] {
                let state = ledger.with_pending_step(forged);
                assert!(
                    !ledger
                        .reads_in(&state, &ledger.operation, 1, 360)
                        .unwrap_or(false)
                );
            }
            let mut unwon = ledger.operation.clone();
            unwon.activation = None;
            assert!(!ledger.reads_in(&ledger.state, &unwon, 1, 360).unwrap());
        }
        let outcome = if activate {
            TargetRuntimeOutcome::Activated(Box::new(ledger.proof(node, &ledger.current)))
        } else {
            ledger.started()
        };
        ledger.resolve(outcome);
        for reader in nodes.keys() {
            assert!(!ledger.reads(*reader, 360), "reader {reader} after reply");
        }
    }
}

/// The local activation is committed before the remaining voters confirm it.
/// Each of them is still a live replica until its own ConfirmActivation, so a
/// started voter keeps reading the intent during a sibling's confirmation, but
/// only for the exact signed activation Control retained.
#[test]
fn started_confirm_voters_follow_only_the_retained_signed_confirmation() {
    let mut ledger = confirm_ledger();
    let nodes = ledger.operation.request.target_nodes.clone();
    for node in 1..=3 {
        let step = ledger.start();
        ledger.dispatch(
            Uuid::from_u128(8720 + u128::from(node)),
            node,
            if node == 1 { 450 } else { 500 },
            step,
            40 + 10 * node,
        );
        ledger.resolve(ledger.started());
    }
    let step = ledger.activate();
    ledger.dispatch(Uuid::from_u128(8724), 1, 500, step, 80);
    let retained = ledger.proof(1, &ledger.current);
    ledger.resolve(TargetRuntimeOutcome::Activated(Box::new(retained.clone())));
    assert_eq!(
        activation::local_proof(&ledger.state, &ledger.operation).unwrap(),
        Some(&retained)
    );

    for (sequence, node) in [(1, 2), (2, 3)] {
        // The second confirmation ends before the third voter's own start
        // does, so its own deadline is the binding one.
        let active_cap = if sequence == 1 { 500 } else { 480 };
        ledger.dispatch(
            Uuid::from_u128(8724 + sequence),
            node,
            active_cap,
            TargetRuntimeStep::ConfirmActivation(Box::new(retained.clone())),
            80 + 10 * u64::try_from(sequence).unwrap(),
        );
        for reader in nodes.keys() {
            assert!(
                ledger.reads(*reader, 360),
                "reader {reader} during confirmation by voter {node}"
            );
        }
        ledger.assert_only_the_exact_current_sibling_reads(1, 450);
        ledger.assert_only_the_exact_current_sibling_reads(3, active_cap);

        // Another voter's equally valid signature over the same activation is
        // not the proof Control retained.
        let unretained = ledger.with_pending_step(TargetRuntimeStep::ConfirmActivation(Box::new(
            ledger.proof(2, &ledger.current),
        )));
        // Another operation's activation: validly signed by a voter of this
        // target, for a different activation input. Neither carrying it nor
        // Control retaining it makes it this operation's activation.
        let mut elsewhere = ledger.current.clone();
        elsewhere.request.phase_input_sha256 = "a0".repeat(32);
        let foreign = ledger.proof(1, &elsewhere);
        let carried = ledger.with_pending_step(TargetRuntimeStep::ConfirmActivation(Box::new(
            foreign.clone(),
        )));
        let foreign_retained = ledger.retaining(&foreign);
        // An activation bound to a competing issuer activation that did not
        // win, even when Control retained it.
        let losing = ledger.proof_with(1, &ledger.current, |observation| {
            observation.activation.issuer_receipt_sha256 = ledger.rival.1.receipt.digest().unwrap();
        });
        let losing_retained = ledger.retaining(&losing);
        // The retained proof is stale once another issuer activation is the
        // committed winner.
        let (rival_state, rival_operation) = ledger.with_rival_winner();
        assert_eq!(
            activation::winner(&rival_state, &rival_operation)
                .unwrap()
                .command
                .command_id,
            ledger.rival.0.command_id
        );
        // Without a retained local activation, or without a committed issuer
        // winner, a confirmation dispatch proves nothing.
        let mut unproved = ledger.operation.clone();
        for voter in unproved.voters.values_mut() {
            voter.confirmation = None;
        }
        let mut unwon = ledger.operation.clone();
        unwon.activation = None;
        for reader in nodes.keys() {
            for (state, operation, case) in [
                (&unretained, &ledger.operation, "another signer"),
                (
                    &carried,
                    &ledger.operation,
                    "another operation's activation",
                ),
                (
                    &foreign_retained,
                    &ledger.operation,
                    "another operation's activation retained",
                ),
                (
                    &losing_retained,
                    &ledger.operation,
                    "losing issuer activation",
                ),
                (
                    &rival_state,
                    &rival_operation,
                    "winner changed after retention",
                ),
                (&ledger.state, &unproved, "no retained activation"),
                (&ledger.state, &unwon, "no issuer winner"),
            ] {
                assert!(
                    ledger.refused(state, operation, *reader),
                    "reader {reader}: {case}"
                );
            }
        }

        ledger.resolve(TargetRuntimeOutcome::Activated(Box::new(
            ledger.proof(node, &ledger.current),
        )));
        // Voter one's activation stays the retained proof for the next voter.
        assert_eq!(
            activation::local_proof(&ledger.state, &ledger.operation).unwrap(),
            Some(&retained)
        );
        for reader in nodes.keys() {
            assert!(!ledger.reads(*reader, 360), "reader {reader} after reply");
        }
    }
    assert!(
        ledger
            .operation
            .voters
            .values()
            .all(|voter| voter.confirmation.is_some())
    );
}

/// A Confirm intent's credential can expire after the local activation
/// committed. The planner then commits a fresh intent for the same activation
/// input, starts every voter again under it and confirms the remaining voters
/// with the activation proof it selects from the confirmed voters, which still
/// names the earlier intent. Voters started under the fresh intent keep reading
/// it through those confirmations, but only for that exact selected proof. The
/// earlier intent and a start resolved only under it admit no sibling.
#[test]
fn a_renewed_confirm_intent_keeps_started_voters_reading_through_the_selected_activation() {
    let mut ledger = confirm_ledger();
    let nodes = ledger.operation.request.target_nodes.clone();
    for node in 1..=3 {
        let step = ledger.start();
        ledger.dispatch(
            Uuid::from_u128(8730 + u128::from(node)),
            node,
            500,
            step,
            40 + 10 * node,
        );
        ledger.resolve(ledger.started());
    }
    let step = ledger.activate();
    ledger.dispatch(Uuid::from_u128(8734), 1, 500, step, 80);
    let expired = ledger.current.clone();
    let retained = ledger.proof(1, &expired);
    ledger.resolve(TargetRuntimeOutcome::Activated(Box::new(retained.clone())));
    let earlier_starts: BTreeMap<u64, Uuid> = ledger
        .operation
        .voters
        .iter()
        .map(|(node, voter)| (*node, voter.started.unwrap()))
        .collect();
    let next = |ledger: &ConfirmLedger, now| {
        activation::next_dispatch(&ledger.state, &ledger.operation, Uuid::new_v4(), now, 5000)
            .unwrap()
    };
    // Before expiry the planner confirms under the original intent.
    let RecoveryDispatch::Target { node_id, request } = next(&ledger, 999) else {
        panic!("confirmation under the original intent expected")
    };
    assert_eq!(node_id, 2);
    assert_eq!(request.command_id, expired.request.command_id);
    assert_eq!(
        request.step,
        TargetRuntimeStep::ConfirmActivation(Box::new(retained.clone()))
    );
    // At its credential expiry the planner asks for a fresh intent instead.
    let RecoveryDispatch::ControlIntent(renewal) = next(&ledger, 1000) else {
        panic!("an expired Confirm intent must be renewed before confirmation")
    };
    assert_eq!(renewal.phase, LifecyclePhase::Activate);
    assert_eq!(
        renewal.phase_input_sha256,
        expired.request.phase_input_sha256
    );

    let renewed = fixture::intent(
        &ledger.completion.origin,
        LifecyclePhase::Activate,
        expired.request.phase_input_sha256.clone(),
        100,
        1000,
        2000,
    );
    confirm_intent(&mut ledger.state, &ledger.operation, &renewed);
    ledger.operation.current_intent = Some(renewed.request.command_id);
    ledger.current = renewed.clone();
    ledger.now = 1100;
    for node in 1..=3 {
        // Every voter, the activated one included, starts again first.
        let RecoveryDispatch::Target { node_id, request } = next(&ledger, 1000 + 10 * node) else {
            panic!("a fresh start under the renewed intent expected")
        };
        assert_eq!(
            (node_id, request.command_id),
            (node, renewed.request.command_id)
        );
        assert_eq!(request.step, ledger.start());
        ledger.dispatch(
            Uuid::from_u128(8740 + u128::from(node)),
            node,
            if node == 1 { 1450 } else { 1500 },
            request.step,
            100 + 10 * node,
        );
        ledger.resolve(ledger.started());
    }

    for (sequence, node) in [(1_u64, 2_u64), (2, 3)] {
        // The planner's own confirmation: outer command of the renewed
        // intent, the selected activation proof naming the expired one.
        let RecoveryDispatch::Target { node_id, request } = next(&ledger, 1100) else {
            panic!("a confirmation under the renewed intent expected")
        };
        assert_eq!(node_id, node);
        assert_eq!(request.command_id, renewed.request.command_id);
        let TargetRuntimeStep::ConfirmActivation(selected) = &request.step else {
            panic!("confirmation expected, got {:?}", request.step)
        };
        assert_eq!(**selected, retained);
        assert_eq!(
            selected.observation.activation.intent.request.command_id,
            expired.request.command_id
        );
        let active_cap = if sequence == 1 { 1500 } else { 1480 };
        ledger.dispatch(
            Uuid::from_u128(8744 + u128::from(sequence)),
            node,
            active_cap,
            request.step.clone(),
            130 + 10 * sequence,
        );
        for reader in nodes.keys() {
            assert!(
                ledger.reads(*reader, ledger.now),
                "reader {reader} during the renewed confirmation by voter {node}"
            );
        }
        ledger.assert_only_the_exact_current_sibling_reads(1, 1450);
        ledger.assert_only_the_exact_current_sibling_reads(3, active_cap);
        let pending = ledger.operation.pending_phase.unwrap();
        // The same facts signed again under the renewed intent, and another
        // voter's signature over the selected facts, are not the selected proof.
        let resigned = ledger.with_pending_step(TargetRuntimeStep::ConfirmActivation(Box::new(
            ledger.proof(1, &renewed),
        )));
        let cosigned = ledger.with_pending_step(TargetRuntimeStep::ConfirmActivation(Box::new(
            ledger.proof(3, &expired),
        )));
        for (reader, member) in &nodes {
            // The earlier intent is not current, even for the voters it started.
            assert!(
                !quorum::current_replica_intent_reader(
                    &ledger.state,
                    &ledger.operation,
                    pending,
                    expired.request.command_id,
                    "operator",
                    (&member.principal, &member.certificate_sha256),
                    || Ok(ledger.now),
                )
                .unwrap(),
                "reader {reader} of the expired intent"
            );
            // A voter whose own start resolved only under the earlier intent
            // has not started under this one.
            let mut unstarted = ledger.operation.clone();
            unstarted.voters.get_mut(reader).unwrap().started = Some(earlier_starts[reader]);
            assert!(
                ledger.refused(&ledger.state, &unstarted, *reader),
                "reader {reader} started only under the expired intent"
            );
            for (state, case) in [(&resigned, "re-signed"), (&cosigned, "co-signed")] {
                assert!(
                    ledger.refused(state, &ledger.operation, *reader),
                    "reader {reader} through a {case} activation"
                );
            }
        }
        // The voter reports the activation fact it replayed, which still names
        // the earlier intent.
        ledger.resolve(TargetRuntimeOutcome::Activated(Box::new(
            ledger.proof(node, &expired),
        )));
        assert_eq!(
            activation::local_proof(&ledger.state, &ledger.operation).unwrap(),
            Some(&retained)
        );
        for reader in nodes.keys() {
            assert!(
                !ledger.reads(*reader, ledger.now),
                "reader {reader} after reply"
            );
        }
    }
    assert!(
        ledger
            .operation
            .voters
            .values()
            .all(|voter| voter.confirmation.is_some())
    );
}

/// The planner and the reader rule select the same proof: the signed
/// observation of the first confirmed voter in node order, not necessarily the
/// voter that executed Activate. Once voter one confirms an activation that
/// voter two executed, voter one's own signed observation is the only proof a
/// later confirmation may carry.
#[test]
fn confirmation_readers_follow_the_proof_the_planner_selects() {
    let mut ledger = confirm_ledger();
    let nodes = ledger.operation.request.target_nodes.clone();
    for node in 1..=3 {
        let step = ledger.start();
        ledger.dispatch(
            Uuid::from_u128(8750 + u128::from(node)),
            node,
            500,
            step,
            40 + 10 * node,
        );
        ledger.resolve(ledger.started());
    }
    // Activate was rerouted to voter two, which committed and signed it.
    let step = ledger.activate();
    ledger.dispatch(Uuid::from_u128(8754), 2, 500, step, 80);
    let executed = ledger.proof(2, &ledger.current);
    ledger.resolve(TargetRuntimeOutcome::Activated(Box::new(executed.clone())));
    let next = |ledger: &ConfirmLedger| {
        let RecoveryDispatch::Target { node_id, request } = activation::next_dispatch(
            &ledger.state,
            &ledger.operation,
            Uuid::new_v4(),
            ledger.now,
            5000,
        )
        .unwrap() else {
            panic!("target confirmation expected")
        };
        (node_id, request.step)
    };
    assert_eq!(
        next(&ledger),
        (
            1,
            TargetRuntimeStep::ConfirmActivation(Box::new(executed.clone()))
        )
    );
    ledger.dispatch(
        Uuid::from_u128(8755),
        1,
        500,
        TargetRuntimeStep::ConfirmActivation(Box::new(executed.clone())),
        90,
    );
    for reader in nodes.keys() {
        assert!(ledger.reads(*reader, 360), "reader {reader}");
    }
    let observed = ledger.proof(1, &ledger.current);
    ledger.resolve(TargetRuntimeOutcome::Activated(Box::new(observed.clone())));
    // Voter one now precedes voter two: its own observation is selected.
    assert_eq!(
        activation::local_proof(&ledger.state, &ledger.operation).unwrap(),
        Some(&observed)
    );
    let (node, step) = next(&ledger);
    assert_eq!(
        (node, &step),
        (
            3,
            &TargetRuntimeStep::ConfirmActivation(Box::new(observed.clone()))
        )
    );
    ledger.dispatch(Uuid::from_u128(8756), 3, 500, step, 100);
    for reader in nodes.keys() {
        assert!(ledger.reads(*reader, 360), "reader {reader}");
    }
    // The proof the executing voter signed is no longer the selected one.
    let superseded = ledger.with_pending_step(TargetRuntimeStep::ConfirmActivation(Box::new(
        executed.clone(),
    )));
    for reader in nodes.keys() {
        assert!(
            ledger.refused(&superseded, &ledger.operation, *reader),
            "reader {reader} through the superseded proof"
        );
    }
}

#[test]
fn first_membership_dispatch_requires_the_intent_principal_after_acceptance() {
    let (mut state, mut operation, _) = fixture_state();
    let original_id = operation.initialization.take().unwrap();
    let original = state
        .recovery_control
        .phases
        .remove(&original_id.to_string())
        .unwrap();
    let RecoveryDispatch::Target { request, .. } = original.input else {
        unreachable!()
    };
    let TargetRuntimeStep::Initialize(quorum) = request.step.clone() else {
        unreachable!()
    };
    // The fixture's Initialize intent was accepted at 150 for "operator".
    operation.phase = RecoveryPhase::Initialize;
    operation.current_intent = Some(request.command_id);
    operation.pending_phase = None;
    operation.completion_intent = None;
    operation.completion_preparation_attempt = None;
    let start = |state: &mut TenantState, operation: &mut RecoveryRecord, node: u64| {
        let started = retained(
            state,
            operation,
            Uuid::from_u128(2000 + u128::from(node)),
            RecoveryDispatch::Target {
                node_id: node,
                request: Box::new(TargetRuntimeRequest {
                    step: TargetRuntimeStep::Start(TargetReplicaInput::Quorum(quorum.clone())),
                    ..(*request).clone()
                }),
            },
            Some(RecoveryDispatchOutcome::Target(Box::new(
                TargetRuntimeResponse {
                    node_id: node,
                    command_id: request.command_id,
                    outcome: TargetRuntimeOutcome::Started {
                        origin_sha256: quorum.origin_sha256.clone(),
                    },
                },
            ))),
            20 + node,
        );
        let voter = operation.voters.get_mut(&node).unwrap();
        voter.started = Some(started.phase_id);
        voter.start_attempt = Some(started.phase_id);
    };
    start(&mut state, &mut operation, 2);
    start(&mut state, &mut operation, 3);
    state.revision = 101;
    let prepare = |state: &TenantState,
                   operation: &RecoveryRecord,
                   step: TargetRuntimeStep,
                   principal: &str,
                   admitted_at_ms: u64| {
        let mut candidate = state.clone();
        candidate.recovery_control.operations.insert(
            operation.request.operation_id.to_string(),
            operation.clone(),
        );
        let before = candidate.recovery_control.clone();
        let command = super::super::RecoveryCommand {
            authorization: super::super::RecoveryAuthorization {
                context: RequestContext {
                    tenant: state.tenant.clone(),
                    principal: principal.into(),
                    scopes: BTreeSet::from([Action::Admin]),
                    request_id: "first-membership".into(),
                    authorization: RequestAuthorization::service_identity(),
                },
                policy_epoch: state.policy_epoch,
                admitted_at_ms,
                expires_at_ms: 900,
            },
            mutation: super::super::RecoveryMutation::Prepare {
                operation_id: operation.request.operation_id,
                phase_id: Uuid::new_v4(),
                expected_sequence: operation.next_phase_sequence,
                expected_pending: None,
                input: Box::new(RecoveryDispatch::Target {
                    node_id: 1,
                    request: Box::new(TargetRuntimeRequest {
                        step,
                        ..(*request).clone()
                    }),
                }),
            },
        };
        let applied = super::super::apply(&mut candidate, &command, None).map(drop);
        (applied, before == candidate.recovery_control)
    };
    // A second administrator, or the original one before the intent was
    // accepted, would commit a marker the target never accepts.
    for step in [
        TargetRuntimeStep::Start(TargetReplicaInput::Quorum(quorum.clone())),
        TargetRuntimeStep::Initialize(quorum.clone()),
    ] {
        if matches!(step, TargetRuntimeStep::Initialize(_)) {
            start(&mut state, &mut operation, 1);
        }
        for (principal, admitted_at_ms) in [("second-admin", 200), ("operator", 149)] {
            let (applied, unchanged) =
                prepare(&state, &operation, step.clone(), principal, admitted_at_ms);
            let error = match applied {
                Err(kasumi_query::ReadFailure::Query(error)) => error,
                other => panic!("expected a deterministic principal rejection: {other:?}"),
            };
            assert_eq!(error.code, ErrorCode::Conflict);
            assert!(unchanged);
        }
        let (applied, _) = prepare(&state, &operation, step, "operator", 200);
        assert!(applied.is_ok(), "{applied:?}");
    }
}
