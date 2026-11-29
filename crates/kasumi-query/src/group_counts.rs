//! Grouped counts answered from one field's postings.
//!
//! An aggregate query whose aggregates are all `{"count": "*"}` and whose one
//! `group_by` field has a declared index needs only, for each value of that
//! field, how many candidates hold it. A scalar field's postings partition the
//! collection: every document is in exactly one of them, absent and null
//! values included (they have their own `Missing` and `Null` postings). So a
//! value's group counts `|candidates ∩ posting(value)|`, and no document is
//! read. Array fields cannot be group keys, and several group fields would
//! need joint intersections rather than one posting per value, so both keep
//! reading documents.
//!
//! When the candidates are the collection's whole ID set, a posting counts by
//! its length. Under a selective filter, a small dictionary can classify each
//! candidate by probing the postings in turn. For larger candidate sets, a
//! temporary hash set makes scanning the disjoint postings linear in their
//! total length. The planner weighs those costs against reading the matching
//! documents and intersecting each posting individually. An individual
//! intersection uses the cheaper of probing either set or merging them in order.
//!
//! A group-ordered limit walks the dictionary up to its last returned group.
//! A count-ordered limit can scan in tie order and retain only the best
//! counts when the dictionary or candidate cardinality proves the group
//! budget will hold. Both paths honor the result-byte and memory budgets.
//! A candidate whose body this source could not read is counted by its
//! indexed value, as ungrouped counts already are. The engine's ordinary and snapshot
//! reads still hydrate a query's archived candidates from cold history before
//! it runs, so an unavailable archive fails these counts as it fails others.
use crate::groups::{Directed, GroupOrder, GroupSort};
use crate::scalar::{Scalar, exhausted};
use crate::structured::{FieldIndex, IdSet, Posting, Structured};
use crate::workspace;
use crate::{Accumulator, GroupAdmission, QueryCancellation, QueryMemory, QueryWorkspace};
use kasumi_types::{
    AggregateFunction, Aggregation, ErrorCode, Limits, QueryRequest, Result, ScalarType,
};
use std::collections::{BTreeMap, BinaryHeap, HashSet};

mod classify;
mod runs;
pub(super) use runs::collect_runs;

/// Steps a document read costs beyond finding it among `U` documents:
/// lending and checking the record, extracting and copying the group key,
/// and finding its group, in units of one ID comparison. On the in-memory
/// source, the cheapest one, a read took 0.8-1.5 µs against 9-30 ns per
/// posting step, 20 to 140 steps beyond the lookup (release build, 50,000
/// documents, 2026-11-28). The low end keeps postings to the queries where
/// they clearly win; stored documents only cost more.
const DOCUMENT_STEPS: usize = 32;

/// How one posting is intersected with the candidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Intersect {
    /// Look up each posting ID among the candidates.
    Posting,
    /// Look up each candidate in the posting.
    Candidates,
    /// Walk both in ID order.
    Merge,
}

/// The cheapest intersection of a posting of `p` IDs with `n` candidates and
/// its cost in ID comparisons. Ties prefer the order listed.
pub(crate) fn intersect(p: usize, n: usize) -> (Intersect, usize) {
    let options = [
        (Intersect::Posting, p.saturating_mul(bits(n))),
        (Intersect::Candidates, n.saturating_mul(bits(p))),
        (Intersect::Merge, p.saturating_add(n)),
    ];
    let mut best = options[0];
    for option in options {
        if option.1 < best.1 {
            best = option;
        }
    }
    best
}

/// Comparisons to find one ID among `n`: `ceil(log2(n + 1))`.
fn bits(n: usize) -> usize {
    (usize::BITS - n.leading_zeros()) as usize
}

/// What reading every one of `n` candidates among `universe` documents costs.
pub(crate) fn document_cost(n: usize, universe: usize) -> usize {
    n.saturating_mul(bits(universe).saturating_add(DOCUMENT_STEPS))
}

/// The postings that answer a grouped count, and how to intersect them.
pub(crate) struct PostingCounts<'a> {
    field: &'a FieldIndex,
    /// The candidates are the collection's whole ID set.
    whole: bool,
    filtered: Filtered<'a>,
    /// Under test, one intersection for every posting.
    #[cfg(test)]
    forced: Option<Intersect>,
}

