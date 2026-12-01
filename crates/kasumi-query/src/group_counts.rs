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
use crate::scalar::{Scalar, exhausted, scalar};
use crate::structured::{FieldIndex, IdSet, Posting, Structured};
use crate::workspace;
use crate::{Accumulator, GroupAdmission, QueryCancellation, QueryMemory, QueryWorkspace};
use kasumi_types::{
    AggregateFunction, Aggregation, ErrorCode, Limits, QueryRequest, Result, ScalarType,
};
use std::collections::{BTreeMap, BinaryHeap, HashSet};

mod classify;
pub(super) const MAX_CLASSIFIED_VALUES: usize = classify::MAX_VALUES;
mod packed;
use packed::PackedSet;
mod runs;
pub(super) use runs::{OrderedRunIds, collect_runs};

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

/// Visit matching owners drawn from the left set, in document order. The
/// caller admits both tree cursors before starting the merge.
pub(crate) fn visit_intersection(
    left: &IdSet,
    right: &IdSet,
    cancellation: &QueryCancellation,
    mut visit: impl FnMut(&std::sync::Arc<str>) -> Result<()>,
) -> Result<()> {
    let (mut left, mut right) = (left.iter(), right.iter());
    let (mut a, mut b) = (left.next(), right.next());
    while let (Some(x), Some(y)) = (a, b) {
        cancellation.check()?;
        match x.cmp(y) {
            std::cmp::Ordering::Less => a = left.next(),
            std::cmp::Ordering::Greater => b = right.next(),
            std::cmp::Ordering::Equal => {
                visit(x)?;
                a = left.next();
                b = right.next();
            }
        }
    }
    Ok(())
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
    Packed(PackedSet),
}

fn hash_bytes(n: usize) -> Result<Option<u64>> {
    let Some(buckets) = n.checked_mul(2).and_then(usize::checked_next_power_of_two) else {
        return Ok(None);
    };
    crate::allocation::vec_bytes::<(&str, u8)>(buckets.max(8)).map(Some)
}

