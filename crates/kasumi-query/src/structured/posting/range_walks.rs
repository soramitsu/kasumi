//! Time the actual range walks with the field index and bounds prepared.
//! A visit charges values. Cardinality additionally charges every matching ID.
use super::{
    Stage, take_range,
    walks::{fixture, key},
};
use crate::{
    QueryCancellation,
    paired_bench::{
        CountRangeLimit, CountRangeRows, CountRangeValues, CountRangeVisit, Counts, compare,
    },
    scalar::exhausted,
    structured::ScalarRange,
};
use kasumi_types::{ErrorCode, ScalarType};
use std::ops::Bound::{Excluded, Included, Unbounded};

#[derive(Clone, Copy)]
enum Walk {
    Visit,
    Cardinality,
}

fn run(timed: bool) {
    use Stage::{Cardinality as Counted, Visit as Visited};
    use Walk::{Cardinality, Visit};
    let cancel = QueryCancellation::default();
    let kind = ScalarType::String;
    // In the last two cases either the eighth singleton cannot be
    // visited or the third posting (lengths 3, 3, 2, 2) exceeds the ID cap.
    for (label, walk, rows, width, cap, expected) in [
        ("capped", Visit, 9, 4, 4, Visited(4, true)),
        ("capped_over", Visit, 9, 4, 3, Visited(4, false)),
        ("zero", Cardinality, 1, 1, 0, Visited(1, false)),
        ("one", Cardinality, 1, 1, 1, Counted(1, 1, true)),
        ("exact", Cardinality, 8, 2, 8, Counted(8, 2, true)),
        (
            "mixed",
            Cardinality,
            11,
            7,
            usize::MAX,
            Counted(11, 7, true),
        ),
        ("long", Cardinality, 257, 129, 257, Counted(257, 129, true)),
        ("visit_over", Cardinality, 8, 8, 7, Visited(8, false)),
        ("row_over", Cardinality, 10, 4, 7, Counted(8, 3, false)),
    ] {
        let tree = fixture(kind, rows, width, 512);
        let end = key(kind, width);
        let range = ScalarRange::new(&tree.fields["/bucket"], Unbounded, Excluded(&end)).unwrap();
        let (polls, accepted) = match expected {
            Visited(n, ok) | Counted(_, n, ok) => (n, ok),
            Stage::Uncapped(_) => unreachable!(),
        };
        let accumulates = matches!(walk, Cardinality) && cap > 0;
        let execute = |range: &ScalarRange<'_>, token: &QueryCancellation| match walk {
            Visit => {
                // The callback observes every admitted posting without
                // applying a second limit to the number of IDs.
                let mut totals = (0, 0);
                range
                    .visit(Some(cap), token, |posting| {
                        totals.0 += posting.len();
                        totals.1 += 1;
                        Ok(())
                    })
                    .map(|()| totals)
            }
            Cardinality => range.cardinality(cap, token),
        };
        for (scope, component, reached) in [
            ("visit_walk", CountRangeVisit, true),
            ("rows_walk", CountRangeRows, accumulates),
            ("values_walk", CountRangeValues, accumulates),
            ("limit_walk", CountRangeLimit, accumulates),
            ("walk", Counts, true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_range();
                    let token = QueryCancellation::after_checks(polls);
                    let result = execute(&range, &token);
                    assert_eq!(take_range(), Some(expected), "{label}");
                    if accepted {
                        assert_eq!(result.unwrap(), (rows, width), "{label}");
                    } else {
                        let err = result.unwrap_err();
                        assert_eq!(err.code, ErrorCode::ResourceExhausted);
                        assert_eq!(err.message, "query candidate budget exceeded", "{label}");
                    }
                    assert!(token.check().is_err(), "{label}");
                    // Cancellation on the last poll wins even if the next
                    // visit or its posting would have exceeded the budget.
                    let stop = QueryCancellation::after_checks(polls - 1);
                    let err = execute(&range, &stop).unwrap_err();
                    assert_eq!(err.message, "query work cancelled", "{label}");
                    assert_eq!(take_range(), None);
                });
            }
            if timed {
                let measure = |range: &ScalarRange<'_>, rust| {
                    component.with_rust(rust, || {
                        execute(range, &cancel).map_err(|err| (err.code, err.message))
                    })
                };
                compare(
                    &format!("range_{scope}_{label}"),
                    std::slice::from_ref(&range),
                    if width > 128 { 32 } else { 256 },
                    |range| measure(range, false),
                    |range| measure(range, true),
                );
            }
        }
    }
}

#[test]
fn range_walks_charge_values_and_rows_separately() {
    run(false);
}

#[test]
fn range_visits_check_limits_before_callbacks_and_propagate_the_first_error() {
    let kind = ScalarType::String;
    let tree = fixture(kind, 9, 4, 512);
    let field = &tree.fields["/bucket"];
    let end = key(kind, 4);
    let range = ScalarRange::new(field, Unbounded, Excluded(&end)).unwrap();
    let expected: Vec<_> = field.entries.values().take(4).collect();
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            for cap in [None, Some(0), Some(2), Some(4)] {
                let limit = cap.unwrap_or(4);
                let token = QueryCancellation::after_checks((limit + 1).min(4));
                let mut seen = 0;
                let result = range.visit(cap, &token, |posting| {
                    assert!(std::ptr::eq(posting, expected[seen]));
                    seen += 1;
                    Ok(())
                });
                assert_eq!(seen, limit);
                let stage = match cap {
                    None => Stage::Uncapped(4),
                    Some(n) if n < 4 => Stage::Visit(n + 1, false),
                    Some(_) => Stage::Visit(4, true),
                };
                assert_eq!(take_range(), Some(stage));
                if limit < 4 {
                    assert_eq!(
                        result.unwrap_err().message,
                        "query candidate budget exceeded"
                    );
                } else {
                    result.unwrap();
                }
                assert!(token.check().is_err());
            }
            // A subset skips the value cap but still polls before each
            // callback. The second posting must not reach the callback.
            let stop = QueryCancellation::after_checks(1);
            let mut seen = 0;
            let result = range.visit(None, &stop, |_| {
                seen += 1;
                Ok(())
            });
            assert_eq!(result.unwrap_err().message, "query work cancelled");
            assert_eq!(seen, 1);

            let token = QueryCancellation::after_checks(2);
            let mut seen = 0;
            let result = range.visit(Some(2), &token, |_| {
                seen += 1;
                if seen == 2 {
                    return Err(exhausted("callback stopped"));
                }
                Ok(())
            });
            assert_eq!(result.unwrap_err().message, "callback stopped");
            assert_eq!(seen, 2);
            assert!(!token.is_cancelled());
            assert!(token.check().is_err());
        });
    }
}

#[test]
fn empty_ranges_never_poll_or_invoke_the_callback() {
    let kind = ScalarType::String;
    let tree = fixture(kind, 9, 4, 512);
    let field = &tree.fields["/bucket"];
    let first = key(kind, 0);
    // Both a valid interval before the first key and inconsistent bounds.
    for lower in [Unbounded, Included(&first)] {
        let range = ScalarRange::new(field, lower, Excluded(&first)).unwrap();
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let token = QueryCancellation::after_checks(0);
                range.visit(None, &token, |_| unreachable!()).unwrap();
                assert_eq!(range.cardinality(0, &token).unwrap(), (0, 0));
                assert!(!token.is_cancelled());
            });
        }
    }
}

#[test]
#[ignore = "paired release-mode visits and scalar range cardinality"]
fn bench_makoto_range_walks() {
    run(true);
}
