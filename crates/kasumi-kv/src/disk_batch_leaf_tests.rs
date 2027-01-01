use super::*;

fn padded_key(id: u32) -> [u8; 256] {
    let mut key = [0; 256];
    key[..4].copy_from_slice(&id.to_be_bytes());
    key
}

#[test]
fn sixteen_sorted_updates_copy_one_multileaf_path_and_keep_both_snapshots_hot() {
    let reads = Reads::new(InMemoryGroup::new());
    let admission = Admission::new(16 << 20);
    let mut state = create(reads.clone(), admission.clone(), LARGE_CACHE);
    let mut setup = vec![Operation::create_table("accounts")];
    setup.extend((0..128u32).map(|id| Operation::put("accounts", padded_key(id), [id as u8; 16])));
    state.commit(&setup).unwrap();
    let old = state.snapshot().unwrap();
    assert_eq!(old.root().height, 2);
    assert_eq!(old.root().entries, 129);
    let updates: Vec<_> = (0..16u32)
        .map(|id| Operation::put("accounts", padded_key(id), [200 + id as u8; 16]))
        .collect();
    let before = state.arena.stats().unwrap();
    let reads_before = reads.count();
    state.commit(&updates).unwrap();
    let after = state.arena.stats().unwrap();
    let pages_read = after.pages_read - before.pages_read;
    let pages_written = after.pages_written - before.pages_written;
    let arena_syncs = after.syncs - before.syncs;
    let backend_reads = reads.count() - reads_before;
    let current = state.snapshot().unwrap();
    assert_eq!(current.root().height, 2);
    assert_eq!(current.root().entries, old.root().entries);
    assert_eq!(
        pages_written, 2,
        "one leaf and its selecting root are copied once"
    );
    assert_eq!(arena_syncs, 1);
    eprintln!(
        "native_batch_cow operations=16 height=2 pages_read={pages_read} pages_written={pages_written} arena_syncs={arena_syncs} backend_reads={backend_reads}"
    );
    let resident_reads = reads.count();
    for id in 0..128u32 {
        assert_eq!(
            value(&mut state, &old, &padded_key(id)).unwrap(),
            [id as u8; 16]
        );
        let expected = if id < 16 { 200 + id as u8 } else { id as u8 };
        assert_eq!(
            value(&mut state, &current, &padded_key(id)).unwrap(),
            [expected; 16]
        );
    }
    assert_eq!(
        reads.count(),
        resident_reads,
        "fitting pinned and current multileaf roots stay resident"
    );
    assert_eq!(state.cache_stats().unwrap().evictions, 0);
    let expected_root = current.root();
    drop((old, current, state));
    assert_eq!(admission.used.load(Ordering::Acquire), 0);
    let mut reopened = DiskState::open(
        Arc::new(reads.group.crash()),
        admission.clone(),
        GROUP,
        LARGE_CACHE,
    )
    .unwrap();
    let current = reopened.snapshot().unwrap();
    assert_eq!(current.root(), expected_root);
    for id in 0..128u32 {
        let expected = if id < 16 { 200 + id as u8 } else { id as u8 };
        assert_eq!(
            value(&mut reopened, &current, &padded_key(id)).unwrap(),
            [expected; 16]
        );
    }
    drop((current, reopened));
    assert_eq!(admission.used.load(Ordering::Acquire), 0);
}

#[test]
fn sorted_appends_fill_the_remaining_leaf_space_before_splitting() {
    let reads = Reads::new(InMemoryGroup::new());
    let admission = Admission::new(16 << 20);
    let mut state = create(reads.clone(), admission.clone(), LARGE_CACHE);
    let put = |id: u32| Operation::put("accounts", padded_key(id), id.to_be_bytes());
    let mut setup = vec![Operation::create_table("accounts")];
    setup.extend((0..48).map(put));
    state.commit(&setup).unwrap();
    let old = state.snapshot().unwrap();
    assert_eq!(old.root().height, 1);

    let before = state.arena.stats().unwrap();
    state
        .commit(&(48..64).map(put).collect::<Vec<_>>())
        .unwrap();
    let after = state.arena.stats().unwrap();
    let written = after.pages_written - before.pages_written;
    assert_eq!(
        written, 6,
        "one fill, a leaf split with its new root, then one path copy"
    );
    assert_eq!(after.syncs - before.syncs, 1);
    for id in 48..64 {
        assert_eq!(value(&mut state, &old, &padded_key(id)), None);
    }
    let root = state.snapshot().unwrap().root();
    assert_eq!(root.height, 2);
    drop((old, state));
    let mut reopened = DiskState::open(
        Arc::new(reads.group.crash()),
        admission.clone(),
        GROUP,
        LARGE_CACHE,
    )
    .unwrap();
    let current = reopened.snapshot().unwrap();
    assert_eq!(current.root(), root);
    for id in 0..64u32 {
        assert_eq!(
            value(&mut reopened, &current, &padded_key(id)).unwrap(),
            id.to_be_bytes()
        );
    }
    drop((current, reopened));
    assert_eq!(admission.used.load(Ordering::Acquire), 0);
}