enum Filtered<'a> {
    Ordered,
    ByValue([usize; classify::MAX_VALUES]),
    Hashed { ids: HashSet<&'a str>, bytes: u64 },
}

/// Borrow the selected IDs once for repeated probes across disjoint postings.
/// The standard hash table uses power-of-two buckets at up to 7/8 load. Allow
/// two buckets per ID before rounding, a control byte per bucket and alignment.
fn hash_candidates<'a, W: QueryWorkspace>(
    candidates: &'a IdSet,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<Filtered<'a>>> {
    let Some(buckets) = candidates
        .len()
        .checked_mul(2)
        .and_then(usize::checked_next_power_of_two)
    else {
        return Ok(None);
    };
    let bytes = crate::allocation::vec_bytes::<(&str, u8)>(buckets.max(8))?;
    let iterator = workspace::imbl_iterator_bytes()?;
    if let Err(error) = memory.reserve(crate::allocation::add(bytes, iterator)?) {
        cancellation.check()?;
        return if error.code == ErrorCode::ResourceExhausted {
            Ok(None)
        } else {
            Err(error)
        };
    }
    let mut ids = HashSet::with_capacity(candidates.len());
    for id in candidates {
        cancellation.check()?;
        ids.insert(id.as_ref());
    }
    memory.release(iterator)?;
    Ok(Some(Filtered::Hashed { ids, bytes }))
}

/// Under test, a plan chosen regardless of cost.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Force {
    /// Read every candidate.
    Documents,
    /// Count postings, each as the planner would.
    Postings,
    /// Count postings, every one with this intersection.
    With(Intersect),
}

#[cfg(test)]
thread_local! {
    /// The plan of eligible queries on this thread, when set.
    pub(crate) static FORCE: std::cell::Cell<Option<Force>> = const { std::cell::Cell::new(None) };
}

pub(super) fn count_field<'a>(
    structured: &'a Structured,
    request: &QueryRequest,
) -> Option<&'a FieldIndex> {
    let [path] = request.group_by.as_slice() else {
        return None;
    };
    if !request.aggregate.values().all(|aggregate| {
        aggregate.function == AggregateFunction::Count && aggregate.field.is_none()
    }) {
        return None;
    }
    let field = structured.fields.get(path)?;
    // Array postings overlap: one document is in one posting per element.
    (!matches!(
        field.kind,
        ScalarType::StringArray | ScalarType::NumberArray
    ))
    .then_some(field)
}

