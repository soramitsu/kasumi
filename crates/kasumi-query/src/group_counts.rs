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
//! its length. Otherwise each posting takes the cheapest of three
//! intersections, counted in ID comparisons: probing the candidates with each
//! posting ID (`p·log2 N`), probing the posting with each candidate
//! (`N·log2 p`), or walking both in ID order (`p + N`). The plan adds one step
//! per value and keeps the document path, which loads, decodes and looks up
//! the group of every candidate, whenever that costs less.
//!
//! Groups are found in their map order, so a group-ordered limit stops after
//! its last returned group, and are admitted under the same group, result-byte
//! and memory budgets as groups read from documents. The response is the
//! same. Only document errors differ: no document is loaded here, so a
//! candidate whose body this source could not read is counted by its indexed
//! value, as ungrouped counts already are. The engine's ordinary and snapshot
//! reads still hydrate a query's archived candidates from cold history before
//! it runs, so an unavailable archive fails these counts as it fails others.
use crate::groups::Directed;
use crate::scalar::{Scalar, exhausted};
use crate::structured::{FieldIndex, IdSet, Posting, Structured};
use crate::workspace;
use crate::{Accumulator, GroupAdmission, QueryCancellation, QueryMemory, QueryWorkspace};
use kasumi_types::{AggregateFunction, Aggregation, Limits, QueryRequest, Result, ScalarType};
use std::collections::BTreeMap;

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
    /// Under test, one intersection for every posting.
    #[cfg(test)]
    forced: Option<Intersect>,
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

/// Postings answer `request` when its only aggregates are `{"count": "*"}`,
/// its one group field is indexed, and counting costs less than reading the
/// candidates. `None` keeps the document path.
pub(crate) fn plan<'a, W: QueryWorkspace>(
    structured: &'a Structured,
    request: &QueryRequest,
    candidates: &IdSet,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<PostingCounts<'a>>> {
    let [path] = request.group_by.as_slice() else {
        return Ok(None);
    };
    if !request.aggregate.values().all(|aggregate| {
        aggregate.function == AggregateFunction::Count && aggregate.field.is_none()
    }) {
        return Ok(None);
    }
    let Some(field) = structured.fields.get(path) else {
        return Ok(None);
    };
    // Array postings overlap: one document is in one posting per element.
    if matches!(
        field.kind,
        ScalarType::StringArray | ScalarType::NumberArray
    ) {
        return Ok(None);
    }
    // Every value has a document, so a projection without the collection's
    // IDs (a seek worker's) cannot count postings by their length.
    let whole = candidates.ptr_eq(&structured.ids) && field.entries.len() <= structured.ids.len();
    let counts = PostingCounts {
        field,
        whole,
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
    // Each value costs a step and at least one more for every posting ID or
    // candidate it compares, and the postings hold every candidate.
    if values.saturating_add(values.max(n.min(universe))) > budget {
        return Ok(None);
    }
    // The postings hold `universe` IDs in all, so probing every one of them
    // or merging every posting bounds the cost from above.
    let upper = values.saturating_add(
        universe
            .saturating_mul(bits(n))
            .min(universe.saturating_add(values.saturating_mul(n))),
    );
    if upper <= budget {
        return Ok(Some(counts));
    }
    let iterator_bytes = workspace::imbl_iterator_bytes()?;
    memory.reserve(iterator_bytes)?;
    let mut cost = values;
    for posting in field.entries.values() {
        cancellation.check()?;
        cost = cost.saturating_add(intersect(posting.len(), n).1);
        if cost > budget {
            memory.release(iterator_bytes)?;
            return Ok(None);
        }
    }
    memory.release(iterator_bytes)?;
    Ok(Some(counts))
}

impl PostingCounts<'_> {
    /// Add every group that has candidates to `groups`, in map order, each of
    /// its count aggregates set to its size. A group-ordered limit stops at
    /// its first group that cannot be returned.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect<W: QueryWorkspace>(
        &self,
        groups: &mut BTreeMap<Vec<Directed>, Vec<Accumulator>>,
        admission: &mut GroupAdmission,
        descending: bool,
        aggregates: &[&Aggregation],
        candidates: &IdSet,
        limits: &Limits,
        cancellation: &QueryCancellation,
        memory: &mut QueryMemory<W>,
    ) -> Result<()> {
        // The value iterator, and a posting's and the candidates' iterators
        // while they are walked together.
        let iterator_bytes = workspace::product(workspace::imbl_iterator_bytes()?, 3)?;
        memory.reserve(iterator_bytes)?;
        let mut fill = Fill {
            counts: self,
            groups,
            admission,
            descending,
            aggregates,
            candidates,
            limits,
            cancellation,
            memory,
        };
        if descending {
            fill.scan(self.field.entries.iter().rev())?;
        } else {
            fill.scan(self.field.entries.iter())?;
        }
        memory.release(iterator_bytes)
    }

    /// The candidates in `posting`.
    fn count(
        &self,
        posting: &Posting,
        candidates: &IdSet,
        cancellation: &QueryCancellation,
    ) -> Result<u64> {
        let ids = match posting {
            Posting::One(id) => return Ok(u64::from(self.whole || candidates.contains(id))),
            Posting::Many(ids) => ids,
        };
        if self.whole || ids.ptr_eq(candidates) {
            return to_count(ids.len());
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
        to_count(count)
    }
}

fn to_count(count: usize) -> Result<u64> {
    u64::try_from(count).map_err(|_| exhausted("count overflow"))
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
    fn scan<'e>(&mut self, entries: impl Iterator<Item = (&'e Scalar, &'e Posting)>) -> Result<()> {
        for (value, posting) in entries {
            self.cancellation.check()?;
            // In map order every later group ranks after a full map's
            // groups, which admission would turn away.
            if self.admission.full(self.groups) {
                break;
            }
            let count = self
                .counts
                .count(posting, self.candidates, self.cancellation)?;
            if count == 0 {
                continue;
            }
            let mut key = Vec::with_capacity(1);
            key.push(Directed {
                value: value.clone(),
                descending: self.descending,
            });
            if let Some(values) =
                self.admission
                    .admit(self.groups, key, self.aggregates, self.limits, self.memory)?
            {
                for accumulator in values {
                    *accumulator = Accumulator::Count(count);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
