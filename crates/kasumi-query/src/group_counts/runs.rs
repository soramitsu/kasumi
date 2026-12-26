//! Count adjacent IDs in one filter posting that share the seed row's group.
use super::{
    Accumulator, CountRank, Directed, FieldIndex, GroupAdmission, GroupOrder, Groups, Posting,
    histogram,
};
use crate::scalar::{Scalar, exhausted, scalar};
use crate::structured::{GroupPostings, IdSet, PostingIter};
use crate::{
    DocumentSource, QueryCancellation, QueryMemory, QueryWorkspace, ReadResult, allocation,
    document_source,
};
use kasumi_types::{Aggregation, Limits, Result, ScalarType};
use serde_json::Value;
use std::iter::Peekable;
use std::sync::Arc;

#[cfg(all(test, feature = "makoto-counts"))]
mod accumulation;
#[cfg(all(test, feature = "makoto-counts"))]
mod matched;
mod ordinal;
#[cfg(all(test, feature = "makoto-counts"))]
mod probes;
#[cfg(all(test, feature = "makoto-counts"))]
mod runpage;
mod sample;
mod schedule;
#[cfg(all(test, feature = "makoto-counts"))]
mod totals;

pub(crate) enum OrderedRunIds<'a> {
    Set(IdSet),
    Page(Vec<&'a Arc<str>>),
}

impl<'a> OrderedRunIds<'a> {
    pub(crate) fn from_page(
        page: GroupPostings<'a>,
        matched: usize,
        prepaid: u64,
        cancellation: &QueryCancellation,
    ) -> Result<Option<Self>> {
        // This replaces the union, which has not been built. The public
        // executor already admitted its candidate storage; direct callers
        // with no such allowance keep their original candidate source.
        let bytes = allocation::vec_bytes::<&Arc<str>>(matched)?;
        #[cfg(all(test, feature = "makoto-counts"))]
        let (rust_prepaid, rust_sort) = {
            use crate::paired_bench::{CountPageSort, CountPrepaid, Counts, reference};
            let component = reference();
            (
                matches!(component, Some(Counts | CountPrepaid)),
                matches!(component, Some(Counts | CountPageSort)),
            )
        };
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let (rust_prepaid, rust_sort) = (
            !cfg!(feature = "makoto-counts"),
            !cfg!(feature = "makoto-counts"),
        );
        if !super::request::prepaid(bytes, prepaid, rust_prepaid) {
            return Ok(None);
        }
        let mut ids = Vec::with_capacity(matched);
        for posting in page {
            for id in posting {
                cancellation.check()?;
                ids.push(id);
            }
        }
        debug_assert_eq!(ids.len(), matched);
        // Bound unchecked in-memory work for small pages. Larger sorts check
        // cancellation while comparing keys.
        let small = super::request::small_page(ids.len(), rust_sort);
        #[cfg(all(test, feature = "makoto-counts"))]
        super::makoto::ordered_pages::observed_page(ids.len(), small);
        if small {
            ids.sort_unstable();
            cancellation.check()?;
        } else {
            crate::cancellation::sort(&mut ids, cancellation, |a, b| a.cmp(b))?;
        }
        Ok(Some(Self::Page(ids)))
    }

    fn visit<E>(
        &self,
        mut f: impl FnMut(&str) -> std::result::Result<(), E>,
    ) -> std::result::Result<(), E> {
        match self {
            Self::Set(ids) => {
                for id in ids {
                    f(id)?;
                }
            }
            Self::Page(ids) => {
                for &id in ids {
                    f(id)?;
                }
            }
        }
        Ok(())
    }
}