/// Postings answer a single-field grouped row count when intersecting them
/// costs less than reading the candidates. `None` keeps the document path.
pub(crate) fn plan<'a, W: QueryWorkspace>(
    structured: &'a Structured,
    request: &QueryRequest,
    candidates: &'a IdSet,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<PostingCounts<'a>>> {
    let Some(field) = count_field(structured, request) else {
        return Ok(None);
    };
    // Every value has a document, so a projection without the collection's
    // IDs (a seek worker's) cannot count postings by their length.
    let whole = candidates.ptr_eq(&structured.ids) && field.entries.len() <= structured.ids.len();
    let counts = PostingCounts {
        field,
        whole,
        filtered: Filtered::Ordered,
        #[cfg(test)]
        forced: None,
    };
    #[cfg(test)]
    match FORCE.get() {
        Some(Force::Documents) => return Ok(None),
        Some(Force::Postings) => return Ok(Some(counts)),
        Some(Force::With(strategy)) => {
            return Ok(Some(PostingCounts {
                whole: false,
                forced: Some(strategy),
                ..counts
            }));
        }
        None => {}
    }
    if whole {
        // Each posting counts by its length, and the collection has at
        // least one document per value: never more than a document read each.
        return Ok(Some(counts));
    }
    let n = candidates.len();
    if n == 0 {
        // No document is read either way.
        return Ok(None);
    }
    let universe = structured.ids.len();
    let budget = document_cost(n, universe);
    let values = field.entries.len();
    // The postings hold `universe` IDs in all, so probing every one of them
    // or merging every posting bounds the cost from above.
    let upper = values.saturating_add(
        universe
            .saturating_mul(bits(n))
            .min(universe.saturating_add(values.saturating_mul(n))),
    );
    // Each nonempty posting costs at least bits(n), even a singleton. When
    // the bounds straddle the decision, inspect posting lengths up to the
    // cutoff. Skew can make ordered intersections much cheaper than the upper
    // bound for equally sized postings suggests.
    let lower = values.saturating_add(values.saturating_mul(bits(n)).max(n.min(universe)));
    let ordered_within = |cutoff: usize, memory: &mut QueryMemory<W>| -> Result<bool> {
        if lower > cutoff {
            return Ok(false);
        }
        if upper <= cutoff {
            return Ok(true);
        }
        let iterator = workspace::imbl_iterator_bytes()?;
        memory.reserve(iterator)?;
        let mut cost = values;
        for posting in field.entries.values() {
            cancellation.check()?;
            cost = cost.saturating_add(intersect(posting.len(), n).1);
            if cost > cutoff {
                break;
            }
        }
        memory.release(iterator)?;
        Ok(cost <= cutoff)
    };
    // A limit in dictionary order may finish in its first postings, before
    // constructing a membership table or classifying all IDs could pay off.
    let ranks_counts = request.limit.is_none()
        || request
            .sort
            .first()
            .is_some_and(|key| key.field.starts_with("/values/"));
    if ranks_counts && n <= universe / 2 {
        if classify::cost(values, n, universe).is_some_and(|cost| cost <= budget && cost < upper) {
            let iterator = workspace::imbl_iterator_bytes()?;
            memory.reserve(iterator)?;
            let bins = classify::counts(field, candidates, cancellation)?;
            memory.release(iterator)?;
            return Ok(Some(PostingCounts {
                filtered: Filtered::ByValue(bins),
                ..counts
            }));
        }
        // A scalar dictionary contains U IDs altogether. Charge four comparison
        // steps per hash insertion or probe, including touching the ID bytes.
        let hash_cost = values.saturating_add(n.saturating_add(universe).saturating_mul(4));
        if hash_cost <= budget {
            if ordered_within(hash_cost, memory)? {
                return Ok(Some(counts));
            }
            if let Some(filtered) = hash_candidates(candidates, cancellation, memory)? {
                return Ok(Some(PostingCounts { filtered, ..counts }));
            }
        }
    }
    Ok(ordered_within(budget, memory)?.then_some(counts))
}

type Groups = BTreeMap<Vec<Directed>, Vec<Accumulator>>;

/// Forward only the growth of a trial's peak. A workspace capacity denial
/// permits a cheaper retry; the query's own group and result limits do not.
struct HashWorkspace<'a, W: QueryWorkspace> {
    outer: &'a mut QueryMemory<W>,
    peak: u64,
    refused: bool,
}

impl<W: QueryWorkspace> QueryWorkspace for HashWorkspace<'_, W> {
    fn ensure_peak(&mut self, total: u64) -> Result<()> {
        self.outer.reserve(total - self.peak).inspect_err(|error| {
            self.refused = error.code == ErrorCode::ResourceExhausted;
        })?;
        self.peak = total;
        Ok(())
    }
}

