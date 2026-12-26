//! The best counts of a whole partition. Rust walks the dictionary in tie
//! order and gathers postings that can still enter the page. The Makoto kernel
//! keeps the page as a heap of packed words, in the array order that
//! `BinaryHeap` gives `whole_lowest` and `top_counts`.
use super::{CountRank, Fill, Filtered, GroupOrder, Posting, PostingCounts};
use crate::topk::{Scan, observe, offer};
use crate::{QueryWorkspace, Scalar};
use kasumi_types::{ErrorCode, Limits, Result};
use std::mem::MaybeUninit;

// A word holds a count, a place in tie order and a slot of the page.
const COUNTS: usize = 1 << 28;
const PLACES: usize = 1 << 20;
const SLOTS: usize = 1 << 16;

/// Offers per call of the kernel.
const BATCH: usize = 32;
/// Dictionary entries between two cancellation checks.
const WALK: usize = 4 * BATCH;
/// Slots that need no allocation.
const SMALL: usize = 32;

/// The documents that the key of a word stands for.
fn documents(word: u64, descending: bool) -> usize {
    let key = (word >> 36) as usize;
    if descending { COUNTS - 1 - key } else { key }
}

/// Values on the stack. The buffers of a selection are not cleared, because
/// that takes longer than some of the pages.
struct Stack<T, const N: usize> {
    len: usize,
    items: [MaybeUninit<T>; N],
}

impl<T: Copy, const N: usize> Stack<T, N> {
    fn new() -> Self {
        Self {
            len: 0,
            items: [const { MaybeUninit::uninit() }; N],
        }
    }

    #[inline]
    fn push(&mut self, item: T) {
        self.items[self.len].write(item);
        self.len += 1;
    }

    #[inline]
    fn held(&mut self) -> &mut [T] {
        // SAFETY: `push` wrote these items.
        unsafe { self.items[..self.len].assume_init_mut() }
    }
}

/// The heap and the key of each slot.
struct Page<'e> {
    slots: usize,
    small: [MaybeUninit<u64>; SMALL],
    large: Vec<MaybeUninit<u64>>,
    small_keys: Stack<&'e Scalar, SMALL>,
    large_keys: Vec<&'e Scalar>,
}

impl<'e> Page<'e> {
    fn new() -> Self {
        Self {
            slots: 0,
            small: [const { MaybeUninit::uninit() }; SMALL],
            large: Vec::new(),
            small_keys: Stack::new(),
            large_keys: Vec::new(),
        }
    }

    fn grow(&mut self, slots: usize) {
        if slots > SMALL {
            self.large.reserve_exact(slots - self.large.len());
            self.large_keys.reserve_exact(slots - self.large_keys.len());
            if self.slots <= SMALL {
                self.large.extend_from_slice(&self.small[..self.slots]);
                self.large_keys.extend_from_slice(self.small_keys.held());
            }
            self.large.resize(slots, MaybeUninit::uninit());
        }
        self.slots = slots;
    }

    /// Room for a word in every slot. The kernel writes them in heap order.
    #[inline]
    fn words(&mut self) -> &mut [MaybeUninit<u64>] {
        if self.slots > SMALL {
            &mut self.large
        } else {
            &mut self.small[..self.slots]
        }
    }

    /// The word at the root of a page that holds one.
    #[inline]
    fn root(&mut self, scan: &Scan) -> u64 {
        self.held(scan)[0]
    }

    #[inline]
    fn held(&mut self, scan: &Scan) -> &[u64] {
        // SAFETY: The kernel wrote every word that it counts.
        unsafe { self.words()[..scan.len as usize].assume_init_ref() }
    }

    /// Slots are taken in order and then given to other keys.
    #[inline]
    fn assign(&mut self, slot: usize, key: &'e Scalar) {
        if self.slots > SMALL {
            if slot == self.large_keys.len() {
                self.large_keys.push(key);
            } else {
                self.large_keys[slot] = key;
            }
        } else if slot == self.small_keys.len {
            self.small_keys.push(key);
        } else {
            self.small_keys.held()[slot] = key;
        }
    }

    #[inline]
    fn key(&mut self, word: u64) -> &'e Scalar {
        let slot = (word & 0xffff) as usize;
        if self.slots > SMALL {
            self.large_keys[slot]
        } else {
            self.small_keys.held()[slot]
        }
    }
}

impl PostingCounts<'_> {
    /// The rank of a limited count order whose words cannot overflow, when
    /// every posting counts by its length.
    pub(super) fn packable(
        &self,
        order: &GroupOrder,
        matched: usize,
        limits: &Limits,
    ) -> Option<CountRank> {
        #[cfg(test)]
        if crate::paired_bench::TopK.use_rust() {
            return None;
        }
        let values = self.field.entries.len();
        let fits = self.whole
            && matches!(self.filtered, Filtered::Ordered)
            && values <= matched
            && matched < COUNTS
            && self.field.max_posting_len < COUNTS
            && values <= PLACES;
        CountRank::from_order(order, values, values, limits)
            .filter(|rank| fits && (1..=SLOTS).contains(&rank.limit))
    }
}