/// Borrow the selected IDs once for repeated probes across disjoint postings.
/// The standard hash table uses power-of-two buckets at up to 7/8 load. Allow
/// two buckets per ID before rounding, a control byte per bucket and alignment.
fn hash_candidates<'a, W: QueryWorkspace>(
    candidates: &'a IdSet,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<Filtered<'a>>> {
    let Some(bytes) = hash_bytes(candidates.len())? else {
        return Ok(None);
    };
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

fn ranks_counts(request: &QueryRequest) -> bool {
    request.limit.is_none()
        || request
            .sort
            .first()
            .is_some_and(|key| key.field.starts_with("/values/"))
}

fn hash_steps(values: usize, n: usize, universe: usize) -> usize {
    values.saturating_add(n.saturating_add(universe).saturating_mul(4))
}

fn packed_size(values: usize, n: usize, universe: usize) -> bool {
    n >= 1024 && n >= universe.div_ceil(8) && (3..=256).contains(&values)
}

fn ordered_upper(values: usize, n: usize, universe: usize) -> usize {
    // The postings hold `universe` IDs in all, so probing every one of them
    // or merging every posting bounds the cost from above.
    values.saturating_add(
        universe
            .saturating_mul(bits(n))
            .min(universe.saturating_add(values.saturating_mul(n))),
    )
}

fn classify_within(
    values: usize,
    n: usize,
    universe: usize,
    cutoff: usize,
    packed: impl FnOnce() -> bool,
) -> bool {
    classify::cost(values, n, universe).is_some_and(|cost| {
        // The dictionary setup retains its full cost when probes fit in words.
        cost <= cutoff || (values + (cost - values).div_ceil(2) <= cutoff && packed())
    })
}

fn ordered_within<W: QueryWorkspace>(
    field: &FieldIndex,
    n: usize,
    universe: usize,
    upper: usize,
    cutoff: usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<bool> {
    let values = field.entries.len();
    // Each nonempty posting costs at least bits(n), even a singleton. When
    // the bounds straddle the decision, inspect posting lengths up to the
    // cutoff. Skew can make ordered intersections much cheaper than the upper
    // bound for equally sized postings suggests.
    let lower = values.saturating_add(values.saturating_mul(bits(n)).max(n.min(universe)));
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
}

/// This page is sparse enough to rule out packed candidate membership.
pub(crate) fn prefer_sparse_runs<W: QueryWorkspace>(
    field: &FieldIndex,
    n: usize,
    universe: usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<bool> {
    #[cfg(test)]
    if FORCE.get().is_some() {
        return Ok(false);
    }
    let values = field.entries.len();
    let budget = document_cost(n, universe);
    let hash_cost = hash_steps(values, n, universe);
    if values <= classify::MAX_VALUES || hash_cost <= budget {
        return Ok(false);
    }
    Ok(!ordered_within(
        field,
        n,
        universe,
        ordered_upper(values, n, universe),
        budget,
        cancellation,
        memory,
    )?)
}

/// A certified scalar range supplies each selected ID once. Populate the hash
/// directly while visiting these postings, then release it before admitting
/// any output groups.
#[inline(never)]
pub(super) fn range_hash_counts<'a, W: QueryWorkspace>(
    request: &QueryRequest,
    field: &'a FieldIndex,
    postings: &crate::structured::GroupPostings<'_>,
    matched: usize,
    universe: usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<KnownCounts<'a>>> {
    let values = field.entries.len();
    let cost = hash_steps(values, matched, universe);
    if values > crate::joint_counts::MAX_ROWS
        || !ranks_counts(request)
        || cost > document_cost(matched, universe)
    {
        return Ok(None);
    }
    let Some(bytes) = hash_bytes(matched)? else {
        return Ok(None);
    };
    memory.scope(|memory| {
        // The ordinary posting planner prefers ordered intersections when
        // their total cost fits below the hash, including skewed dictionaries.
        match ordered_within(
            field,
            matched,
            universe,
            ordered_upper(values, matched, universe),
            cost,
            cancellation,
            memory,
        ) {
            Ok(false) => (),
            Ok(true) => return Ok((None, 0)),
            Err(error) => {
                cancellation.check()?;
                return if error.code == ErrorCode::ResourceExhausted {
                    Ok((None, 0))
                } else {
                    Err(error)
                };
            }
        }
        // The dictionary page or group iterator can coexist with a posting cursor.
        let cursor = workspace::imbl_iterator_bytes()?;
        let required = crate::allocation::add(bytes, crate::allocation::add(cursor, cursor)?)?;
        if let Err(error) = memory.reserve(required) {
            cancellation.check()?;
            return if error.code == ErrorCode::ResourceExhausted {
                Ok((None, 0))
            } else {
                Err(error)
            };
        }
        let mut ids = HashSet::with_capacity(matched);
        for posting in postings.clone() {
            for id in posting {
                cancellation.check()?;
                ids.insert(id.as_ref());
            }
        }
        let mut bins = [0; crate::joint_counts::MAX_ROWS];
        for (bin, group) in bins.iter_mut().zip(field.entries.values()) {
            for id in group {
                cancellation.check()?;
                *bin += usize::from(ids.contains(id.as_ref()));
            }
        }
        Ok((
            Some(KnownCounts {
                field,
                matched,
                bins,
            }),
            0,
        ))
    })
}

/// Postings answer a single-field grouped row count when intersecting them
/// costs less than reading the candidates. `None` keeps the document path.
pub(crate) fn plan<'a, W: QueryWorkspace>(
    structured: &'a Structured,
    request: &QueryRequest,
    candidates: &'a IdSet,
    resident_candidates: bool,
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
    // A broad scan visits at most eight posting IDs per candidate overall.
    // Require 1,024 candidates and three groups to amortize construction.
    // Large dictionaries can often skip most groups when ranking a limit.
    if resident_candidates
        && packed_size(values, n, universe)
        && ranks_counts(request)
        && let Some(set) = PackedSet::build(candidates, &structured.ids, cancellation, memory)?
    {
        return Ok(Some(PostingCounts {
            filtered: Filtered::Packed(set),
            ..counts
        }));
    }
    let upper = ordered_upper(values, n, universe);
    // A limit in dictionary order may finish in its first postings, before
    // constructing a membership table or classifying all IDs could pay off.
    if ranks_counts(request) && n <= universe / 2 {
        let cutoff = budget.min(upper.saturating_sub(1));
        if classify_within(values, n, universe, cutoff, || {
            classify::likely_packed_ids(candidates, &structured.ids)
        }) {
            let bins = memory.scope(|memory| {
                memory.reserve(workspace::imbl_iterator_bytes()?)?;
                classify::counts(
                    field,
                    candidates,
                    resident_candidates.then_some(universe),
                    cancellation,
                    memory,
                )
                .map(|bins| (bins, 0))
            })?;
            return Ok(Some(PostingCounts {
                filtered: Filtered::ByValue(bins),
                ..counts
            }));
        }
        // A scalar dictionary contains U IDs altogether. Charge four comparison
        // steps per hash insertion or probe, including touching the ID bytes.
        let hash_cost = hash_steps(values, n, universe);
        if hash_cost <= budget {
            if ordered_within(field, n, universe, upper, hash_cost, cancellation, memory)? {
                return Ok(Some(counts));
            }
            if let Some(filtered) = hash_candidates(candidates, cancellation, memory)? {
                return Ok(Some(PostingCounts { filtered, ..counts }));
            }
        }
    }
    Ok(ordered_within(field, n, universe, upper, budget, cancellation, memory)?.then_some(counts))
}

pub(super) type Groups = BTreeMap<Vec<Directed>, Vec<Accumulator>>;

pub(super) struct KnownCounts<'a> {
    pub field: &'a FieldIndex,
    pub matched: usize,
    pub bins: [usize; crate::joint_counts::MAX_ROWS],
}

