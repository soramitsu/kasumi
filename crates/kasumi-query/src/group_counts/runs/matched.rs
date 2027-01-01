//! Isolate the run counter with the same posting membership on both paths.
use super::{IdSet, Posting, QueryCancellation, matching_tail};
use crate::paired_bench::{CountTail, compare};
use std::sync::Arc;

fn run(timed: bool) {
    let cancel = QueryCancellation::default();
    for (name, n, expected) in [
        ("empty", 0, 0),
        ("miss", 64, 0),
        ("single", 1, 1),
        ("partial", 64, 32),
        ("full", 64, 64),
        ("copied", 64, 64),
        ("mixed", 64, 64),
        ("long", 256, 256),
    ] {
        // The seed is already counted by the caller. For a partial run
        // remove just one member so later hits cannot inflate the count.
        let keys: Vec<Arc<str>> = (0usize..1024)
            .map(|i| {
                let width = if name == "mixed" {
                    [7, 8, 9, 16, 17][i % 5]
                } else {
                    8
                };
                format!("{i:04}{}", "\0".repeat(width - 4)).into()
            })
            .collect();
        let selected = Posting::from_set(
            &keys[..=n]
                .iter()
                .map(|id| {
                    if name == "copied" {
                        Arc::from(id.as_ref())
                    } else {
                        id.clone()
                    }
                })
                .collect::<IdSet>(),
        );
        let group = if name == "miss" {
            Posting::One(keys[0].clone())
        } else {
            let mut owners: IdSet = keys.iter().cloned().collect();
            if expected < n {
                owners.remove(&keys[expected + 1]);
            }
            Posting::Many(owners)
        };
        assert_eq!(selected.len(), n + 1);
        assert_eq!(
            Arc::ptr_eq(selected.get_min().unwrap(), &keys[0]),
            name != "copied"
        );
        assert_eq!(
            selected
                .iter()
                .skip(1)
                .take_while(|id| group.contains(id))
                .count(),
            expected,
            "{name}"
        );
        for rust in [false, true] {
            CountTail.with_rust(rust, || {
                let mut ids = selected.iter().peekable();
                assert_eq!(ids.next(), Some(&keys[0]));
                let matched = matching_tail(&mut ids, &group, &cancel).unwrap();
                assert_eq!(matched, expected as u64, "{name}");
                assert!(ids.eq(selected.iter().skip(1 + expected)), "{name}");

                if n != 0 {
                    let stop = expected.min(n - 1);
                    let token = QueryCancellation::after_checks(stop);
                    let mut ids = selected.iter().peekable();
                    ids.next();
                    let err = matching_tail(&mut ids, &group, &token).unwrap_err();
                    assert_eq!(err.message, "query work cancelled");
                    assert!(ids.eq(selected.iter().skip(1 + stop)), "{name}");
                }
            });
        }
        if timed {
            let measure = |&(posting, group): &(&Posting, &Posting), rust| {
                let mut ids = posting.iter().peekable();
                ids.next();
                CountTail.with_rust(rust, || matching_tail(&mut ids, group, &cancel).unwrap())
            };
            compare(
                &format!("matched_tail_scan_{name}"),
                &[(&selected, &group)],
                if expected <= 1 { 512 } else { 16 },
                |case| measure(case, false),
                |case| measure(case, true),
            );
        }
    }
}

#[test]
fn tail_matches_preserve_the_first_miss_and_cancelled_candidate() {
    run(false);
}

#[test]
#[ignore = "paired release-mode matched counts in posting tails"]
fn bench_makoto_matched_tail_scan() {
    run(true);
}
