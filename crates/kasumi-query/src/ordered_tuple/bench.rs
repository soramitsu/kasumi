//! Compare complete codec operations and individual exported functions.
//! Inputs and the reference values used to create them stay outside the timer.
use super::window_tests::per_row;
use super::*;
use crate::paired_bench::compare;
use kasumi_types::{Document, ScalarType};
use std::borrow::Cow;
use std::ops::Bound::{Excluded, Included};

fn field(bytes: &[u8]) -> FieldValue<'_> {
    FieldValue {
        tag: 5,
        bytes: Cow::Borrowed(bytes),
    }
}

fn one_field<C: Codec>(input: &[u8]) -> (Vec<u8>, bool) {
    let mut c = C::default();
    let complete = c.part(field(input));
    (c.finish(), complete)
}

// Give the original Rust escape loop the same fixed buffer and final copy
// as the Makoto path to isolate the cost of growing a Vec.
fn fixed_field(input: &[u8]) -> (Vec<u8>, bool) {
    let mut out = [0; MAX_ORDERED_TUPLE_BYTES];
    let mut len = 0;
    let complete = rust_part(field(input), |byte| {
        if len == out.len() {
            return false;
        }
        out[len] = byte;
        len += 1;
        true
    });
    (out[..len].to_vec(), complete)
}