pub(super) enum SelectedCounts<'a> {
    Ready(KnownCounts<'a>),
    AfterPostingPlan(KnownCounts<'a>),
}

impl KnownCounts<'_> {
    pub(super) fn collect<W: QueryWorkspace>(
        &self,
        admission: GroupAdmission,
        order: &GroupOrder,
        aggregates: &[&Aggregation],
        limits: &Limits,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> Result<Groups> {
        collect_known(
            || self.field.entries.iter(),
            |ordinal, _| self.bins[ordinal],
            self.matched,
            self.field.entries.len(),
            admission,
            order,
            aggregates,
            limits,
            cancellation,
            memory,
        )
    }
}

/// Use exact joint counts when the filter and grouping share a table.
/// Otherwise an indexed scalar IN can classify its disjoint postings directly.
pub(super) fn selected_counts<'a, W: QueryWorkspace>(
    structured: &'a Structured,
    filter: &crate::structured::Node<'_>,
    request: &QueryRequest,
    cap: usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<SelectedCounts<'a>>> {
    let mut deferred = None;
    if let Some(table) = &structured.joint
        && let Some(counts) =
            table.counts(structured, filter, &request.group_by, cap, cancellation)?
    {
        if posting_only_counts(request, &counts, structured.ids.len()) {
            return Ok(Some(SelectedCounts::Ready(counts)));
        }
        deferred = Some(SelectedCounts::AfterPostingPlan(counts));
    }
    if let crate::structured::Node::Leaf {
        path,
        test: crate::structured::Test::In(operands),
    } = filter
        && let Some(counts) = classify_in(
            structured,
            path,
            operands,
            request,
            cap,
            cancellation,
            memory,
        )?
    {
        return Ok(Some(SelectedCounts::Ready(counts)));
    }
    Ok(deferred)
}

// A cheap mixed-group plan can read the group key from the selected source.
// Use joint counts only where the posting planner can answer from the indexes.
// The upper bounds avoid allocating a candidate set to establish eligibility.
fn posting_only_counts(request: &QueryRequest, counts: &KnownCounts<'_>, universe: usize) -> bool {
    let n = counts.matched;
    let values = counts.field.entries.len();
    if n == 0 || n == universe {
        return true;
    }
    let budget = document_cost(n, universe);
    let upper = ordered_upper(values, n, universe);
    if upper <= budget {
        return true;
    }
    // Packed and hashed membership depend on ID shape or workspace admission.
    // Let the actual planner choose the source of group values in those cases.
    ranks_counts(request)
        && n <= universe / 2
        && classify::cost(values, n, universe)
            .is_some_and(|cost| cost <= budget.min(upper.saturating_sub(1)))
}

