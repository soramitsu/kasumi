use super::super::Identity;
use super::*;
use std::collections::HashMap;

fn file(binding: u8) -> AccountedFile {
    AccountedFile::durable(NamespaceBinding([binding; 32]), 4096, 0, 12)
}
fn directory(binding: u8, parent: Option<Identity>) -> AccountedDirectory {
    AccountedDirectory {
        binding: NamespaceBinding([binding; 32]),
        parent_inode: parent.map(|parent| parent.1),
        bytes: 8192,
        allocation: super::super::census::DirectoryAllocation::default(),
        settled: true,
        len: 24,
        children: 3,
        live_handles: 0,
        transaction_children: 0,
        transaction_claimed: false,
        membership_generation: 0,
    }
}

#[test]
fn typed_entries_never_reinterpret_another_inode_kind() {
    let mut inode = AccountedInode::File(file(1));
    assert_eq!(inode.binding(), NamespaceBinding([1; 32]));
    assert!(inode.directory().is_none());
    assert!(inode.directory_mut().is_none());
    inode.file_mut().unwrap().pending = 19;
    assert_eq!(inode.file().unwrap().pending, 19);
    let mut inode = AccountedInode::Directory(directory(2, Some(Identity(4, 5))));
    assert_eq!(inode.binding(), NamespaceBinding([2; 32]));
    assert!(inode.file().is_none());
    assert!(inode.file_mut().is_none());
    inode.directory_mut().unwrap().live_handles = 7;
    assert_eq!(inode.directory().unwrap().live_handles, 7);
}

#[test]
fn unified_identity_rejects_cross_kind_double_enrollment() {
    let id = Identity(4, 5);
    let mut map = HashMap::new();
    assert!(map.insert(id, AccountedInode::File(file(1))).is_none());
    // Census requires every insert's previous entry to be None. A second
    // kind under this physical identity therefore fails the same check.
    assert!(
        map.insert(id, AccountedInode::Directory(directory(2, None)))
            .is_some()
    );
    assert_eq!(map.len(), 1);
}

#[test]
fn retained_and_replacement_bounds_preserve_independent_file_capacity() {
    let n = 8;
    let roots = 2;
    let (retained, replacement) = capacities(n, n, roots).unwrap();
    let mut old = HashMap::new();
    for index in 0..n + roots {
        old.insert(
            Identity(1, index),
            AccountedInode::Directory(directory(1, None)),
        );
    }
    for index in 0..n {
        old.insert(Identity(2, index), AccountedInode::File(file(2)));
    }
    assert_eq!(old.len() as u64, retained);
    assert_eq!(retained, replacement);
    // The complete directory and file populations fit in each simultaneously
    // retained bank; work-step boundaries never reduce logical capacity.
    for files in 0..=n {
        for directories in 0..=n {
            let mut new = HashMap::new();
            for index in 0..files {
                new.insert(Identity(3, index), AccountedInode::File(file(3)));
            }
            for index in 0..directories + roots {
                new.insert(
                    Identity(4, index),
                    AccountedInode::Directory(directory(4, None)),
                );
            }
            assert_eq!(
                new.values().filter(|entry| entry.file().is_some()).count() as u64,
                files
            );
            assert_eq!(
                new.values()
                    .filter(|entry| entry.directory().is_some())
                    .count() as u64,
                directories + roots
            );
            assert!(new.len() as u64 <= replacement);
            assert!((old.len() + new.len()) as u64 <= 4 * n + 2 * roots);
        }
    }
}

#[test]
fn peak_cardinality_overflow_fails_before_allocation() {
    assert_eq!(capacities(u64::MAX, 1, 0), None);
    assert_eq!(capacities(u64::MAX / 2 + 1, u64::MAX / 2 + 1, 0), None);
    assert_eq!(
        capacities(u64::MAX / 2, u64::MAX / 2, 1),
        Some((u64::MAX, u64::MAX))
    );
    assert_eq!(
        capacities(1_000_000, 1_000_000, 1),
        Some((2_000_001, 2_000_001))
    );
}

