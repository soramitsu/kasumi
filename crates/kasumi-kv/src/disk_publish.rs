//! Reconcile only identities touched by a mutation before refill.
//!
//! The mutation records the identities it supersedes outside the cache, in a
//! fixed record admitted with the capture and proof workspace before the
//! commit's first disk effect (`SupersededIdentities` bounds it by the
//! batch's operations and the selected tree's height). The cache stays fully
//! usable during private writes and root publication. Both run without the
//! Core state lock, and readers keep loading through the cache. Only once that
//! publication is durable, back under the state lock, does the commit
//! recapture pins, begin the candidate scope, mark the record and drain it.
//! The state lock then excludes new pins, mutations and physical reclamation
//! until the scope is drained. Concurrent pin drops are safe: captures
//! conservatively retain their old reachable identities for this pass.
//!
//! Which pins still reach a superseded identity follows from generations
//! alone: roots follow one another, each keeps or drops what the one before
//! it reached, and a dropped page or value never comes back. The record holds
//! the generation each identity was born in, so the captured roots from that
//! one up to the publication that superseded it, and no others, reach it. A
//! publication therefore reads no directory page to reconcile its record,
//! however many roots are pinned and however large the tree is.
//!
//! Maintenance publications (an evacuated leaf, a packed pair) record the
//! paths they copy the same way and reconcile them right after installing,
//! still under the state lock, before retaining their fresh pages. Each one
//! replaces the root and the internal pages the previous one retained, so
//! without this a cycle would leave about one dead path per publication
//! cached until a warm pass or reclamation found it. Their record is
//! optional: a refused admission skips only the cleanup.

use super::auto_warming::{DeferredIdentity, DeferredWitness};
use super::warming::{CachedIdentityProofWorkspace, CachedReach};
use super::*;
use crate::cache::CacheCandidate;
use crate::directory::{DIRECTORY_PAGE_BYTES, page_digest, page_generation};
use crate::page_cache::SupersededIdentities;
use crate::snapshot_pins::SnapshotRoots;

#[cfg(test)]
thread_local! {
    /// Deferred identities this thread's publications decided again.
    pub(super) static DEFERRED_PROOFS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// A model test's independent check of every decision a publication takes.
    pub(super) static REACH_CHECK: std::cell::RefCell<Option<ReachCheck>> =
        const { std::cell::RefCell::new(None) };
}

/// Told the captured roots and the one an identity was kept for, if any.
#[cfg(test)]
pub(super) type ReachCheck =
    Box<dyn FnMut(&DiskState, NativeIdentity, &SnapshotRoots, Option<DirectoryRoot>)>;

pub(super) struct PublicationCache {
    cache: NativeSharedCache,
    capture: SnapshotRoots,
    pub(super) proof: CachedIdentityProofWorkspace,
    /// Written only by the commit's own mutation; locked for its `Sync` view.
    pub(super) superseded: Mutex<SupersededIdentities>,
    _superseded_charge: NativeResidentLease,
    active: bool,
}

#[cfg(test)]
impl PublicationCache {
    pub(super) fn replace_capture_for_test(&mut self, capture: SnapshotRoots) {
        self.capture = capture;
    }
}

impl Drop for PublicationCache {
    fn drop(&mut self) {
        if self.active {
            // Cleanup is required even after capacity rollback or unwinding.
            // It does not serve bytes or retire any cached identity. A poisoned
            // lock already fences the owning state and cannot be reused.
            let _ = catch_unwind(AssertUnwindSafe(|| {
                if let Ok(mut cache) = self.cache.lock() {
                    let _ = cache.cleanup_publication_candidates();
                }
            }));
        }
    }
}

impl DiskState {
    /// Admit everything a publication of `operations` operations needs, before
    /// any disk effect: the pin capture, the proof workspace and the fixed
    /// superseded-identity record. Nothing here touches cache membership; the
    /// candidate scope begins only in `begin_cache_publication`.
    pub(super) fn prepare_cache_publication(
        &self,
        operations: usize,
    ) -> Result<Option<PublicationCache>, CoreError> {
        let pages = operations
            .checked_mul(usize::from(self.selected.height))
            .ok_or(CoreError::new(crate::CoreErrorCause::CapacityDenied))?;
        self.prepare_publication_record(pages, operations)
    }