fn classify_in<'a, W: QueryWorkspace>(
    structured: &'a Structured,
    path: &str,
    operands: &[serde_json::Value],
    request: &QueryRequest,
    cap: usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<KnownCounts<'a>>> {
    const MAX_POSTINGS: usize = 8;
    if !(2..=MAX_POSTINGS).contains(&operands.len()) || !ranks_counts(request) {
        return Ok(None);
    }
    let Some(field) = count_field(structured, request) else {
        return Ok(None);
    };
    let Some(filter) = structured.fields.get(path) else {
        return Ok(None);
    };
    let values = field.entries.len();
    if !(1..=classify::MAX_VALUES).contains(&values)
        || matches!(
            filter.kind,
            ScalarType::StringArray | ScalarType::NumberArray
        )
        || structured.ids.is_empty()
    {
        return Ok(None);
    }

    let mut postings: [Option<&Posting>; MAX_POSTINGS] = [None; MAX_POSTINGS];
    let mut distinct = 0;
    let mut matched = 0usize;
    for operand in operands {
        cancellation.check()?;
        let key = scalar(Some(operand), Some(filter.kind))?;
        if let Some(posting) = filter.entries.get(&key)
            && !postings[..distinct]
                .iter()
                .flatten()
                .any(|&prev| std::ptr::eq(prev, posting))
        {
            postings[distinct] = Some(posting);
            distinct += 1;
            matched = matched.saturating_add(posting.len());
        }
    }
    if distinct < 2 || matched > structured.ids.len() / 2 {
        return Ok(None);
    }
    crate::structured::check_size(matched, cap)?;
    let selected = &postings[..distinct];
    let universe = structured.ids.len();
    let cutoff = document_cost(matched, universe)
        .min(ordered_upper(values, matched, universe).saturating_sub(1))
        .saturating_sub((distinct - 1) * values);
    if !classify_within(values, matched, universe, cutoff, || {
        selected.iter().flatten().all(|posting| match posting {
            Posting::Many(ids) => classify::likely_packed_ids(ids, &structured.ids),
            Posting::One(_) => false,
        })
    }) {
        return Ok(None);
    }

    let bins = memory.scope(|memory| {
        memory.reserve(workspace::imbl_iterator_bytes()?)?;
        if let [Some(Posting::Many(left)), Some(Posting::Many(right))] = selected
            && let Some(bins) =
                classify::pair_counts(field, left, right, universe, cancellation, memory)?
        {
            return Ok((bins, 0));
        }
        let mut bins = [0; classify::MAX_VALUES];
        for posting in selected.iter().flatten() {
            cancellation.check()?;
            match posting {
                Posting::Many(ids) => {
                    let partial =
                        classify::counts(field, ids, Some(universe), cancellation, memory)?;
                    for (bin, count) in bins.iter_mut().zip(partial) {
                        *bin += count;
                    }
                }
                Posting::One(id) => {
                    if let Some(i) = field.entries.values().position(|group| group.contains(id)) {
                        bins[i] += 1;
                    }
                }
            }
        }
        Ok((bins, 0))
    })?;
    let mut output = [0; crate::joint_counts::MAX_ROWS];
    output[..bins.len()].copy_from_slice(&bins);
    Ok(Some(KnownCounts {
        field,
        matched,
        bins: output,
    }))
}

/// Emit known counts in dictionary order after checking the candidate budget.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_known<
    'a,
    W: QueryWorkspace,
    I: DoubleEndedIterator<Item = (&'a Scalar, &'a Posting)>,
