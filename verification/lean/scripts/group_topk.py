#!/usr/bin/env python3
"""Check the selection of the best counts and the order of counted groups in
kasumi-query, their Makoto package and the calls between them, and the
contracts, generated code, feature, tests and proofs that they rely on."""

import ast
import re

import makoto_package
import rust_source
from directory_page import locate, places
from makoto_package import (
    AUDIT, COMMANDS, LIBRARY, Package, UNPROVED, closing, commands, common_edits, declarations, fence, statement,
)
from mutation import Fragment, exactly
from publication import at
from rust_source import tokens, write_or_check

QUERY = "crates/kasumi-query/"
SRC = QUERY + "src/"
COUNTS = SRC + "group_counts.rs"
ADMISSION = SRC + "group_counts/admission.rs"
LOWEST = SRC + "group_counts/lowest.rs"
REMAINING = SRC + "group_counts/remaining.rs"
TOKEN = SRC + "cancellation.rs"
GROUPS = SRC + "groups.rs"
HARNESS = SRC + "paired_bench.rs"
CRATE = SRC + "lib.rs"
POSTINGS = SRC + "structured.rs"
PAGE = SRC + "group_counts/topk.rs"
ORDER = SRC + "topk.rs"
PAGE_TESTS = SRC + "group_counts/topk/tests.rs"
ORDER_TESTS = SRC + "topk/tests.rs"
BENCHMARKS = SRC + "group_counts/topk/bench.rs"
LIBRARY_TESTS = QUERY + "tests/topk_cancellation.rs"
CARGO = QUERY + "Cargo.toml"
BUILD = QUERY + "build.rs"
PACKAGE = QUERY + "makoto/topk/"
MAKOTO = PACKAGE + "src/topk.mkt"
SPEC = PACKAGE + "src/topk.spec.mkt"
PROOF = PACKAGE + "src/topk.proof.mkt"
MANIFEST = PACKAGE + "Kamotsu.toml"
C = PACKAGE + "topk.c"
REGENERATE = makoto_package.QUERY_SCRIPT
CHECK_ALL = makoto_package.CHECK_ALL
NAMESPACE = "Kasumi.TopK"
LEAN = "verification/lean/Kasumi/"

# The Rust code that `Source` transcribes, each with the Lean definition that
# stands for it: first the reference, which the crate keeps, then the
# host of the kernels.
REFERENCE = (
    ("Source.frontier", COUNTS, ('fn rust_frontier(remaining: usize, posting: usize, cutoff: usize, descending: bool) -> Frontier',), """
        if (descending && remaining <= cutoff) || (!descending && cutoff == 1) {
            Frontier::Stop
        } else if descending && posting <= cutoff {
            Frontier::Skip
        } else {
            Frontier::Count
        }
    """),
    ("Source.rank", COUNTS, ('fn rust_count_key(count: usize, descending: bool) -> usize',), """
        if descending { !count } else { count }
    """),
    ("Source.growth", ADMISSION, ('fn grow<const RUST: bool>(slots: usize, limit: usize) -> usize',), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::makoto_6kasumi_9admission_grow(slots as u64, limit as u64) as usize;
        }
        slots.saturating_mul(2).max(1).min(limit)
    """),
    ("Source.counted", ADMISSION, ('fn admit<const RUST: bool>(count: usize, used: usize, limit: usize) -> Action',), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return decode(inline::makoto_6kasumi_9admission_admit(
                count as u64,
                used as u64,
                limit as u64,
            ));
        }
        if count == 0 {
            Action::Ignore
        } else if used < limit {
            Action::Insert
        } else {
            Action::Compare
        }
    """),
    ("Source.counted", REMAINING, ('fn empty<const RUST: bool>(left: usize) -> bool',), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_9remaining_empty(left as u64);
        }
        left == 0
    """),
    ("Source.counted", REMAINING, ('fn consume<const RUST: bool>(left: usize, count: usize) -> Option<usize>',), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            let mut next = 0;
            let ok = inline::makoto_6kasumi_9remaining_consume(left as u64, count as u64, &mut next);
            return (ok == 1).then_some(next as usize);
        }
        left.checked_sub(count)
    """),
    ("Source.lowest", LOWEST, ('fn stop<const RUST: bool>(cutoff: usize) -> bool',), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_6lowest_stop(cutoff as u64);
        }
        cutoff == 1
    """),
    ("Source.lowest", LOWEST, ('fn replace<const RUST: bool>(count: usize, cutoff: usize) -> bool',), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_6lowest_replace(count as u64, cutoff as u64);
        }
        count < cutoff
    """),
    ("Source.lowest", COUNTS, ("fn whole_lowest_with<'e, const RUST: bool>",), """
        type Entry<'a> = (usize, usize, &'a Scalar);
        let bytes = crate::allocation::vec_bytes::<Entry>(limit)?;
        self.memory.reserve(bytes)?;
        let mut winners = BinaryHeap::with_capacity(limit);
        let mut entries = entries.enumerate();
        for (tie, (key, posting)) in entries.by_ref().take(limit) {
            self.cancellation.check()?;
            winners.push((posting.len(), tie, key));
        }
        // Read the worst count once between replacements. Most postings can be
        // rejected without touching the heap or enumerating candidate IDs.
        let mut cutoff = winners.peek().expect("nonempty rank").0;
        for (tie, (key, posting)) in entries {
            if lowest::stop::<RUST>(cutoff) {
                break;
            }
            self.cancellation.check()?;
            let count = posting.len();
            if lowest::replace::<RUST>(count, cutoff) {
                *winners.peek_mut().expect("nonempty rank") = (count, tie, key);
                cutoff = winners.peek().expect("nonempty rank").0;
            }
        }
        self.memory.release(iterator_bytes)?;
        for (count, _, key) in winners {
            self.cancellation.check()?;
            self.insert(key, count)?;
        }
        self.memory.release(bytes)

    """),
    ("Source.counted", COUNTS, ("fn top_counts_with<'e, const RUST: bool>",), """
        use admission::Action;
        // Smaller ranks win. Complement reverses count order and is its own
        // inverse. The unique scan ordinal breaks ties without comparing keys.
        let rank = |count| count_key(count, descending);
        type Entry<'a> = (usize, usize, &'a Scalar);
        let mut winners: BinaryHeap<Entry> = BinaryHeap::new();
        let (mut slots, mut bytes) = (0usize, 0);
        // Scalar postings are disjoint. A skipped posting can still contain
        // matches, so only subtract intersections that we actually counted.
        let mut remaining = self.matched;
        for (tie, (ordinal, (value, posting))) in entries.enumerate() {
            self.cancellation.check()?;
            if remaining::empty::<RUST>(remaining) {
                break;
            }
            if winners.len() == limit {
                let cutoff = rank(winners.peek().expect("positive group limit").0);
                let action = frontier(remaining, posting.len(), cutoff, descending);
                #[cfg(all(test, feature = "makoto-counts"))]
                makoto::heap_pages::inspect_frontier(action);
                match action {
                    Frontier::Stop => break,
                    Frontier::Skip => continue,
                    Frontier::Count => {}
                }
            }
            let count = (self.count)(ordinal, posting)?;
            remaining = remaining::consume::<RUST>(remaining, count).ok_or_else(|| {
                kasumi_types::Error::new(
                    ErrorCode::Corruption,
                    "posting count exceeds remaining matches",
                )
            })?;
            let action = admission::admit::<RUST>(count, winners.len(), limit);
            if action == Action::Ignore {
                continue;
            }
            let entry = (rank(count), tie, value);
            if action == Action::Insert {
                // A selective filter may match far fewer groups than the
                // limit. Grow only for actual winners and admit reallocations.
                if winners.len() == slots {
                    let next = admission::grow::<RUST>(slots, limit);
                    #[cfg(all(test, feature = "makoto-counts"))]
                    admission_queries::observe_growth(next);
                    let next_bytes = crate::allocation::vec_bytes::<Entry>(next)?;
                    self.memory.reserve(next_bytes)?;
                    winners.reserve_exact(next - slots);
                    self.memory.release(bytes)?;
                    (slots, bytes) = (next, next_bytes);
                }
                winners.push(entry);
            } else if let Some(mut worst) = winners.peek_mut()
                && lowest::replace::<RUST>(entry.0, worst.0)
            {
                *worst = entry;
            }
        }
        self.memory.release(iterator_bytes)?;
        for (priority, _, value) in winners {
            self.cancellation.check()?;
            self.insert(value, rank(priority))?;
        }
        self.memory.release(bytes)

    """),
    ("Source.cancelled", TOKEN, ('pub fn cancel(&self)',), """
        self.0.cancelled.store(true, Ordering::Release);

    """),
    ("Source.cancelled", TOKEN, ('pub fn is_cancelled(&self) -> bool',), """
        self.0.cancelled.load(Ordering::Acquire)

    """),
    ("Source.cancelled", TOKEN, ('pub fn check(&self) -> Result<()>',), """
        #[cfg(test)]
        if self.0.limit_checks.load(Ordering::Relaxed)
            && self
                .0
                .checks_left
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                    left.checked_sub(1)
                })
                .is_err()
        {
            self.cancel();
        }
        if self.is_cancelled() {
            Err(Error::new(
                ErrorCode::ResourceExhausted,
                "query work cancelled",
            ))
        } else {
            Ok(())
        }

    """),
    ("Source.Order.smallest", TOKEN, ('fn sort<T>',), """
        token.check()?;
        for root in (0..items.len() / 2).rev() {
            sift(items, root, items.len(), token, &compare)?;
        }
        for end in (1..items.len()).rev() {
            token.check()?;
            items.swap(0, end);
            sift(items, 0, end, token, &compare)?;
        }
        token.check()
    """),
    ("Source.Order.smallest", TOKEN, ('fn smallest<T>',), """
        let len = items.len();
        if count >= len {
            return sort(items, token, compare);
        }
        let reversed = |left: &T, right: &T| compare(right, left);
        token.check()?;
        for root in (0..len / 2).rev() {
            sift(items, root, len, token, &reversed)?;
        }
        // Each round moves the smallest remaining item to the end of the heap.
        for end in (len - count..len).rev() {
            token.check()?;
            items.swap(0, end);
            sift(items, 0, end, token, &reversed)?;
        }
        items[len - count..].reverse();
        items.rotate_right(count);
        token.check()
    """),
    ("Source.Order.siftChecks", TOKEN, ('fn sift<T>',), """
        let mut node = root;
        while let Some(left) = node
            .checked_mul(2)
            .and_then(|x| x.checked_add(1))
            .filter(|x| *x < end)
        {
            let right = left + 1;
            node = if right < end {
                token.check()?;
                if compare(&items[left], &items[right]).is_lt() {
                    right
                } else {
                    left
                }
            } else {
                left
            };
        }
        // The deepest node on that path whose item is greater than the
        // root's: sifting down would stop there, as no item below it is.
        while node > root {
            token.check()?;
            if compare(&items[root], &items[node]).is_lt() {
                break;
            }
            node = (node - 1) / 2;
        }
        // The root's item moves to that node, and each item on the path
        // above it moves up one level.
        while node > root {
            items.swap(root, node);
            node = (node - 1) / 2;
        }
        Ok(())
    """),
    ("Source.Order.reference", CRATE, ('fn rank_groups<W: QueryWorkspace>',), """
        let count = groups.len();
        // Averages compare as returned, rounded at their scale; each is computed
        // once per group.
        let mut averaged: Vec<usize> = Vec::new();
        for (key, _) in &order.keys {
            if let GroupSort::Value(index) = *key
                && aggregates[index].function == AggregateFunction::Avg
                && !averaged.contains(&index)
            {
                averaged.push(index);
            }
        }
        let averages_len = count
            .checked_mul(averaged.len())
            .ok_or_else(|| exhausted("query group budget exceeded"))?;
        let mut admitted = allocation::add(
            allocation::add(
                allocation::vec_bytes::<GroupEntry>(count)?,
                allocation::vec_bytes::<usize>(count)?,
            )?,
            allocation::vec_bytes::<Option<BigDecimal>>(averages_len)?,
        )?;
        // Scale alignment during decimal comparisons can allocate as well as
        // rounding an average. Keep scratch admitted through the sort.
        let scratch = scalar::PROVISIONAL_DECIMAL_SCRATCH_BYTES;
        memory.reserve(allocation::add(admitted, scratch)?)?;
        let mut entries: Vec<GroupEntry> = Vec::with_capacity(count);
        for entry in groups {
            cancellation.check()?;
            entries.push(entry);
        }
        let mut averages: Vec<Option<BigDecimal>> = Vec::with_capacity(averages_len);
        for (_, accumulators) in &entries {
            cancellation.check()?;
            for &index in &averaged {
                let scale = aggregates[index].scale.expect("validated average scale");
                // An average keeps one digit per place of its scale: admit its
                // coefficient before computing it.
                let bytes = accumulators[index].average_bytes(scale);
                memory.reserve(bytes)?;
                admitted = allocation::add(admitted, bytes)?;
                averages.push(accumulators[index].average(scale));
            }
        }
        #[cfg(feature = "makoto-topk")]
        if let Some(chosen) = topk::rank(&entries, aggregates, order, cancellation)? {
            drop(averages);
            memory.release(scratch)?;
            return Ok((entries, chosen, admitted));
        }
        let mut chosen: Vec<usize> = Vec::with_capacity(count);
        for position in 0..count {
            cancellation.check()?;
            chosen.push(position);
        }
        let returned = order.limit.unwrap_or(count).min(count);
        cancellation::smallest(&mut chosen, returned, cancellation, |&left, &right| {
            for &(key, descending) in &order.keys {
                let ordering = match key {
                    GroupSort::Group(position) => {
                        let slot = order.slot[position];
                        entries[left].0[slot]
                            .value
                            .cmp(&entries[right].0[slot].value)
                    }
                    GroupSort::Value(index) => {
                        let (a, b) = (&entries[left].1[index], &entries[right].1[index]);
                        match aggregates[index].function {
                            AggregateFunction::Count
                            | AggregateFunction::Sum
                            | AggregateFunction::Min
                            | AggregateFunction::Max => a.compare(b),
                            AggregateFunction::Avg => {
                                let column = averaged
                                    .iter()
                                    .position(|averaged| *averaged == index)
                                    .expect("every averaged sort key is computed");
                                let at = |group: usize| &averages[group * averaged.len() + column];
                                at(left).cmp(at(right))
                            }
                        }
                    }
                };
                let ordering = if descending {
                    ordering.reverse()
                } else {
                    ordering
                };
                if !ordering.is_eq() {
                    return ordering;
                }
            }
            // Positions follow ascending group key order.
            left.cmp(&right)
        })?;
        chosen.truncate(returned);
        drop(averages);
        memory.release(scratch)?;
        Ok((entries, chosen, admitted))
    """),
    ("Source.port", COUNTS, ('fn collect_groups<W: QueryWorkspace>',), """
        // The dictionary alone for precomputed counts, plus a posting for
        // hash probes, or both posting and candidates for an ordered merge.
        let iterators = match self.filtered {
            Filtered::ByValue(_) => 1,
            Filtered::Hashed { .. } | Filtered::Packed(_) => 2,
            Filtered::Ordered => 3,
        };
        let iterator_bytes = workspace::product(workspace::imbl_iterator_bytes()?, iterators)?;
        memory.reserve(iterator_bytes)?;
        let mut groups = Groups::new();
        let mut fill = Fill {
            count: |ordinal, posting: &Posting| {
                self.count(ordinal, posting, candidates, cancellation)
            },
            matched: candidates.len(),
            groups: &mut groups,
            admission,
            descending: order.layout[0].1,
            aggregates,
            limits,
            cancellation,
            memory,
        };
        let values = self.field.entries.len();
        #[cfg(feature = "makoto-topk")]
        if let Some(rank) = self.packable(order, candidates.len(), limits) {
            let prefix = rank.whole_prefix(self.field, candidates.len(), cancellation)?;
            let counted = prefix.is_some() || rank.descending;
            let total = prefix.unwrap_or(values);
            let entries = self.field.entries.iter();
            if rank.reverse_ties {
                fill.select(entries.rev(), total, rank, counted, iterator_bytes)?;
            } else {
                fill.select(entries, total, rank, counted, iterator_bytes)?;
            }
            return Ok(groups);
        }
        if self.whole
            && let Some(rank) = CountRank::from_order(order, values, values, limits)
        {
            if let Some(prefix) = rank.whole_prefix(self.field, candidates.len(), cancellation)? {
                let entries = self.field.entries.iter().enumerate();
                fill.top_counts(
                    rank.tie_order(entries).take(prefix),
                    rank.limit,
                    rank.descending,
                    iterator_bytes,
                )?;
                return Ok(groups);
            }
            if !rank.descending {
                fill.whole_lowest(
                    rank.tie_order(self.field.entries.iter()),
                    rank.limit,
                    iterator_bytes,
                )?;
                return Ok(groups);
            }
        }
        fill.collect(self.field.entries.iter(), values, order, iterator_bytes)?;
        Ok(groups)

    """),
    ("Source.documents", PAGE, ('fn documents(word: u64, descending: bool) -> usize',), """
        let key = (word >> 36) as usize;
        if descending { COUNTS - 1 - key } else { key }
    """),
    ("Source.port", PAGE, ('fn packable',), """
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

    """),
    ("Source.select", PAGE, ("fn select<'e>",), """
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

    """),
    ("Source.serve", ORDER, ("fn offer<'a>(",), """
        let mut lease = (&mut *notes).into();
        let code = makoto_6kasumi_4topk_offer(&mut heap.into(), &offers.into(), &mut lease, scan);
        // It leaves an invalid state as it is.
        let placed = if code == 4 { 0 } else { scan.placed };
        // SAFETY: The call wrote this many notes.
        (code, unsafe { notes[..placed as usize].assume_init_ref() })
    """),
    ("Source.checks", ORDER, ('fn observe(token: &QueryCancellation, checks: usize) -> Result<()>',), """
        #[cfg(test)]
        if crate::cancellation::checks_left(token).is_some() {
            for _ in 1..checks {
                token.check()?;
            }
        }
        if checks > 0 { token.check() } else { Ok(()) }
    """),
    ("Source.Order.byCount", ORDER, ('fn by_count(aggregates: &[&Aggregation], order: &GroupOrder) -> Option<(usize, bool, bool)>',), """
        let ((GroupSort::Value(index), descending), ties) = order.keys.split_first()? else {
            return None;
        };
        if aggregates[*index].function != AggregateFunction::Count {
            return None;
        }
        for (key, reverse) in ties {
            match key {
                GroupSort::Value(other) if other == index => {}
                // One group field alone tells all groups apart.
                GroupSort::Group(_) if order.layout.len() == 1 => {
                    return Some((*index, *descending, *reverse));
                }
                _ => return None,
            }
        }
        Some((*index, *descending, false))
    """),
    ("Source.Order.rank", ORDER, ('fn rank(',), """
        #[cfg(test)]
        if crate::paired_bench::TopK.use_rust() {
            return Ok(None);
        }
        let Some((index, descending, reverse)) = by_count(aggregates, order) else {
            return Ok(None);
        };
        let len = entries.len();
        let returned = order.limit.unwrap_or(len).min(len);
        let Some(last) = u32::try_from(len).ok().and_then(|len| len.checked_sub(1)) else {
            return Ok(None);
        };
        // Flipping every bit reverses the order of the words. A partial sort
        // drains the smallest ones, and a full one the greatest ones, last first.
        let partial = returned < len;
        let mut words = Vec::with_capacity(len);
        for (place, (_, accumulators)) in (0..=last).zip(entries) {
            let Accumulator::Count(count) = accumulators[index] else {
                return Ok(None);
            };
            let Ok(count) = u32::try_from(count) else {
                return Ok(None);
            };
            let key = if descending { u32::MAX - count } else { count };
            let place = if reverse { last - place } else { place };
            let word = u64::from(key) << 32 | u64::from(place);
            words.push(if partial { !word } else { word });
        }
        // One check for each position, and one before the sort.
        observe(cancellation, len + 1)?;
        let mut state = Drain {
            build: len as u64 / 2,
            end: len as u64,
            rest: if partial { (len - returned) as u64 } else { 1 },
        };
        loop {
            let mut lease = words.as_mut_slice().into();
            let steps = makoto_6kasumi_4topk_drain(&mut lease, &mut state, BUDGET);
            if steps == 0 {
                break;
            }
            observe(cancellation, steps as usize)?;
        }
        if partial {
            words[len - returned..].reverse();
            words.copy_within(len - returned.., 0);
            words.truncate(returned);
        }
        cancellation.check()?;
        let place = |word: u64| {
            let place = (if partial { !word } else { word }) as u32;
            (if reverse { last - place } else { place }) as usize
        };
        Ok(Some(words.into_iter().map(place).collect()))
    """),
)

