use super::*;

fn open(
    group: &InMemoryGroup,
    roll: Arc<Roll>,
    admission: Arc<Admission>,
) -> DirectoryArenaBackend {
    let mut stage = ArenaOpening::default();
    stage
        .build_with_format(
            BackendRef::Original(crate::native_backend::OriginalBackend::component_fixture(
                Arc::new(group.clone()),
            )),
            roll,
            admission,
            GROUP,
            true,
        )
        .unwrap();
    let mut arena = stage.take_completed().unwrap();
    arena.max_pages = 2;
    arena
}

fn varied() -> Vec<u8> {
    let mut seed = 0x369d_ae95_u32;
    (0..DIRECTORY_PAGE_BYTES)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as u8
        })
        .collect()
}

fn batch() -> PendingPages {
    PendingPages::for_transaction(256, crate::segment::root_replay_workspace_bytes())
}

#[test]
fn batched_payloads_keep_identical_references_images_and_syncs_with_fewer_writes() {
    let random = varied();
    for packed in [false, true] {
        let run = |pending: PendingPages| {
            let (group, roll, admission, raw) = setup();
            let mut arena = if packed {
                open(&group, roll, admission.clone())
            } else {
                raw
            };
            arena.max_pages = MAX_PAGES;
            let backend = Arc::new(ExpiringGroup {
                inner: group.clone(),
                admission,
                expire: Mutex::new(None),
                read_len: None,
                effects: Mutex::new(Vec::new()),
            });
            arena.backend = BackendRef::Original(
                crate::native_backend::OriginalBackend::ComponentFixture(backend.clone()),
            );
            let mut refs = Vec::new();
            arena
                .with_write_batch(pending, || {
                    let mut out = [0; DIRECTORY_PAGE_BYTES];
                    for byte in 0..=255u8 {
                        // Include incompressible pages in the packed run too.
                        let repeated = [byte; DIRECTORY_PAGE_BYTES];
                        let input = if byte % 32 == 0 {
                            random.as_slice()
                        } else {
                            &repeated
                        };
                        let reference = arena.append_page(input)?;
                        arena.read_page(reference, &mut out)?;
                        assert_eq!(out.as_slice(), input);
                        let mut wrong = reference;
                        wrong.sha256[0] ^= 1;
                        assert!(matches!(
                            arena
                                .read_page(wrong, &mut out)
                                .unwrap_err()
                                .rejected_cause(),
                            Some(crate::CoreErrorCause::Corrupt(_))
                        ));
                        refs.push(reference);
                    }
                    arena.sync_pages_ordered()
                })
                .unwrap();
            let effects = backend.effects.lock().unwrap();
            assert_eq!(effects.last(), Some(&Effect::Sync));
            let writes = effects
                .iter()
                .filter(|&&effect| effect == Effect::PageWrite)
                .count();
            let stats = arena.stats().unwrap();
            assert_eq!(stats.pages_written, 256);
            assert_eq!(stats.syncs, 2);
            (
                writes,
                refs,
                group
                    .crash()
                    .durable_image(GroupFile::directory(1))
                    .unwrap(),
            )
        };
        let (direct, refs, image) = run(PendingPages::default());
        let (batched, batched_refs, batched_image) = run(batch());
        assert_eq!(refs, batched_refs);
        assert_eq!(image, batched_image);
        assert_eq!(direct, 256);
        assert_eq!(batched, if packed { 1 } else { 16 });
        eprintln!(
            "arena_payloads packed={packed} bytes={} direct={direct} batched={batched}",
            image.len()
        );
    }
}