#[test]
fn sixteen_sorted_puts_copy_one_leaf_and_preserve_snapshot_parity() {
    check_fitting_puts(std::array::from_fn(|key| key as u32));
}

#[test]
fn sixteen_interleaved_puts_copy_one_leaf_and_preserve_snapshot_parity() {
    // Alternate high and low keys as a document and its secondary index would.
    check_fitting_puts([8, 0, 9, 1, 10, 2, 11, 3, 12, 4, 13, 5, 14, 6, 15, 7]);
}

fn check_fitting_puts(keys: [u32; 16]) {
    let reads = Reads::new(InMemoryGroup::new());
    let admission = Admission::new(16 << 20);
    let mut state = create(reads.clone(), admission.clone(), LARGE_CACHE);
    state
        .commit(&[Operation::create_table("accounts")])
        .unwrap();
    let old = state.snapshot().unwrap();
    assert_eq!(old.root().height, 1);
    assert_eq!(old.root().entries, 1);

    // All rows fit together in the existing root leaf.
    let operations: Vec<_> = keys
        .into_iter()
        .map(|key| Operation::put("accounts", key.to_be_bytes(), [key as u8; 16]))
        .collect();
    let before = state.arena.stats().unwrap();
    let reads_before = reads.count();
    state.commit(&operations).unwrap();
    // Capture native work before verification performs any additional reads.
    let after = state.arena.stats().unwrap();
    let backend_reads = reads.count() - reads_before;
    let pages_read = after.pages_read - before.pages_read;
    let pages_written = after.pages_written - before.pages_written;
    let arena_syncs = after.syncs - before.syncs;
    let current = state.snapshot().unwrap();
    assert_eq!(current.root().height, 1);
    assert_eq!(current.root().entries, 17);
    assert_eq!(
        pages_written, 1,
        "one batch copies the fitting root leaf once"
    );
    assert_eq!(
        arena_syncs, 1,
        "one transaction synchronizes its pages once"
    );
    eprintln!(
        "native_batch_cow operations=16 height=1 live_pages=1 pages_read={pages_read} pages_written={pages_written} arena_syncs={arena_syncs} backend_reads={backend_reads}"
    );

    let resident_reads = reads.count();
    for key in 0..16u32 {
        assert_eq!(value(&mut state, &old, &key.to_be_bytes()), None);
        assert_eq!(
            value(&mut state, &current, &key.to_be_bytes()).unwrap(),
            [key as u8; 16],
        );
    }
    assert_eq!(
        reads.count(),
        resident_reads,
        "fitting old and new roots stay hot"
    );
    assert_eq!(state.cache_stats().unwrap().evictions, 0);
    let expected = current.root();
    drop(old);
    drop(current);
    drop(state);
    assert_eq!(admission.used.load(Ordering::Acquire), 0);

    let mut reopened = DiskState::open(
        Arc::new(reads.group.crash()),
        admission.clone(),
        GROUP,
        LARGE_CACHE,
    )
    .unwrap();
    let current = reopened.snapshot().unwrap();
    assert_eq!(current.root(), expected);
    for key in 0..16u32 {
        assert_eq!(
            value(&mut reopened, &current, &key.to_be_bytes()).unwrap(),
            [key as u8; 16],
        );
    }
    assert_eq!(value(&mut reopened, &current, &16u32.to_be_bytes()), None);
    drop(current);
    drop(reopened);
    assert_eq!(admission.used.load(Ordering::Acquire), 0);
}