>(
    entries: impl FnOnce() -> I,
    count: impl Fn(usize, &Posting) -> usize,
    matched: usize,
    values: usize,
    mut admission: GroupAdmission,
    order: &GroupOrder,
    aggregates: &[&Aggregation],
    limits: &Limits,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Groups> {
    let iterator_bytes = workspace::imbl_iterator_bytes()?;
    memory.reserve(iterator_bytes)?;
    let mut groups = Groups::new();
    let mut fill = Fill {
        count: |ordinal, posting: &Posting| Ok(count(ordinal, posting)),
        matched,
        groups: &mut groups,
        admission: &mut admission,
        descending: order.layout[0].1,
        aggregates,
        limits,
        cancellation,
        memory,
    };
    fill.collect(entries(), values, order, iterator_bytes)?;
    Ok(groups)
}

/// Forward only the growth of a trial's peak. A workspace capacity denial
/// permits a cheaper retry; the query's own group and result limits do not.
struct TableWorkspace<'a, W: QueryWorkspace> {
    outer: &'a mut QueryMemory<W>,
    peak: u64,
    refused: bool,
}

impl<W: QueryWorkspace> QueryWorkspace for TableWorkspace<'_, W> {
    fn ensure_peak(&mut self, total: u64) -> Result<()> {
        self.outer.reserve(total - self.peak).inspect_err(|error| {
            self.refused = error.code == ErrorCode::ResourceExhausted;
        })?;
        self.peak = total;
        Ok(())
    }
}

impl PostingCounts<'_> {
    fn membership_bytes(&self) -> Option<u64> {
        match &self.filtered {
            Filtered::Hashed { bytes, .. } => Some(*bytes),
            Filtered::Packed(set) => Some(set.bytes),
            _ => None,
        }
    }

    // Source and workspace selection have committed to a posting plan.
    // Drop its scratch before emitting counts already held by the generation.
    pub(super) fn release<W: QueryWorkspace>(self, memory: &mut QueryMemory<W>) -> Result<()> {
        let bytes = self.membership_bytes();
        drop(self);
        if let Some(bytes) = bytes {
            memory.release(bytes)?;
        }
        Ok(())
    }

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
        let temporary = self.membership_bytes();
        if let Some(bytes) = temporary {
            let returned = admission.returned;
            let trial = memory.scope(|outer| {
                let mut inner = QueryMemory::empty(TableWorkspace {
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
        if self.whole
            && values <= limits.max_query_groups
            && let Some(rank) = CountRank::from_order(order, values)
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
    }

    /// The candidates in `posting`.
    fn count(
        &self,
        ordinal: usize,
        posting: &Posting,
        candidates: &IdSet,
        cancellation: &QueryCancellation,
    ) -> Result<usize> {
        match &self.filtered {
            Filtered::ByValue(bins) => Ok(bins[ordinal]),
            Filtered::Hashed { ids, .. } => {
                Self::count_members(posting, candidates, cancellation, |id| ids.contains(id))
            }
            Filtered::Packed(set) => {
                Self::count_members(posting, candidates, cancellation, |id| set.contains(id))
            }
            Filtered::Ordered => self.ordered_count(posting, candidates, cancellation),
        }
    }

    fn count_members(
        posting: &Posting,
        candidates: &IdSet,
        cancellation: &QueryCancellation,
        contains: impl Fn(&str) -> bool,
    ) -> Result<usize> {
        if matches!(posting, Posting::Many(posted) if posted.ptr_eq(candidates)) {
            return Ok(candidates.len());
        }
        let mut count = 0;
        for id in posting {
            cancellation.check()?;
            count += usize::from(contains(id));
        }
        Ok(count)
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
                visit_intersection(ids, candidates, cancellation, |_| {
                    count += 1;
                    Ok(())
                })?;
            }
        }
        Ok(count)
    }
}

/// Ranking for document-count aliases of one group field. Value sorts after
/// the first count compare equal, so the first group sort determines ties.
#[derive(Clone, Copy)]
struct CountRank {
    limit: usize,
    descending: bool,
    reverse_ties: bool,
}

impl CountRank {
    fn tie_order<T>(
        self,
        mut entries: impl DoubleEndedIterator<Item = T>,
    ) -> impl Iterator<Item = T> {
        std::iter::from_fn(move || {
            if self.reverse_ties {
                entries.next_back()
            } else {
                entries.next()
            }
        })
    }

    fn whole_prefix(
        self,
        field: &FieldIndex,
        matched: usize,
        cancellation: &QueryCancellation,
    ) -> Result<Option<usize>> {
        let bounds = field.whole_count_bounds(matched);
        if bounds.start() == bounds.end() {
            return Ok(Some(self.limit));
        }

        // Only the first K postings are needed for uniform counts. With
        // unequal counts, look for K extrema near the front in tie order.
        // Bound the extra dictionary work if the probe misses a late winner.
        let probe = (field.entries.len() / 32).min(64);
        if probe < self.limit {
            return Ok(None);
        }
        let best = if self.descending {
            *bounds.end()
        } else {
            *bounds.start()
        };
        let mut winners = 0;
        for (offset, (_, posting)) in self.tie_order(field.entries.iter()).take(probe).enumerate() {
            cancellation.check()?;
            if posting.len() == best {
                winners += 1;
                if winners == self.limit {
                    return Ok(Some(offset + 1));
                }
            }
        }
        Ok(None)
    }

    fn from_order(order: &GroupOrder, possible: usize) -> Option<Self> {
        let limit = order.limit.filter(|&limit| limit < possible)?;
        let &(GroupSort::Value(_), descending) = order.keys.first()? else {
            return None;
        };
        let reverse_ties = order
            .keys
            .iter()
            .find_map(|(key, descending)| matches!(key, GroupSort::Group(_)).then_some(*descending))
            .unwrap_or(false);
        Some(Self {
            limit,
            descending,
            reverse_ties,
        })
    }
}

/// One pass over the values of a group field, in map order.
struct Fill<'f, C, W: QueryWorkspace> {
    count: C,
    matched: usize,
    groups: &'f mut BTreeMap<Vec<Directed>, Vec<Accumulator>>,
    admission: &'f mut GroupAdmission,
    descending: bool,
    aggregates: &'f [&'f Aggregation],
    limits: &'f Limits,
    cancellation: &'f QueryCancellation,
    memory: &'f mut QueryMemory<W>,
}