/// The caller has verified that these disjoint filter postings cover exactly
/// the selected IDs and admitted the one posting iterator used at a time.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_runs<'a, S: DocumentSource + ?Sized, W: QueryWorkspace>(
    source: &S,
    field: &FieldIndex,
    path: &str,
    postings: GroupPostings<'a>,
    matched: usize,
    candidate_ids: impl FnOnce(&mut QueryMemory<W>) -> ReadResult<OrderedRunIds<'a>, S::Failure>,
    order: &GroupOrder,
    aggregates: &[&Aggregation],
    limits: &Limits,
    admission: &mut GroupAdmission,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> ReadResult<Groups, S::Failure> {
    #[cfg(all(test, feature = "makoto-counts"))]
    super::makoto::ordered_pages::entered_runs();
    let descending = order.layout[0].1;
    let mut groups = Groups::new();
    #[cfg(all(test, feature = "makoto-counts"))]
    let rust_run = {
        use crate::paired_bench::{CountRun, Counts, reference};
        matches!(reference(), Some(Counts | CountRun))
    };
    #[cfg(not(all(test, feature = "makoto-counts")))]
    let rust_run = !cfg!(feature = "makoto-counts");
    let mut schedule = schedule::Schedule::new();
    let mut add_seed = |seed: &str,
                        tail: Option<&mut Peekable<PostingIter<'_>>>,
                        memory: &mut QueryMemory<W>|
     -> ReadResult<u64, S::Failure> {
        let value = document_source::with_live(source, seed, None, cancellation, |document| {
            scalar(allocation::pointer(&document.body, path), Some(field.kind))
        })?;
        let run = schedule.run(tail, field, &value, cancellation)?;
        let key = vec![Directed { value, descending }];
        if let Some(values) = admission.admit(&mut groups, key, aggregates, limits, memory)? {
            add_count(values, run, rust_run)?;
        }
        Ok(run)
    };

    let mut sampled = [""; sample::CAPACITY];
    let mut sample = sample::Sample::new(matched);
    'postings: for posting in postings {
        cancellation.check()?;
        let mut ids = posting.iter().peekable();
        while let Some(seed) = ids.next() {
            let run = add_seed(seed, Some(&mut ids), memory)?;
            if let Some(slot) = sample.record(run) {
                sampled[slot] = seed;
                if sample.full() {
                    break 'postings;
                }
            }
        }
    }
    if sample.full() {
        // The sample saved no reads. Restore locality by walking document IDs
        // in order, skipping the already counted seeds in a single merge.
        sampled.sort_unstable();
        // Only mixed postings need the global ID order. The range page and
        // its current ID iterator have both been dropped at this point.
        let ordered = candidate_ids(memory)?;
        let candidates = &ordered;
        // A candidate contributes at most one group, including values missing
        // from the index. Prune only when all distinct groups fit the budget.
        let remaining = matched - sampled.len();
        let rank =
            CountRank::from_order(order, field.entries.len().min(remaining), matched, limits);
        if StringBins::worthwhile(field, remaining, rank.is_some()) {
            return collect_mixed(
                source,
                field,
                path,
                candidates,
                sampled,
                groups,
                rank,
                descending,
                aggregates,
                limits,
                admission,
                cancellation,
                memory,
            );
        }
        let mut seen = sampled.into_iter().peekable();
        candidates.visit(|id| -> ReadResult<(), S::Failure> {
            cancellation.check()?;
            if seen.next_if_eq(&id).is_none() {
                add_seed(id, None, memory)?;
            }
            Ok(())
        })?;
    }
    Ok(groups)
}

