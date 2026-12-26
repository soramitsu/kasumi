//! Canonical ordered components for a bounded compound directory key.
//! Missing fields make a tuple sparse. A tuple exceeding the native key
//! budget remains a valid unique tuple and keeps its generation's fallback.
use crate::{FieldValue, Record, Scalar, structured::record_value};
use kasumi_types::{IndexField, Result};
use std::{cmp::Ordering, ops::Bound};

/// Leaves room for the collection and fixed ordinal in a 1 KiB page key.
pub const MAX_ORDERED_TUPLE_BYTES: usize = 720;
pub const ORDERED_TUPLE_WINDOW: usize = 16;
pub type OrderedTupleWindow = Vec<(Vec<u8>, String)>;

#[cfg(feature = "makoto-tuples")]
mod makoto;
#[cfg(feature = "makoto-tuples")]
use makoto::Makoto as Selected;
#[cfg(not(feature = "makoto-tuples"))]
type Selected = Rust;

// Select byte comparisons and row validation independently of encoding.
#[cfg(feature = "makoto-seek")]
type Seek = Selected;
#[cfg(not(feature = "makoto-seek"))]
type Seek = Rust;

#[cfg(all(test, feature = "makoto-tuples"))]
mod bench;
#[cfg(all(test, feature = "makoto-tuples"))]
mod parity;
#[cfg(test)]
mod window_tests;

// Keep scalar normalization, missing fields, resource limits and errors
// identical. Only the codec and byte-order decisions vary by implementation.
trait Codec: Default {
    fn len(&self) -> usize;
    fn part(&mut self, value: FieldValue<'_>) -> bool;
    fn finish(self) -> Vec<u8>;
    fn inclusive(complete: bool, requested: bool, lower: bool) -> bool;
    fn compare(a: &[u8], b: &[u8]) -> Ordering;
    fn valid_row(
        key: &[u8],
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        previous: Option<&[u8]>,
        descending: bool,
    ) -> bool;

    fn check_window(
        rows: &[(Vec<u8>, String)],
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        descending: bool,
    ) -> Result<()> {
        let corrupt = || {
            kasumi_types::Error::new(
                kasumi_types::ErrorCode::Corruption,
                "compound directory returned an invalid ordered window",
            )
        };
        if rows.len() > ORDERED_TUPLE_WINDOW {
            return Err(corrupt());
        }
        // Strict order between every adjacent pair makes the two extrema
        // sufficient for range membership. A singleton needs both bounds.
        let last = rows.len().saturating_sub(1);
        let (min, max) = if descending { (last, 0) } else { (0, last) };
        let mut previous: Option<&[u8]> = None;
        for (i, (key, id)) in rows.iter().enumerate() {
            let lo = if i == min { lower } else { Bound::Unbounded };
            let hi = if i == max { upper } else { Bound::Unbounded };
            if !Self::valid_row(key, lo, hi, previous, descending)
                || kasumi_types::validate_name(id).is_err()
            {
                return Err(corrupt());
            }
            previous = Some(key);
        }
        Ok(())
    }

    fn parts(key: &[Scalar], keep_prefix: bool) -> (Vec<u8>, bool) {
        let mut result = Self::default();
        for scalar in key {
            let value = if *scalar == Scalar::UpperBound {
                FieldValue {
                    tag: 6,
                    bytes: std::borrow::Cow::Borrowed(&[]),
                }
            } else {
                FieldValue::from_scalar(scalar)
            };
            if (!keep_prefix && value.bytes.len() > MAX_ORDERED_TUPLE_BYTES - result.len())
                || !result.part(value)
            {
                return (result.finish(), false);
            }
        }
        (result.finish(), true)
    }

    fn encode(key: &[Scalar]) -> Option<Vec<u8>> {
        let (result, complete) = Self::parts(key, false);
        complete.then_some(result)
    }

    /// Every stored key is at most M bytes. For a longer limit, a stored key
    /// equal to its first M bytes sorts strictly before the complete limit.
    /// This remains true if the cut splits a zero escape or a tuple terminator.
    fn range_bound(bound: &Bound<Vec<Scalar>>, lower: bool) -> Bound<Vec<u8>> {
        let (key, inclusive) = match bound {
            Bound::Included(key) => (key, true),
            Bound::Excluded(key) => (key, false),
            Bound::Unbounded => return Bound::Unbounded,
        };
        let (prefix, complete) = Self::parts(key, true);
        let inclusive = Self::inclusive(complete, inclusive, lower);
        if inclusive {
            Bound::Included(prefix)
        } else {
            Bound::Excluded(prefix)
        }
    }

    /// Compare an entire native key against an oversized typed tuple without
    /// materializing the latter. Equal prefixes sort before the longer tuple.
    fn compare_overflow<Order: Codec>(native: &[u8], overflow: &[Scalar]) -> Ordering {
        let (prefix, complete) = Self::parts(overflow, true);
        debug_assert!(!complete);
        Order::compare(native, &prefix).then(Ordering::Less)
    }

    /// Encode the same logical key directly from a live or archived projection.
    fn ordered_record_tuple(fields: &[IndexField], record: Record<'_>) -> Result<Option<Vec<u8>>> {
        let mut result = Self::default();
        for field in fields {
            let Some(value) = record_value(record, &field.path) else {
                return Ok(None);
            };
            let value = FieldValue::predicate(value, field.kind)?;
            if value.bytes.len() > MAX_ORDERED_TUPLE_BYTES - result.len() || !result.part(value) {
                return Ok(None);
            }
        }
        Ok(Some(result.finish()))
    }
}

#[cfg(any(test, not(feature = "makoto-seek")))]
#[derive(Default)]
struct Rust(Vec<u8>);

#[cfg(any(test, not(feature = "makoto-seek")))]
impl Codec for Rust {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn part(&mut self, value: FieldValue<'_>) -> bool {
        let out = &mut self.0;

        let mut push = |byte| {
            if out.len() == MAX_ORDERED_TUPLE_BYTES {
                return false;
            }
            out.push(byte);
            true
        };
        rust_part(value, &mut push)
    }

