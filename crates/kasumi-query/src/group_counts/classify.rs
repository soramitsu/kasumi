//! Count a selective set of candidates against a small scalar dictionary.
use super::{FieldIndex, IdSet, Posting, QueryCancellation, Result, bits};

pub(super) const MAX_VALUES: usize = 8;

/// Estimate the work with (D + 1) / 2 probes per ID for D equally likely
/// values, each probe searching a posting of average size. Consecutive hits
/// on the same value take just one probe.
pub(super) fn cost(values: usize, n: usize, universe: usize) -> Option<usize> {
    if !(1..=MAX_VALUES).contains(&values) || n > universe || values > universe {
        return None;
    }
    let probe = bits(universe.div_ceil(values));
    let per_id = ((values + 1) * probe).div_ceil(2);
    Some(values.saturating_add(n.saturating_mul(per_id)))
}

/// Counts in dictionary order for a scalar field admitted by `cost`. Ignore
/// candidates absent from every posting, including in projected indexes.
pub(super) fn counts(
    field: &FieldIndex,
    candidates: &IdSet,
    cancellation: &QueryCancellation,
) -> Result<[usize; MAX_VALUES]> {
    cancellation.check()?;
    let mut counts = [0; MAX_VALUES];
    let Some((_, first)) = field.entries.get_min() else {
        return Ok(counts);
    };
    let mut slots = [(first, 0); MAX_VALUES];
    let postings = &mut slots[..field.entries.len()];
    for (ordinal, (slot, posting)) in postings.iter_mut().zip(field.entries.values()).enumerate() {
        if matches!(posting, Posting::Many(ids) if ids.ptr_eq(candidates)) {
            counts[ordinal] = candidates.len();
            return Ok(counts);
        }
        *slot = (posting, ordinal);
    }
    for id in candidates {
        cancellation.check()?;
        if let Some(hit) = postings
            .iter()
            .position(|(posting, _)| posting.contains(id))
        {
            counts[postings[hit].1] += 1;
            postings.swap(0, hit);
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scalar::Scalar;
    use kasumi_types::{ErrorCode, ScalarType};
    use std::sync::Arc;

    #[test]
    fn counts_by_original_ordinal_and_skips_unmatched_ids() {
        let ids = |values: &[&str]| -> IdSet { values.iter().map(|&id| Arc::from(id)).collect() };
        let field = FieldIndex {
            kind: ScalarType::Boolean,
            entries: [
                (Scalar::Missing, Posting::from_set(&ids(&["d"]))),
                (Scalar::Null, Posting::from_set(&ids(&["a", "b"]))),
                (
                    Scalar::Boolean(true),
                    Posting::from_set(&ids(&["c", "e", "f"])),
                ),
            ]
            .into_iter()
            .collect(),
            share_strings: false,
            present: IdSet::new(),
        };
        let selected = ids(&["a", "b", "c", "e", "f", "z"]);
        assert_eq!(
            counts(&field, &selected, &QueryCancellation::default()).unwrap(),
            [0, 2, 3, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            counts(&field, &selected, &QueryCancellation::after_checks(2))
                .unwrap_err()
                .code,
            ErrorCode::ResourceExhausted
        );
    }
}