#[test]
#[ignore = "paired release-mode ordered tuple benchmark"]
fn bench_makoto_tuples() {
    let inputs: Vec<_> = (0..256)
        .map(|i| format!("zone-{:04}\0event-{i:08}", i % 17))
        .collect();
    compare(
        "field",
        &inputs,
        32,
        |x| one_field::<Selected>(x.as_bytes()),
        |x| one_field::<Rust>(x.as_bytes()),
    );
    compare(
        "field_fixed",
        &inputs,
        32,
        |x| one_field::<Selected>(x.as_bytes()),
        |x| fixed_field(x.as_bytes()),
    );
    let keys: Vec<_> = inputs
        .iter()
        .enumerate()
        .map(|(i, s)| {
            vec![
                Scalar::String(s.as_str().into()),
                Scalar::Boolean(i % 2 == 0),
                Scalar::Number(crate::scalar::decimal(&format!("-{i}.25")).unwrap()),
            ]
        })
        .collect();
    compare(
        "encode",
        &keys,
        32,
        |x| Selected::encode(x),
        |x| Rust::encode(x),
    );

    let fields = [
        ("/region", ScalarType::String),
        ("/paid", ScalarType::Boolean),
        ("/n", ScalarType::Number),
    ]
    .map(|(path, kind)| IndexField {
        path: path.into(),
        kind,
    });
    let docs: Vec<_> = inputs
        .iter()
        .enumerate()
        .map(|(i, s)| Document {
            id: format!("id-{i}"),
            version: 1,
            body: serde_json::json!({"region":s, "paid":i%2==0,"n":i}),
        })
        .collect();
    compare(
        "record",
        &docs,
        16,
        |doc| Selected::ordered_record_tuple(&fields, Record::Live(doc)).unwrap(),
        |doc| Rust::ordered_record_tuple(&fields, Record::Live(doc)).unwrap(),
    );

    let modes: Vec<_> = (0..256)
        .map(|i| (i & 1 != 0, i & 2 != 0, i & 4 != 0))
        .collect();
    compare(
        "inclusive",
        &modes,
        1024,
        |&(c, r, l)| Selected::inclusive(c, r, l),
        |&(c, r, l)| Rust::inclusive(c, r, l),
    );
    compare(
        "inclusive_c",
        &modes,
        1024,
        |&(c, r, l)| Selected::inclusive_c(c, r, l),
        |&(c, r, l)| Rust::inclusive(c, r, l),
    );
    for (name, bounds) in [
        ("range", keys.clone()),
        (
            "range_cut",
            inputs
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    vec![Scalar::String(
                        format!("{}{s}", "k".repeat(706 + i % 24)).into(),
                    )]
                })
                .collect(),
        ),
    ] {
        let requests: Vec<_> = bounds
            .into_iter()
            .enumerate()
            .map(|(i, k)| {
                let bound = if i % 2 == 0 { Included(k) } else { Excluded(k) };
                (bound, i % 4 < 2)
            })
            .collect();
        compare(
            name,
            &requests,
            16,
            |(b, l)| Selected::range_bound(b, *l),
            |(b, l)| Rust::range_bound(b, *l),
        );
    }

    let overflows: Vec<_> = inputs
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let key = vec![Scalar::String(format!("{}{}", s, "p".repeat(800)).into())];
            // Every probe must itself be storable. The tag, the single
            // escape and the terminator consume four bytes in addition to s.
            let mut probe = format!("{}{}", s, "p".repeat(MAX_ORDERED_TUPLE_BYTES - 4 - s.len()));
            match i % 3 {
                0 => probe.replace_range(..1, "a"),
                1 => probe.replace_range(probe.len() - 1.., "q"),
                _ => {} // The terminator sorts before the longer payload.
            }
            let native = Rust::encode(&[Scalar::String(probe.into())]).unwrap();
            assert_eq!(native.len(), MAX_ORDERED_TUPLE_BYTES);
            assert!(Rust::encode(&key).is_none());
            (native, key)
        })
        .collect();
    compare(
        "overflow",
        &overflows,
        8,
        |(p, k)| Selected::compare_overflow::<Selected>(p, k),
        |(p, k)| Rust::compare_overflow::<Rust>(p, k),
    );

    compare(
        "overflow_mixed",
        &overflows,
        8,
        |(p, k)| Selected::compare_overflow::<Rust>(p, k),
        |(p, k)| Rust::compare_overflow::<Rust>(p, k),
    );

    let lengths = [
        1, 2, 3, 4, 5, 7, 8, 9, 12, 16, 17, 23, 32, 33, 50, 63, 64, 65, 127, 720,
    ];
    for (name, size) in [
        ("tiny", 4),
        ("short", 16),
        ("medium", 64),
        ("long", MAX_ORDERED_TUPLE_BYTES),
        ("mixed", 0),
    ] {
        let count = if size == 0 { lengths.len() * 16 } else { 256 };
        let pairs: Vec<_> = (0..count)
            .map(|i| {
                let n = if size == 0 {
                    lengths[(i / 4) % lengths.len()]
                } else {
                    size
                };
                let a = vec![i as u8; n];
                let mut b = a.clone();
                match i % 4 {
                    0 => b[0] ^= 1,
                    1 => b[n - 1] ^= 1,
                    2 => b.truncate(n - 1),
                    _ => {}
                }
                (a, b)
            })
            .collect();
        compare(
            &format!("compare_{name}"),
            &pairs,
            64,
            |(a, b)| Selected::compare(a, b),
            |(a, b)| Rust::compare(a, b),
        );
        compare(
            &format!("compare_c_{name}"),
            &pairs,
            64,
            |(a, b)| Selected::compare_c(a, b),
            |(a, b)| Rust::compare(a, b),
        );
    }
    for (name, n) in [("short", 16), ("long", MAX_ORDERED_TUPLE_BYTES)] {
        // Accepted pages use long common prefixes, including both endpoint keys.
        let windows: Vec<_> = (0..32)
            .map(|i| {
                let prefix = char::from(b'A' + i).to_string().repeat(n - 5);
                let key =
                    |j| Rust::encode(&[Scalar::String(format!("{prefix}{j:02}").into())]).unwrap();
                let mut rows: OrderedTupleWindow =
                    (1..=16).map(|j| (key(j), format!("doc-{j:02}"))).collect();
                let descending = i % 2 != 0;
                if descending {
                    rows.reverse();
                }
                (rows, key(1), key(16), descending)
            })
            .collect();
        for (rows, lo, hi, d) in &windows {
            per_row::<Rust>(rows, Included(lo), Included(hi), *d).unwrap();
        }
        // Exercise both bounds and the predecessor in isolation. Alternate
        // valid steps with duplicate keys that must be rejected.
        let rows: Vec<_> = windows
            .iter()
            .flat_map(|(rows, lo, hi, d)| {
                (1..rows.len()).map(move |i| {
                    let previous = if i % 2 == 0 {
                        &rows[i].0
                    } else {
                        &rows[i - 1].0
                    };
                    (
                        rows[i].0.as_slice(),
                        lo.as_slice(),
                        hi.as_slice(),
                        previous.as_slice(),
                        *d,
                    )
                })
            })
            .collect();
        compare(
            &format!("valid_row_{name}"),
            &rows,
            32,
            |&(key, lo, hi, prev, d)| {
                Selected::valid_row(key, Included(lo), Included(hi), Some(prev), d)
            },
            |&(key, lo, hi, prev, d)| {
                Rust::valid_row(key, Included(lo), Included(hi), Some(prev), d)
            },
        );
        compare(
            &format!("valid_row_c_{name}"),
            &rows,
            32,
            |&(key, lo, hi, prev, d)| {
                Selected::valid_row_c(key, Included(lo), Included(hi), Some(prev), d)
            },
            |&(key, lo, hi, prev, d)| {
                Rust::valid_row(key, Included(lo), Included(hi), Some(prev), d)
            },
        );
        compare(
            &format!("valid_step_{name}"),
            &rows,
            32,
            |&(key, _, _, prev, d)| {
                Selected::valid_row(key, Bound::Unbounded, Bound::Unbounded, Some(prev), d)
            },
            |&(key, _, _, prev, d)| {
                Rust::valid_row(key, Bound::Unbounded, Bound::Unbounded, Some(prev), d)
            },
        );
        compare(
            &format!("valid_step_c_{name}"),
            &rows,
            32,
            |&(key, _, _, prev, d)| {
                Selected::valid_row_c(key, Bound::Unbounded, Bound::Unbounded, Some(prev), d)
            },
            |&(key, _, _, prev, d)| {
                Rust::valid_row(key, Bound::Unbounded, Bound::Unbounded, Some(prev), d)
            },
        );
        // Retain the original per-row workload, then compare the optimized
        // implementation with each Rust algorithm on these same windows.
        compare(
            &format!("window_{name}"),
            &windows,
            16,
            |(rows, lo, hi, d)| per_row::<Selected>(rows, Included(lo), Included(hi), *d).is_ok(),
            |(rows, lo, hi, d)| per_row::<Rust>(rows, Included(lo), Included(hi), *d).is_ok(),
        );
        compare(
            &format!("window_endpoints_{name}"),
            &windows,
            16,
            |(rows, lo, hi, d)| {
                Selected::check_window(rows, Included(lo), Included(hi), *d).is_ok()
            },
            |(rows, lo, hi, d)| per_row::<Rust>(rows, Included(lo), Included(hi), *d).is_ok(),
        );
        compare(
            &format!("window_control_{name}"),
            &windows,
            16,
            |(rows, lo, hi, d)| {
                Selected::check_window(rows, Included(lo), Included(hi), *d).is_ok()
            },
            |(rows, lo, hi, d)| Rust::check_window(rows, Included(lo), Included(hi), *d).is_ok(),
        );
    }
}