# The attributes and the whole signature of each of them, and the blocks around it.
PLACES = {
    (COUNTS, "fn rust_frontier(remaining: usize, posting: usize, cutoff: usize, descending: bool) -> Frontier"): "67fb68b6bdb71e43",
    (COUNTS, "fn rust_count_key(count: usize, descending: bool) -> usize"): "67fb68b6bdb71e43",
    (COUNTS, "fn whole_lowest_with<'e, const RUST: bool>"): "abc725d5990d7f26",
    (COUNTS, "fn top_counts_with<'e, const RUST: bool>"): "abc725d5990d7f26",
    (COUNTS, "fn collect_groups<W: QueryWorkspace>"): "c20eb304f3424f9a",
    (ADMISSION, "fn grow<const RUST: bool>(slots: usize, limit: usize) -> usize"): "93e61866050a4a70",
    (ADMISSION, "fn admit<const RUST: bool>(count: usize, used: usize, limit: usize) -> Action"): "93e61866050a4a70",
    (REMAINING, "fn empty<const RUST: bool>(left: usize) -> bool"): "93e61866050a4a70",
    (REMAINING, "fn consume<const RUST: bool>(left: usize, count: usize) -> Option<usize>"): "93e61866050a4a70",
    (LOWEST, "fn stop<const RUST: bool>(cutoff: usize) -> bool"): "93e61866050a4a70",
    (LOWEST, "fn replace<const RUST: bool>(count: usize, cutoff: usize) -> bool"): "93e61866050a4a70",
    (TOKEN, "pub fn cancel(&self)"): "be711901fb65e6de",
    (TOKEN, "pub fn is_cancelled(&self) -> bool"): "be711901fb65e6de",
    (TOKEN, "pub fn check(&self) -> Result<()>"): "be711901fb65e6de",
    (TOKEN, "fn sort<T>"): "58f47dc57c016116",
    (TOKEN, "fn smallest<T>"): "58f47dc57c016116",
    (TOKEN, "fn sift<T>"): "055539df4a0b804c",
    (CRATE, "fn rank_groups<W: QueryWorkspace>"): "055539df4a0b804c",
    (PAGE, "fn documents(word: u64, descending: bool) -> usize"): "055539df4a0b804c",
    (PAGE, "fn packable"): "1dd003df165ebf69",
    (PAGE, "fn select<'e>"): "231e4106dda34de9",
    (ORDER, "fn offer<'a>("): "1073425275ea62af",
    (ORDER, "fn observe(token: &QueryCancellation, checks: usize) -> Result<()>"): "1073425275ea62af",
    (ORDER, "fn by_count(aggregates: &[&Aggregation], order: &GroupOrder) -> Option<(usize, bool, bool)>"): "055539df4a0b804c",
    (ORDER, "fn rank("): "58f47dc57c016116",
}

