//! The few payloads a writer touched last, beside the cache.
//!
//! The cache admits a new identity only into free space or, for a demand
//! read, in place of an entry that was used no more often. A published
//! directory page is always a new identity, so on a full cache the pages every
//! next write needs first, the root and the branches and leaves of its hot
//! rows, would be the ones left out, and each commit would read back from the
//! device, and hash again, what the previous one had just written.
//!
//! These entries have their own small, optional credit: at most
//! `MAX_ENTRIES`, and at most a sixteenth of the cache's byte limit. They hold
//! exactly the bytes of their identity, replace each other by least recent
//! use, never evict a cache entry and leave the cache's recency, frequency
//! and statistics alone. Any refusal only skips the entry.

use super::{ALLOCATION_ALLOWANCE, CachedBytes, Payload, PayloadLease, pool};
use crate::{AdmissionError, StorageAdmission};
use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize};

/// Enough for the paths of a few commits of every tenant that shares a node.
const MAX_ENTRIES: u64 = 256;
/// One part of the cache's byte limit that the entries may add to it.
const LIMIT_SHARE: u64 = 16;

struct Slot<K> {
    key: K,
    value: CachedBytes,
    /// When it was used last, in uses of any entry.
    used: u64,
}

pub(super) struct Recent<K> {
    slots: Vec<Slot<K>>,
    uses: u64,
    // Last: the slots and their payloads retire before the credit they use.
    pool: Option<pool::Pool>,
}

impl<K: Copy + Eq> Recent<K> {
    pub(super) const fn new() -> Self {
        Self {
            slots: Vec::new(),
            uses: 0,
            pool: None,
        }
    }

    pub(super) fn get(&mut self, key: K, len: usize) -> Option<CachedBytes> {
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.key == key && slot.value.as_bytes().len() == len)?;
        self.uses += 1;
        slot.used = self.uses;
        Some(slot.value.clone())
    }

    /// Drop every entry; readers keep the payloads they still hold charged.
    pub(super) fn clear(&mut self) {
        self.slots = Vec::new();
        self.pool = None;
    }

    /// Copy the exact bytes of `key`, replacing the entries unused for longest
    /// while its slot or credit is missing. Only an owner failure is an error.
    pub(super) fn insert(
        &mut self,
        admission: &Arc<dyn StorageAdmission>,
        byte_limit: u64,
        key: K,
        bytes: &[u8],
    ) -> Result<(), AdmissionError> {
        if self.slots.iter().any(|slot| slot.key == key) {
            return Ok(());
        }
        let Some(charge) = CachedBytes::charge_for_len(bytes.len()) else {
            return Ok(());
        };
        if self.pool.is_none() {
            let limit = (byte_limit / LIMIT_SHARE / charge).min(MAX_ENTRIES);
            if limit == 0 || !self.reserve(admission, limit, charge)? {
                return Ok(());
            }
        }
        if self.slots.len() == self.slots.capacity() {
            self.evict_oldest();
        }
        let credit = loop {
            let pool = self.pool.as_ref().expect("reserved recent credit");
            match pool.borrow(admission.as_ref(), charge, true) {
                Ok(credit) => break credit,
                // A reader still holds the payload of an entry replaced
                // before, with its credit.
                Err(pool::BorrowError::Limit) if self.evict_oldest() => {}
                Err(error) => return Self::optional(error),
            }
        };
        let mut copy = Vec::new();
        if copy.try_reserve_exact(bytes.len()).is_err() || copy.capacity() != bytes.len() {
            return Ok(());
        }
        copy.extend_from_slice(bytes);
        self.uses += 1;
        self.slots.push(Slot {
            key,
            value: CachedBytes::new(Payload {
                bytes: copy,
                charge,
                cache_owners: AtomicUsize::new(0),
                validated: AtomicU64::new(0),
                lease: PayloadLease::Pool(credit),
            }),
            used: self.uses,
        });
        Ok(())
    }

    fn evict_oldest(&mut self) -> bool {
        let oldest = (0..self.slots.len()).min_by_key(|&index| self.slots[index].used);
        if let Some(index) = oldest {
            drop(self.slots.swap_remove(index));
        }
        oldest.is_some()
    }

    /// The fixed slot array and the credit limit for `limit` payloads.
    fn reserve(
        &mut self,
        admission: &Arc<dyn StorageAdmission>,
        limit: u64,
        charge: u64,
    ) -> Result<bool, AdmissionError> {
        let control = limit * size_of::<Slot<K>>() as u64
            + ALLOCATION_ALLOWANCE
            + pool::Pool::backing_bytes();
        let quote = match admission.quote_cache_memory(control + limit * charge) {
            Ok(quote) => quote,
            Err(AdmissionError::CapacityDenied) => return Ok(false),
            Err(error) => return Err(error),
        };
        let pool = match pool::Pool::new(admission, control, quote.charged_bytes()) {
            Ok(pool) => pool,
            Err(error) => return Self::optional(error).map(|()| false),
        };
        let mut slots = Vec::new();
        let limit = limit as usize;
        if slots.try_reserve_exact(limit).is_err() || slots.capacity() != limit {
            return Ok(false);
        }
        self.slots = slots;
        self.pool = Some(pool);
        Ok(true)
    }

    fn optional(error: pool::BorrowError) -> Result<(), AdmissionError> {
        match error {
            pool::BorrowError::Limit
            | pool::BorrowError::Provider(AdmissionError::CapacityDenied) => Ok(()),
            pool::BorrowError::Provider(error) => Err(error),
        }
    }
}

#[cfg(test)]
impl<K> Recent<K> {
    pub(super) fn len(&self) -> usize {
        self.slots.len()
    }
}
