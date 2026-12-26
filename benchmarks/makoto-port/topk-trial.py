"""Turn a copy of the Kasumi tree into the three trials of topk.md:

    rsync -a --exclude target --exclude .git ./ COPY/
    python3 benchmarks/makoto-port/topk-trial.py COPY

Never run it on the tree itself. The copy gets the cancellation check that the
library has outside tests, and what the Rust side of a comparison runs is chosen
by TOPK_RUST: `reference` (today's code), `packed` or `std`. HARNESS_WARM=1 runs
an untimed batch before each pair, and the harness prints how the second half of
the control pairs compares with the first."""
import sys
A = sys.argv[1] + "/crates/kasumi-query/src/"
def edit(path, *pairs):
    s = open(A + path).read()
    for a, b in pairs:
        assert s.count(a) == 1, (path, s.count(a), a)
        s = s.replace(a, b)
    open(A + path, "w").write(s)
s = open(A + "cancellation.rs").read()
i = s.index("        #[cfg(test)]\n        if self.0.limit_checks"); j = s.index("        if self.is_cancelled() {", i)
open(A + "cancellation.rs", "w").write(s[:i] + s[j:])
edit("topk.rs",
("""    #[cfg(test)]
    if crate::cancellation::checks_left(token).is_some() {
        for _ in 1..checks {
            token.check()?;
        }
    }
""", ""),
("""    #[cfg(test)]
    if crate::paired_bench::TopK.use_rust() {
        return Ok(None);
    }
    let Some((index""", """    let mode = if crate::paired_bench::TopK.use_rust() { improved() } else { 0 };
    if mode == REFERENCE {
        return Ok(None);
    }
    let Some((index"""),
("""    // One check for each position, and one before the sort.
""", """    if mode != 0 {
        observe(cancellation, 1)?;
        if mode == PACKED {
            sort_words(&mut words, if partial { len - returned } else { 1 }, cancellation)?;
        } else if partial {
            // The words are complemented: the greatest come first.
            if returned > 0 {
                words.select_nth_unstable_by(returned - 1, |a, b| b.cmp(a));
            }
            words.truncate(returned);
            words.sort_unstable_by(|a, b| b.cmp(a));
        } else {
            words.sort_unstable();
        }
        if partial && mode == PACKED {
            words[len - returned..].reverse();
            words.copy_within(len - returned.., 0);
            words.truncate(returned);
        }
        cancellation.check()?;
        let place = |word: u64| {
            let place = (if partial { !word } else { word }) as u32;
            (if reverse { last - place } else { place }) as usize
        };
        return Ok(Some(words.into_iter().map(place).collect()));
    }
    // One check for each position, and one before the sort.
"""))
s = open(A + "topk.rs").read()
s = s.replace("#[cfg(test)]\npub(crate) mod tests;", """pub(crate) const REFERENCE: u8 = 1;
pub(crate) const PACKED: u8 = 2;
/// What the Rust side of a comparison runs.
pub(crate) fn improved() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("TOPK_RUST").as_deref() {
        Ok("packed") => PACKED,
        Ok("std") => 3,
        _ => REFERENCE,
    })
}

/// The heapsort of `cancellation` on words, with one check for 1,024 steps.
fn sort_words(words: &mut [u64], rest: usize, cancellation: &QueryCancellation) -> Result<()> {
    fn sift(words: &mut [u64], root: usize) -> usize {
        let (mut node, mut steps) = (root, 0);
        loop {
            let left = 2 * node + 1;
            if left + 1 >= words.len() {
                if left < words.len() {
                    node = left;
                }
                break;
            }
            node = left + usize::from(words[left] < words[left + 1]);
            steps += 1;
        }
        let x = words[root];
        while node > root {
            steps += 1;
            if x >= words[node] {
                node = (node - 1) / 2;
            } else {
                break;
            }
        }
        let mut held = x;
        while node > root {
            std::mem::swap(&mut words[node], &mut held);
            node = (node - 1) / 2;
        }
        words[root] = held;
        steps
    }
    let mut steps = 0;
    let mut spend = |more: usize| {
        steps += more;
        if steps >= 1024 {
            steps = 0;
            return cancellation.check();
        }
        Ok(())
    };
    for root in (0..words.len() / 2).rev() {
        spend(sift(words, root))?;
    }
    for end in (rest..words.len()).rev() {
        words.swap(0, end);
        spend(1 + sift(&mut words[..end], 0))?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;""")
