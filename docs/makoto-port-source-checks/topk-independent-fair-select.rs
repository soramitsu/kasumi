// The two scans as one loop over packed entries, with a cached cutoff.
struct Winner<'a>(u64, &'a Scalar);
impl PartialEq for Winner<'_> { fn eq(&self, other: &Self) -> bool { self.0 == other.0 } }
impl Eq for Winner<'_> {}
impl PartialOrd for Winner<'_> { fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) } }
impl Ord for Winner<'_> { fn cmp(&self, other: &Self) -> std::cmp::Ordering { self.0.cmp(&other.0) } }
impl<C: Fn(usize, &Posting) -> Result<usize>, W: QueryWorkspace> Fill<'_, C, W> {
    fn fair<'e>(&mut self, mut entries: impl Iterator<Item = (&'e Scalar, &'e Posting)>, total: usize, rank: CountRank, counted: bool, iterator_bytes: u64) -> Result<()> {
        const EVERY: usize = if crate::fair::LEVEL == 1 { 1 } else { 128 };
        const TOP: u64 = u32::MAX as u64;
        let slot_bytes = crate::allocation::vec_bytes::<(usize, usize, &Scalar)>;
        let CountRank { limit, descending, .. } = rank;
        let (mut slots, mut bytes) = (0, 0);
        let mut heap: BinaryHeap<Winner> = BinaryHeap::new();
        if !counted {
            bytes = slot_bytes(limit)?;
            self.memory.reserve(bytes)?;
            heap.reserve_exact(limit);
            slots = limit;
        }
        let mut left = if counted { self.matched as u64 } else { u64::MAX };
        // A rank has to be below this one to enter the page.
        let mut bound = u64::MAX;
        let mut tie = 0;
        'walk: while tie < total {
            self.cancellation.check()?;
            for _ in 0..EVERY.min(total - tie) {
                let Some((key, posting)) = entries.next() else { break 'walk };
                let count = posting.len() as u64;
                let rank = if descending { TOP - count } else { count };
                tie += 1;
                if rank >= bound {
                    if !descending { left = left.saturating_sub(count); }
                    continue;
                }
                if counted {
                    if count == 0 { continue; }
                    if count > left {
                        self.cancellation.check()?;
                        return Err(kasumi_types::Error::new(ErrorCode::Corruption, "posting count exceeds remaining matches"));
                    }
                }
                left -= count;
                let winner = Winner(rank << 32 | (tie - 1) as u64, key);
                if heap.len() < limit {
                    if heap.len() == slots {
                        self.cancellation.check()?;
                        let next = slots.saturating_mul(2).max(1).min(limit);
                        let next_bytes = slot_bytes(next)?;
                        self.memory.reserve(next_bytes)?;
                        heap.reserve_exact(next - slots);
                        self.memory.release(bytes)?;
                        (slots, bytes) = (next, next_bytes);
                    }
                    heap.push(winner);
                } else {
                    *heap.peek_mut().expect("a full page") = winner;
                }
                if heap.len() == limit { bound = heap.peek().expect("a full page").0 >> 32; }
                if left == 0 || bound != u64::MAX && if descending { left <= TOP - bound } else { bound == 1 } { break 'walk; }
            }
        }
        self.cancellation.check()?;
        self.memory.release(iterator_bytes)?;
        for Winner(word, key) in heap {
            self.cancellation.check()?;
            let rank = word >> 32;
            self.insert(key, (if descending { TOP - rank } else { rank }) as usize)?;
        }
        self.memory.release(bytes)
    }
}
