//! Use the original per-row range checks as the reference for both codecs.
use super::*;
use std::ops::Bound::{Excluded, Included, Unbounded};

pub(super) fn per_row<C: Codec>(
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
    let mut previous: Option<&[u8]> = None;
    for (key, id) in rows {
        if !C::valid_row(key, lower, upper, previous, descending)
            || kasumi_types::validate_name(id).is_err()
        {
            return Err(corrupt());
        }
        previous = Some(key);
    }
    Ok(())
}

fn parity(
    rows: &[(Vec<u8>, String)],
    lo: Bound<&[u8]>,
    hi: Bound<&[u8]>,
    descending: bool,
) -> bool {
    let outcome = |result: Result<()>| result.map_err(|e| (e.code, e.message));
    let original = outcome(per_row::<Rust>(rows, lo, hi, descending));
    assert_eq!(
        outcome(Rust::check_window(rows, lo, hi, descending)),
        original,
        "{rows:?} {lo:?} {hi:?} descending={descending}"
    );
    #[cfg(feature = "makoto-tuples")]
    assert_eq!(
        outcome(Selected::check_window(rows, lo, hi, descending)),
        original,
        "{rows:?} {lo:?} {hi:?} descending={descending}"
    );
    original.is_ok()
}

#[test]
fn endpoint_checks_match_every_small_window_and_bound_pair() {
    // Include a prefix pair, repeated keys, inversions, contradictory
    // bounds, empty windows and singletons for both directions.
    let keys: [&[u8]; 3] = [&[1], &[1, 0], &[2]];
    let mut bounds = vec![Unbounded];
    for key in keys {
        bounds.extend([Included(key), Excluded(key)]);
    }
    for len in 0..=4 {
        for mut code in 0..keys.len().pow(len) {
            let rows: OrderedTupleWindow = (0..len)
                .map(|i| {
                    let key = keys[code % keys.len()];
                    code /= keys.len();
                    (key.to_vec(), format!("doc-{i}"))
                })
                .collect();
            for &lo in &bounds {
                for &hi in &bounds {
                    for descending in [false, true] {
                        parity(&rows, lo, hi, descending);
                    }
                }
            }
        }
    }
}

#[test]
fn endpoint_checks_reject_corruption_at_every_position() {
    for descending in [false, true] {
        let mut rows: OrderedTupleWindow = (0..=ORDERED_TUPLE_WINDOW)
            .map(|i| {
                let mut key = vec![1; MAX_ORDERED_TUPLE_BYTES];
                key[MAX_ORDERED_TUPLE_BYTES - 1] = i as u8;
                (key, format!("doc-{i}"))
            })
            .collect();
        if descending {
            rows.reverse();
        }
        let valid = |rows: &[_]| parity(rows, Unbounded, Unbounded, descending);
        assert!(!valid(&rows));
        rows.pop();
        assert!(valid(&rows));
        for i in 0..rows.len() {
            let mut bad = rows.clone();
            // The extra byte preserves strict order, isolating the size check.
            bad[i].0.push(0);
            assert!(!valid(&bad));
            bad[i].0.clear();
            assert!(!valid(&bad));
            bad[i].0.clone_from(&rows[i].0);
            bad[i].1.clear();
            assert!(!valid(&bad));
            if i > 0 {
                bad[i].1.clone_from(&rows[i].1);
                bad.swap(i - 1, i);
                assert!(!valid(&bad));
            }
        }
    }
}