#[test]
fn batch_runs_preserve_repeated_descending_and_create_table_operation_order() {
    let reads = Reads::new(InMemoryGroup::new());
    let admission = Admission::new(16 << 20);
    let mut state = create(reads.clone(), admission.clone(), LARGE_CACHE);
    state
        .commit(&[
            Operation::create_table("accounts"),
            Operation::put("accounts", b"a", b"old-a"),
            Operation::put("accounts", b"b", b"old-b"),
        ])
        .unwrap();
    let old = state.snapshot().unwrap();
    // Cross the 16-entry run boundary before the interleaved creations.
    // Prepared value locations retain their absolute transaction indices.
    let mut operations: Vec<_> = (0..18u32)
        .map(|id| {
            Operation::put(
                "accounts",
                format!("batch/{id:02}").into_bytes(),
                id.to_be_bytes(),
            )
        })
        .collect();
    // Independent keys may be reordered in the private directory. Repeated
    // keys and table creations retain their caller-visible ordering.
    operations.extend([
        Operation::put("accounts", b"c", b"first-c"),
        Operation::put("accounts", b"b", b"first-b"),
        Operation::delete("accounts", b"a"),
        Operation::put("accounts", b"a", b"new-a"),
        Operation::delete("accounts", b"b"),
        Operation::put("accounts", b"c", b"new-c"),
        Operation::create_table("documents"),
        Operation::put("documents", b"a", b"doc-a"),
        Operation::put("documents", b"b", b"doc-b"),
        Operation::create_table("accounts"),
        Operation::put("accounts", b"z", b"tail"),
    ]);
    state.commit(&operations).unwrap();
    let current = state.snapshot().unwrap();
    let before = reads.count();
    assert_eq!(value(&mut state, &old, b"a").unwrap(), b"old-a");
    assert_eq!(value(&mut state, &old, b"b").unwrap(), b"old-b");
    assert_eq!(value(&mut state, &old, b"c"), None);
    assert!(!state.table_exists(&old, "documents").unwrap());
    for id in 0..18u32 {
        let key = format!("batch/{id:02}");
        assert_eq!(value(&mut state, &old, key.as_bytes()), None);
        assert_eq!(
            value(&mut state, &current, key.as_bytes()).unwrap(),
            id.to_be_bytes()
        );
    }
    for (key, expected) in [
        (b"a", b"new-a".as_slice()),
        (b"c", b"new-c"),
        (b"z", b"tail"),
    ] {
        assert_eq!(value(&mut state, &current, key).unwrap(), expected);
    }
    assert_eq!(value(&mut state, &current, b"b"), None);
    for (key, expected) in [(b"a", b"doc-a"), (b"b", b"doc-b")] {
        assert_eq!(
            state
                .get(&current, "documents", key, 16)
                .unwrap()
                .unwrap()
                .as_bytes(),
            expected,
        );
    }
    assert_eq!(
        reads.count(),
        before,
        "ordered fallback leaves fitting roots hot"
    );
    let expected_root = current.root();
    drop((old, current, state));
    assert_eq!(admission.used.load(Ordering::Acquire), 0);
    let mut reopened = DiskState::open(
        Arc::new(reads.group.crash()),
        admission.clone(),
        GROUP,
        LARGE_CACHE,
    )
    .unwrap();
    let current = reopened.snapshot().unwrap();
    assert_eq!(current.root(), expected_root);
    for id in 0..18u32 {
        assert_eq!(
            value(&mut reopened, &current, format!("batch/{id:02}").as_bytes()).unwrap(),
            id.to_be_bytes()
        );
    }
    assert_eq!(value(&mut reopened, &current, b"a").unwrap(), b"new-a");
    assert_eq!(value(&mut reopened, &current, b"b"), None);
    assert_eq!(value(&mut reopened, &current, b"c").unwrap(), b"new-c");
    assert_eq!(value(&mut reopened, &current, b"z").unwrap(), b"tail");
    assert_eq!(
        reopened
            .get(&current, "documents", b"b", 16)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"doc-b",
    );
    drop((current, reopened));
    assert_eq!(admission.used.load(Ordering::Acquire), 0);
}