    /// As `prepare_cache_publication`, for a maintenance publication that
    /// copies `paths` root-to-leaf paths of the selected tree. Its record is
    /// optional cleanup: a capacity refusal returns `None`, and the
    /// publication then leaves the pages it replaces cached until a warm pass
    /// or reclamation removes them.
    pub(super) fn prepare_maintenance_publication(
        &self,
        paths: usize,
    ) -> Result<Option<PublicationCache>, CoreError> {
        let pages = paths
            .checked_mul(usize::from(self.selected.height))
            .ok_or(CoreError::new(crate::CoreErrorCause::CapacityDenied));
        match pages.and_then(|pages| self.prepare_publication_record(pages, 0)) {
            Err(error) if error.is_capacity_denied() => Ok(None),
            result => result,
        }
    }

    fn prepare_publication_record(
        &self,
        pages: usize,
        values: usize,
    ) -> Result<Option<PublicationCache>, CoreError> {
        self.owner.check()?;
        if self
            .cache
            .lock()
            .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?
            .config()
            .byte_limit
            == 0
        {
            return Ok(None);
        }
        let capture = self.pins.capture()?;
        let proof = CachedIdentityProofWorkspace::new(&self.owner.admission)?;
        let bytes = SupersededIdentities::backing_bytes(pages, values)
            .and_then(|bytes| {
                bytes.checked_add(
                    crate::native_sync::mutex_backing_bytes()
                        + 2 * ALLOCATION_ALLOWANCE
                        + LEASE_ALLOWANCE,
                )
            })
            .ok_or(CoreError::new(crate::CoreErrorCause::CapacityDenied))?;
        let charge = self
            .owner
            .admission
            .reserve_workspace(bytes as u64)
            .map(NativeResidentLease::new)?;
        let superseded =
            crate::native_sync::mutex(SupersededIdentities::with_capacity(pages, values)?, &charge);
        Ok(Some(PublicationCache {
            cache: self.cache.clone(),
            capture,
            proof,
            superseded,
            _superseded_charge: charge,
            active: false,
        }))
    }

    /// Open the single recorded step of a maintenance publication before its
    /// mutation reads the selected tree: pages below the publication's first
    /// append are the committed ones it copies.
    pub(super) fn begin_maintenance_record(
        &self,
        publication: Option<&PublicationCache>,
        fresh: AppendFloor,
    ) -> Result<(), CoreError> {
        let Some(publication) = publication else {
            return Ok(());
        };
        // Without an active arena the first append rolls a fresh one, so
        // every existing page is committed.
        let floor = if fresh == AppendFloor::NONE {
            let next = self
                .owner
                .lock()?
                .last_directory_id()
                .checked_add(1)
                .ok_or(CoreError::new(crate::CoreErrorCause::InvalidInput(
                    "directory identifier overflow",
                )))?;
            AppendFloor::at(next, 0)
        } else {
            fresh
        };
        let mut record = lock_record(&publication.superseded)?;
        record.set_floor(floor);
        record.begin_step();
        Ok(())
    }

    /// Once a maintenance publication is installed, drop the identities it
    /// replaced that no root reaches; those a pinned root still reaches are
    /// deferred like a foreground commit's. Call before retaining its fresh
    /// pages, so old and new paths never compete for cache space.
    pub(super) fn reconcile_maintenance(
        &mut self,
        publication: Option<PublicationCache>,
    ) -> Result<(), CoreError> {
        let Some(mut publication) = publication else {
            return Ok(());
        };
        // The rewrite appended its whole path: every recorded page is copied.
        lock_record(&publication.superseded)?.end_step(true);
        self.begin_cache_publication(&mut publication)?;
        self.reconcile_publication(&mut publication)
    }

