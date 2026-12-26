//! Differential checks against the original Rust tuple implementation.
use super::*;
use crate::scalar::decimal;
use kasumi_types::{ArchivedDocument, Document, ScalarType};
use serde_json::json;
use std::ops::Bound::{Excluded, Included, Unbounded};

fn check(key: Vec<Scalar>) {
    let (prefix, complete) = Rust::parts(&key, true);
    assert_eq!(Selected::parts(&key, true), (prefix.clone(), complete));
    assert_eq!(Selected::parts(&key, false), Rust::parts(&key, false));
    assert_eq!(encode(&key), Rust::encode(&key));
    if !complete {
        assert_eq!(prefix.len(), MAX_ORDERED_TUPLE_BYTES);
        let probes: [&[u8]; 4] = [&[0], &prefix[..prefix.len() - 1], &prefix, &[6]];
        for native in probes {
            assert_eq!(
                Selected::compare_overflow::<Rust>(native, &key),
                Rust::compare_overflow::<Rust>(native, &key)
            );
            assert_eq!(
                compare_overflow(native, &key),
                Rust::compare_overflow::<Rust>(native, &key)
            );
        }
        assert!(compare_overflow(&prefix, &key).is_lt());
    }
    for bound in [Included(key.clone()), Excluded(key)] {
        for lower in [false, true] {
            assert_eq!(range_bound(&bound, lower), Rust::range_bound(&bound, lower));
        }
        if !complete {
            assert_eq!(range_bound(&bound, true), Excluded(prefix.clone()));
            assert_eq!(range_bound(&bound, false), Included(prefix.clone()));
        }
    }
}

#[test]
fn mixed_components_and_unbounded_limits() {
    for lower in [false, true] {
        assert_eq!(
            range_bound(&Unbounded, lower),
            Rust::range_bound(&Unbounded, lower)
        );
    }
    check(vec![]);
    let values = [
        Scalar::Missing,
        Scalar::Null,
        Scalar::Boolean(false),
        Scalar::Boolean(true),
        Scalar::Number(decimal("-1.25e-1000").unwrap()),
        Scalar::Number(decimal("0").unwrap()),
        Scalar::Number(decimal("10.50e1000").unwrap()),
        Scalar::String("".into()),
        Scalar::String("東\0京".into()),
        Scalar::UpperBound,
    ];
    for a in &values {
        for b in &values {
            check(vec![a.clone(), b.clone()]);
        }
    }
}

#[test]
fn every_cut_across_escape_terminator_next_tag_and_numeric_payload() {
    // One tag precedes the padding. With 718 bytes of padding the final
    // available byte holds the zero, leaving its escape marker outside.
    for pad in MAX_ORDERED_TUPLE_BYTES - 32..=MAX_ORDERED_TUPLE_BYTES + 1 {
        for tail in ["", "\0", "\0\0", "東京"] {
            let text = Scalar::String(format!("{}{tail}", "x".repeat(pad)).into());
            check(vec![text.clone()]);
            check(vec![
                text,
                Scalar::Number(decimal("-10.25").unwrap()),
                Scalar::UpperBound,
            ]);
        }
    }
    check(vec![
        Scalar::Boolean(true),
        Scalar::String("\0".repeat(4096).into()),
    ]);
}

#[test]
fn sparse_null_invalid_and_oversized_record_projections() {
    let fields = [
        IndexField {
            path: "/a~1b/~0".into(),
            kind: ScalarType::String,
        },
        IndexField {
            path: "/price".into(),
            kind: ScalarType::Decimal,
        },
        IndexField {
            path: "/paid".into(),
            kind: ScalarType::Boolean,
        },
    ];
    for body in [
        json!({"a/b":{"~":"円\0"},"price":"-1.200","paid":false}),
        json!({"a/b":{"~":null},"price":null,"paid":true}),
        json!({"a/b":{"~":"abc"},"paid":false}),
        json!({"a/b":{"~":"abc"},"price":12,"paid":true}),
        json!({"a/b":{"~":"\0".repeat(360)},"price":12,"paid":true}),
    ] {
        let archived = ArchivedDocument {
            version: 1,
            archive_id: "archive".into(),
            chunk_index: 0,
            document_sha256: "digest".into(),
            document_bytes: 100,
            indexed_fields: fields
                .iter()
                .filter_map(|field| Some((field.path.clone(), body.pointer(&field.path)?.clone())))
                .collect(),
        };
        let live = Document {
            id: "doc".into(),
            version: 1,
            body,
        };
        for record in [Record::Live(&live), Record::Archived(&archived)] {
            assert_eq!(
                ordered_record_tuple(&fields, record).map_err(|e| (e.code, e.message)),
                Rust::ordered_record_tuple(&fields, record).map_err(|e| (e.code, e.message))
            );
        }
    }
}