# The types that the callers pass between them. The functions are in RECEIVERS.
TYPES = {
    (COUNTS, "struct CountRank"): "511ad2ca4af6b2a6",
    (GROUPS, "pub(crate) struct GroupOrder"): "d0bc2de353cdd845",
    (TOKEN, "struct CancellationState"): "65eee40ea045080c",
}

# The host files as a whole, and the tests that compare it with the reference.
FILES = {
    PAGE: "7359865520e7c249",
    ORDER: "464bbb52d1ba4875",
    PAGE_TESTS: "71c1a5b1f7359075",
    ORDER_TESTS: "e3a844d8ce5b49ff",
    BENCHMARKS: "8aef1895908f02bf",
    LIBRARY_TESTS: "27619df8d9400ca3",
}
TEST_NAMES = {
    PAGE_TESTS: (
        "whole_pages_agree_at_every_check",
        "pages_beyond_the_stack_grow_like_the_reference",
        "result_bytes_run_out_at_the_same_group",
        "counts_above_the_matches_left_are_corruption",
        "an_ascending_page_subtracts_what_cannot_enter_it",
        "empty_postings_count_as_checks_only",
        "complete_queries_agree_at_every_check",
        "pages_whose_words_could_overflow_stay_with_the_reference",
        "offers_reach_the_limits_of_a_word",
        "a_cancelled_scan_ends_within_a_batch",
    ),
    ORDER_TESTS: (
        "a_sort_resumes_after_every_budget",
        "a_sort_spends_the_checks_of_the_reference",
        "a_selection_keeps_the_array_order_of_the_standard_heap",
        "invalid_states_have_no_effect",
        "ranked_groups_agree_at_every_check",
        "counts_that_do_not_fit_stay_with_the_reference",
        "a_sort_checks_after_a_bounded_number_of_steps",
    ),
    LIBRARY_TESTS: ("a_cancelled_page_reserves_nothing_more",),
}

# The contract, item by item, with the Lean declaration that states the same
# or is proved from it. `None` has no counterpart in Lean.
CONTRACT = (
    ("Source.Scan", """
        pub struct Scan {
            pub limit: u64,
            pub descending: u64,
            pub len: u64,
            pub left: u64,
            pub used: u64,
            pub placed: u64,
        }
    """),
    ("Heap.Heaped", """
        pub spec fn heaped(h: Seq<u64>, n: int) -> bool {
            n <= h.len() && (forall |i in 1..n| h[i] <= h[(i - 1) / 2])
        }
    """),
    ("State.Rows", """
        pub spec fn seated(h: Seq<u64>, n: int, len: int) -> bool {
            n <= h.len() && (forall |i in 0..n| h[i] % 65536 < len)
        }
    """),
    ("State.Same", """
        pub spec fn valid(heap: int, offers: int, slots: int, scan: Scan) -> bool {
            0 < scan.limit
                && scan.limit <= 65536
                && scan.len <= scan.limit
                && scan.len <= heap
                && heap <= scan.limit
                && scan.used <= offers
                && offers <= 65536
                && offers <= slots
        }
    """),
    ("Source.key", """
        pub spec fn key(descending: int, count: int) -> int {
            if descending == 0 { count } else { 268435455 - count }
        }
    """),
    ("Kernel.finished", """
        pub spec fn decided(h: Seq<u64>, scan: Scan) -> bool
            requires scan.len <= h.len()
        {
            if scan.len < scan.limit || scan.len == 0 {
                scan.left == 0
            } else if scan.descending == 0 {
                scan.left == 0 || h[0] / 68719476736 == 1
            } else {
                scan.left <= 268435455 - h[0] / 68719476736
            }
        }
    """),
    ("Source.settled", """
        pub spec fn noted(slots: Seq<u32>, m: int, len: int, used: int) -> bool {
            m <= slots.len() && (forall |k in 0..m| slots[k] % 65536 < len && slots[k] / 65536 < used)
        }
    """),
    ("Source.offer", """
        pub fn offer(heap: &mut [u64], offers: &[u64], slots: &mut [u32], scan: &mut Scan) -> u8
            ensures result <= 5
            ensures result == 4
                <==> !valid(heap.len() as int, offers.len() as int, slots.len() as int, old(scan))
            ensures result != 4 ==> valid(heap.len() as int, offers.len() as int, slots.len() as int, scan)
            ensures scan.limit == old(scan).limit && scan.descending == old(scan).descending
            ensures result != 4 ==> old(scan).used <= scan.used && old(scan).len <= scan.len
            ensures heaped(old(heap)@, old(scan).len as int) ==> heaped(heap@, scan.len as int)
            ensures result == 0 ==> scan.used == offers.len() && !decided(heap@, scan)
            ensures result == 1 ==> decided(heap@, scan)
            ensures result == 2 ==> scan.len == heap.len() && scan.len < scan.limit
            ensures result == 2 || result == 3 || result == 5 ==> scan.used < offers.len()
            ensures result == 3 ==> scan.left < offers[scan.used] / 4294967296
            ensures result != 4 ==> scan.placed <= scan.used - old(scan).used
            ensures seated(old(heap)@, old(scan).len as int, old(scan).len as int) && result != 4
                ==> seated(heap@, scan.len as int, scan.len as int)
                    && noted(slots@, scan.placed as int, scan.len as int, scan.used as int);
    """),
    (None, """
        const NONE: Scan = Scan { limit: 0, descending: 1, len: 0, left: 9, used: 0, placed: 0 };
        const FRESH: Scan = Scan { limit: 2, descending: 1, len: 0, left: 9, used: 0, placed: 0 };
        const FIRST: Scan = Scan { limit: 2, descending: 1, len: 1, left: 4, used: 1, placed: 1 };
        const FULL: Scan = Scan { limit: 2, descending: 1, len: 2, left: 4, used: 0, placed: 0 };
        const OPEN: Scan = Scan { limit: 2, descending: 1, len: 2, left: 6, used: 1, placed: 0 };
        const TAKEN: Scan = Scan { limit: 2, descending: 1, len: 2, left: 4, used: 1, placed: 0 };
        const FIVE: u64 = 18446743661392691200;
        const FOUR: u64 = 18446743730112167936;
        example offer([0, 0] => [0, 0], [21474836480], [0] => [0], NONE => NONE) admits 4;
        example offer([0, 0] => [0, 0], [21474836480], [0] => [0], FRESH => FRESH) forbids 4;
        example offer([0, 0] => [0, 0], [21474836480], [0] => [0], FRESH => FRESH) forbids 0;
        example offer([0, 0] => [0, 0], [21474836480], [0] => [0], FRESH => FRESH) forbids 1;
        example offer([0, 0] => [0, 0], [21474836480], [0] => [0], FRESH => FRESH) forbids 2;
        example offer([0, 0] => [0, 0], [21474836480], [0] => [0], FRESH => FRESH) forbids 3;
        example offer([0, 0] => [FIVE, 0], [21474836480], [0] => [0], FRESH => FIRST) admits 0;
        example offer([0, 0] => [FIVE, 0], [21474836480], [0] => [1], FRESH => FIRST) forbids 0;
        example offer([FOUR, FIVE] => [FOUR, FIVE], [21474836480], [0] => [0], FULL => FULL) admits 1;
        example offer([FOUR, FIVE] => [FOUR, FIVE], [21474836480], [0] => [0], FULL => TAKEN) forbids 0;
        example offer([FOUR, FIVE] => [FIVE, FIVE], [4294967296], [0] => [0], FULL => OPEN) forbids 1;
    """),
    ("Source.Order.Drain", """
        pub struct Drain {
            pub build: u64,
            pub end: u64,
            pub rest: u64,
        }
    """),
    ("Drain.drained_eq", """
        pub spec fn ready(words: int, state: Drain, budget: int) -> bool {
            words <= 4294967296
                && state.end <= words
                && 2 * state.build <= state.end
                && 0 < budget
                && budget <= 4294967296
        }
    """),
    ("Drain.extract_done", """
        pub spec fn drained(state: Drain) -> bool {
            state.build == 0 && (state.end <= state.rest || state.end <= 1)
        }
    """),
    ("Drain.emptying_extract", """
        pub spec fn same(a: Seq<u64>, b: Seq<u64>, at: int) -> bool
            requires 0 <= at
        {
            a.len() == b.len() && (forall |i in at..a.len()| a[i] == b[i])
        }
    """),
    ("Source.Order.drain", """
        pub fn drain(words: &mut [u64], state: &mut Drain, budget: u64) -> u64
            ensures result == 0
                <==> !ready(words.len() as int, old(state), budget as int) || drained(old(state))
            ensures result == 0
                ==> state.build == old(state).build
                    && state.end == old(state).end
                    && same(words@, old(words)@, 0)
            ensures result != 0 ==> ready(words.len() as int, state, budget as int)
            ensures state.rest == old(state).rest
            ensures state.build <= old(state).build && state.end <= old(state).end
            ensures result != 0 ==> state.build < old(state).build || state.end < old(state).end
            ensures state.build > 0 ==> state.end == old(state).end
            ensures state.build > 0 && result != 0 ==> budget <= result
            ensures old(state).build == 0 && result != 0 && !drained(state) ==> budget <= result
            ensures result <= budget + 2 * words.len()
            ensures ready(words.len() as int, old(state), budget as int)
                ==> same(words@, old(words)@, old(state).end as int);
    """),
    (None, """
        const SORTED: Drain = Drain { build: 0, end: 1, rest: 0 };
        const HEAP: Drain = Drain { build: 0, end: 3, rest: 0 };
        const PAIR: Drain = Drain { build: 0, end: 2, rest: 0 };
        const LOOSE: Drain = Drain { build: 1, end: 3, rest: 0 };
        const WIDE: Drain = Drain { build: 2, end: 3, rest: 0 };
        example drain([1, 2, 3] => [1, 2, 3], SORTED => SORTED, 1) admits 0;
        example drain([1, 2, 3] => [1, 2, 3], WIDE => WIDE, 1) admits 0;
        example drain([1, 2, 3] => [1, 2, 3], LOOSE => LOOSE, 0) admits 0;
        example drain([1, 2, 3] => [2, 1, 3], SORTED => SORTED, 1) forbids 0;
        example drain([1, 2, 3] => [1, 2, 3], LOOSE => LOOSE, 1) forbids 0;
        example drain([1, 2, 3] => [3, 2, 1], LOOSE => HEAP, 1) admits 2;
        example drain([3, 2, 1] => [2, 1, 3], HEAP => PAIR, 1) admits 2;
        example drain([3, 2, 1] => [2, 1, 3], HEAP => PAIR, 4) forbids 2;
        example drain([3, 2, 1] => [3, 2, 1], HEAP => HEAP, 1) forbids 1;
    """),
)

# The Makoto functions with their contracts and bodies, which `Source` transcribes.
FUNCTIONS = {
    "greater": "697c48952d271542",
    "settle": "280883986fafbb70",
    "rise": "7a1ebdf09649d31d",
    "word": "9bbb3a1a78e70c23",
    "fill": "15a3f0a6ae78d415",
    "closed": "ce8535685732997e",
    "replace": "7a9df02b8e5999c7",
    "offer": "f7d7afc7bf8e963f",
    "sift": "844c39f6a69a0d90",
    "gather": "c6d0039416a12f49",
    "empty": "5c2da01e7692767b",
    "drain": "1fcdbbadbfb5596c",
}

SOURCES = {
    MANIFEST: "cc1616ef3e44678c",
    MAKOTO: "616e67011065ad3e",
    SPEC: "4bdd8a91a67836a0",
    PROOF: "b5ee65dfe9fef86f",
}
GENERATED = "9d5387d78cc32c051632b75e97ea0a4629dcae1d316cb96497592ba7f749ab57"