#[test]
fn dispersed_puts_copy_each_leaf_and_the_shared_root_once() {
    let reads = Reads::new(InMemoryGroup::new());
    let admission = Admission::new(32 << 20);
    let mut state = create(reads.clone(), admission.clone(), LARGE_CACHE);
    let mut setup = vec![Operation::create_table("accounts")];
    // Gaps allow inserts in front of an existing key that is also replaced.
    for id in (0..256u32).step_by(2) {
        setup.push(Operation::put("accounts", padded_key(id), [id as u8; 16]));
    }
    state.commit(&setup).unwrap();
    let old = state.snapshot().unwrap();
    assert_eq!(old.root().height, 2);
    let changed = [197u32, 2, 113, 114, 56, 1, 198];
    let operations: Vec<_> = changed
        .iter()
        .map(|&id| Operation::put("accounts", padded_key(id), id.to_be_bytes()))
        .collect();
    let before = state.arena.stats().unwrap();
    state.commit(&operations).unwrap();
    let after = state.arena.stats().unwrap();
    let pages = after.pages_written - before.pages_written;
    eprintln!("dispersed 7-put commit: {pages} directory pages");
    assert_eq!(pages, 5);
    assert_eq!(after.syncs - before.syncs, 1);
    let current = state.snapshot().unwrap();
    assert_eq!(current.root().entries, old.root().entries + 3);
    for &id in &changed {
        assert_eq!(
            value(&mut state, &old, &padded_key(id)),
            (id % 2 == 0).then(|| vec![id as u8; 16])
        );
        assert_eq!(
            value(&mut state, &current, &padded_key(id)).unwrap(),
            id.to_be_bytes()
        );
    }
    let expected = current.root();
    drop((old, current, state));
    let mut reopened = DiskState::open(
        Arc::new(reads.group.crash()),
        admission.clone(),
        GROUP,
        LARGE_CACHE,
    )
    .unwrap();
    let current = reopened.snapshot().unwrap();
    assert_eq!(current.root(), expected);
    for id in 0..256u32 {
        let expected = if changed.contains(&id) {
            Some(id.to_be_bytes().to_vec())
        } else if id % 2 == 0 {
            Some(vec![id as u8; 16])
        } else {
            None
        };
        assert_eq!(value(&mut reopened, &current, &padded_key(id)), expected);
    }
    drop((current, reopened));
    assert_eq!(admission.used.load(Ordering::Acquire), 0);
}

<<<<<<< HEAD
// Reproduce the key distribution of a single encrypted namespace. Only
// the last 32 bytes vary. This isolates the directory from encryption and
// file system latency. Report per-interval page counts at each dataset size.
#[test]
#[ignore = "release I/O count across 65536 inserts"]
fn random_directory_count() {
    let mut state = create(
        Reads::new(InMemoryGroup::new()),
        Admission::new(128 << 20),
        CacheConfig { byte_limit: 0 },
    );
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    state
        .commit(&[Operation::create_table("accounts")])
        .unwrap();
    let mut rows = 0;
    for sets in [16, 48, 128, 64] {
        let before = state.arena.stats().unwrap();
        let t = std::time::Instant::now();
        for _ in 0..sets {
            let mut keys = vec![];
            for _ in 0..256 {
                let mut key = [0u8; 96];
                for dst in key[64..].chunks_exact_mut(8) {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    dst.copy_from_slice(&seed.to_be_bytes());
                }
                keys.push(key);
            }
            keys.sort();
            let ops: Vec<_> = keys
                .into_iter()
                .map(|key| Operation::put("accounts", key, &key[64..]))
                .collect();
            state.commit(&ops).unwrap();
            rows += 256;
        }
        let after = state.arena.stats().unwrap();
        let root = state.snapshot().unwrap();
        assert_eq!(root.root().entries, rows + 1);
        eprintln!(
            "rows={rows} sets={sets} height={} reads={} writes={} elapsed={:?}",
            root.root().height,
            after.pages_read - before.pages_read,
            after.pages_written - before.pages_written,
            t.elapsed()
        );
    }
}

