fn proposal_topology() -> crate::control::ControlTopology {
    serde_json::from_value(json!({
        "nodes": {"1": {"endpoint":"https://node.invalid/", "failure_domain":"rack", "certificate_pins":["01".repeat(32)]}},
        "tenants": {}
    })).unwrap()
}

#[tokio::test]
async fn topology_input_credit_survives_actual_child_after_caller_cancellation() {
    use crate::control::{CONTROL_TENANT, ControlPlane};
    let fixture = CredentialFixture::new_for_tenant(CONTROL_TENANT).await;
    let plane = ControlPlane::new(fixture.db.clone()).unwrap();
    plane.initialize(fixture.context.clone()).await.unwrap();
    fixture.db.proposals.check().unwrap();
    let monitor = fixture.db.worker_test_hooks.monitor_iteration.lock().await;
    let quiescent = fixture.audit.quiescent_jobs_for_test().await;
    // Take both charge classes in one ledger sample. Native-cache residency
    // can change while the cancelled caller's proposal is still queued.
    let charges = || {
        let usage = fixture.db.admission().snapshot();
        (
            usage.reserved_bytes - usage.bookkeeping_bytes - usage.resident_reserved_bytes,
            usage.resident_reserved_bytes_by_origin.ordinary_operation,
            usage.inflight_operations,
        )
    };
    let before = charges();
    let (baseline_workspace, baseline_inputs, baseline_operations) = before;
    assert_eq!(baseline_operations, 0);
    let source = proposal_topology();
    let key = "cancelled-topology-input";
    let exact = proposal_input::retained_for_test(&source, key);
    let clock = Arc::new(CredentialClock(std::sync::atomic::AtomicU64::new(0)));
    let context = fixture.credential(clock.clone());
    let mut quoted = proposal_input::OperationInput::topology(
        fixture.db.admission(),
        proposal_topology(),
        Precondition::Absent,
        key,
    )
    .unwrap();
    // The actual queue retains input/control backing in addition to the
    // topology producer's exact grant. Measure that same synchronous admission
    // before dispatch; it contributes one retained charge, no active slot.
    assert_eq!(charges(), (baseline_workspace, baseline_inputs + exact, 0));
    assert!(
        quoted
            .admit_waiting_mutation(fixture.db.admission(), &context)
            .unwrap()
    );
    let (workspace, queued_inputs, operations) = charges();
    let waiting_bytes = queued_inputs.checked_sub(baseline_inputs + exact).unwrap();
    assert!(waiting_bytes > 0);
    assert_eq!((workspace, operations), (baseline_workspace, 0));
    let quoted = quoted.into_command(context.clone());
    let max_bytes = proposal_input_len(&quoted.command).unwrap() + (64 << 10);
    let Operation::Mutate(batch) = &quoted.command.operation else {
        panic!("topology input must be a mutation");
    };
    let input_bytes = kasumi_raft::ApplicationInputRequirements::for_capacity(max_bytes)
        .with_mutation_change_tree(batch)
        .unwrap()
        .with_token::<ProposalBudget>()
        .unwrap();
    let command_workspace =
        max_bytes as u64 * 3 + input_bytes + ProposalBudget::required_bytes().unwrap();
    drop(quoted);
    assert_eq!(charges(), before);
    let gate = fixture.db.proposal_gate.lock().await;
    let mut request =
        Box::pin(plane.replace_topology(context, source, Precondition::Absent, key.into()));
    tokio::time::timeout(
        Duration::from_secs(5),
        fixture.db.proposals.wait_for_admission(request.as_mut()),
    )
    .await
    .unwrap();
    let admitted = charges();
    assert_eq!(
        admitted,
        (
            baseline_workspace + command_workspace,
            baseline_inputs + exact + waiting_bytes,
            1,
        )
    );
    assert_eq!(fixture.db.fixture_running_proposals(), 1);
    drop(request);
    assert_eq!(fixture.db.fixture_running_proposals(), 1);
    assert_eq!(charges(), admitted);
    // Release with the captured authority expired. No synthetic mutation is
    // submitted; the actual child destroys the original topology Command.
    clock.0.store(1000, Ordering::SeqCst);
    drop(gate);
    tokio::time::timeout(Duration::from_secs(5), async {
        fixture.db.work.drain().await;
        while fixture.db.fixture_running_proposals() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    fixture.db.proposals.check().unwrap();
    assert_eq!(charges(), before);
    drop(quiescent);
    drop(monitor);
    assert!(plane.topology(&fixture.context).await.unwrap().is_none());
    assert!(
        fixture
            .db
            .operation_receipt(&fixture.context, key)
            .await
            .unwrap()
            .is_none()
    );
    drop(plane);
    fixture.close().await;
}

#[tokio::test]
async fn topology_input_refused_actual_proposal_destroys_json_before_its_credit() {
    use crate::allocation_tests::check_deallocation;
    let fixture = CredentialFixture::new().await;
    let node = fixture.db.admission().clone();
    let source = proposal_topology();
    let exact = proposal_input::retained_for_test(&source, "refused");
    let input =
        proposal_input::OperationInput::topology(&node, source, Precondition::Absent, "refused")
            .unwrap();
    let command = input.into_command(fixture.context.clone());
    let address = proposal_input::payload_address_for_test(&command);
    let topology_charge = proposal_input::observe_topology_charge_for_test(&command);
    assert_eq!(topology_charge(), Some((exact, true)));
    let reservation = node
        .reserve(ProposalBudget::required_bytes().unwrap(), None)
        .unwrap();
    let work_charge = reservation.observe_fixture_charge();
    let work = ProposalWork {
        group: fixture.db.group.clone(),
        admission_gate: fixture.db.proposal_gate.clone(),
        clock: fixture.db.command_clock.lock().unwrap().clone(),
        source_engine: fixture.db.engine.clone(),
        admission: node.clone(),
        _reservation: ProposalBudget::new(reservation),
        _registration: Arc::new(fixture.db.work.begin(QueryCancellation::default()).unwrap()),
    };
    let jobs = proposal_jobs::Jobs::default();
    jobs.drain().await.unwrap(); // actual closed registry refuses before polling
    check_deallocation(
        address,
        move || {
            let error = jobs.start(work, command, 8 << 20, None).err().unwrap();
            assert_eq!(error.code, ErrorCode::Unavailable);
        },
        // Other proposals and maintenance share the node. Observe the grant
        // that owns these exact JSON bytes while their deallocation is paused.
        || assert_eq!(topology_charge(), Some((exact, true))),
    );
    assert_eq!(topology_charge(), None);
    assert_eq!(work_charge(), None);
    fixture.close().await;
}