# What regenerate.py runs for this package (`makoto_package.query_program`).
REGENERATION = {
    "library_sources": "0e6ad7733dc06ec4",
    "main": "77b813fc8ee1f979",
    "prepare_topk": "24ef608a809c091d",
    "regenerate": "d46ef615e952818b",
}

# The proof modules with a digest of everything that is not a theorem, and of the
# statement of each theorem that the audit requires.
STATEMENTS = {
    "OrderedQueryApiHeap": {
        "": "1e9cb1179f1a24a0",
    },
    "OrderedQueryApiOrder": {
        "": "519b026e4e013c60",
    },
    "HeapOrder": {
        "": "6dff5025f13daed2",
    },
    "OrderedQueryApiDrain": {
        "": "56767f3c1a28a9c3",
    },
    "TopKHeap": {
        "": "5ee8b0ce1534c749",
        "Heap.Heaped.top": "11827cd8a6ac68dd",
        "Heap.settle_heaped": "1b4e78666276d830",
        "Heap.rise_heaped": "e2473da78d535a33",
        "Heap.siftDown_eq": "6fc703eead5fa270",
        "Heap.rise_map": "850a531f8fa7ff85",
        "Heap.settle_map": "8baf2090139c024b",
    },
    "TopKKernel": {
        "": "d7e54351016cc97c",
        "Kernel.word_pair": "51dc5731891ad081",
        "Kernel.offer_finished": "805745301f466812",
        "Kernel.offer_nil": "bd86ef884a9d36c4",
        "Kernel.offer_corrupt": "ffd5cb01ea2cc5e7",
        "Kernel.offer_grow": "acab93e7f15cc47f",
        "Kernel.offer_push": "ac4cab135766ea1f",
        "Kernel.offer_replace": "e1adb7189c60a25e",
        "Kernel.offer_pass": "329eb416a7c6abeb",
    },
    "TopKState": {
        "": "ba9f1cfafbb859ef",
        "State.finished_iff": "935cb5b5415321a0",
        "State.refer_decided": "3148aa193097a439",
        "State.refer_rejected": "ed25e49752c7d47a",
        "State.refer_corrupt": "c81ca676f819fab7",
        "State.refer_taken": "4471a537c1380f18",
    },
    "TopKSelect": {
        "": "4f14180e29e0904b",
        "Select.same_later": "66365ef4ddfa45a4",
        "Select.same_grown": "7e5acb67cd0600a7",
        "Select.same_taken": "7764c6355ad0cf15",
        "Select.same_rejected": "99301a938376a1e5",
    },
    "TopKSelected": {
        "": "6533f4056ca780fc",
        "Selected.serve_refer": "ef88670a19d77f71",
        "Selected.select_refer": "dfacdaee023f2fca",
        "Selected.port_refer": "58f77ee23db077d9",
        "Selected.counted_eq": "d277f910191bbc73",
        "Selected.lowest_eq": "f804a81abc077551",
        "Selected.last_check": "3b32397ba32ddabe",
    },
    "TopKDrain": {
        "": "cbfc73184c11bb84",
        "Drain.sift_eq": "78efcb7c441f254d",
        "Drain.some_check": "970c490303498c49",
        "Drain.gathering_build": "94824d059eaef000",
        "Drain.emptying_extract": "66901080fce8684a",
        "Drain.drained_eq": "c8928aba691b0143",
        "Drain.sift_map": "c2520ba5c7963412",
        "Drain.byCount_compare": "267c952a579333bd",
        "Drain.rank_eq": "1199a61e62e9b4ed",
        "Drain.reference_congr": "d3d1226ddceae9b1",
        "Drain.ranked_eq": "6f8a0798d5f386d6",
    },
}

def text(relative):
    return makoto_package.text_of(relative)


def read(relative):
    return tokens(text(relative))


def listed():
    """The files of the helper, the proof modules and all Lean files that name their
    namespace: one of these could put another definition in the place of a modelled one."""
    root = rust_source.ROOT
    proofs = {path.relative_to(root).as_posix() for path in (root / LEAN).glob("**/*.lean")
              if path.stem in STATEMENTS or b"TopK" in path.read_bytes()}
    return makoto_package.files() | proofs


# The callers by the rule in verification/lean/README.md: the two functions that
# take the results, and those through which these pass on: the prefix that the
# selection walks, the insertion of a group, the order of the group keys, the length
# of a posting, and the hooks of the tests. The functions of REFERENCE stand here
# too, so that the names that they use keep their meaning.
RECEIVERS = {
    (COUNTS, "PostingCounts::collect_groups"): "9e90c9722f2d56af",
    (COUNTS, "CountRank::from_order"): "732b34dff1d4f00a",
    (COUNTS, "CountRank::whole_prefix"): "115a35d48ab7b64b",
    (COUNTS, "CountRank::whole_winners"): "4c956990b53e4bc0",
    (COUNTS, "CountRank::rust_winners"): "43d6ac0c04d1e377",
    (COUNTS, "CountRank::tie_order"): "f8bfeeee81012dd4",
    (COUNTS, "Fill::insert"): "420d759c9922c071",
    (CRATE, "rank_groups"): "7f951a6bfc2a4cc9",
    (CRATE, "GroupAdmission::full"): "624fcb14a600cade",
    (CRATE, "GroupAdmission::admit"): "51fe3792a0fe3bcf",
    (CRATE, "group_key_bytes"): "d28610cb426c50f5",
    (COUNTS, "Fill::collect"): "a0538d70ec6f5b14",
    (COUNTS, "PostingCounts::collect"): "7953a16187362736",
    (CRATE, "finish_groups"): "2d2b32f4ec98b582",
    (POSTINGS, "Posting::len"): "2f13898981bd7678",
    (GROUPS, "Directed::cmp"): "ddac7f207487de40",
    (GROUPS, "Directed::partial_cmp"): "2e3e19177984c468",
    (GROUPS, "GroupOrder::new"): "ddc8ec1929bc789a",
    (GROUPS, "GroupOrder::by_key"): "43676eadab9d3cb0",
    (TOKEN, "QueryCancellation::after_checks"): "f3edb60094bafb80",
    (TOKEN, "checks_left"): "4d6bc2eb19b1d937",
    (COUNTS, "rust_frontier"): "b9294b3a2ffce42f",
    (COUNTS, "rust_count_key"): "a09a23698741c45d",
    (COUNTS, "Fill::whole_lowest"): "4ff55840ce1099c9",
    (COUNTS, "Fill::whole_lowest_with"): "267d1bcc33ee49e9",
    (COUNTS, "Fill::top_counts"): "b38844b12bc9aea8",
    (COUNTS, "Fill::top_counts_with"): "f8293405691b5848",
    (ADMISSION, "admit"): "553c4c12a461519a",
    (ADMISSION, "grow"): "2f25e54f15d4144f",
    (REMAINING, "empty"): "7ed0c52b8397ff1f",
    (REMAINING, "consume"): "0227eabfa10620fe",
    (LOWEST, "stop"): "9f9956893f9d5469",
    (LOWEST, "replace"): "6c6dd348e269fb14",
    (TOKEN, "QueryCancellation::cancel"): "646480c271e74e18",
    (TOKEN, "QueryCancellation::is_cancelled"): "5fe30f0518427f57",
    (TOKEN, "QueryCancellation::check"): "90bcf65d1b8679f4",
    (TOKEN, "sort"): "f41e9e602a73999d",
    (TOKEN, "smallest"): "545e86bc1fff53cf",
    (TOKEN, "sift"): "61c392c98a09fb36",
}
STATEMENTS_OF_CALLERS = {
    (COUNTS, ""): "f14c321105367fe9",
    (CRATE, ""): "f14c321105367fe9",
}
SCOPES = {
    COUNTS: "6d802bbd375166b2",
    ADMISSION: "e815fe8a885d6d6d",
    REMAINING: "6b97a4e139962590",
    LOWEST: "c2476d675b70fe2e",
<<<<<<< HEAD
    CRATE: "21f810b9a284a428",
=======
    CRATE: "f706d0de402c3948",
>>>>>>> origin/master
    TOKEN: "6428a07e375301d0",
    GROUPS: "8ede8c0fbf40747d",
    POSTINGS: "866cc99ce52b030a",
}

PACKAGED = Package(
    name="group_topk", crate=QUERY, feature="makoto-topk", symbols="makoto_6kasumi_4topk",
    binding=ORDER, sources=SOURCES, generated={C: GENERATED}, forwarded={CARGO: ["dep:cc"]},
    calls=("topk", '"makoto-topk"', "self.packable", "fill.select"),
    whole=tuple(FILES), receivers=RECEIVERS, statements=STATEMENTS_OF_CALLERS, scopes=SCOPES,
    namespace=NAMESPACE, modules={name: found for name, found in STATEMENTS.items() if name.startswith("TopK")},
    regeneration=REGENERATION, module="topk", component="TopK",
)


def check_reference():
    for name, path, scopes, expected in REFERENCE:
        items = read(path)
        start = locate(items, scopes)
        brace = items.index("{", start + len(tokens(scopes[-1])))
        try:
            exactly(items[brace + 1:closing(items, brace) - 1], expected)
        except (ValueError, IndexError) as error:
            raise ValueError(f"{scopes[-1]} differs from {NAMESPACE}.{name}: {error}") from None
        fence(f"{path}: the declaration of {scopes[-1]}", places(items, [start])[start], PLACES[path, scopes[-1]])


def check_callers():
    makoto_package.check_callers(PACKAGED, text, listed())
    for (path, declaration), expected in TYPES.items():
        items = read(path)
        start = locate(items, [declaration])
        end = closing(items, items.index("{", start + len(tokens(declaration))))
        fence(f"{declaration} in {path}", [places(items, [start])[start], items[start:end]], expected)
    # The limits that every new group of either side meets.
    at(read(CRATE), """
        let mut admission = GroupAdmission {
            keep: order.limit.filter(|_| by_key),
            check_returned: order.limit.is_none(),
            returned: 0,
        };
    """)
    # Nothing else in the two files uses the modules.
    source = read(COUNTS)
    at(source, '#[cfg(feature = "makoto-topk")] mod topk;')
    if source.count("topk") != 1:
        raise ValueError(f"{COUNTS} uses the selection elsewhere")
    source = read(CRATE)
    at(source, '#[cfg(feature = "makoto-topk")] mod topk;')
    if source.count("topk") != 2:
        raise ValueError(f"{CRATE} uses the order of groups elsewhere")
    for path in (CRATE, COUNTS):
        items = read(path)
        if any(items[i:i + 3] == ["#", "[", "path"] for i in range(len(items))):
            raise ValueError(f"{path} takes a module from another file")


def check_host():
    for path, expected in FILES.items():
        fence(path, read(path), expected)
    # The digests do not excuse a test that no longer runs.
    for path, names in TEST_NAMES.items():
        source = read(path)
        if source.count("ignore") or source.count("cfg"):
            raise ValueError(f"{path} turns tests off")
        for name in names:
            at(source, f"#[test] fn {name}() {{")


def check_contracts():
    fragment = Fragment(read(SPEC))
    lean = model() + "".join(text(LEAN + name + ".lean") for name in STATEMENTS)
    for name, clauses in CONTRACT:
        try:
            fragment.take(clauses)
        except (ValueError, IndexError) as error:
            raise ValueError(f"contract differs from {NAMESPACE}.{name}: {error}") from None
        last = name and name.split(".")[-1]
        if name and not re.search(rf"^(theorem|def|structure) {re.escape(last)}(?![\w.'])", lean, re.M):
            raise ValueError(f"no Lean declaration {name}")
    fragment.end()