    fn finish(self) -> Vec<u8> {
        self.0
    }

    fn inclusive(complete: bool, requested: bool, lower: bool) -> bool {
        if complete { requested } else { !lower }
    }

    fn compare(a: &[u8], b: &[u8]) -> Ordering {
        a.cmp(b)
    }

    fn valid_row(
        key: &[u8],
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        previous: Option<&[u8]>,
        descending: bool,
    ) -> bool {
        use std::ops::RangeBounds;
        !key.is_empty()
            && key.len() <= MAX_ORDERED_TUPLE_BYTES
            && RangeBounds::<[u8]>::contains(&(lower, upper), key)
            && previous.is_none_or(|last| if descending { last > key } else { last < key })
    }
}

#[cfg(any(test, not(feature = "makoto-seek")))]
fn rust_part(value: FieldValue<'_>, mut push: impl FnMut(u8) -> bool) -> bool {
    if !push(value.tag) {
        return false;
    }
    if matches!(value.tag, 4 | 5) {
        for &byte in value.bytes.as_ref() {
            if !push(byte) || (byte == 0 && !push(255)) {
                return false;
            }
        }
        if !push(0) || !push(1) {
            return false;
        }
    }
    true
}

pub(crate) fn check_window(
    rows: &[(Vec<u8>, String)],
    lower: Bound<&[u8]>,
    upper: Bound<&[u8]>,
    descending: bool,
) -> Result<()> {
    Seek::check_window(rows, lower, upper, descending)
}

pub(crate) fn encode(key: &[Scalar]) -> Option<Vec<u8>> {
    Selected::encode(key)
}

pub(crate) fn range_bound(bound: &Bound<Vec<Scalar>>, lower: bool) -> Bound<Vec<u8>> {
    Selected::range_bound(bound, lower)
}

pub(crate) fn compare_overflow(native: &[u8], overflow: &[Scalar]) -> Ordering {
    Selected::compare_overflow::<Seek>(native, overflow)
}

/// Encode the same logical key directly from a live or archived projection.
pub fn ordered_record_tuple(fields: &[IndexField], record: Record<'_>) -> Result<Option<Vec<u8>>> {
    Selected::ordered_record_tuple(fields, record)
}

/// Immutable full-order checkpoint rows carry an ordinal, a complete typed
/// tuple digest and the ID of the document that owns its original values.
#[derive(Debug)]
pub struct RankedOwner {
    pub rank: u64,
    pub digest: [u8; 32],
    pub id: String,
}

pub enum RankedCompound<'a> {
    Count(u64),
    Owner {
        rank: u64,
        digest: [u8; 32],
        id: &'a str,
    },
}
pub(crate) fn ranked_bound(bound: &Bound<Vec<Scalar>>) -> std::ops::Bound<Vec<FieldValue<'_>>> {
    bound.as_ref().map(|parts| {
        parts
            .iter()
            .map(|part| {
                if *part == Scalar::UpperBound {
                    FieldValue {
                        tag: 6,
                        bytes: std::borrow::Cow::Borrowed(&[]),
                    }
                } else {
                    FieldValue::from_scalar(part)
                }
            })
            .collect()
    })
}