#[test]
fn batched_roll_syncs_old_payload_and_capacity_refusal_never_reuses_offsets() {
    let (group, _, _, arena) = setup();
    let result: Result<(), _> = arena.with_write_batch(batch(), || {
        let first = arena.append_page(&[1; DIRECTORY_PAGE_BYTES])?;
        arena.append_page(&[2; DIRECTORY_PAGE_BYTES])?;
        assert_eq!(group.len(GroupFile::directory(1))?, HEADER_BYTES as u64);
        let third = arena.append_page(&[3; DIRECTORY_PAGE_BYTES])?;
        assert_eq!((first.arena_id, third.arena_id), (1, 2));
        assert_eq!(
            group.durable_len(GroupFile::directory(1)),
            Some(HEADER_BYTES + 2 * DIRECTORY_PAGE_BYTES)
        );
        Err(CoreError::new(crate::CoreErrorCause::CapacityDenied))
    });
    assert!(result.unwrap_err().is_capacity_denied());
    assert_eq!(
        group.len(GroupFile::directory(2)).unwrap(),
        (HEADER_BYTES + DIRECTORY_PAGE_BYTES) as u64
    );
    assert_eq!(arena.writer.lock().unwrap().pending.bytes.capacity(), 0);
    let fourth = arena.append_page(&[4; DIRECTORY_PAGE_BYTES]).unwrap();
    assert_eq!((fourth.arena_id, fourth.page_index), (2, 1));
    arena.sync_pages().unwrap();
    let image = group
        .crash()
        .durable_image(GroupFile::directory(2))
        .unwrap();
    assert_eq!(
        &image[HEADER_BYTES..HEADER_BYTES + DIRECTORY_PAGE_BYTES],
        &[3; DIRECTORY_PAGE_BYTES]
    );
    assert_eq!(
        &image[HEADER_BYTES + DIRECTORY_PAGE_BYTES..],
        &[4; DIRECTORY_PAGE_BYTES]
    );
}

#[test]
fn batched_write_and_sync_failures_fence_without_retrying_on_cleanup() {
    for timing in [FaultTiming::BeforeEffect, FaultTiming::AfterEffect] {
        for (operation, abort) in [
            (GroupOp::Write, true),
            (GroupOp::Write, false),
            (GroupOp::Sync, false),
        ] {
            let (group, _, _, arena) = setup();
            let result = arena.with_write_batch(batch(), || {
                arena.append_page(&[3; DIRECTORY_PAGE_BYTES])?;
                arena.append_page(&[4; DIRECTORY_PAGE_BYTES])?;
                group.fail(operation, 1, timing);
                if abort {
                    return Err(CoreError::new(crate::CoreErrorCause::CapacityDenied));
                }
                arena.sync_pages_ordered()
            });
            assert!(result.unwrap_err().io_error().is_some());
            assert!(arena.writer.lock().unwrap().poisoned);
            assert!(arena.sync_pages().is_err());
            assert!(arena.append_page(&[5; DIRECTORY_PAGE_BYTES]).is_err());
            let written = operation == GroupOp::Sync || timing == FaultTiming::AfterEffect;
            assert_eq!(
                group.len(GroupFile::directory(1)).unwrap(),
                (HEADER_BYTES + if written { 2 * DIRECTORY_PAGE_BYTES } else { 0 }) as u64
            );
            assert_eq!(
                arena.stats().unwrap().pages_written,
                if operation == GroupOp::Sync { 2 } else { 0 }
            );
        }
    }
}

#[test]
fn owner_expiry_after_batched_write_prevents_sync_and_unwind_releases_window() {
    let (group, _, admission, mut arena) = setup();
    let backend = Arc::new(ExpiringGroup {
        inner: group,
        admission,
        expire: Mutex::new(Some(Effect::PageWrite)),
        read_len: None,
        effects: Mutex::new(Vec::new()),
    });
    arena.backend = BackendRef::Original(crate::native_backend::OriginalBackend::ComponentFixture(
        backend.clone(),
    ));
    let result = arena.with_write_batch(batch(), || {
        arena.append_page(&[1; DIRECTORY_PAGE_BYTES])?;
        arena.sync_pages_ordered()
    });
    assert!(matches!(
        result.unwrap_err().rejected_cause(),
        Some(crate::CoreErrorCause::OwnerFailed)
    ));
    assert_eq!(
        backend.effects.lock().unwrap().last(),
        Some(&Effect::PageWrite)
    );
    assert!(arena.writer.lock().unwrap().poisoned);

    let (group, _, _, arena) = setup();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        arena.with_write_batch(batch(), || -> Result<(), CoreError> {
            arena.append_page(&[2; DIRECTORY_PAGE_BYTES])?;
            panic!("interrupted editor");
        })
    }));
    assert!(result.is_err());
    assert_eq!(arena.writer.lock().unwrap().pending.bytes.capacity(), 0);
    assert_eq!(
        group.len(GroupFile::directory(1)).unwrap(),
        HEADER_BYTES as u64
    );
    assert!(arena.sync_pages().is_err());
}