impl<C: Fn(usize, &Posting) -> Result<usize>, W: QueryWorkspace> Fill<'_, C, W> {
    /// `top_counts` for a page that is counted against the matches left, and
    /// `whole_lowest` otherwise, over the first `total` postings in tie order.
    #[inline]
    pub(super) fn select<'e>(
        &mut self,
        mut entries: impl Iterator<Item = (&'e Scalar, &'e Posting)>,
        mut total: usize,
        rank: CountRank,
        counted: bool,
        iterator_bytes: u64,
    ) -> Result<()> {
        let slot_bytes = crate::allocation::vec_bytes::<(usize, usize, &Scalar)>;
        let CountRank {
            limit, descending, ..
        } = rank;
        let mut page = Page::new();
        let mut bytes = 0;
        if !counted {
            bytes = slot_bytes(limit)?;
            self.memory.reserve(bytes)?;
            page.grow(limit);
        }
        let mut scan = Scan {
            limit: limit as u64,
            descending: descending.into(),
            left: if counted {
                self.matched as u64
            } else {
                u64::MAX
            },
            ..Scan::default()
        };
        let mut offers = Stack::<u64, BATCH>::new();
        let mut keys = Stack::<&Scalar, BATCH>::new();
        let mut notes = [const { MaybeUninit::uninit() }; BATCH];
        // Counts from `low` on, below `low + span`, can enter the page. An
        // empty posting never ranks when postings are counted.
        let (mut low, mut span) = (usize::from(counted), usize::MAX);
        // A page of the smallest counts is final once it holds only ones.
        let mut ones = 0;
        // Entries walked, and those whose cancellation check was made.
        let (mut walked, mut checked) = (0, 0);
        let mut end = BATCH;
        'scan: while walked < total {
            (offers.len, keys.len) = (0, 0);
            while walked < end.min(total) && offers.len < BATCH {
                let Some((key, posting)) = entries.next() else {
                    total = walked;
                    break;
                };
                let count = posting.len();
                if count.wrapping_sub(low) < span {
                    offers.push((count as u64) << 32 | walked as u64);
                    keys.push(key);
                    // The last offer is the only group of such a page.
                    if limit == 1 && descending {
                        (low, span) = (count + 1, COUNTS);
                    } else if limit == 1 && !counted {
                        span = count;
                    }
                    if count == 1 && !counted {
                        ones += 1;
                        if ones == limit {
                            end = 0;
                        }
                    }
                }
                walked += 1;
            }
            end = walked + WALK;
            let (offers, keys) = (offers.held(), keys.held());
            let place = |i: u64| offers[i as usize] as u32 as usize;
            scan.used = 0;
            loop {
                if offers.is_empty() {
                    break;
                }
                let (code, notes) = offer(page.words(), offers, &mut notes, &mut scan);
                for note in notes {
                    page.assign((note & 0xffff) as usize, keys[(note >> 16) as usize]);
                }
                match code {
                    0 => break,
                    // A counted page notices its end at the next entry, after
                    // the check. The other one looks before it checks.
                    1 => {
                        let last = place(scan.used - 1);
                        let seen = (last + 1 + usize::from(counted)).min(total);
                        observe(self.cancellation, seen - checked)?;
                        break 'scan;
                    }
                    2 => {
                        let seen = place(scan.used) + 1;
                        observe(self.cancellation, seen - checked)?;
                        checked = seen;
                        let next = page.slots.saturating_mul(2).max(1).min(limit);
                        let next_bytes = slot_bytes(next)?;
                        self.memory.reserve(next_bytes)?;
                        page.grow(next);
                        self.memory.release(bytes)?;
                        bytes = next_bytes;
                    }
                    _ => {
                        let seen = place(scan.used) + 1;
                        observe(self.cancellation, seen - checked)?;
                        return Err(kasumi_types::Error::new(
                            ErrorCode::Corruption,
                            "posting count exceeds remaining matches",
                        ));
                    }
                }
            }
            observe(self.cancellation, walked - checked)?;
            checked = walked;
            if scan.len == scan.limit {
                let worst = documents(page.root(&scan), descending);
                if descending {
                    (low, span) = (worst + 1, COUNTS);
                } else if !counted {
                    span = worst;
                }
            }
        }
        self.memory.release(iterator_bytes)?;
        for i in 0..scan.len as usize {
            self.cancellation.check()?;
            let word = page.held(&scan)[i];
            self.insert(page.key(word), documents(word, descending))?;
        }
        self.memory.release(bytes)
    }
}

#[cfg(test)]
mod bench;
#[cfg(test)]
mod tests;