impl PostingCounts<'_> {
    /// Collect the groups needed for the response, each count set to the
    /// cardinality of the intersection with its posting.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect<W: QueryWorkspace>(
        mut self,
        mut admission: GroupAdmission,
        order: &GroupOrder,
        aggregates: &[&Aggregation],
        candidates: &IdSet,
        limits: &Limits,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> Result<Groups> {
        if let Filtered::Hashed { bytes, .. } = self.filtered {
            let returned = admission.returned;
            let trial = memory.scope(|outer| {
                let mut inner = QueryMemory::empty(HashWorkspace {
                    outer,
                    peak: 0,
                    refused: false,
                });
                match self.collect_groups(
                    &mut admission,
                    order,
                    aggregates,
                    candidates,
                    limits,
                    cancellation,
                    &mut inner,
                ) {
                    Ok(groups) => Ok((Some(groups), inner.live_bytes())),
                    Err(_) if inner.workspace().refused => {
                        cancellation.check()?;
                        Ok((None, 0))
                    }
                    Err(error) => Err(error),
                }
            });
            // The trial owns its partial groups and heap. Its scope keeps only
            // a successful result's keys, so a retry starts with neither.
            self.filtered = Filtered::Ordered;
            memory.release(bytes)?;
            if let Some(groups) = trial? {
                return Ok(groups);
            }
            admission.returned = returned;
        }
        self.collect_groups(
            &mut admission,
            order,
            aggregates,
            candidates,
            limits,
            cancellation,
            memory,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_groups<W: QueryWorkspace>(
        &self,
        admission: &mut GroupAdmission,
        order: &GroupOrder,
        aggregates: &[&Aggregation],
        candidates: &IdSet,
        limits: &Limits,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> Result<Groups> {
        // The dictionary alone for precomputed counts, plus a posting for
        // hash probes, or both posting and candidates for an ordered merge.
        let iterators = match self.filtered {
            Filtered::ByValue(_) => 1,
            Filtered::Hashed { .. } => 2,
            Filtered::Ordered => 3,
        };
        let iterator_bytes = workspace::product(workspace::imbl_iterator_bytes()?, iterators)?;
        memory.reserve(iterator_bytes)?;
        let mut groups = Groups::new();
        let mut fill = Fill {
            counts: self,
            groups: &mut groups,
            admission,
            descending: order.layout[0].1,
            aggregates,
            candidates,
            limits,
            cancellation,
            memory,
        };
        fill.collect(order, iterator_bytes)?;
        Ok(groups)
    }

    /// The candidates in `posting`.
    fn count(
        &self,
        ordinal: usize,
        posting: &Posting,
        candidates: &IdSet,
        cancellation: &QueryCancellation,
    ) -> Result<usize> {
        if let Filtered::ByValue(bins) = &self.filtered {
            return Ok(bins[ordinal]);
        }
        if let Filtered::Hashed { ids, .. } = &self.filtered {
            if matches!(posting, Posting::Many(posted) if posted.ptr_eq(candidates)) {
                return Ok(candidates.len());
            }
            let mut count = 0;
            for id in posting {
                cancellation.check()?;
                count += usize::from(ids.contains(id.as_ref()));
            }
            return Ok(count);
        }
        self.ordered_count(posting, candidates, cancellation)
    }

    fn ordered_count(
        &self,
        posting: &Posting,
        candidates: &IdSet,
        cancellation: &QueryCancellation,
    ) -> Result<usize> {
        let ids = match posting {
            Posting::One(id) => return Ok(usize::from(self.whole || candidates.contains(id))),
            Posting::Many(ids) => ids,
        };
        if self.whole || ids.ptr_eq(candidates) {
            return Ok(ids.len());
        }
        let strategy = intersect(ids.len(), candidates.len()).0;
        #[cfg(test)]
        let strategy = self.forced.unwrap_or(strategy);
        let mut count = 0usize;
        match strategy {
            Intersect::Posting => {
                for id in ids {
                    cancellation.check()?;
                    count += usize::from(candidates.contains(id));
                }
            }
            Intersect::Candidates => {
                for id in candidates {
                    cancellation.check()?;
                    count += usize::from(ids.contains(id));
                }
            }
            Intersect::Merge => {
                let (mut left, mut right) = (ids.iter(), candidates.iter());
                let (mut a, mut b) = (left.next(), right.next());
                while let (Some(x), Some(y)) = (a, b) {
                    cancellation.check()?;
                    match x.cmp(y) {
                        std::cmp::Ordering::Less => a = left.next(),
                        std::cmp::Ordering::Greater => b = right.next(),
                        std::cmp::Ordering::Equal => {
                            count += 1;
                            a = left.next();
                            b = right.next();
                        }
                    }
                }
            }
        }
        Ok(count)
    }
}

/// One pass over the values of a group field, in map order.
struct Fill<'f, 'a, W: QueryWorkspace> {
    counts: &'f PostingCounts<'a>,
    groups: &'f mut BTreeMap<Vec<Directed>, Vec<Accumulator>>,
    admission: &'f mut GroupAdmission,
    descending: bool,
    aggregates: &'f [&'f Aggregation],
    candidates: &'f IdSet,
    limits: &'f Limits,
    cancellation: &'f QueryCancellation,
    memory: &'f mut QueryMemory<W>,
}

impl<W: QueryWorkspace> Fill<'_, '_, W> {
    fn collect(&mut self, order: &GroupOrder, iterator_bytes: u64) -> Result<()> {
        let entries = self.counts.field.entries.iter().enumerate();
        // Disjoint postings yield at most one group per value and per candidate.
        // Only prune once this proves that every matching group fits the budget.
        let possible = self.counts.field.entries.len().min(self.candidates.len());
        if let (Some(limit), Some(&(GroupSort::Value(_), descending))) =
            (order.limit, order.keys.first())
            && limit < possible
            && possible <= self.limits.max_query_groups
        {
            // All aggregate aliases count the same rows. The first group sort
            // breaks count ties; without one the smaller group key wins.
            let reverse_ties = order.keys.iter().find_map(|(key, desc)| match key {
                GroupSort::Group(_) => Some(*desc),
                GroupSort::Value(_) => None,
            });
            if reverse_ties == Some(true) {
                return self.top_counts(entries.rev(), limit, descending, iterator_bytes);
            }
            return self.top_counts(entries, limit, descending, iterator_bytes);
        }
        if self.descending {
            self.scan(entries.rev())?;
        } else {
            self.scan(entries)?;
        }
        self.memory.release(iterator_bytes)
    }

    fn scan<'e>(
        &mut self,
        entries: impl Iterator<Item = (usize, (&'e Scalar, &'e Posting))>,
    ) -> Result<()> {
        for (ordinal, (value, posting)) in entries {
            self.cancellation.check()?;
            // In map order every later group ranks after a full map's
            // groups, which admission would turn away.
            if self.admission.full(self.groups) {
                break;
            }
            let count = self
                .counts
                .count(ordinal, posting, self.candidates, self.cancellation)?;
            if count > 0 {
                self.insert(value, count)?;
            }
        }
        Ok(())
    }

    /// Scan in tie order so later groups must strictly beat the cutoff count.
    /// The heap borrows its keys; only the winners need owned group entries.
    fn top_counts<'e>(
        &mut self,
        entries: impl Iterator<Item = (usize, (&'e Scalar, &'e Posting))>,
        limit: usize,
        descending: bool,
        iterator_bytes: u64,
    ) -> Result<()> {
        // Smaller ranks win. Complement reverses count order and is its own
        // inverse. The unique scan ordinal breaks ties without comparing keys.
        let rank = |count: usize| if descending { !count } else { count };
        type Entry<'a> = (usize, usize, &'a Scalar);
        let mut winners: BinaryHeap<Entry> = BinaryHeap::new();
        let (mut slots, mut bytes) = (0usize, 0);
        let mut remaining = self.candidates.len();
        for (tie, (ordinal, (value, posting))) in entries.enumerate() {
            self.cancellation.check()?;
            if remaining == 0 {
                break;
            }
            if winners.len() == limit {
                let cutoff = rank(winners.peek().expect("positive group limit").0);
                // Disjointness bounds every unseen count by the number of
                // candidates still unaccounted for. Nonempty groups count >= 1.
                if (descending && remaining <= cutoff) || (!descending && cutoff == 1) {
                    break;
                }
                // |posting ∩ candidates| <= |posting| even before intersection.
                if descending && posting.len() <= cutoff {
                    continue;
                }
            }
            let count = self
                .counts
                .count(ordinal, posting, self.candidates, self.cancellation)?;
            remaining -= count;
            if count == 0 {
                continue;
            }
            let entry = (rank(count), tie, value);
            if winners.len() < limit {
                // A selective filter may match far fewer groups than the
                // limit. Grow only for actual winners and admit reallocations.
                if winners.len() == slots {
                    let next = slots.saturating_mul(2).max(1).min(limit);
                    let next_bytes = crate::allocation::vec_bytes::<Entry>(next)?;
                    self.memory.reserve(next_bytes)?;
                    winners.reserve_exact(next - slots);
                    self.memory.release(bytes)?;
                    (slots, bytes) = (next, next_bytes);
                }
                winners.push(entry);
            } else if let Some(mut worst) = winners.peek_mut()
                && entry.0 < worst.0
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
    }

    fn insert(&mut self, value: &Scalar, count: usize) -> Result<()> {
        let count = u64::try_from(count).map_err(|_| exhausted("count overflow"))?;
        let key = vec![Directed {
            value: value.clone(),
            descending: self.descending,
        }];
        if let Some(values) =
            self.admission
                .admit(self.groups, key, self.aggregates, self.limits, self.memory)?
        {
            values.fill(Accumulator::Count(count));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