#[test]
fn packed_and_raw_pages_share_one_arena_and_preserve_physical_reservations_and_floors() {
    let (group, roll, admission, _) = setup();
    let arena = open(&group, roll.clone(), admission.clone());
    assert_eq!(
        admission.last_workspace_bytes.load(Ordering::SeqCst),
        DirectoryArenaBackend::request_bytes::<Arc<Roll>>() + packed::SCRATCH_BYTES as u64
    );
    let charged = admission.workspace_calls.load(Ordering::SeqCst);
    admission.deny_workspace.store(true, Ordering::SeqCst);
    let compressible = [0x5a; DIRECTORY_PAGE_BYTES];
    let random = varied();
    let first = arena.append_page(&compressible).unwrap();
    let (start, size) = packed::extent(first.page_index).unwrap();
    assert_eq!(start, HEADER_BYTES as u64);
    assert!(size < 128, "stored {size} bytes for a constant 16 KiB page");
    let floor = arena.append_floor();
    assert!(floor.precedes(first));
    let (existing, fresh) = arena.transaction_space(2, 2).unwrap();
    let existing = existing.unwrap();
    assert_eq!(existing.initial_len, HEADER_BYTES as u64 + size as u64);
    assert_eq!(
        existing.maximum_len,
        existing.initial_len + DIRECTORY_PAGE_BYTES as u64
    );
    assert_eq!(fresh.count, 1);
    let second = arena.append_page(&random).unwrap();
    assert_eq!(first.arena_id, second.arena_id);
    assert!(!floor.precedes(second));
    assert_eq!(
        packed::extent(second.page_index).unwrap(),
        (existing.initial_len, DIRECTORY_PAGE_BYTES)
    );
    assert_eq!(group.len(existing.file).unwrap(), existing.maximum_len);
    let third = arena.append_page(&[0x7c; DIRECTORY_PAGE_BYTES]).unwrap();
    assert_eq!(third.arena_id, first.arena_id + 1);
    assert!(group.len(GroupFile::directory(third.arena_id)).unwrap() < fresh.last_len);
    arena.sync_pages().unwrap();
    let mut out = [0; DIRECTORY_PAGE_BYTES];
    for (reference, expected) in [
        (first, compressible.as_slice()),
        (second, random.as_slice()),
    ] {
        arena.read_page(reference, &mut out).unwrap();
        assert_eq!(out.as_slice(), expected);
    }
    assert_eq!(admission.workspace_calls.load(Ordering::SeqCst), charged);
    admission.deny_workspace.store(false, Ordering::SeqCst);
    let crashed = group.crash();
    let restarted = open(
        &crashed,
        Arc::new(Roll {
            group: crashed.clone(),
            root: Mutex::new(roll.root.lock().unwrap().clone()),
        }),
        admission,
    );
    restarted.read_page(first, &mut out).unwrap();
    assert_eq!(out, compressible);
    restarted.read_page(second, &mut out).unwrap();
    assert_eq!(out.as_slice(), random);
    restarted.read_page(third, &mut out).unwrap();
    assert_eq!(out, [0x7c; DIRECTORY_PAGE_BYTES]);
    assert!(restarted.append_page(&random).unwrap().arena_id > third.arena_id);
}