fn tuple_digest<'a>(parts: impl IntoIterator<Item = Result<FieldValue<'a>>>) -> Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"kasumi.checkpoint.ranked.compound.v1");
    for part in parts {
        let part = part?;
        hash.update([part.tag]);
        hash.update((part.bytes.len() as u64).to_be_bytes());
        hash.update(&part.bytes);
    }
    Ok(hash.finalize().into())
}

pub(crate) fn ranked_scalar_digest(tuple: &[Scalar]) -> [u8; 32] {
    tuple_digest(tuple.iter().map(|part| Ok(FieldValue::from_scalar(part))))
        .expect("immutable scalar encoding")
}

fn ranked_component<'a>(field: &IndexField, record: Record<'a>) -> Result<FieldValue<'a>> {
    let raw = record_value(record, &field.path).ok_or_else(|| {
        kasumi_types::Error::new(
            kasumi_types::ErrorCode::Corruption,
            "ranked tuple field absent from document",
        )
    })?;
    FieldValue::predicate(raw, field.kind)
}

pub fn ranked_record_digest(fields: &[IndexField], record: Record<'_>) -> Result<[u8; 32]> {
    tuple_digest(fields.iter().map(|field| ranked_component(field, record)))
}

pub(crate) fn compare_ranked_record(
    fields: &[IndexField],
    record: Record<'_>,
    target: &[FieldValue<'_>],
) -> Result<std::cmp::Ordering> {
    for (field, limit) in fields.iter().zip(target) {
        let value = ranked_component(field, record)?;
        let order = value
            .tag
            .cmp(&limit.tag)
            .then_with(|| value.bytes.cmp(&limit.bytes));
        if !order.is_eq() {
            return Ok(order);
        }
    }
    Ok(fields.len().cmp(&target.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scalar::decimal;
    #[test]
    fn seek_windows_enforce_the_bound_and_progress_in_both_directions() {
        use std::ops::Bound::{Excluded, Included, Unbounded};
        let rows = |keys: &[u8]| -> OrderedTupleWindow {
            keys.iter()
                .map(|&key| (vec![key], format!("id{key}")))
                .collect()
        };
        check_window(&rows(&[2, 3]), Excluded(&[1]), Included(&[3]), false).unwrap();
        check_window(&rows(&[3, 2]), Excluded(&[1]), Included(&[3]), true).unwrap();
        for keys in [&[3, 1][..], &[2, 2], &[1], &[4]] {
            assert_eq!(
                check_window(&rows(keys), Excluded(&[1]), Included(&[3]), false)
                    .unwrap_err()
                    .code,
                kasumi_types::ErrorCode::Corruption
            );
        }
        assert!(
            check_window(
                &rows(&[1; ORDERED_TUPLE_WINDOW + 1]),
                Unbounded,
                Unbounded,
                false
            )
            .is_err()
        );
        assert!(check_window(&[(vec![1], String::new())], Unbounded, Unbounded, false).is_err());
    }
    #[test]
    fn very_long_seek_bounds_preserve_order_for_every_storable_key() {
        use std::ops::{Bound, RangeBounds};
        let long = "k".repeat(MAX_ORDERED_TUPLE_BYTES - 4);
        let stored = [
            vec![Scalar::Null],
            vec![Scalar::String(long.clone().into())],
            vec![Scalar::String(format!("{long}a").into())],
            vec![Scalar::String(format!("{long}b").into())],
            vec![Scalar::String(long.clone().into()), Scalar::Boolean(true)],
            vec![Scalar::String("z".into())],
        ];
        let limits = [
            vec![Scalar::String(
                format!("{long}a{}", "a".repeat(4096)).into(),
            )],
            vec![Scalar::String(format!("{long}\0x").into())],
            vec![
                Scalar::String(long.into()),
                Scalar::String("k".repeat(1024).into()),
            ],
            vec![Scalar::UpperBound],
        ];
        for limit in limits {
            for original in [Bound::Included(limit.clone()), Bound::Excluded(limit)] {
                for tuple in &stored {
                    let native = encode(tuple).expect("stored key fits");
                    for lower in [true, false] {
                        let capped = range_bound(&original, lower);
                        let logical = if lower {
                            (original.as_ref(), Bound::Unbounded)
                        } else {
                            (Bound::Unbounded, original.as_ref())
                        };
                        let physical = if lower {
                            (capped.as_ref(), Bound::Unbounded)
                        } else {
                            (Bound::Unbounded, capped.as_ref())
                        };
                        assert_eq!(logical.contains(tuple), physical.contains(&native));
                    }
                }
            }
        }
    }
    #[test]
    fn bounded_compound_encoding_matches_scalar_order_including_prefixes_and_sentinels() {
        let fields = vec![
            Scalar::Null,
            Scalar::Boolean(false),
            Scalar::Boolean(true),
            Scalar::Number(decimal("-20.5").unwrap()),
            Scalar::Number(decimal("-1.2").unwrap()),
            Scalar::Number(decimal("0").unwrap()),
            Scalar::Number(decimal("1.21").unwrap()),
            Scalar::String("".into()),
            Scalar::String("a".into()),
            Scalar::String("a\0".into()),
            Scalar::String("a\0z".into()),
            Scalar::String("aa".into()),
            Scalar::String("é".into()),
            Scalar::UpperBound,
        ];
        let mut tuples = vec![vec![]];
        for field in &fields {
            tuples.push(vec![field.clone()]);
            for other in &fields {
                tuples.push(vec![field.clone(), other.clone()]);
            }
        }
        tuples.sort();
        let encoded = tuples
            .iter()
            .map(|tuple| encode(tuple).unwrap())
            .collect::<Vec<_>>();
        assert!(encoded.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            encode(&[Scalar::String(
                "x".repeat(MAX_ORDERED_TUPLE_BYTES - 3).into()
            )])
            .is_some()
        );
        assert!(
            encode(&[Scalar::String(
                "x".repeat(MAX_ORDERED_TUPLE_BYTES - 2).into()
            )])
            .is_none()
        );
        assert!(
            encode(&[Scalar::String(
                "\0".repeat(MAX_ORDERED_TUPLE_BYTES / 2).into()
            )])
            .is_none()
        );
    }
}
