use super::*;
use proposal_group::Queued;
use proposal_input::{MAX_COMMAND_NESTING, OperationInput, check_command_nesting};
use std::{collections::VecDeque, hint::black_box, time::Instant};

// Keep the original CPU paths from be2224728 in this test binary so both
// implementations see the same commands, allocator, compiler and machine load.
fn batch(item: &Queued) -> Option<&MutationBatch> {
    let Operation::Mutate(batch) = &item.command.command.operation else {
        return None;
    };
    (item.work.group.is_local()
        && !batch.operations.is_empty()
        && batch.operations.len() <= 16
        && proposal_input_len(&item.command.command).ok()? <= 64 << 10)
        .then_some(batch)
}

/// Take only a consecutive independent prefix. Other commands and conflicting
/// targets stay ordered behind it, so their admission sees its applied state.
fn original_take(queue: &mut VecDeque<Queued>) -> Vec<Queued> {
    let Some(first) = queue.pop_front() else {
        return Vec::new();
    };
    let mut operations = batch(&first).map_or(0, |batch| batch.operations.len());
    let mut selected = vec![first];
    if operations == 0 {
        return selected;
    }
    while selected.len() < 16 {
        let Some(next) = queue.front() else { break };
        let Some(candidate) = batch(next) else { break };
        if operations + candidate.operations.len() > 32 {
            break;
        }
        let conflict = selected.iter().any(|prior| {
            let prior_batch = batch(prior).expect("selected mutation");
            (prior.command.command.context.principal == next.command.command.context.principal
                && prior_batch.idempotency_key == candidate.idempotency_key)
                || prior_batch.operations.iter().any(|previous| {
                    candidate
                        .operations
                        .iter()
                        .any(|next| previous.target() == next.target())
                })
        });
        if conflict {
            break;
        }
        operations += candidate.operations.len();
        selected.push(queue.pop_front().expect("peeked proposal"));
    }
    selected
}