def check_makoto():
    source = read(MAKOTO)
    found = declarations(source)
    if list(found) != list(FUNCTIONS):
        raise ValueError(f"other Makoto functions: {sorted(set(found) ^ set(FUNCTIONS))}")
    for name, expected in FUNCTIONS.items():
        start = at(source, f"fn {name}(") + 1
        end = closing(source, start + len(found[name]))
        fence(f"contract or body of {name}", source[start:end], expected)


def check_package():
    makoto_package.check_package(PACKAGED, text, listed())
    folders = (SRC + "topk/", SRC + "group_counts/topk/", LEAN)
    expected = {PAGE_TESTS, ORDER_TESTS, BENCHMARKS, LEAN + "TopKSource.lean", *(LEAN + name + ".lean" for name in STATEMENTS)}
    if found := {path for path in listed() if path.startswith(folders)} ^ expected:
        raise ValueError(f"other files: {sorted(found)}")


def check_gate():
    # Turning the feature on by default is a decision of the owner. To forward it
    # from another crate, add that manifest to PACKAGED.
    makoto_package.check_surroundings(PACKAGED, text, listed())
    # The digest of the build script leaves its table out.
    source = read(BUILD)
    at(source, '#[cfg(feature = "makoto-topk")] ("topk", "makoto/topk/topk.c"),')
    if source.count("topk") != 0 or sum("topk" in item for item in source) != 4:
        raise ValueError(f"{BUILD} names the package elsewhere")


def check_statements():
    """The rules of `makoto_package.check_statements` for modules with namespaces of
    their own, two of which build on the proof of the heapsort. The digest of a module
    covers the name of every theorem, so none can be added either."""
    found = {}
    for module, expected in STATEMENTS.items():
        items = commands(text(LEAN + module + ".lean"))
        if any('"' in word for words in items for word in words):
            raise ValueError(f"{module} has a string, which could hide a comment")
        names = set()
        for words in items:
            # Lean accepts a further command at any column.
            if words[0] == "theorem":
                later = [word for word in words[1:] if word in COMMANDS or word.startswith(("@[", "#"))]
                if later:
                    raise ValueError(f"{module}: another Lean command after {words[1]}: {later}")
                if words[1] in names:
                    raise ValueError(f"second Lean theorem {words[1]}")
                names.add(words[1])
            if UNPROVED & set(re.findall(r"\w+", " ".join(words))):
                raise ValueError(f"{module} is not a complete proof")
        fence(f"the definitions, scopes and names of {module}",
              [words[:2] if words[0] == "theorem" else words for words in items], expected[""])
        for words in items:
            name = f"{module.removeprefix('TopK')}.{words[1]}" if words[0] == "theorem" else None
            if name in expected:
                fence(f"Lean theorem {name}", statement(words), expected[name])
                found[name] = module
        if set(expected) - {"", *found}:
            raise ValueError(f"missing Lean statements: {sorted(set(expected) - {'', *found})}")
    for module in ("TopKSelected", "TopKDrain"):
        makoto_package.check_audit(text, NAMESPACE, found, module)


# One changed token must stop the check, on either side or between them.
MUTATIONS = (
    (COUNTS, "(descending && remaining <= cutoff) ||", "(descending && remaining < cutoff) ||"),
    (COUNTS, "descending && posting <= cutoff", "descending && posting < cutoff"),
    (COUNTS, "if descending { !count } else { count }", "if descending { count } else { !count }"),
    (COUNTS, "winners.push((posting.len(), tie, key));", "winners.push((posting.len(), 0, key));"),
    (COUNTS, "entries.by_ref().take(limit)", "entries.by_ref().take(limit - 1)"),
    (COUNTS, "let entry = (rank(count), tie, value);", "let entry = (rank(count), !tie, value);"),
    (COUNTS, "let counted = prefix.is_some() || rank.descending;", "let counted = prefix.is_some();"),
    (COUNTS, "let total = prefix.unwrap_or(values);", "let total = values;"),
    (COUNTS, "if rank.reverse_ties { fill.select(entries.rev()", "if rank.reverse_ties { fill.select(entries"),
    (ADMISSION, "slots.saturating_mul(2)", "slots.saturating_mul(4)"),
    (ADMISSION, "if count == 0 {", "if count == 1 {"),
    (REMAINING, "left == 0", "left <= 1"),
    (REMAINING, "left.checked_sub(count)", "Some(left.saturating_sub(count))"),
    (LOWEST, "cutoff == 1", "cutoff <= 1"),
    (LOWEST, "count < cutoff", "count <= cutoff"),
    (TOKEN, "if count >= len {", "if count > len {"),
    (TOKEN, "for end in (len - count..len).rev()", "for end in (len - count + 1..len).rev()"),
    (TOKEN, "compare(right, left)", "compare(left, right)"),
    (TOKEN, "compare(&items[root], &items[node]).is_lt()", "compare(&items[root], &items[node]).is_le()"),
    (TOKEN, "self.0.cancelled.store(true, Ordering::Release)", "self.0.cancelled.store(false, Ordering::Release)"),
    (CRATE, "topk::rank(&entries, aggregates, order, cancellation)? {", "topk::rank(&entries, aggregates, order, cancellation)?.filter(|_| false) {"),
    (CRATE, "left.cmp(&right)", "right.cmp(&left)"),
    (GROUPS, "layout.push((position, false));", "layout.push((position, true));"),
    (PAGE, "const COUNTS: usize = 1 << 28;", "const COUNTS: usize = 1 << 29;"),
    (PAGE, "const PLACES: usize = 1 << 20;", "const PLACES: usize = 1 << 21;"),
    (PAGE, "matched < COUNTS", "matched <= COUNTS"),
    (PAGE, "(last + 1 + usize::from(counted)).min(total)", "(last + 1).min(total)"),
    (PAGE, "(low, span) = (worst + 1, COUNTS);", "(low, span) = (worst + 2, COUNTS);"),
    (PAGE, "(usize::from(counted), usize::MAX)", "(1, usize::MAX)"),
    (PAGE, "if ones == limit {", "if ones == 1 {"),
    (PAGE, "assume_init_ref", "assume_init_mut"),
    (ORDER, "if code == 4 { 0 }", "if code == 5 { 0 }"),
    (PAGE, "(note & 0xffff) as usize", "(note & 0x7fff) as usize"),
    (ORDER, "GroupSort::Group(_) if order.layout.len() == 1", "GroupSort::Group(_) if order.layout.len() >= 1"),
    (ORDER, "let partial = returned < len;", "let partial = returned <= len;"),
    (ORDER, "build: len as u64 / 2", "build: len as u64 / 4"),
    (ORDER, "observe(cancellation, len + 1)?;", "observe(cancellation, len)?;"),
    (ORDER, "if checks > 0 { token.check() } else { Ok(()) }", "Ok(())"),
    (ORDER, "const BUDGET: u64 = 1024;", "const BUDGET: u64 = 1 << 40;"),
    (ORDER_TESTS, "for &bytes in &plain.3 {", "for &bytes in &plain.3[..0] {"),
    (HARNESS, "reference() == Some(self)", "reference() != Some(self)"),
    (MAKOTO, "if x >= best {", "if x > best {"),
    (MAKOTO, "if x <= above {", "if x < above {"),
    (MAKOTO, "heap[child] <= heap[child + 1] { child + 1 }", "heap[child] < heap[child + 1] { child + 1 }"),
    (MAKOTO, "left == 0 || key == 1", "left == 0 || key <= 1"),
    (MAKOTO, "if descending == 0 { left = left - count; }", "left = left - count;"),
    (MAKOTO, "if words[child] < words[child + 1]", "if words[child] <= words[child + 1]"),
    (MAKOTO, "if x < words[node]", "if x <= words[node]"),
    (MAKOTO, "steps = steps + 1 + done;", "steps = steps + done;"),
    (MAKOTO, "end as u64 > rest && end > 1", "end as u64 > rest"),
    (SPEC, "h[i] <= h[(i - 1) / 2]", "h[i] <= h[i / 2]"),
    (SPEC, "h[0] / 68719476736 == 1", "h[0] / 68719476736 <= 1"),
    (SPEC, "result <= budget + 2 * words.len()", "result <= budget + 4 * words.len()"),
    (SPEC, "2 * state.build <= state.end", "state.build <= state.end"),
    (PROOF, "ensures heaped(b, n)", "ensures heaped(b, n - 1)"),
)

