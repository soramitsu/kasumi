//! Count adjacent IDs in one filter posting that share the seed row's group.
use super::{Accumulator, Directed, FieldIndex, GroupAdmission, Groups, Posting};
use crate::scalar::{exhausted, scalar};
use crate::structured::{GroupPostings, IdSet, PostingIter};
use crate::{
    DocumentSource, QueryCancellation, QueryMemory, QueryWorkspace, ReadResult, allocation,
    document_source,
};
use kasumi_types::{Aggregation, Limits, Result};
use std::iter::Peekable;

/// The caller has verified that these disjoint filter postings cover exactly
/// the selected IDs and admitted the one posting iterator used at a time.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_runs<S: DocumentSource + ?Sized, W: QueryWorkspace>(
    source: &S,
    field: &FieldIndex,
    path: &str,
    postings: GroupPostings<'_>,
    candidates: &IdSet,
    descending: bool,
    aggregates: &[&Aggregation],
    limits: &Limits,
    admission: &mut GroupAdmission,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> ReadResult<Groups, S::Failure> {
    let mut groups = Groups::new();
    let mut opportunity = 1usize;
    let mut add_seed =
        |seed: &str, tail: Option<&mut Peekable<PostingIter<'_>>>| -> ReadResult<u64, S::Failure> {
            let value = document_source::with_live(source, seed, None, cancellation, |document| {
                scalar(allocation::pointer(&document.body, path), Some(field.kind))
            })?;
            let mut run = 1;
            // Probe at opportunities 1, 2, 4, 8, ... after misses. A verified
            // hit resumes probing immediately.
            if let Some(ids) = tail
                && ids.peek().is_some()
            {
                if opportunity.is_power_of_two()
                    && let Some(group) = field.entries.get(&value)
                {
                    run += matching_tail(ids, group, cancellation)?;
                }
                opportunity = if run == 1 {
                    opportunity.saturating_add(1)
                } else {
                    1
                };
            }
            let key = vec![Directed { value, descending }];
            if let Some(values) = admission.admit(&mut groups, key, aggregates, limits, memory)? {
                for value in values {
                    let Accumulator::Count(count) = value else {
                        unreachable!("filter runs require document counts");
                    };
                    *count = count
                        .checked_add(run)
                        .ok_or_else(|| exhausted("count overflow"))?;
                }
            }
            Ok(run)
        };

    let mut sampled = [""; 8];
    let mut sampled_len = 0;
    let mut sampling = candidates.len() > sampled.len();
    'postings: for posting in postings {
        cancellation.check()?;
        let mut ids = posting.iter().peekable();
        while let Some(seed) = ids.next() {
            let run = add_seed(seed, Some(&mut ids))?;
            if sampling {
                if run > 1 {
                    sampling = false;
                } else {
                    sampled[sampled_len] = seed;
                    sampled_len += 1;
                    if sampled_len == sampled.len() {
                        break 'postings;
                    }
                }
            }
        }
    }
    if sampled_len == sampled.len() {
        // The sample saved no reads. Restore locality by walking document IDs
        // in order, skipping the already counted seeds in a single merge.
        sampled.sort_unstable();
        let mut seen = sampled.into_iter().peekable();
        for id in candidates {
            cancellation.check()?;
            if seen.next_if_eq(&id.as_ref()).is_none() {
                add_seed(id, None)?;
            }
        }
    }
    Ok(groups)
}

/// Leave the first ID outside the group for the next document read.
fn matching_tail(
    ids: &mut Peekable<PostingIter<'_>>,
    group: &Posting,
    cancellation: &QueryCancellation,
) -> Result<u64> {
    let mut matched = 0;
    while let Some(id) = ids.peek() {
        cancellation.check()?;
        if !group.contains(id) {
            break;
        }
        ids.next();
        matched += 1;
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
        let selected = posting(&["a", "b", "c", "d"]);
        let group = posting(&["a", "b", "d"]);
        let mut ids = selected.iter().peekable();
        assert_eq!(ids.next().unwrap().as_ref(), "a");
        let cancellation = QueryCancellation::default();
        assert_eq!(matching_tail(&mut ids, &group, &cancellation).unwrap(), 1);
        assert_eq!(ids.next().unwrap().as_ref(), "c");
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