open(A + "topk.rs", "w").write(s)
edit("group_counts/topk.rs",
("        if crate::paired_bench::TopK.use_rust() {\n", "        if crate::paired_bench::TopK.use_rust()\n            && crate::topk::improved() == crate::topk::REFERENCE\n        {\n"),
("""        } = rank;
        let mut page = Page::new();
""", """        } = rank;
        if crate::paired_bench::TopK.use_rust() {
            return self.select_rust(entries, total, rank, counted, iterator_bytes);
        }
        let mut page = Page::new();
"""),
("""        self.memory.release(bytes)
    }
}

#[cfg(test)]
mod bench;
""", """        self.memory.release(bytes)
    }

    /// What a careful author would write in Rust: one integer per winner, a
    /// cached cutoff and one check for a batch of entries.
    fn select_rust<'e>(
        &mut self,
        entries: impl Iterator<Item = (&'e Scalar, &'e Posting)>,
        total: usize,
        rank: CountRank,
        counted: bool,
        iterator_bytes: u64,
    ) -> Result<()> {
        struct Winner<'a>(u64, &'a Scalar);
        impl PartialEq for Winner<'_> {
            fn eq(&self, other: &Self) -> bool {
                self.0 == other.0
            }
        }
        impl Eq for Winner<'_> {}
        impl PartialOrd for Winner<'_> {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for Winner<'_> {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.0.cmp(&other.0)
            }
        }
        let slot_bytes = crate::allocation::vec_bytes::<(usize, usize, &Scalar)>;
        let CountRank {
            limit, descending, ..
        } = rank;
        let (mut slots, mut bytes) = (0, 0);
        let mut heap = std::collections::BinaryHeap::<Winner>::new();
        if !counted {
            bytes = slot_bytes(limit)?;
            self.memory.reserve(bytes)?;
            heap.reserve_exact(limit);
            slots = limit;
        }
        let mut left = if counted { self.matched } else { usize::MAX };
        // The key that a count must beat, once the page is full.
        let mut worst = u64::MAX;
        let (mut place, mut pending) = (0u64, 0);
        for (key, posting) in entries.take(total) {
            if left == 0
                || worst != u64::MAX
                    && if descending {
                        left <= COUNTS - 1 - worst as usize
                    } else {
                        worst == 1
                    }
            {
                pending += usize::from(counted);
                break;
            }
            pending += 1;
            if pending == WALK {
                self.cancellation.check()?;
                pending = 0;
            }
            let count = posting.len();
            let rank = if descending { COUNTS - 1 - count } else { count } as u64;
            if rank >= worst {
                if !descending {
                    left -= count.min(left);
                }
            } else if count > 0 || !counted {
                if count > left {
                    self.cancellation.check()?;
                    return Err(kasumi_types::Error::new(
                        ErrorCode::Corruption,
                        "posting count exceeds remaining matches",
                    ));
                }
                left -= count;
                let winner = Winner(rank << 32 | place, key);
                if heap.len() < limit {
                    if heap.len() == slots {
                        self.cancellation.check()?;
                        pending = 0;
                        let next = slots.saturating_mul(2).max(1).min(limit);
                        let next_bytes = slot_bytes(next)?;
                        self.memory.reserve(next_bytes)?;
                        heap.reserve_exact(next - slots);
                        self.memory.release(bytes)?;
                        (slots, bytes) = (next, next_bytes);
                    }
                    heap.push(winner);
                    if heap.len() == limit {
                        worst = heap.peek().unwrap().0 >> 32;
                    }
                } else {
                    *heap.peek_mut().unwrap() = winner;
                    worst = heap.peek().unwrap().0 >> 32;
                }
            }
            place += 1;
        }
        if pending > 0 {
            self.cancellation.check()?;
        }
        self.memory.release(iterator_bytes)?;
        for Winner(word, key) in heap {
            self.cancellation.check()?;
            let rank = (word >> 32) as usize;
            self.insert(key, if descending { COUNTS - 1 - rank } else { rank })?;
        }
        self.memory.release(bytes)
    }
}

#[cfg(test)]
mod bench;
"""))
edit("group_counts/topk/bench.rs",
("""                            let aggregates: Vec<_> = request.aggregate.values().collect();
                            reference(entries, &aggregates, order)
""", """                            let aggregates: Vec<_> = request.aggregate.values().collect();
                            if crate::topk::improved() == crate::topk::REFERENCE {
                                return reference(entries, &aggregates, order);
                            }
                            TopK.with_rust(true, || rank(entries, &aggregates, order, &cancel))
                                .unwrap()
                                .unwrap()
"""))
# The order of the halves: how much faster the second one is, and with
# HARNESS_WARM an untimed batch of the second half before each pair.
edit("paired_bench.rs",
("""        let mut timings = [None; 2];
        for half in""", """        let mut timings = [None; 2];
        if std::env::var_os("HARNESS_WARM").is_some() {
            halves[1 - i % 2]();
        }
        for half in"""),
("""    let all: Vec<_> = pairs.iter().collect();
""", """    let all: Vec<_> = pairs.iter().collect();
    let order = |pairs: &[Pair]| {
        let mut ratios: Vec<f64> = pairs
            .iter()
            .enumerate()
            .map(|(i, (a, b))| if i % 2 == 0 { b.cpu / a.cpu } else { a.cpu / b.cpu })
            .collect();
        ratios.sort_unstable_by(f64::total_cmp);
        (ratios[(ratios.len() - 1) / 2] + ratios[ratios.len() / 2]) / 2.0
    };
    println!("ORDER {name} control_second_over_first={:.4}", order(&controls));
"""))
