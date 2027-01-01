//! One physical-inode key space for file and directory enrollment.
//!
//! Both retained banks fund the entire permitted namespace F + D + R. Census
//! work includes dot and EOF observations but never spends logical inode slots.
use super::{AccountedDirectory, AccountedFile, Identity, NamespaceBinding, fixed_map};
use std::{collections::HashMap, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AccountedInode {
    File(AccountedFile),
    Directory(AccountedDirectory),
}
impl AccountedInode {
    pub(super) fn binding(&self) -> NamespaceBinding {
        #[cfg(test)]
        tests::BINDING_READS.set(tests::BINDING_READS.get() + 1);
        match self {
            Self::File(entry) => entry.binding,
            Self::Directory(entry) => entry.binding,
        }
    }
    pub(super) fn file(&self) -> Option<&AccountedFile> {
        match self {
            Self::File(entry) => Some(entry),
            Self::Directory(_) => None,
        }
    }
    pub(super) fn file_mut(&mut self) -> Option<&mut AccountedFile> {
        match self {
            Self::File(entry) => Some(entry),
            Self::Directory(_) => None,
        }
    }
    pub(super) fn directory(&self) -> Option<&AccountedDirectory> {
        match self {
            Self::Directory(entry) => Some(entry),
            Self::File(_) => None,
        }
    }
    pub(super) fn directory_mut(&mut self) -> Option<&mut AccountedDirectory> {
        match self {
            Self::Directory(entry) => Some(entry),
            Self::File(_) => None,
        }
    }
}

// The inode banks own all accounting. This derived directory of names stores
// only identities, so a bank rebuild never leaves pointers into retired slots.
// State excludes readers while a successful census replaces the index. Failed
// and cancelled censuses only touch the spare inode bank.
pub(super) struct Ledger {
    inodes: fixed_map::Banks<AccountedInode>,
    names: HashMap<NamespaceBinding, Identity>,
}

// Only forward shared access. Enrollment, removal, publication and census
// commit must also maintain the name index.
impl std::ops::Deref for Ledger {
    type Target = fixed_map::Banks<AccountedInode>;

    fn deref(&self) -> &Self::Target {
        &self.inodes
    }
}

impl Ledger {
    pub(super) fn new(limit: usize) -> io::Result<Self> {
        let mut names = HashMap::new();
        names
            .try_reserve(limit)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        if names.capacity() < limit {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        Ok(Self {
            inodes: fixed_map::Banks::new(limit)?,
            names,
        })
    }

    pub(super) fn index_bytes(limit: usize) -> io::Result<u64> {
        fixed_map::table_bytes::<NamespaceBinding, Identity>(limit)
    }

    fn lookup(
        &self,
        binding: NamespaceBinding,
        file_only: bool,
    ) -> Option<(Identity, &AccountedInode)> {
        // Every indexed key has a live owner. If more than one inode has
        // the same binding, preserve the original exact search, including
        // the file-only filter. Never infer absence from an ambiguous index.
        if self.names.len() != self.inodes.len() {
            return self.inodes.iter().find_map(|(&id, entry)| {
                (entry.binding() == binding && (!file_only || entry.file().is_some()))
                    .then_some((id, entry))
            });
        }
        let id = *self.names.get(&binding)?;
        let entry = &self.inodes[&id];
        debug_assert_eq!(entry.binding(), binding);
        Some((id, entry))
    }

    pub(super) fn named(&self, binding: NamespaceBinding) -> Option<&AccountedInode> {
        self.lookup(binding, false).map(|(_, entry)| entry)
    }

    pub(super) fn named_file(
        &self,
        binding: NamespaceBinding,
    ) -> Option<(Identity, &AccountedFile)> {
        let (id, entry) = self.lookup(binding, true)?;
        Some((id, entry.file()?))
    }

    fn rebuild_names(&mut self) {
        // Unlike clear, drain restores growth capacity even on a map with
        // only tombstones. The original allocation holds the full ledger.
        drop(self.names.drain());
        assert!(self.names.capacity() >= self.inodes.len());
        for (&id, entry) in self.inodes.iter() {
            self.names.insert(entry.binding(), id);
        }
    }

    fn index(&mut self, binding: NamespaceBinding, id: Identity) {
        // A rename can consume the last growth slot even with no net new
        // inode. Never call HashMap::insert at zero growth after an effect.
        if self.names.len() == self.names.capacity() {
            self.rebuild_names();
        } else {
            self.names.insert(binding, id);
        }
    }

    pub(super) fn insert(&mut self, id: Identity, entry: AccountedInode) -> Option<AccountedInode> {
        let ambiguous = self.names.len() != self.inodes.len();
        let old = self.inodes.insert(id, entry);
        if let Some(previous) = old {
            if ambiguous {
                self.rebuild_names();
                return old;
            }
            self.names.remove(&previous.binding());
        }
        self.index(entry.binding(), id);
        old
    }

    pub(super) fn remove(&mut self, id: &Identity) -> Option<AccountedInode> {
        let ambiguous = self.names.len() != self.inodes.len();
        let old = self.inodes.remove(id)?;
        if ambiguous {
            // The removed key might still have an owner. Restore the fast
            // path as soon as the final duplicate disappears.
            self.rebuild_names();
        } else {
            self.names.remove(&old.binding());
        }
        Some(old)
    }

    pub(super) fn publish_file(&mut self, id: Identity, binding: NamespaceBinding) {
        let ambiguous = self.names.len() != self.inodes.len();
        let file = self
            .inodes
            .get_mut(&id)
            .and_then(AccountedInode::file_mut)
            .expect("validated publication enrollment");
        let old = std::mem::replace(&mut file.binding, binding);
        if ambiguous {
            self.rebuild_names();
        } else {
            self.names.remove(&old);
            self.index(binding, id);
        }
    }

    /// Adjust charges and live handles in place. Only publish_file changes
    /// the binding of an enrolled inode.
    pub(super) fn get_mut(&mut self, id: &Identity) -> Option<&mut AccountedInode> {
        self.inodes.get_mut(id)
    }

    pub(super) fn try_reserve(&mut self, additional: usize) -> io::Result<()> {
        self.inodes.try_reserve(additional)
    }

    pub(super) fn stage(
        &mut self,
        limit: usize,
    ) -> io::Result<&mut fixed_map::Map<AccountedInode>> {
        self.inodes.stage(limit)
    }

    pub(super) fn cancel_stage(&mut self) {
        self.inodes.cancel_stage()
    }

    pub(super) fn commit_stage(&mut self) {
        self.inodes.commit_stage();
        self.rebuild_names();
    }
}

/// Retained and replacement banks have the same full logical inode capacity.
pub(super) fn capacities(files: u64, subdirectories: u64, roots: u64) -> Option<(u64, u64)> {
    let capacity = files.checked_add(subdirectories)?.checked_add(roots)?;
    Some((capacity, capacity))
}

#[cfg(test)]
#[path = "ledger/tests.rs"]
mod tests;

/// Both retained bank capacities, independent of census step work.
pub(super) fn map_limits(config: &super::NodeDiskConfig) -> std::io::Result<(usize, usize)> {
    let roots = u64::try_from(config.roots.len()).map_err(|_| crate::disk_memory::overflow())?;
    let (retained, census) = capacities(
        config.max_persistent_files,
        config.max_persistent_subdirectories,
        roots,
    )
    .ok_or_else(crate::disk_memory::overflow)?;
    Ok((
        usize::try_from(retained).map_err(|_| crate::disk_memory::overflow())?,
        usize::try_from(census).map_err(|_| crate::disk_memory::overflow())?,
    ))
}