#[test]
fn packed_reads_reject_invalid_extent_truncation_and_decoded_digest_mismatch() {
    let (group, roll, admission, _) = setup();
    let arena = open(&group, roll, admission);
    let reference = arena.append_page(&[3; DIRECTORY_PAGE_BYTES]).unwrap();
    let file = GroupFile::directory(reference.arena_id);
    let (at, n) = packed::extent(reference.page_index).unwrap();
    let mut out = [0; DIRECTORY_PAGE_BYTES];
    for invalid in [
        DirectoryPageRef {
            page_index: u64::MAX,
            ..reference
        },
        DirectoryPageRef {
            sha256: [0; 32],
            ..reference
        },
        DirectoryPageRef {
            page_index: packed::reference(0, n + 1),
            ..reference
        },
    ] {
        assert!(matches!(
            arena
                .read_page(invalid, &mut out)
                .unwrap_err()
                .rejected_cause(),
            Some(crate::CoreErrorCause::Corrupt(_))
        ));
    }
    group.write(file, at, &vec![0xff; n]).unwrap();
    assert!(matches!(
        arena
            .read_page(reference, &mut out)
            .unwrap_err()
            .rejected_cause(),
        Some(crate::CoreErrorCause::Corrupt(_))
    ));
    group.set_len(file, at + n as u64 - 1).unwrap();
    assert!(matches!(
        arena
            .read_page(reference, &mut out)
            .unwrap_err()
            .rejected_cause(),
        Some(crate::CoreErrorCause::Corrupt(_))
    ));
}

#[test]
fn interrupted_packed_header_recovery_preserves_format_and_refuses_foreign_or_legacy_header() {
    let admission: Arc<dyn StorageAdmission> = Arc::new(Admission::default());
    let file = GroupFile::directory(1);
    let mut expected = [0; HEADER_BYTES];
    encode_header_into(GROUP, 1, true, &mut expected);
    for end in [0, 15, 16, 17, 127, HEADER_BYTES - 1, HEADER_BYTES] {
        let group = InMemoryGroup::new();
        group.create(file).unwrap();
        group.write(file, 0, &expected[..end]).unwrap();
        recover_directory_intent_with_format(&group, &admission, GROUP, 1, true).unwrap();
        let restarted = group.crash();
        let mut actual = [0; HEADER_BYTES];
        restarted.read(file, 0, &mut actual).unwrap();
        assert_eq!(actual, expected);
        assert!(validate_header(&actual, GROUP, 1, false).is_err());
    }
    let group = InMemoryGroup::new();
    group.create(file).unwrap();
    group.write(file, 0, &encode_header(GROUP, 1)).unwrap();
    assert!(recover_directory_intent_with_format(&group, &admission, GROUP, 1, true).is_err());
}

#[test]
fn torn_packed_append_never_changes_a_durable_page_or_reuses_its_offset_after_reopen() {
    for prefix_case in 0..5 {
        // The fault injector updates the old image's durable prefix. Start
        // each simulated power loss from the same independent durable state.
        let (group, roll, admission, _) = setup();
        let arena = open(&group, roll.clone(), admission.clone());
        let old = arena.append_page(&[0x16; DIRECTORY_PAGE_BYTES]).unwrap();
        arena.sync_pages().unwrap();
        let next = arena.append_page(&[0x20; DIRECTORY_PAGE_BYTES]).unwrap();
        let (_, n) = packed::extent(next.page_index).unwrap();
        let keep = [0, 1, n / 2, n - 1, n][prefix_case];
        let damaged = group.crash_torn(GroupFile::directory(old.arena_id), keep);
        let restart = open(
            &damaged,
            Arc::new(Roll {
                group: damaged.clone(),
                root: Mutex::new(roll.root.lock().unwrap().clone()),
            }),
            admission.clone(),
        );
        let mut page = [0; DIRECTORY_PAGE_BYTES];
        restart.read_page(old, &mut page).unwrap();
        assert_eq!(page, [0x16; DIRECTORY_PAGE_BYTES]);
        if keep == n {
            restart.read_page(next, &mut page).unwrap();
            assert_eq!(page, [0x20; DIRECTORY_PAGE_BYTES]);
        } else {
            assert!(restart.read_page(next, &mut page).is_err());
        }
        let fresh = restart.append_page(&[0x30; DIRECTORY_PAGE_BYTES]).unwrap();
        assert!(fresh.arena_id > next.arena_id);
    }
}