impl<C: Fn(usize, &Posting) -> Result<usize>, W: QueryWorkspace> Fill<'_, C, W> {
    fn collect<'e>(
        &mut self,
        entries: impl DoubleEndedIterator<Item = (&'e Scalar, &'e Posting)>,
        values: usize,
        order: &GroupOrder,
        iterator_bytes: u64,
    ) -> Result<()> {
        // Disjoint postings yield at most one group per value and per candidate.
        // Only prune once this proves that every matching group fits the budget.
        let possible = values.min(self.matched);
        if possible <= self.limits.max_query_groups
            && let Some(rank) = CountRank::from_order(order, possible)
        {
            if rank.reverse_ties {
                return self.top_counts(
                    (0..values).rev().zip(entries.rev()),
                    rank.limit,
                    rank.descending,
                    iterator_bytes,
                );
            }
            return self.top_counts(
                entries.enumerate(),
                rank.limit,
                rank.descending,
                iterator_bytes,
            );
        }
        if self.descending {
            self.scan((0..values).rev().zip(entries.rev()))?;
        } else {
            self.scan(entries.enumerate())?;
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
            let count = (self.count)(ordinal, posting)?;
            if count > 0 {
                self.insert(value, count)?;
            }
        }
        Ok(())
    }

    /// Every posting in a full scalar partition contributes its exact,
    /// nonzero count. In tie order an equal count cannot displace a winner.
    fn whole_lowest<'e>(
        &mut self,
        entries: impl Iterator<Item = (&'e Scalar, &'e Posting)>,
        limit: usize,
        iterator_bytes: u64,
    ) -> Result<()> {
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
            if cutoff == 1 {
                break;
            }
            self.cancellation.check()?;
            let count = posting.len();
            if count < cutoff {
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
        let mut remaining = self.matched;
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
            let count = (self.count)(ordinal, posting)?;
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