# Changes that leave the operations alone: each group names what a proof or a
# test run would no longer establish.
EDITS = {
    "changed limits on returned groups": (
        ((CRATE, "self.returned > limits.max_result_bytes", "self.returned >= limits.max_result_bytes"),),
        ((CRATE, "groups.len() >= limits.max_query_groups {", "groups.len() > limits.max_query_groups {"),),
        ((CRATE, "groups.len() >= keep", "groups.len() > keep"),),
        ((CRATE, "check_returned: order.limit.is_none()", "check_returned: order.limit.is_some()"),),
        ((CRATE, "returned.saturating_add(text.len()).saturating_add(2)", "returned.saturating_add(text.len())"),),
        ((COUNTS, "            admission.returned = returned;\n", ""),),
    ),
    "changed contracts": (
        ((SPEC, "    ensures result == 0 ==> scan.used == offers.len() && !decided(heap@, scan)\n", ""),),
        ((SPEC, "    ensures result == 1 ==> decided(heap@, scan)\n", "    ensures result == 1 ==> scan.used <= offers.len()\n"),),
        ((SPEC, "    ensures heaped(old(heap)@, old(scan).len as int) ==> heaped(heap@, scan.len as int)\n", ""),),
        ((SPEC, "pub fn drain(words: &mut [u64], state: &mut Drain, budget: u64) -> u64\n",
          "pub fn drain(words: &mut [u64], state: &mut Drain, budget: u64) -> u64\n    requires budget == 1024\n"),),
        ((SPEC, "        ==> same(words@, old(words)@, old(state).end as int);",
          "        ==> same(words@, old(words)@, old(state).end as int) || true;"),),
        ((SPEC, "    ensures state.build > 0 && result != 0 ==> budget <= result\n", ""),),
        ((SPEC, "            && noted(slots@, scan.placed as int, scan.len as int, scan.used as int);",
          "            && noted(slots@, 0, scan.len as int, scan.used as int);"),),
        ((MAKOTO, "    ensures result < 2 * words.len()\n", ""),),
        ((MAKOTO, "    requires n < heap.len()\n", "    requires n + 1 < heap.len()\n"),),
    ),
    "changed definitions and examples": (
        ((SPEC, "    n <= h.len() && (forall |i in 1..n| h[i] <= h[(i - 1) / 2])\n",
          "    n <= h.len() && (forall |i in 2..n| h[i] <= h[(i - 1) / 2])\n"),),
        ((SPEC, "        && offers <= slots\n", ""),),
        ((SPEC, "    if descending == 0 { count } else { 268435455 - count }\n", "    count\n"),),
        ((SPEC, "/// The heap holds only words", "pub spec fn spare() -> int { 0 }\n\n/// The heap holds only words"),),
        ((SPEC, "example drain([3, 2, 1] => [3, 2, 1], HEAP => HEAP, 1) forbids 1;\n", ""),),
        ((SPEC, "LOOSE => HEAP, 1) admits 2;", "LOOSE => HEAP, 1) forbids 3;"),),
    ),
    "assumptions": (
        ((MAKOTO, "                assert was[up as int] % 65536 < n + 1;\n", "                assume was[up as int] % 65536 < n + 1;\n"),),
        ((PROOF, "", "\naxiom cheat(a: int, b: int)\n    ensures a == b;\n"),),
        ((MAKOTO, "\nfn closed(root", "\ntrusted fn closed(root"),),
    ),
    "constants changed on both sides": (
        ((MAKOTO, "budget > 4294967296", "budget > 8589934592"), (SPEC, "&& budget <= 4294967296", "&& budget <= 8589934592")),
        ((MAKOTO, "scan.limit > 65536", "scan.limit > 65535"), (SPEC, "&& scan.limit <= 65536", "&& scan.limit <= 65535")),
    ),
    "edits of the generated C": (
        ((C, "", "/* edited */\n"),),
        ((C, "#include <stdint.h>", "#include <stdint.h>\n#define uint8_t uint16_t"),),
    ),
    "changed layouts and calls": (
        ((ORDER, "#[repr(C)]\nstruct Drain", "struct Drain"),),
        ((ORDER, "    build: u64,\n    end: u64,\n    rest: u64,\n}", "    end: u64,\n    build: u64,\n    rest: u64,\n}"),),
        ((ORDER, "    pub(crate) len: u64,\n    pub(crate) left: u64,\n", "    pub(crate) left: u64,\n    pub(crate) len: u64,\n"),),
        ((ORDER, 'unsafe extern "C" {', 'unsafe extern "Rust" {'),),
        ((ORDER, "pub(crate) fn offer<'a>(", "#[cfg(any())]\npub(crate) fn offer<'a>("),),
        ((BUILD, '            .std("c11")\n', '            .std("c11")\n            .define("makoto_6kasumi_4topk_drain", "other")\n'),),
        ((BUILD, '        #[cfg(feature = "makoto-topk")]\n        ("topk", "makoto/topk/topk.c"),',
          '        #[cfg(feature = "makoto-topk")]\n        ("topk", "makoto/topk/other.c"),'),),
        ((BUILD, "fn main() {\n", "fn main() {\n    println!(\"cargo:rustc-cfg=other\");\n"),),
    ),
    "bypassed Makoto calls": (
        ((COUNTS, '        #[cfg(feature = "makoto-topk")]\n        if let Some(rank)', '        #[cfg(any())]\n        if let Some(rank)'),),
        ((PAGE, "        CountRank::from_order(order, values, values, limits)\n            .filter(|rank| fits",
          "        CountRank::from_order(order, values, values, limits)\n            .filter(|rank| !fits"),),
        ((ORDER, "    #[cfg(test)]\n    if crate::paired_bench::TopK.use_rust() {\n        return Ok(None);",
          "    if order.limit.is_none() {\n        return Ok(None);"),),
        ((CRATE, "    if order.by_key() || groups.len() <= 1 {", "    if order.by_key() || groups.len() <= 100 {"),),
        ((POSTINGS, "    pub(crate) fn len(&self) -> usize {\n", "    pub(crate) fn len(&self) -> usize {\n        return 1;\n"),),
        ((CRATE, '    #[cfg(feature = "makoto-topk")]\n    if let Some(chosen) =', '    #[cfg(all(feature = "makoto-topk", debug_assertions))]\n    if let Some(chosen) ='),),
    ),
    "reviewed text beside or inside other code": (
        ((COUNTS, "    fn whole_lowest_with<'e, const RUST: bool>(", "    #[cfg(any())]\n    fn whole_lowest_with<'e, const RUST: bool>("),),
        ((COUNTS, "    fn top_counts_with<'e, const RUST: bool>(",
          "    fn top_counts_with<'e, const RUST: bool>() {}\n    #[cfg(any())]\n    fn top_counts_with<'e, const RUST: bool>("),),
        ((COUNTS, "use std::collections::{", "use crate::quiet::BinaryHeap;\nuse std::collections::{"),),
        ((GROUPS, "impl PartialOrd for Directed {", "#[cfg(any())]\nimpl PartialOrd for Directed {"),),
        ((TOKEN, "pub(crate) fn smallest<T>(", "#[cfg(any())]\npub(crate) fn smallest<T>("),),
        ((CRATE, '#[cfg(feature = "makoto-topk")]\nmod topk;', '#[cfg(feature = "makoto-topk")]\n#[path = "other.rs"]\nmod topk;'),),
        ((CRATE, "mod validation;", "macro_rules! assert_eq {\n    ($($t:tt)*) => {};\n}\nmod validation;"),),
        ((COUNTS, "", "\nmod other {\n    pub(super) use super::topk;\n}\n"),),
        ((COUNTS, "struct CountRank {\n    limit: usize,", "struct CountRank {\n    limit: u8,"),),
        ((TOKEN, "struct CancellationState {\n    cancelled: AtomicBool,", "struct CancellationState {\n    cancelled: Once,"),),
        ((SRC + "topk/other.rs", "", "fn spare() {}\n"),),
        ((SRC + "groups.rs", "/// One part of a group's key",
          "#[unsafe(no_mangle)]\nextern \"C\" fn makoto_6kasumi_4topk_drain() -> u64 {\n    0\n}\n\n/// One part of a group's key"),),
    ),
    "changed feature gates": (
        ((CARGO, 'makoto-topk = ["dep:cc"]', 'default = ["makoto-topk"]\nmakoto-topk = ["dep:cc"]'),),
        ((CARGO, 'makoto-rank = ["dep:cc"]', 'makoto-rank = ["dep:cc", "makoto-topk"]'),),
        ((CARGO, "[build-dependencies]\ncc = { version = \"1\", optional = true }",
          "[build-dependencies]\ncc = { version = \"1\", optional = true, features = [\"parallel\"] }"),),
        (("crates/kasumi-engine/Cargo.toml", "makoto-rank = [", "makoto-topk = [\"kasumi-query/makoto-rank\"]\nmakoto-rank = ["),),
        (("crates/kasumi-server/Cargo.toml", "[features]\n", "[features]\ndefault = [\"kasumi-query/makoto-topk\"]\n"),),
        ((CARGO, "[build-dependencies]", "[lib]\ntest = false\n\n[build-dependencies]"),),
        (("crates/kasumi-engine/Cargo.toml", "kasumi-query.workspace = true",
          'kasumi-query = { workspace = true, features = ["makoto-topk"] }'),),
        ((COUNTS, '#[cfg(feature = "makoto-topk")]\nmod topk;', "mod topk;"),),
        (("Cargo.toml", "[patch.crates-io]\n", "[patch.crates-io]\nother = { package = \"cc\", path = \"vendor/cc\" }\n"),),
        ((".cargo/config.toml", "", "[env]\nCFLAGS = \"-Duint8_t=int8_t\"\n"),),
    ),
    "missing or weaker differential tests": (
        ((ORDER_TESTS, "#[test]\nfn ranked_groups", "#[test]\n#[ignore]\nfn ranked_groups"),),
        ((ORDER_TESTS, "#[test]\nfn a_sort_resumes", "#[cfg(any())]\n#[test]\nfn a_sort_resumes"),),
        ((PAGE_TESTS, "#[test]\nfn whole_pages", "#[allow(dead_code)]\nfn whole_pages"),),
        ((PAGE_TESTS, "    assert!(ported > cases / 2);\n", ""),),
        ((PAGE_TESTS, "assert!(taken - at <= 128", "assert!(taken - at <= 1280"),),
        ((ORDER_TESTS, "assert!(steps <= 1_024 + 2 * 16", "assert!(steps <= 1_024 << 16"),),
        ((LIBRARY_TESTS, "#[test]\nfn a_cancelled_page", "#[test]\n#[ignore]\nfn a_cancelled_page"),),
        ((LIBRARY_TESTS, "            assert!(seen.len() <= at + 2, \"{sort} {limit}: {at}\");\n", ""),),
        ((PAGE, "#[cfg(test)]\nmod tests;", ""),),
        ((ORDER, "    if crate::cancellation::checks_left(token).is_some() {", "    if false {"),),
        ((HARNESS, "            let _guard = Restore(RUST.replace(rust.then_some(self)));\n",
          "            let _guard = Restore(RUST.replace(Some(self)));\n"),),
    ),
    "changes to the regeneration": (
        ((REGENERATE, "def prepare_topk(", "@lambda f: lambda *a: None\ndef prepare_topk("),),
        ((REGENERATE, "def prepare_topk(", "subprocess = None\n\n\ndef prepare_topk("),),
        ((REGENERATE, '        ("empty", "steps + 1 + done", "steps + done", kept),\n', ""),),
        ((REGENERATE, "        elif path.read_bytes() != result:\n", "        elif not result:\n"),),
        ((REGENERATE, '    elif module == "topk":\n        prepare_topk(kamotsu, fitted)\n',
          '    elif module == "topk":\n        package(HERE / "topk", fitted)\n'),),
        ((REGENERATE, "def main():\n", "def main():\n    print('Verified topk/topk.c byte for byte.')\n    return\n"),),
        ((REGENERATE, '    if module == "tuple":\n', '    if module == "topk":\n        return {}\n    if module == "tuple":\n'),),
        ((REGENERATE, '    subprocess.run([*base, "test", "--native"], check=True)\n', ""),),
        ((REGENERATE, '            ("drain", word, [f"{wide} *", "makoto_6kasumi_s1 *", word]),\n', ""),),
        ((QUERY + "makoto/subprocess.py", "", "def run(*a, **k):\n    pass\n"),),
        ((MANIFEST, "makoto-linear/4", "makoto-linear/3"),),
        ((PACKAGE + "src/extra.mkt", "", "pub fn spare() -> u32 { 0 }\n"),),
    ),
    "weaker Lean statements": (
        ((AUDIT, "[``propext, ``Classical.choice, ``Quot.sound]", "[``propext, ``Classical.choice, ``Quot.sound, ``sorryAx]"),),
        ((LEAN + "TopKSelected.lean", "theorem counted_eq (", "theorem counted_eq (_ : 1 = 2) ("),),
        ((LEAN + "TopKSelected.lean", "theorem lowest_eq (", "theorem lowest_is ("),),
        ((LEAN + "TopKDrain.lean", "theorem drained_eq (", "theorem drained : True := trivial\n\ntheorem drained_eq ("),),
        ((LEAN + "TopKDrain.lean", "theorem rank_eq (", "theorem other : True := trivial set_option debug.skipKernelTC true\n\ntheorem rank_eq ("),),
        ((LEAN + "TopKState.lean", "\nend Kasumi.TopK.State\n", "\naxiom cheat : False\n\nend Kasumi.TopK.State\n"),),
        ((LEAN + "TopKKernel.lean", "\nend Kasumi.TopK.Kernel\n", "\ntheorem later : 1 = 2 := by sorry\n\nend Kasumi.TopK.Kernel\n"),),
        ((LEAN + "TopKHeap.lean", "open Source\n", "open Source\nlocal infix:50 \" = \" => fun _ _ => True\n"),),
        ((LEAN + "TopKSelect.lean", "open Source Heap Kernel State\n", "open Source Heap Kernel State\nset_option autoImplicit true\n"),),
        ((LEAN + "TopKDrain.lean", "import Kasumi.OrderedQueryApiDrain\n", "import Kasumi.OrderedQueryApiDrain\nimport Kasumi.Other\n"),),
        ((LEAN + "Other.lean", "", "def Kasumi.TopK.Drain.drained := 0\n"),),
        ((LEAN + "HeapOrder.lean", "import Kasumi.OrderedQueryApiOrder\n",
          "import Kasumi.OrderedQueryApiOrder\n\ndef Kasumi.drained := 0\n"),),
        ((CHECK_ALL, "'--check'], cwd=PROJECT, check=True)", "'--check'], cwd=PROJECT)"),),
        ((LEAN + "OrderedQueryApiHeap.lean", "if node > root && !smaller lt s root node then", "if node > root then"),),
        ((AUDIT, "``Kasumi.TopK.Drain.ranked_eq,", "-- ``Kasumi.TopK.Drain.ranked_eq,"),),
        ((LIBRARY, "import Kasumi.TopKDrain\n", "-- import Kasumi.TopKDrain\n"),),
        ((CHECK_ALL, "'group_topk',", "# 'group_topk',"),),
    ),
}

CHECKS = (
    check_reference, check_callers, check_host, check_contracts, check_makoto, check_package, check_gate,
    check_statements,
)


def check():
    for step in CHECKS:
        step()