#[test]
fn byte_order_and_seek_rows_preserve_every_endpoint_mode() {
    let bytes = [
        vec![],
        vec![0],
        vec![0, 0],
        vec![0, 1],
        vec![0, 255],
        vec![1],
        vec![5, 1, 0],
        vec![255],
        vec![255; 719],
        vec![255; 720],
        vec![255; 721],
    ];
    let mut bounds = vec![Unbounded];
    for key in &bytes {
        bounds.extend([Included(key.as_slice()), Excluded(key.as_slice())]);
        for other in &bytes {
            assert_eq!(Selected::compare(key, other), Rust::compare(key, other));
            assert_eq!(Selected::compare_c(key, other), Rust::compare(key, other));
            assert_eq!(
                Selected::compare_rank(key, other),
                (Rust::compare(key, other) as i8 + 1) as u8
            );
        }
    }
    for key in &bytes {
        for &lo in &bounds {
            for &hi in &bounds {
                for descending in [false, true] {
                    for previous in
                        std::iter::once(None).chain(bytes[1..].iter().map(|p| Some(p.as_slice())))
                    {
                        assert_eq!(
                            Selected::valid_row(key, lo, hi, previous, descending),
                            Rust::valid_row(key, lo, hi, previous, descending),
                            "key {:?} lo {:?} hi {:?} previous {:?} descending {}",
                            key,
                            lo,
                            hi,
                            previous,
                            descending,
                        );
                        assert_eq!(
                            Selected::valid_row_c(key, lo, hi, previous, descending),
                            Rust::valid_row(key, lo, hi, previous, descending),
                            "key {:?} lo {:?} hi {:?} previous {:?} descending {}",
                            key,
                            lo,
                            hi,
                            previous,
                            descending,
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn partial_fields_fill_exactly_the_remaining_budget() {
    for tag in 0..=6 {
        for n in [
            0, 1, 3, 7, 357, 358, 359, 716, 717, 718, 719, 720, 721, 2048,
        ] {
            for step in [1, 2, 17, 4096] {
                let input: Vec<_> = (0..n)
                    .map(|i| if (i + 1) % step == 0 { 0 } else { 255 })
                    .collect();
                let make = || FieldValue {
                    tag,
                    bytes: std::borrow::Cow::Borrowed(input.as_slice()),
                };
                for used in 0..=MAX_ORDERED_TUPLE_BYTES {
                    // A preceding sequence of single-byte null fields consumes this prefix.
                    let mut r = Rust(vec![1; used]);
                    let mut m = Selected::default();
                    m.prefill_for_test(used);
                    assert_eq!(m.part(make()), r.part(make()));
                    assert_eq!(
                        m.finish(),
                        r.finish(),
                        "tag {tag}, length {n}, used {used}, step {step}"
                    );
                }
            }
        }
    }
}

#[test]
fn inline_and_c_match_every_bound_flag_and_byte_position() {
    for (a, b, c) in (0..8).map(|i| (i & 1 != 0, i & 2 != 0, i & 4 != 0)) {
        assert_eq!(Selected::inclusive(a, b, c), Rust::inclusive(a, b, c));
        assert_eq!(Selected::inclusive_c(a, b, c), Rust::inclusive(a, b, c));
    }
    let x = [128; MAX_ORDERED_TUPLE_BYTES];
    let mut y = x;
    for i in 0..x.len() {
        for b in [0, 127, 129, 255] {
            y[i] = b;
            assert_eq!(Selected::compare(&x, &y), Rust::compare(&x, &y));
            assert_eq!(Selected::compare_c(&x, &y), Rust::compare(&x, &y));
        }
        y[i] = 128;
    }
}