fn original_nesting(bytes: &[u8]) -> Result<()> {
    let (mut depth, mut string, mut escaped) = (0usize, false, false);
    for &byte in bytes {
        if string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                string = false;
            }
            continue;
        }
        match byte {
            b'"' => string = true,
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_COMMAND_NESTING {
                    return Err(Error::new(
                        ErrorCode::InvalidArgument,
                        "JSON exceeds the depth or node-count limit",
                    ));
                }
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

#[test]
fn nesting_preserves_depth_and_truncated_escape_boundaries() {
    // This check only counts containers. Even malformed input must produce
    // precisely the old outcome, including the error returned to a caller.
    let check = |bytes: &[u8]| {
        assert_eq!(
            serde_json::to_vec(&check_command_nesting(bytes)).unwrap(),
            serde_json::to_vec(&original_nesting(bytes)).unwrap(),
            "input {bytes:?}"
        );
    };
    check(b"");
    check(b"]}}[{}]");
    for depth in [
        0,
        MAX_COMMAND_NESTING - 1,
        MAX_COMMAND_NESTING,
        MAX_COMMAND_NESTING + 1,
    ] {
        let mut input = b"]}".to_vec();
        input.extend(std::iter::repeat_n(b'[', depth));
        check(&input);
        input.push(b'"');
        for run in [0, 1, 15, 16, 17, 31, 32, 63, 64, 4096] {
            let mut bytes = input.clone();
            bytes.extend(std::iter::repeat_n(b'{', run));
            // Each byte can be an escape target, including a non-UTF-8 byte.
            // Truncate at every suffix boundary, even after the backslash.
            for escaped in 0..=u8::MAX {
                let mut case = bytes.clone();
                case.extend_from_slice(&[b'\\', escaped, b'"', b'[', b'{']);
                for end in bytes.len()..=case.len() {
                    check(&case[..end]);
                }
            }
            bytes.extend_from_slice(br#"\\\"[{{\\"]}"#);
            bytes.extend_from_slice(&[b'['; MAX_COMMAND_NESTING + 1]);
            check(&bytes);
        }
    }
}

fn queue(fixture: &CredentialFixture, count: usize, proof: &str) -> VecDeque<Queued> {
    let db = &fixture.db;
    (0..count)
        .map(|i| {
            let mut context = fixture.context.clone();
            context.request_id = format!("request-{i:02}");
            let mutation = MutationBatch::with_key(format!("key-{i:02}")).upsert(
                "docs",
                format!("doc-{i:02}"),
                json!({"active": true, "seq": i, "proof": proof}),
            );
            let command =
                OperationInput::ordinary(Operation::Mutate(mutation)).into_command(context);
            let reservation = db
                .admission()
                .reserve(ProposalBudget::required_bytes().unwrap(), None)
                .unwrap();
            Queued {
                work: ProposalWork {
                    group: db.group.clone(),
                    admission_gate: db.proposal_gate.clone(),
                    clock: db.command_clock.lock().unwrap().clone(),
                    source_engine: db.engine.clone(),
                    admission: db.admission().clone(),
                    _registration: Arc::new(db.work.begin(QueryCancellation::default()).unwrap()),
                    _reservation: ProposalBudget::new(reservation),
                },
                max_bytes: proposal_input_len(&command.command).unwrap(),
                command,
                send: tokio::sync::oneshot::channel().0,
            }
        })
        .collect()
}

fn backlog(queue: &mut VecDeque<Queued>) -> Vec<Queued> {
    proposal_group::take(queue, false)
}

fn after_yield(queue: &mut VecDeque<Queued>) -> Vec<Queued> {
    proposal_group::take(queue, true)
}

fn check_prefix(queue: &mut VecDeque<Queued>, expected: usize) {
    check_selection(queue, expected, expected);
}

fn check_selection(queue: &mut VecDeque<Queued>, original: usize, current: usize) {
    // Several cases edit a queued command to create a conflict. Recompute
    // the exact preflight length a real submission carries after each edit.
    for item in queue.iter_mut() {
        assert_eq!(item.command.command.timestamp_ms, u64::MAX);
        item.max_bytes = proposal_input_len(&item.command.command).unwrap();
    }
    let wire = |item: &Queued| serde_json::to_vec(&item.command.command).unwrap();
    let commands: Vec<_> = queue.iter().map(wire).collect();
    let yielded = if queue.len() > 16 { 1 } else { current };
    for (select, expected) in [
        (
            original_take as fn(&mut VecDeque<Queued>) -> Vec<Queued>,
            original,
        ),
        (backlog, current),
        (after_yield, yielded),
    ] {
        let selected = select(queue);
        assert_eq!(selected.len(), expected);
        assert_eq!(
            selected.iter().map(wire).collect::<Vec<_>>(),
            commands[..expected]
        );
        assert_eq!(
            queue.iter().map(wire).collect::<Vec<_>>(),
            commands[expected..]
        );
        for item in selected.into_iter().rev() {
            queue.push_front(item);
        }
    }
}

#[tokio::test]
async fn group_selection_preserves_conflicts_and_limits() {
    let fixture = CredentialFixture::new().await;
    check_prefix(&mut VecDeque::new(), 0);
    check_prefix(&mut queue(&fixture, 1, ""), 1);
    check_prefix(&mut queue(&fixture, 17, ""), 16);
    {
        let mut items = queue(&fixture, 5, "");
        let candidate = &mut items[3].command.command;
        candidate.operation = Operation::Mutate(grouped_put("key-00", "other"));
        check_prefix(&mut items, 3);
        items[3].command.command.context.principal = "another".into();
        check_prefix(&mut items, 5);
        items[3].command.command.operation =
            Operation::Mutate(grouped_put("different", "other").patch("docs", "doc-00", json!({})));
        check_prefix(&mut items, 3);
        items[3].command.command.operation = Operation::Suspend(true);
        check_prefix(&mut items, 3);
    }
    // Distinguish the per-member limit of 16 from the group limit of 32.
    for (counts, expected) in [([1, 0], 1), ([1, 17], 1), ([16, 15], 3), ([16, 16], 2)] {
        let mut items = queue(&fixture, 3, "");
        for (i, count) in counts.into_iter().enumerate() {
            let mut batch = MutationBatch::with_key(format!("key-{i}"));
            for j in 0..count {
                batch = batch.upsert("docs", format!("{i}-{j}"), json!({}));
            }
            items[i].command.command.operation = Operation::Mutate(batch);
        }
        check_prefix(&mut items, expected);
    }
    let overhead = proposal_input_len(&queue(&fixture, 1, "")[0].command.command).unwrap();
    // The original selector stopped at 64 KiB. A single Put is now
    // eligible up to 96 KiB, still within the aggregate 1 MiB ceiling.
    for size in [64 << 10, 96 << 10]
        .into_iter()
        .flat_map(|n| [n - 1, n, n + 1])
    {
        let mut items = queue(&fixture, 2, &"a".repeat(size - overhead));
        assert_eq!(proposal_input_len(&items[1].command.command).unwrap(), size);
        let original = if size <= 64 << 10 { 2 } else { 1 };
        let current = if size <= 96 << 10 { 2 } else { 1 };
        check_selection(&mut items, original, current);
        items[0].command.command.operation = Operation::Mutate(grouped_put("small", "small"));
        check_selection(&mut items, original, current);
    }
    // The extra allowance applies only to a single Put. A patch keeps
    // the original per-member ceiling even with aggregate headroom.
    let patch = |size| {
        Operation::Mutate(MutationBatch::with_key("patch").patch(
            "docs",
            "other",
            json!({"v": "a".repeat(size)}),
        ))
    };
    let mut items = queue(&fixture, 2, "");
    items[1].command.command.operation = patch(0);
    let overhead_patch = proposal_input_len(&items[1].command.command).unwrap();
    for size in [(64 << 10) - 1, 64 << 10, (64 << 10) + 1] {
        items[1].command.command.operation = patch(size - overhead_patch);
        assert_eq!(proposal_input_len(&items[1].command.command).unwrap(), size);
        check_prefix(&mut items, if size <= 64 << 10 { 2 } else { 1 });
    }
    drop(items);
    for extra in [0, 1] {
        let mut items = queue(&fixture, 16, "");
        for (i, item) in items.iter_mut().enumerate() {
            // Each serialized sequence number has its own width. Fill the
            // entire group exactly, then go one byte over in the first Put.
            let size = (64 << 10) + if i == 0 { extra } else { 0 };
            let proof = "a".repeat(size - item.max_bytes);
            item.command.command.operation =
                Operation::Mutate(MutationBatch::with_key(format!("key-{i:02}")).upsert(
                    "docs",
                    format!("doc-{i:02}"),
                    json!({"active": true, "seq": i, "proof": proof}),
                ));
            item.max_bytes = proposal_input_len(&item.command.command).unwrap();
            assert_eq!(item.max_bytes, size);
        }
        assert_eq!(
            items.iter().map(|item| item.max_bytes).sum::<usize>(),
            (1 << 20) + extra
        );
        if extra == 0 {
            check_prefix(&mut items, 16);
        } else {
            check_selection(&mut items, 1, 15);
        }
    }
    fixture.close().await;
}

#[tokio::test]
async fn replicated_mutations_stay_separate() {
    let fixture = CredentialFixture::new_replicated().await;
    check_prefix(&mut queue(&fixture, 2, ""), 1);
    fixture.close().await;
}

// Alternate order to limit drift. Take many short samples so a descheduled
// thread doesn't dominate the median of one variant on a busy host.
fn report(label: &str, calls: usize, mut sample: impl FnMut(usize) -> Duration) {
    const WARM_UP: usize = 4;
    const PAIRS: usize = 101;
    let mut times = [Vec::new(), Vec::new()];
    for round in 0..WARM_UP + PAIRS {
        for variant in [round % 2, 1 - round % 2] {
            let elapsed = sample(variant);
            if round >= WARM_UP {
                times[variant].push(elapsed);
            }
        }
    }
    let [before, after] = times.map(|mut samples| {
        samples.sort_unstable();
        samples[samples.len() / 2].as_secs_f64() * 1e9 / calls as f64
    });
    eprintln!(
        "{label} pairs={PAIRS} calls={calls} median_wall_ns original={before:.1} optimized={after:.1} speedup={:.2}x",
        before / after
    );
}

fn bench_nesting(name: &str, wire: &[u8]) {
    assert_eq!(original_nesting(wire), check_command_nesting(wire));
    let calls = ((64 << 10) / wire.len()).max(1);
    report(&format!("nest {name} bytes={}", wire.len()), calls, |i| {
        let scan = [original_nesting, check_command_nesting][i];
        let start = Instant::now();
        for _ in 0..calls {
            black_box(scan(black_box(wire))).unwrap();
        }
        start.elapsed()
    });
}

#[tokio::test]
#[ignore = "release benchmark: run with --ignored --nocapture --test-threads=1"]
async fn benchmark_proposal_paths() {
    bench_nesting("short-json", br#"{"key":"hello","flags":[1,true]}"#);
    bench_nesting("short-escapes", br#"{"text":"\"\\\n\t{}\u0061[]"}"#);
    let fixture = CredentialFixture::new().await;
    for (name, count, proof, calls) in [
        ("singleton", 1, String::new(), 256),
        ("small", 16, String::new(), 4),
        ("escaped", 16, "\"\\".repeat(1024), 1),
        ("plain-4k", 16, "x".repeat(4 << 10), 1),
        ("plain-48k", 16, "x".repeat(48 << 10), 1),
    ] {
        let mut items = queue(&fixture, count, &proof);
        check_prefix(&mut items, count);
        let expected: Vec<_> = items
            .iter()
            .map(|item| {
                let mut command = item.command.command.clone();
                command.timestamp_ms = 1_750_000_000_000;
                serde_json::to_vec(&command).unwrap()
            })
            .collect();
        if count > 1 {
            bench_nesting(name, &expected[0]);
        }
        for encode in [false, true] {
            if count == 1 && encode {
                break; // Singletons never enter group preparation.
            }
            let path = if encode { "take+encode+nest" } else { "take" };
            report(&format!("{path} {name} items={count}"), calls, |i| {
                let select = [original_take, backlog][i];
                let scan = [original_nesting, check_command_nesting][i];
                let mut elapsed = Duration::ZERO;
                for _ in 0..calls {
                    let start = Instant::now();
                    let mut selected = black_box(select(black_box(&mut items)));
                    // Model just the encoding and depth guard from prepare().
                    // Exclude clock, permission checks, quoting, storage and apply.
                    let mut encoded = Vec::new();
                    if encode {
                        encoded.reserve_exact(selected.len());
                        for item in &mut selected {
                            item.command.command.timestamp_ms = 1_750_000_000_000;
                            let wire = encode_proposal_input(&item.command.command, item.max_bytes)
                                .unwrap();
                            scan(&wire).unwrap();
                            encoded.push(wire);
                        }
                    }
                    elapsed += start.elapsed();
                    assert_eq!(selected.len(), count);
                    if encode {
                        assert_eq!(encoded, expected);
                        for item in &mut selected {
                            item.command.command.timestamp_ms = u64::MAX;
                        }
                    }
                    items.extend(selected);
                }
                elapsed
            });
        }
    }
    fixture.close().await;
}
