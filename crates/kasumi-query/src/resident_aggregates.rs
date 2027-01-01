//! One ungrouped result over the complete, nonempty resident ID set.
//! Every indexed path has its own postings, including components of a
//! compound index whose other components may be missing.
use crate::group_counts::Groups;
use crate::structured::{FieldIndex, Posting, Structured};
use crate::{Accumulator, Exact, QueryCancellation, Scalar, exhausted};
use bigdecimal::{BigDecimal, Zero};
use kasumi_types::{AggregateFunction, Aggregation, Result};

/// Leave the initial group untouched if any input needs a document scan.
/// The caller has validated the aggregate kinds and admitted one tree iterator.
pub(super) fn collect(
    structured: &Structured,
    aggregates: &[&Aggregation],
    groups: &mut Groups,
    cancellation: &QueryCancellation,
) -> Result<bool> {
    use AggregateFunction::{Avg, Count, Max, Min, Sum};

    let rows = structured.ids.len();
    for aggregate in aggregates {
        let Some(path) = &aggregate.field else {
            continue; // count(*)
        };
        let Some(field) = structured.fields.get(path) else {
            return Ok(false);
        };
        // Presence and absence partition all IDs, even for array fields whose
        // individual postings may overlap or be empty. Decline partial roots.
        let missing = field.entries.get(&Scalar::Missing).map_or(0, Posting::len);
        if field.present.len().checked_add(missing) != Some(rows) {
            return Ok(false);
        }
        // Multiplication uses arbitrary precision even for short inputs.
        // Require at least four rows per dictionary entry on average.
        if matches!(aggregate.function, Sum | Avg) && field.entries.len() > rows / 4 {
            return Ok(false);
        }
    }

    let values = groups.values_mut().next().expect("ungrouped query");
    for (index, aggregate) in aggregates.iter().enumerate() {
        cancellation.check()?;
        let Some(path) = &aggregate.field else {
            values[index] = Accumulator::Count(count(rows)?);
            continue;
        };
        let field = &structured.fields[path];
        values[index] = match aggregate.function {
            Count => {
                // Empty arrays are present. Array elements cannot be null,
                // so the null posting counts only explicit field nulls.
                let nulls = field.entries.get(&Scalar::Null).map_or(0, Posting::len);
                Accumulator::Count(count(field.present.len() - nulls)?)
            }
            // Only Missing and Null can precede the first numeric entry.
            Min => Accumulator::Extreme(field.entries.keys().find_map(number)),
            Max => Accumulator::Extreme(field.entries.get_max().and_then(|(key, _)| number(key))),
            Sum | Avg => {
                // Aliases and average scales share the same unrounded total.
                if let Some(previous) = aggregates[..index].iter().position(|other| {
                    matches!(other.function, Sum | Avg) && other.field == aggregate.field
                }) {
                    values[previous].clone()
                } else {
                    total(field, cancellation)?
                }
            }
        };
    }
    Ok(true)
}

fn count(rows: usize) -> Result<u64> {
    u64::try_from(rows).map_err(|_| exhausted("count overflow"))
}

fn number(key: &Scalar) -> Option<Exact> {
    match key {
        Scalar::Number(value) => Some(Exact::Big(value.clone())),
        _ => None,
    }
}

fn total(field: &FieldIndex, cancellation: &QueryCancellation) -> Result<Accumulator> {
    let mut sum = BigDecimal::zero();
    let mut inputs = 0;
    for (key, posting) in &field.entries {
        cancellation.check()?;
        if let Scalar::Number(value) = key {
            // Scalar postings are disjoint, so the input count is at most rows.
            let weight = count(posting.len())?;
            inputs += weight;
            sum += value * weight;
        }
    }
    Ok(Accumulator::Sum {
        count: inputs,
        sum: Exact::Big(sum),
    })
}

#[cfg(test)]
mod tests;