// Keep the bounded dictionary's stack frame off the clustered posting path.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn collect_mixed<S: DocumentSource + ?Sized, W: QueryWorkspace>(
    source: &S,
    field: &FieldIndex,
    path: &str,
    candidates: &OrderedRunIds<'_>,
    sampled: [&str; 8],
    mut groups: Groups,
    rank: Option<CountRank>,
    descending: bool,
    aggregates: &[&Aggregation],
    limits: &Limits,
    admission: &mut GroupAdmission,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> ReadResult<Groups, S::Failure> {
    #[cfg(all(test, feature = "makoto-counts"))]
    super::makoto::ordered_pages::entered_bins(rank.is_some());
    #[cfg(all(test, feature = "makoto-counts"))]
    let rust_mixed = {
        use crate::paired_bench::{CountMixed, Counts, reference};
        matches!(reference(), Some(Counts | CountMixed))
    };
    #[cfg(not(all(test, feature = "makoto-counts")))]
    let rust_mixed = !cfg!(feature = "makoto-counts");
    let mut bins = StringBins::new(field);
    let mut seen = sampled.into_iter().peekable();
    candidates.visit(|id| -> ReadResult<(), S::Failure> {
        cancellation.check()?;
        if seen.next_if_eq(&id).is_some() {
            return Ok(());
        }
        let value = document_source::with_live(source, id, None, cancellation, |document| {
            let raw = allocation::pointer(&document.body, path);
            if bins.record(raw, rank.is_some()) {
                Ok(None)
            } else {
                scalar(raw, Some(field.kind)).map(Some)
            }
        })?;
        if let Some(value) = value {
            let key = vec![Directed { value, descending }];
            if let Some(values) = admission.admit(&mut groups, key, aggregates, limits, memory)? {
                add_count(values, 1, rust_mixed)?;
            }
        }
        Ok(())
    })?;
    for (key, values) in &mut groups {
        cancellation.check()?;
        let i = match &key[0].value {
            Scalar::String(s) => bins.find(s),
            Scalar::Missing => Some(MAX_STRINGS),
            Scalar::Null => Some(MAX_STRINGS + 1),
            _ => None,
        };
        if let Some(i) = i {
            // The sample and any values outside the string dictionary stay
            // in the map with their full counts. Rank the remaining strings.
            let count = std::mem::take(&mut bins.counts[i]);
            add_count(
                values,
                super::bin_pending(i, count, rank.is_some()),
                rust_mixed,
            )?;
        }
    }
    if let Some(rank) = rank {
        let mut ordinals = [0u8; MAX_STRINGS];
        for &i in ordinal::winners(&bins.counts[..bins.len], rank, &mut ordinals) {
            cancellation.check()?;
            let i = usize::from(i);
            let key = vec![Directed {
                value: Scalar::String(bins.names[i].into()),
                descending,
            }];
            if let Some(values) = admission.admit(&mut groups, key, aggregates, limits, memory)? {
                add_count(values, bins.counts[i], rust_mixed)?;
            }
        }
    }
    Ok(groups)
}