    /// Recapture pins, begin the candidate scope and mark every recorded
    /// identity still resident. Call under the same state lock as the
    /// installation that follows: readers may have pinned the then-selected
    /// root, and loaded recorded identities, while the root was published.
    pub(super) fn begin_cache_publication(
        &self,
        publication: &mut PublicationCache,
    ) -> Result<(), CoreError> {
        self.owner.check()?;
        self.pins.recapture(&mut publication.capture)?;
        let superseded = publication
            .superseded
            .lock()
            .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?;
        // The record is bounded by construction; an overflow would leave the
        // unrecorded identities cached but unreachable, never served.
        debug_assert!(!superseded.overflowed(), "superseded identity bound");
        let mut cache = self
            .cache
            .lock()
            .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?;
        cache.begin_publication_candidates()?;
        publication.active = true;
        for (identity, _) in superseded.births(self.owner.group_id) {
            cache.mark_publication_candidate(identity)?;
        }
        Ok(())
    }

    /// Check a superseded candidate's own content. A page entered the cache
    /// with its digest verified; `replaced` says the cache loaded it again
    /// since it was last examined, so its digest is verified once more. A
    /// value's checksum is always verified: its cached bytes have no other
    /// check before they are dropped or kept for a pin.
    fn check_superseded(
        &self,
        candidate: &CacheCandidate<NativeIdentity>,
        replaced: bool,
    ) -> Result<(), CoreError> {
        let bytes = candidate.bytes.as_bytes();
        let (group_id, intact) = match candidate.key {
            NativeIdentity::Page {
                group_id, sha256, ..
            } => (
                group_id,
                bytes.len() == DIRECTORY_PAGE_BYTES && (!replaced || page_digest(bytes) == sha256),
            ),
            NativeIdentity::Value {
                group_id, len, crc, ..
            } => (
                group_id,
                bytes.len() == len as usize && crc32c(bytes) == crc,
            ),
        };
        if group_id != self.owner.group_id || !intact {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "superseded cached identity differs",
            )));
        }
        Ok(())
    }

    #[cfg(test)]
    fn check_reach(
        &self,
        identity: NativeIdentity,
        capture: &SnapshotRoots,
        kept: Option<DirectoryRoot>,
    ) {
        REACH_CHECK.with(|check| {
            if let Some(check) = check.borrow_mut().as_mut() {
                check(self, identity, capture, kept);
            }
        });
    }

    pub(super) fn reconcile_publication(
        &mut self,
        publication: &mut PublicationCache,
    ) -> Result<(), CoreError> {
        self.owner.check()?;
        publication.proof.check_owner(&self.owner.admission)?;
        self.pins
            .validate_coverage(&publication.capture, self.selected)?;
        // Identities earlier publications kept only for an older pin.
        let deferred = self.auto_warm.deferred.len();
        let superseded = self.selected.generation;
        let record = publication
            .superseded
            .lock()
            .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?;
        // The cache returns its marks last first, so walking the record
        // backwards meets each popped identity once.
        let mut births = record.births(self.owner.group_id).rev();
        loop {
            let candidate = self
                .cache
                .lock()
                .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?
                .pop_publication_candidate()?;
            let Some(candidate) = candidate else { break };
            self.check_superseded(&candidate, false)?;
            // Without a recorded birth any older pin may reach it.
            let born = births
                .find(|(identity, _)| *identity == candidate.key)
                .map_or(0, |(_, born)| born);
            let kept = publication.capture.oldest_between(born, superseded);
            #[cfg(test)]
            self.check_reach(candidate.key, &publication.capture, kept);
            match kept {
                // The engine still pins the root this publication replaced
                // until it installs the new one. Reconsider it once released.
                Some(root) => {
                    self.auto_warm.deferred.push(DeferredIdentity {
                        key: candidate.key,
                        incarnation: candidate.incarnation,
                        witness: Some(DeferredWitness {
                            root,
                            born,
                            superseded,
                        }),
                    });
                }
                None => {
                    if !self
                        .cache
                        .lock()
                        .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?
                        .remove_if_unchanged(&candidate)?
                    {
                        return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                            "publication candidate changed under owner lock",
                        )));
                    }
                }
            }
            // Returning cache capacity requires dropping the proof's payload
            // Arc as well; external readers continue to carry their own charge.
            drop(candidate);
        }
        drop(births);
        drop(record);
        self.cache
            .lock()
            .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?
            .clear_publication_candidates()?;
        publication.active = false;
        self.prune_deferred(deferred, publication)?;
        self.cache
            .lock()
            .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?
            .trim_metadata()?;
        self.owner.check()
    }

    /// Reconcile the first `count` deferred identities. An unchanged payload
    /// stays while its witnessed root is captured. Once that root is released,
    /// another captured root between the identity's birth and the generation
    /// that superseded it takes its place, or nothing reaches it any more;
    /// neither needs a read. A payload the cache loaded again meanwhile is
    /// verified first, and a missing witness requires a full proof.
    /// Identities this publication deferred follow them unchanged.
    fn prune_deferred(
        &mut self,
        count: usize,
        publication: &mut PublicationCache,
    ) -> Result<(), CoreError> {
        self.owner.check()?;
        publication.proof.check_owner(&self.owner.admission)?;
        // Establish the capture's physical owner even on the all-witness-hit
        // path. The enclosing Core lock excludes publication, new pins and GC;
        // a concurrent pin drop can only defer optional cleanup one more time.
        self.pins
            .validate_coverage(&publication.capture, self.selected)?;
        let mut kept = 0;
        for index in 0..count {
            let identity = self.auto_warm.deferred.get(index);
            let candidate = self
                .cache
                .lock()
                .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?
                .candidate(identity.key)?;
            // An evicted, pruned or reclaimed identity needs nothing more.
            let Some(candidate) = candidate else { continue };
            let (root, born, superseded) = if let Some(witness) = identity.witness {
                let unchanged =
                    identity.incarnation != 0 && identity.incarnation == candidate.incarnation;
                let captured = publication.capture.contains(&witness.root);
                if unchanged && captured {
                    #[cfg(test)]
                    self.check_reach(candidate.key, &publication.capture, Some(witness.root));
                    self.auto_warm.deferred.set(kept, identity);
                    kept += 1;
                    continue;
                }
                if !unchanged {
                    self.check_superseded(&candidate, true)?;
                }
                #[cfg(test)]
                if publication
                    .capture
                    .oldest_between(0, witness.superseded)
                    .is_some()
                {
                    DEFERRED_PROOFS.with(|proofs| proofs.set(proofs.get() + 1));
                }
                let root = if captured {
                    Some(witness.root)
                } else {
                    publication
                        .capture
                        .oldest_between(witness.born, witness.superseded)
                };
                (root, witness.born, witness.superseded)
            } else {
                #[cfg(test)]
                DEFERRED_PROOFS.with(|proofs| proofs.set(proofs.get() + 1));
                let reach = match self.cached_identity_reach(
                    &candidate,
                    &publication.capture,
                    &mut publication.proof,
                ) {
                    Ok(reach) => reach,
                    // Optional cleanup never fails a durable publication: keep
                    // the identity for a later proof.
                    Err(error) if error.is_capacity_denied() => {
                        self.auto_warm.deferred.set(kept, identity);
                        kept += 1;
                        continue;
                    }
                    Err(error) => return Err(error),
                };
                let root = match reach {
                    CachedReach::Selected => continue,
                    CachedReach::Pinned(root) => Some(root),
                    CachedReach::Unreachable => None,
                };
                let born = match candidate.key {
                    NativeIdentity::Page { .. } => page_generation(candidate.bytes.as_bytes()),
                    NativeIdentity::Value { .. } => 0,
                };
                (root, born, self.selected.generation)
            };
            #[cfg(test)]
            self.check_reach(candidate.key, &publication.capture, root);
            if let Some(root) = root {
                self.auto_warm.deferred.set(
                    kept,
                    DeferredIdentity {
                        key: candidate.key,
                        incarnation: candidate.incarnation,
                        witness: Some(DeferredWitness {
                            root,
                            born,
                            superseded,
                        }),
                    },
                );
                kept += 1;
            } else {
                // No root reaches it, so no reader can load it again: a
                // mismatch only means it already left the cache.
                self.cache
                    .lock()
                    .map_err(|_| CoreError::new(crate::CoreErrorCause::OwnerFailed))?
                    .remove_if_unchanged(&candidate)?;
            }
            drop(candidate);
        }
        self.auto_warm.deferred.remove(kept..count);
        self.owner.check()
    }
}
