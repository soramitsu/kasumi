//! A bounded clock of the payloads a writer touched last, beside the cache.
//!
//! The cache admits a new identity only into free space or, for a demand
//! read, in place of an entry that was used no more often. A published
//! directory page is always a new identity, so on a full cache the pages every
//! next write needs first, the root and the branches and leaves of its hot
//! rows, would be the ones left out, and each commit would read back from the
//! device, and hash again, what the previous one had just written.
//!
//! These entries have their own small, optional credit: at most
//! `MAX_ENTRIES`, and at most a quarter of the cache's byte limit. They hold
//! exactly the bytes of their identity, never evict a cache entry and leave
//! the cache's recency, frequency and statistics alone. Any refusal only
//! skips the entry.

use super::{ALLOCATION_ALLOWANCE, CachedBytes, Payload, PayloadLease, pool};
use crate::{AdmissionError, StorageAdmission};
use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize};

/// Enough for the paths of a few commits of every tenant that shares a node.
const MAX_ENTRIES: u64 = 256;
/// One part of the cache's byte limit that the entries may add to it.
const LIMIT_SHARE: u64 = 4;

struct Slot<K> {
    key: K,
    value: CachedBytes,
    used: bool,
}

pub(super) struct Recent<K> {
    slots: Vec<Slot<K>>,
    hand: usize,
    // Last: the slots and their payloads retire before the credit they use.
    pool: Option<pool::Pool>,
}

impl<K: Copy + Eq> Recent<K> {
    pub(super) const fn new() -> Self {
        Self {
            slots: Vec::new(),
            hand: 0,
            pool: None,
        }
    }

    pub(super) fn get(&mut self, key: K, len: usize) -> Option<CachedBytes> {
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.key == key && slot.value.as_bytes().len() == len)?;
        slot.used = true;
        Some(slot.value.clone())
    }

    /// Drop every entry; readers keep the payloads they still hold charged.
    pub(super) fn clear(&mut self) {
        self.slots = Vec::new();
        self.hand = 0;
        self.pool = None;
    }

    /// Copy the exact bytes of `key`, replacing the entry unused for longest
    /// once the slots are full. Only an owner failure is an error.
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
        let full = self.slots.len() == self.slots.capacity();
        if full {
            while self.slots[self.hand].used {
                self.slots[self.hand].used = false;
                self.hand = (self.hand + 1) % self.slots.len();
            }
            drop(self.slots.swap_remove(self.hand));
        }
        let pool = self.pool.as_ref().expect("reserved recent credit");
        let credit = match pool.borrow(admission.as_ref(), charge, true) {
            Ok(credit) => credit,
            Err(error) => return Self::optional(error),
        };
        let mut copy = Vec::new();
        if copy.try_reserve_exact(bytes.len()).is_err() || copy.capacity() != bytes.len() {
            return Ok(());
        }
        copy.extend_from_slice(bytes);
        let last = self.slots.len();
        self.slots.push(Slot {
            key,
            value: CachedBytes::new(Payload {
                bytes: copy,
                charge,
                cache_owners: AtomicUsize::new(0),
                validated: AtomicU64::new(0),
                lease: PayloadLease::Pool(credit),
            }),
            used: false,
        });
        // The replacement takes its predecessor's place under the hand, which
        // moves on: it is the last entry to be examined again.
        if full {
            self.slots.swap(self.hand, last);
            self.hand = (self.hand + 1) % self.slots.len();
        }
        Ok(())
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
        self.hand = 0;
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