// Update aliases in order. If a sum fails, earlier aliases retain their
// updates and the failing alias and its successors stay unchanged.
#[inline]
fn add_count(values: &mut [Accumulator], n: u64, rust: bool) -> Result<()> {
    for value in values {
        let Accumulator::Count(count) = value else {
            unreachable!("filter runs require document counts");
        };
        *count = histogram::checked_add_u64(*count, n, rust)
            .ok_or_else(|| exhausted("count overflow"))?;
    }
    Ok(())
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_bins(distinct: usize, remaining: usize, strings: bool, ranked: bool) -> bool {
    let threshold = if ranked {
        distinct.div_ceil(2)
    } else {
        distinct
    };
    strings && distinct <= MAX_STRINGS && remaining >= threshold.max(8)
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_bin_record(i: usize, count: u64, ranked: bool) -> bool {
    (ranked && i < MAX_STRINGS) || count > 1
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_bin_pending(i: usize, count: u64, ranked: bool) -> u64 {
    if ranked && i < MAX_STRINGS {
        count
    } else {
        count.saturating_sub(1)
    }
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_priority(count: u64, i: u8, descending: bool, reverse: bool) -> (u64, u8) {
    (
        if descending { !count } else { count },
        if reverse { !i } else { i },
    )
}

// Sorted IDs can revisit the same small set of group strings hundreds of
// times. Keep their immutable names borrowed from the index throughout and
// allocate a group key only when its first matching document is admitted.
const MAX_STRINGS: usize = 64;
struct StringBins<'a> {
    names: [&'a str; MAX_STRINGS],
    len: usize,
    counts: [u64; MAX_STRINGS + 2],
    #[cfg(all(test, feature = "makoto-counts"))]
    rust_bin: bool,
}

impl<'a> StringBins<'a> {
    fn worthwhile(field: &FieldIndex, remaining: usize, ranked: bool) -> bool {
        super::bins(
            field.entries.len(),
            remaining,
            field.kind == ScalarType::String,
            ranked,
        )
    }

    fn new(field: &'a FieldIndex) -> Self {
        let mut bins = Self {
            names: [""; MAX_STRINGS],
            len: 0,
            counts: [0; MAX_STRINGS + 2],
            #[cfg(all(test, feature = "makoto-counts"))]
            rust_bin: {
                use crate::paired_bench::{CountBin, Counts, reference};
                matches!(reference(), Some(Counts | CountBin))
            },
        };
        for key in field.entries.keys() {
            if let Scalar::String(s) = key {
                bins.names[bins.len] = s;
                bins.len += 1;
            }
        }
        bins
    }

    fn find(&self, text: &str) -> Option<usize> {
        self.names[..self.len].binary_search(&text).ok()
    }

    fn ordinal(&self, raw: Option<&Value>) -> Option<usize> {
        match raw {
            Some(Value::String(s)) => self.find(s),
            None => Some(MAX_STRINGS),
            Some(Value::Null) => Some(MAX_STRINGS + 1),
            _ => None,
        }
    }

    // Only known strings may defer *all* admissions for a ranked query.
    // Otherwise admit the first occurrence and accumulate the repetitions.
    fn record(&mut self, raw: Option<&Value>, defer_strings: bool) -> bool {
        let Some(i) = self.ordinal(raw) else {
            return false;
        };
        #[cfg(all(test, feature = "makoto-counts"))]
        let rust = self.rust_bin;
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let rust = !cfg!(feature = "makoto-counts");
        self.counts[i] = histogram::bin_increment(self.counts[i], rust);
        super::bin_record(i, self.counts[i], defer_strings)
    }
}

/// Leave the first ID outside the group for the next document read.
fn matching_tail(
    ids: &mut Peekable<PostingIter<'_>>,
    group: &Posting,
    cancellation: &QueryCancellation,
) -> Result<u64> {
    let increment = super::histogram::tail_step();
    let mut matched = 0;
    while let Some(id) = ids.peek() {
        cancellation.check()?;
        if !super::classify::contains(group, id) {
            break;
        }
        ids.next();
        matched = increment(matched);
    }
    Ok(matched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn verifies_each_id_and_preserves_the_first_miss() {
        let posting =
            |ids: &[&str]| Posting::from_set(&ids.iter().map(|&id| Arc::<str>::from(id)).collect());
        // The two equal-width middle IDs differ in their last byte. The
        // final ID requires ordinary string ordering in the same group.
        let [a, b, c, d] = ["a", "document01", "document02", "longer-document-id"];
        let selected = posting(&[a, b, c, d]);
        let group = posting(&[a, b, d]);
        let mut ids = selected.iter().peekable();
        assert_eq!(ids.next().unwrap().as_ref(), a);
        let cancellation = QueryCancellation::default();
        assert_eq!(matching_tail(&mut ids, &group, &cancellation).unwrap(), 1);
        assert_eq!(ids.next().unwrap().as_ref(), c);
        assert_eq!(
            matching_tail(&mut ids, &group, &QueryCancellation::after_checks(0))
                .unwrap_err()
                .message,
            "query work cancelled"
        );
        assert_eq!(matching_tail(&mut ids, &group, &cancellation).unwrap(), 1);
        assert!(ids.next().is_none());
    }
}