thread_local! {
    pub(super) static BINDING_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn unique(id: u64) -> NamespaceBinding {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(&id.to_le_bytes());
    NamespaceBinding(bytes)
}

#[test]
fn ordinary_hit_and_miss_do_not_walk_the_inode_population() {
    let mut ledger = Ledger::new(16_384).unwrap();
    for n in 0..16_384 {
        let mut entry = file(0);
        entry.binding = unique(n);
        ledger.insert(Identity(1, n), AccountedInode::File(entry));
    }
    assert_eq!(ledger.names.len(), ledger.len());
    BINDING_READS.set(0);
    let ((), allocations) = crate::allocation_tests::measure(|| {
        for n in 0..256 {
            let id = n * 61;
            assert_eq!(ledger.named_file(unique(id)).unwrap().0, Identity(1, id));
            assert!(ledger.named(unique(16_384 + n)).is_none());
        }
    });
    // At most one debug consistency check per hit, independent of population.
    assert!(BINDING_READS.get() <= 256);
    assert_eq!(allocations, 0);
}

#[test]
fn duplicate_bindings_never_hide_an_enrolled_file_or_directory() {
    let mut ledger = Ledger::new(3).unwrap();
    let first = Identity(1, 1);
    let second = Identity(1, 2);
    let key = file(9).binding;
    ledger.insert(first, AccountedInode::File(file(9)));
    ledger.insert(second, AccountedInode::Directory(directory(9, None)));
    assert_eq!(ledger.named_file(key).unwrap().0, first);
    ledger.remove(&second).unwrap();
    assert_eq!(ledger.names.len(), ledger.len());
    assert_eq!(ledger.named_file(key).unwrap().0, first);
    ledger.insert(second, AccountedInode::Directory(directory(9, None)));
    ledger.publish_file(first, file(10).binding);
    assert_eq!(ledger.names.len(), ledger.len());
    assert!(ledger.named(key).unwrap().directory().is_some());
    assert!(ledger.named_file(key).is_none());
    assert_eq!(ledger.named_file(file(10).binding).unwrap().0, first);
    assert_eq!(
        ledger.insert(first, AccountedInode::File(file(11))),
        Some(AccountedInode::File(file(10)))
    );
    assert!(ledger.named(file(10).binding).is_none());
    assert_eq!(ledger.named_file(file(11).binding).unwrap().0, first);
    ledger.insert(first, AccountedInode::File(file(9)));
    ledger.insert(first, AccountedInode::File(file(12)));
    assert_eq!(ledger.names.len(), ledger.len());
    assert!(ledger.named(key).unwrap().directory().is_some());
    assert_eq!(ledger.named_file(file(12).binding).unwrap().0, first);
}

#[test]
fn name_index_survives_full_churn_and_switches_only_on_census_commit() {
    let mut ledger = Ledger::new(28).unwrap();
    for n in 0..28 {
        let mut entry = file(0);
        entry.binding = unique(n);
        ledger.insert(Identity(1, n), AccountedInode::File(entry));
    }
    let ((), allocations) = crate::allocation_tests::measure(|| {
        for n in 0..4096 {
            let id = Identity(1, n % 28);
            assert_eq!(ledger.named_file(unique(n)).unwrap().0, id);
            if n % 3 == 0 {
                ledger.remove(&id).unwrap();
                ledger.try_reserve(1).unwrap();
                let mut entry = file(0);
                entry.binding = unique(n + 28);
                ledger.insert(id, AccountedInode::File(entry));
            } else {
                ledger.publish_file(id, unique(n + 28));
            }
            assert!(ledger.named(unique(n)).is_none());
            assert_eq!(ledger.named_file(unique(n + 28)).unwrap().0, id);
            assert_eq!(ledger.names.len(), 28);
        }
        for commit in [false, true] {
            let replacement = ledger.stage(1).unwrap();
            replacement.insert(
                Identity(2, 1),
                AccountedInode::Directory(directory(2, None)),
            );
            assert!(ledger.named(file(2).binding).is_none());
            assert!(ledger.named_file(unique(4096)).is_some());
            if commit {
                ledger.commit_stage();
            } else {
                ledger.cancel_stage();
            }
        }
        assert_eq!(ledger.names.len(), 1);
        assert!(ledger.named_file(unique(4096)).is_none());
        assert!(ledger.named(file(2).binding).unwrap().directory().is_some());
    });
    assert_eq!(allocations, 0);
}

#[test]
fn name_index_and_inode_banks_stay_within_their_pinned_allocation_quotes() {
    drop(Ledger::new(1).unwrap());
    for limit in [1, 3, 4, 7, 8, 14, 15, 28, 29, 112, 1024, 8192] {
        let (ledger, allocations, bytes) =
            crate::allocation_tests::measure_requested(|| Ledger::new(limit).unwrap());
        assert_eq!(allocations, 3);
        let banks = 2 * fixed_map::bank_bytes::<AccountedInode>(limit).unwrap();
        assert!(bytes as u64 <= banks + Ledger::index_bytes(limit).unwrap());
        assert!(ledger.names.capacity() >= limit);
        let ((), retired, retired_bytes) =
            crate::allocation_tests::measure_retired(|| drop(ledger));
        assert_eq!((retired, retired_bytes), (allocations, bytes));
    }
    assert!(Ledger::index_bytes(usize::MAX).is_err());
    assert!(Ledger::new(usize::MAX).is_err());
}