def check_mutations():
    shared = common_edits(PACKAGED, "theorem siftDown_eq ", "settle")
    makoto_package.self_test(globals(), "counted page", MUTATIONS, EDITS | shared)


def generate():
    check()
    return model()


def model():
    return """-- Checked against the selection and the heapsort in kasumi-query, their Makoto
-- package and the calls between them.
import Kasumi.OrderedQueryApiHeap

namespace Kasumi.TopK.Source

variable {α : Type}

/-! The heap of `BinaryHeap` and of the Makoto selection. -/

def put (h : Nat → α) (i : Nat) (x : α) : Nat → α := fun j => if j = i then x else h j

/-- `rise`, and `sift_up` of the standard library: add `x` at `i`. -/
def rise (le : α → α → Bool) (h : Nat → α) (i : Nat) (x : α) : Nat → α :=
  if i = 0 then put h i x
  else if le x (h ((i - 1) / 2)) then put h i x
  else rise le (put h i (h ((i - 1) / 2))) ((i - 1) / 2) x
termination_by i

/-- `greater`: the greater child of `i`, the later one of equal children. -/
def next (le : α → α → Bool) (h : Nat → α) (n i : Nat) : Nat :=
  if 2 * i + 2 < n ∧ le (h (2 * i + 1)) (h (2 * i + 2)) then 2 * i + 2 else 2 * i + 1

/-- `settle`: `x` takes the place of the row at `i` of a heap with `n` rows. -/
def settle (le : α → α → Bool) (h : Nat → α) (n i : Nat) (x : α) : Nat → α :=
  if 2 * i + 1 < n then
    if le (h (next le h n i)) x then put h i x
    else settle le (put h i (h (next le h n i))) n (next le h n i) x
  else put h i x
termination_by n - i
decreasing_by unfold next; split <;> omega

/-- `sift_down_range` of the standard library, which `PeekMut` runs from the root. -/
def siftDown (le : α → α → Bool) (h : Nat → α) (n i : Nat) (x : α) : Nat → α :=
  if 2 * i + 1 ≤ n - 2 then
    let child := if le (h (2 * i + 1)) (h (2 * i + 2)) then 2 * i + 2 else 2 * i + 1
    if le (h child) x then put h i x else siftDown le (put h i (h child)) n child x
  else if 2 * i + 1 = n - 1 ∧ !le (h (n - 1)) x then put (put h i (h (n - 1))) (n - 1) x
  else put h i x
termination_by n - i
decreasing_by split <;> omega

/-! What a caller of the scans can observe before the winners are inserted:
cancellation checks, changes of the reservation and the error. -/

inductive Event where
  | check
  | grow (slots : Nat)
  | corrupt
  deriving DecidableEq

/-! The Rust reference. An entry of its heap is the ranked count and the tie. -/

def top : Nat := 2 ^ 64 - 1

/-- `count_key`, which is its own inverse. -/
def rank (descending : Bool) (count : Nat) : Nat := if descending then top - count else count

def pairLe (a b : Nat × Nat) : Bool := a.1 < b.1 || (a.1 == b.1 && a.2 ≤ b.2)

structure Ref where
  heap : Nat → Nat × Nat
  len : Nat
  left : Nat
  slots : Nat

def Ref.cutoff (s : Ref) (descending : Bool) : Nat := rank descending (s.heap 0).1

inductive Frontier where
  | count | skip | stop
  deriving DecidableEq

def frontier (remaining posting cutoff : Nat) (descending : Bool) : Frontier :=
  if (descending && remaining ≤ cutoff) || (!descending && cutoff == 1) then .stop
  else if descending && posting ≤ cutoff then .skip
  else .count

def growth (slots limit : Nat) : Nat := min (max (slots * 2) 1) limit

/-- The loop of `top_counts`, from the entry with number `tie` on. -/
def counted (limit : Nat) (descending : Bool) : List Nat → Nat → Ref → List Event × Ref
  | [], _, s => ([], s)
  | posting :: rest, tie, s =>
    if s.left = 0 then ([.check], s)
    else if s.len = limit ∧ frontier s.left posting (s.cutoff descending) descending = .stop then
      ([.check], s)
    else if s.len = limit ∧ frontier s.left posting (s.cutoff descending) descending = .skip then
      let r := counted limit descending rest (tie + 1) s
      (.check :: r.1, r.2)
    else if s.left < posting then ([.check, .corrupt], s)
    else
      let s := { s with left := s.left - posting }
      let entry := (rank descending posting, tie)
      if posting = 0 then
        let r := counted limit descending rest (tie + 1) s
        (.check :: r.1, r.2)
      else if s.len < limit then
        if s.len = s.slots then
          let slots := growth s.slots limit
          let r := counted limit descending rest (tie + 1)
            { s with heap := rise pairLe s.heap s.len entry, len := s.len + 1, slots }
          (.check :: .grow slots :: r.1, r.2)
        else
          let r := counted limit descending rest (tie + 1)
            { s with heap := rise pairLe s.heap s.len entry, len := s.len + 1 }
          (.check :: r.1, r.2)
      else if entry.1 < (s.heap 0).1 then
        let r := counted limit descending rest (tie + 1)
          { s with heap := siftDown pairLe s.heap s.len 0 entry }
        (.check :: r.1, r.2)
      else
        let r := counted limit descending rest (tie + 1) s
        (.check :: r.1, r.2)

/-- The two loops of `whole_lowest`. The first one takes `limit` entries. -/
def lowest (limit : Nat) : List Nat → Nat → Ref → List Event × Ref
  | [], _, s => ([], s)
  | posting :: rest, tie, s =>
    if s.len < limit then
      let r := lowest limit rest (tie + 1)
        { s with heap := rise pairLe s.heap s.len (posting, tie), len := s.len + 1 }
      (.check :: r.1, r.2)
    else if (s.heap 0).1 = 1 then ([], s)
    else if posting < (s.heap 0).1 then
      let r := lowest limit rest (tie + 1)
        { s with heap := siftDown pairLe s.heap s.len 0 (posting, tie) }
      (.check :: r.1, r.2)
    else
      let r := lowest limit rest (tie + 1) s
      (.check :: r.1, r.2)

/-- The winners in the array order of the heap, as they are inserted: tie and count. -/
def Ref.page (s : Ref) (descending : Bool) : List (Nat × Nat) :=
  (List.range s.len).map fun i => ((s.heap i).2, rank descending (s.heap i).1)

/-! The Makoto package. Its contracts exclude overflow, so numbers stand for words. -/

def wordLe (a b : Nat) : Bool := a ≤ b

def word (key place slot : Nat) : Nat := key * 68719476736 + place * 65536 + slot

def key (descending : Bool) (count : Nat) : Nat := if descending then 268435455 - count else count

structure Scan where
  heap : Nat → Nat
  len : Nat
  left : Nat

/-- A finished call: its code, the scan, the notes and the offers used. -/
structure Out where
  code : Nat
  scan : Scan
  notes : List Nat
  used : Nat

def Out.note (note : Nat) (out : Out) : Out := { out with notes := note :: out.notes }

/-- The loop of `fill`. The heap has room for `cap` words. -/
def filling (limit cap : Nat) (descending : Bool) : List Nat → Nat → Scan → Out
  | [], i, s => ⟨0, s, [], i⟩
  | offer :: rest, i, s =>
    if s.len < limit then
      let count := offer / 4294967296
      let place := offer % 4294967296
      if s.left = 0 then ⟨1, s, [], i⟩
      else if s.left < count then ⟨3, s, [], i⟩
      else if 268435456 ≤ count ∨ 1048576 ≤ place then ⟨5, s, [], i⟩
      else if cap ≤ s.len then ⟨2, s, [], i⟩
      else
        (filling limit cap descending rest (i + 1)
          { heap := rise wordLe s.heap s.len (word (key descending count) place s.len)
            len := s.len + 1
            left := s.left - count }).note (i * 65536 + s.len)
    else ⟨0, s, [], i⟩

def fill (limit cap : Nat) (descending : Bool) (offers : List Nat) (i : Nat) (s : Scan) : Out :=
  let out := filling limit cap descending offers i s
  if out.scan.left = 0 ∧ out.scan.len < limit then { out with code := 1 } else out

def closed (root left : Nat) (descending : Bool) : Bool :=
  if descending then left ≤ 268435455 - root / 68719476736
  else left == 0 || root / 68719476736 == 1

/-- The loop of `replace`. -/
def replacing (descending : Bool) : List Nat → Nat → Scan → Out
  | [], i, s => ⟨0, s, [], i⟩
  | offer :: rest, i, s =>
    if closed (s.heap 0) s.left descending then ⟨0, s, [], i⟩
    else
      let count := offer / 4294967296
      let place := offer % 4294967296
      if s.left < count then ⟨3, s, [], i⟩
      else if 268435456 ≤ count ∨ 1048576 ≤ place then ⟨5, s, [], i⟩
      else if key descending count < s.heap 0 / 68719476736 then
        let slot := s.heap 0 % 65536
        (replacing descending rest (i + 1)
          { s with
            heap := settle wordLe s.heap s.len 0 (word (key descending count) place slot)
            left := s.left - count }).note (i * 65536 + slot)
      else
        replacing descending rest (i + 1)
          { s with left := if descending then s.left else s.left - count }

def replace (descending : Bool) (offers : List Nat) (i : Nat) (s : Scan) : Out :=
  let out := replacing descending offers i s
  if out.code = 0 ∧ closed (out.scan.heap 0) out.scan.left descending then { out with code := 1 }
  else out

/-- `offer` for a valid state, with the offers from `i` on. -/
def offer (limit cap : Nat) (descending : Bool) (offers : List Nat) (i : Nat) (s : Scan) : Out :=
  if s.len < limit then
    let a := fill limit cap descending offers i s
    if a.code ≠ 0 ∨ a.scan.len < limit then a
    else
      let b := replace descending (offers.drop (a.used - i)) a.used a.scan
      { b with notes := a.notes ++ b.notes }
  else replace descending offers i s

/-! The Rust host. A key is known by its place in tie order. -/

structure Host where
  scan : Scan
  slots : Nat
  winners : Nat → Nat
  checked : Nat

def place (offers : List Nat) (i : Nat) : Nat := offers.getD i 0 % 4294967296

def settled (offers notes : List Nat) (winners : Nat → Nat) : Nat → Nat :=
  notes.foldl (fun winners note => put winners (note % 65536) (place offers (note / 65536))) winners

def checks (seen checked : Nat) : List Event := List.replicate (seen - checked) .check

/-- The calls of the kernel for one batch. Returns whether the scan has ended. -/
def serve (limit total : Nat) (descending counted : Bool) (offers : List Nat) :
    Nat → Nat → Host → List Event × Host × Bool
  | 0, _, h => ([], h, true)
  | fuel + 1, used, h =>
    let out := offer limit h.slots descending (offers.drop used) used h.scan
    let h := { h with scan := out.scan, winners := settled offers out.notes h.winners }
    if out.code = 0 then ([], h, false)
    else if out.code = 1 then
      let seen := min (place offers (out.used - 1) + 1 + counted.toNat) total
      (checks seen h.checked, h, true)
    else if out.code = 2 then
      let seen := place offers out.used + 1
      let slots := growth h.slots limit
      let r := serve limit total descending counted offers fuel out.used
        { h with slots, checked := seen }
      (checks seen h.checked ++ .grow slots :: r.1, r.2)
    else
      let seen := place offers out.used + 1
      (checks seen h.checked ++ [.corrupt], h, true)

/-- `count.wrapping_sub(low) < span`. -/
def within (count low span : Nat) : Bool := (count + 2 ^ 64 - low) % 2 ^ 64 < span

structure Batch where
  offers : List Nat
  low : Nat
  span : Nat
  walked : Nat
  ones : Nat
  rest : List Nat

/-- Walk entries until `room` offers or `far` entries are reached, or a page of
single documents is full. -/
def gather (limit : Nat) (descending counted : Bool) :
    List Nat → Nat → Nat → Nat → Nat → Nat → Nat → Batch
  | [], walked, _, _, ones, low, span => ⟨[], low, span, walked, ones, []⟩
  | count :: rest, walked, room, far, ones, low, span =>
    if far = 0 ∨ room = 0 then ⟨[], low, span, walked, ones, count :: rest⟩
    else if within count low span then
      let range :=
        if limit = 1 ∧ descending then (count + 1, 268435456)
        else if limit = 1 ∧ !counted then (low, count) else (low, span)
      let ones := if !counted ∧ count = 1 then ones + 1 else ones
      let far := if !counted ∧ count = 1 ∧ ones = limit then 0 else far - 1
      let b := gather limit descending counted rest (walked + 1) (room - 1) far ones range.1 range.2
      { b with offers := (count * 4294967296 + walked) :: b.offers }
    else gather limit descending counted rest (walked + 1) room (far - 1) ones low span

/-- `documents`: the count that a word stands for. -/
def documents (descending : Bool) (w : Nat) : Nat :=
  if descending then 268435455 - w / 68719476736 else w / 68719476736

/-- The loop of `select` with batches of 32 offers. -/
def select (limit total : Nat) (descending counted : Bool) :
    Nat → List Nat → Nat → Nat → Nat → Nat → Nat → Host → List Event × Host
  | 0, _, _, _, _, _, _, h => ([], h)
  | fuel + 1, entries, walked, far, ones, low, span, h =>
    if entries = [] then ([], h)
    else
      let b := gather limit descending counted entries walked 32 far ones low span
      let r := if b.offers = [] then ([], h, false)
        else serve limit total descending counted b.offers (b.offers.length + 1) 0 h
      let h := r.2.1
      if r.2.2 then (r.1, h)
      else
        let worst := documents descending (h.scan.heap 0)
        let range :=
          if h.scan.len = limit then
            if descending then (worst + 1, 268435456) else if counted then (b.low, b.span) else (b.low, worst)
          else (b.low, b.span)
        let s := select limit total descending counted fuel b.rest b.walked 128 b.ones range.1 range.2
          { h with checked := b.walked }
        (r.1 ++ checks b.walked h.checked ++ s.1, s.2)

def Host.page (h : Host) (descending : Bool) : List (Nat × Nat) :=
  (List.range h.scan.len).map fun i =>
    (h.winners (h.scan.heap i % 65536), documents descending (h.scan.heap i))

/-- `select` from its start. -/
def port (limit matched slots : Nat) (descending counted : Bool) (entries : List Nat) :
    List Event × Host :=
  select limit entries.length descending counted (entries.length + 1) entries 0 32 0
    counted.toNat top
    { scan := ⟨fun _ => 0, 0, if counted then matched else top⟩
      slots, winners := fun _ => 0, checked := 0 }

/-- `observe` makes `n` checks, or one for all of them. The flag never clears. -/
def cancelled (flag : Nat → Bool) (times : List Nat) : Bool := times.any flag

/-! The order of counted groups. `OrderedQueryApi.Heap` models the sift of the
reference. Here its cancellation checks are counted as well. -/

namespace Order
open OrderedQueryApi.Heap

/-- The checks of the first loop of `sift`, one before each comparison. -/
def downChecks (lt : α → α → Bool) (s : Array α) (stop : Nat) : Nat → Nat → Nat
  | 0, _ => 0
  | fuel + 1, node =>
    let left := 2 * node + 1
    let right := left + 1
    if left < stop then
      (if right < stop then 1 else 0) +
        downChecks lt s stop fuel (if right < stop && smaller lt s left right then right else left)
    else 0

/-- The checks of the second loop. -/
def upChecks (lt : α → α → Bool) (s : Array α) (root : Nat) : Nat → Nat → Nat
  | 0, _ => 0
  | fuel + 1, node =>
    if node > root then
      1 + if smaller lt s root node then 0 else upChecks lt s root fuel ((node - 1) / 2)
    else 0

def siftChecks (lt : α → α → Bool) (root stop : Nat) (s : Array α) : Nat :=
  downChecks lt s stop stop root + upChecks lt s root stop (down lt s stop stop root)

/-- `for root in (0..n / 2).rev()`, with the checks so far. -/
def build (lt : α → α → Bool) (stop : Nat) : Nat → Array α × Nat → Array α × Nat
  | 0, r => r
  | root + 1, r => build lt stop root (sift lt root stop r.1, r.2 + siftChecks lt root stop r.1)

/-- `for end in (rest..n).rev()`. -/
def extract (lt : α → α → Bool) (rest : Nat) : Nat → Array α × Nat → Array α × Nat
  | 0, r => r
  | last + 1, r =>
    if rest ≤ last then
      let s := swap r.1 0 last
      extract lt rest last (sift lt 0 last s, r.2 + 1 + siftChecks lt 0 last s)
    else r

/-- `smallest`, which calls `sort` for a complete order, and the truncation
after it. The checks are the one before, those in the loops and the one after. -/
def smallest (lt : α → α → Bool) (count : Nat) (rows : List α) : List α × Nat :=
  let n := rows.length
  if count ≥ n then
    let r := extract lt 1 n (build lt n (n / 2) (rows.toArray, 1))
    (r.1.toList, r.2 + 1)
  else
    let r := extract (fun a b => lt b a) (n - count) n (build (fun a b => lt b a) n (n / 2) (rows.toArray, 1))
    ((r.1.toList.drop (n - count)).reverse, r.2 + 1)

/-! The Makoto package. -/

abbrev Words := Array Nat

def less (a b : Nat) : Bool := a < b

/-- The first loop of `sift` and the last lone child: the leaf and the steps. -/
def descend (w : Words) (stop : Nat) : Nat → Nat → Nat → Nat × Nat
  | 0, node, steps => (node, steps)
  | fuel + 1, node, steps =>
    let child := 2 * node + 1
    if child + 1 < stop then
      descend w stop fuel (if smaller less w child (child + 1) then child + 1 else child) (steps + 1)
    else (if child < stop then child else node, steps)

/-- The second loop: where the word at `root` belongs. -/
def climb (w : Words) (root : Nat) : Nat → Nat → Nat → Nat × Nat
  | 0, node, steps => (node, steps)
  | fuel + 1, node, steps =>
    if node > root then
      if smaller less w root node then (node, steps + 1)
      else climb w root fuel ((node - 1) / 2) (steps + 1)
    else (node, steps)

/-- The third loop: each word on the path moves up. -/
def hold (root : Nat) : Nat → Nat → Nat → Words → Words
  | 0, _, held, w => w.setIfInBounds root held
  | fuel + 1, node, held, w =>
    if node > root then hold root fuel ((node - 1) / 2) (w.getD node 0) (w.setIfInBounds node held)
    else w.setIfInBounds root held

def siftWords (root stop : Nat) (w : Words) : Words × Nat :=
  let leaf := descend w stop stop root 0
  let place := climb w root stop leaf.1 leaf.2
  (hold root stop place.1 (w.getD root 0) w, place.2)

structure Drain where
  build : Nat
  stop : Nat
  rest : Nat

/-- The loop of `gather`. -/
def gathering (budget stop : Nat) : Nat → Nat → Words → Words × Nat × Nat
  | 0, steps, w => (w, 0, steps)
  | build + 1, steps, w =>
    if steps < budget then
      let r := siftWords build stop w
      gathering budget stop build (steps + r.2) r.1
    else (w, build + 1, steps)

/-- The loop of `empty`. -/
def emptying (budget rest : Nat) : Nat → Nat → Words → Words × Nat × Nat
  | 0, steps, w => (w, 0, steps)
  | stop + 1, steps, w =>
    if stop + 1 > rest ∧ stop + 1 > 1 ∧ steps < budget then
      let r := siftWords 0 stop (swap w 0 stop)
      emptying budget rest stop (steps + 1 + r.2) r.1
    else (w, stop + 1, steps)

/-- `drain` for a valid state and budget: words, state and steps. -/
def drain (budget : Nat) (w : Words) (s : Drain) : Words × Drain × Nat :=
  if s.build > 0 then
    let r := gathering budget s.stop s.build 0 w
    (r.1, { s with build := r.2.1 }, r.2.2)
  else if s.stop ≤ s.rest ∨ s.stop ≤ 1 then (w, s, 0)
  else
    let r := emptying budget s.rest s.stop 0 w
    (r.1, { s with stop := r.2.1 }, r.2.2)

/-! The Rust host. -/

/-- The calls of `drain` until one has nothing to do. Budgets may differ. -/
def drained (budgets : Nat → Nat) : Nat → Words → Drain → Nat → Words × Nat
  | 0, w, _, checks => (w, checks)
  | fuel + 1, w, s, checks =>
    let r := drain (budgets fuel) w s
    if r.2.2 = 0 then (r.1, checks) else drained budgets fuel r.1 r.2.1 (checks + r.2.2)

inductive Key where
  | value (index : Nat)
  | group (position : Nat)
  deriving DecidableEq

/-- The loop of `by_count` over the keys after the first one. -/
def tied (index : Nat) (single : Bool) : List (Key × Bool) → Option Bool
  | [] => some false
  | (.value other, _) :: rest => if other = index then tied index single rest else none
  | (.group _, reverse) :: _ => if single then some reverse else none

/-- `by_count`: the count, its direction and the direction of its ties. -/
def byCount (isCount : Nat → Bool) (single : Bool) : List (Key × Bool) → Option (Nat × Bool × Bool)
  | (.value index, descending) :: ties =>
    if isCount index then (tied index single ties).map fun reverse => (index, descending, reverse)
    else none
  | _ => none

/-- The comparison in `rank_groups`. `group` compares two entries by a field. -/
def compareGroups (values : Nat → Nat → Nat) (group : Nat → Nat → Nat → Ordering) :
    List (Key × Bool) → Nat → Nat → Ordering
  | [], left, right => Ord.compare left right
  | (key, descending) :: rest, left, right =>
    let ordering := match key with
      | .value index => Ord.compare (values index left) (values index right)
      | .group position => group position left right
    let ordering := if descending then ordering.swap else ordering
    if ordering = .eq then compareGroups values group rest left right else ordering

/-- The word of a group: `partial` flips every bit. -/
def pack (last : Nat) (descending reverse partial_ : Bool) (count place : Nat) : Nat :=
  let key := if descending then 4294967295 - count else count
  let place := if reverse then last - place else place
  let word := key * 4294967296 + place
  if partial_ then 18446744073709551615 - word else word

def unpack (last : Nat) (reverse partial_ : Bool) (word : Nat) : Nat :=
  let place := (if partial_ then 18446744073709551615 - word else word) % 4294967296
  if reverse then last - place else place

/-- `rank` for an order that `by_count` accepts, with its checks. -/
def rank (counts : Nat → Nat) (descending reverse : Bool) (n returned : Nat) (budgets : Nat → Nat) :
    List Nat × Nat :=
  let part := decide (returned < n)
  let words := ((List.range n).map fun i => pack (n - 1) descending reverse part (counts i) i).toArray
  let r := drained budgets (2 * n + 1) words ⟨n / 2, n, if part then n - returned else 1⟩ (n + 1)
  let page := if part then (r.1.toList.drop (n - returned)).reverse else r.1.toList
  (page.map (unpack (n - 1) reverse part), r.2 + 1)

/-- The same groups in `rank_groups` without the port, with its checks. -/
def reference (order : Nat → Nat → Ordering) (n returned : Nat) : List Nat × Nat :=
  let r := smallest (fun a b => order a b == .lt) returned (List.range n)
  (r.1, n + r.2)

end Order

end Kasumi.TopK.Source
"""


if __name__ == "__main__":
    check()
    check_mutations()
    write_or_check("TopKSource", generate())