#[test]
fn unsupported_middle_leaf_keeps_both_adjacent_runs_batched() {
    let reads = Reads::new(InMemoryGroup::new());
    let admission = Admission::new(32 << 20);
    let mut state = create(reads.clone(), admission, LARGE_CACHE);
    let mut setup = vec![Operation::create_table("accounts")];
    setup.extend(
        (0..512)
            .filter(|&id| id != 256)
            .map(|id| Operation::put("accounts", padded_key(id), id.to_be_bytes())),
    );
    state.commit(&setup).unwrap();
    let old = state.snapshot().unwrap();
    assert_eq!(old.root().height, 2);

    // These keys cannot share a leaf. Deleting a missing key refuses the
    // multi-path editor in the middle of the sorted run. The original
    // operation order interleaves both sides of that boundary.
    let changes = [320, 0, 384, 64, 256, 128, 448, 192];
    let operations = changes.map(|id| {
        if id == 256 {
            Operation::delete("accounts", padded_key(id))
        } else {
            Operation::put("accounts", padded_key(id), (id + 1).to_be_bytes())
        }
    });
    let before = state.arena.stats().unwrap();
    state.commit(&operations).unwrap();
    let after = state.arena.stats().unwrap();
    assert_eq!(
        after.pages_written - before.pages_written,
        7 + 2,
        "seven changed leaves and one root copy per fitting run"
    );
    assert_eq!(after.syncs - before.syncs, 1);
    let current = state.snapshot().unwrap();
    assert_eq!(current.root().entries, old.root().entries);
    let resident = reads.count();
    for id in changes {
        let key = padded_key(id);
        assert_eq!(
            value(&mut state, &old, &key),
            (id != 256).then(|| id.to_be_bytes().to_vec())
        );
        assert_eq!(
            value(&mut state, &current, &key),
            (id != 256).then(|| (id + 1).to_be_bytes().to_vec())
        );
    }
    assert_eq!(reads.count(), resident);
}
=======
#[test]
fn dispersed_puts_share_a_root_with_missed_deletes_and_replay_present_deletes() {
    for cache in [CacheConfig { byte_limit: 0 }, LARGE_CACHE] {
        for delete in [199u32, 200] {
            let reads = Reads::new(InMemoryGroup::new());
            let admission = Admission::new(32 << 20);
            let mut state = create(reads.clone(), admission.clone(), cache);
            let mut setup = vec![Operation::create_table("accounts")];
            for id in (0..256u32).step_by(2) {
                setup.push(Operation::put("accounts", padded_key(id), [id as u8; 16]));
            }
            state.commit(&setup).unwrap();
            let old = state.snapshot().unwrap();
            assert_eq!(old.root().height, 2);
            let mut operations = vec![Operation::delete("accounts", padded_key(delete))];
            let changed = [197u32, 2, 113, 114, 56, 1, 198];
            for id in changed {
                operations.push(Operation::put("accounts", padded_key(id), id.to_be_bytes()));
            }
            operations.push(Operation::delete("accounts", padded_key(3)));
            let before = state.arena.stats().unwrap();
            state.commit(&operations).unwrap();
            let after = state.arena.stats().unwrap();
            if delete == 199 {
                // Four changed leaves and one root, including two missed deletes.
                assert_eq!(after.pages_written - before.pages_written, 5);
            }
            assert_eq!(after.syncs - before.syncs, 1);
            let current = state.snapshot().unwrap();
            assert_eq!(
                current.root().entries,
                old.root().entries + 3 - u64::from(delete == 200)
            );
            for id in [3, delete] {
                assert_eq!(
                    value(&mut state, &old, &padded_key(id)),
                    (id == 200).then(|| vec![200; 16])
                );
                assert_eq!(value(&mut state, &current, &padded_key(id)), None);
            }
            let expected = current.root();
            drop((old, current, state));
            let mut reopened = DiskState::open(
                Arc::new(reads.group.crash()),
                admission.clone(),
                GROUP,
                cache,
            )
            .unwrap();
            let current = reopened.snapshot().unwrap();
            assert_eq!(current.root(), expected);
            for id in 0..256u32 {
                let expected = if changed.contains(&id) {
                    Some(id.to_be_bytes().to_vec())
                } else if id != delete && id % 2 == 0 {
                    Some(vec![id as u8; 16])
                } else {
                    None
                };
                assert_eq!(value(&mut reopened, &current, &padded_key(id)), expected);
            }
            drop((current, reopened));
            assert_eq!(admission.used.load(Ordering::Acquire), 0);
        }
    }
}
>>>>>>> origin/master
