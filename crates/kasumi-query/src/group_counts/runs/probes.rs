//! Measure the posting walk with group labels supplied in place of document
//! reads. Stop at the same eight-seed boundary as collect_runs.
use super::{
    Arc, FieldIndex, IdSet, Peekable, Posting, PostingIter, QueryCancellation, Scalar, ScalarType,
    sample::Sample, schedule::Schedule,
};
use crate::{
    paired_bench::{CountSample, CountSchedule, CountSeed, Counts},
    structured::posting_pairs,
};

struct Input {
    postings: Vec<Posting>,
    field: FieldIndex,
}

#[derive(Debug, PartialEq)]
struct Walk<'a> {
    seeds: usize,
    counted: u64,
    opportunity: usize,
    sampled: [&'a str; 8],
    full: bool,
}

impl Input {
    fn walk(
        &self,
        cancel: &QueryCancellation,
        mut visit: impl FnMut(&Arc<str>, u64, usize, &mut Peekable<PostingIter<'_>>),
    ) -> Walk<'_> {
        let mut schedule = Schedule::new();
        let mut seeds = 0;
        let mut counted = 0;
        let mut sample = Sample::new(self.field.present.len());
        let mut sampled = [""; 8];
        'postings: for posting in &self.postings {
            cancel.check().unwrap();
            let mut ids = posting.iter().peekable();
            while let Some(seed) = ids.next() {
                let value = Scalar::Boolean(seed.ends_with('b'));
                let run = schedule
                    .run(Some(&mut ids), &self.field, &value, cancel)
                    .unwrap();
                seeds += 1;
                counted += run;
                visit(seed, run, schedule.opportunity(), &mut ids);
                if let Some(slot) = sample.record(run) {
                    sampled[slot] = seed;
                    if sample.full() {
                        break 'postings;
                    }
                }
            }
        }
        Walk {
            seeds,
            counted,
            opportunity: schedule.opportunity(),
            sampled,
            full: sample.full(),
        }
    }
}

#[derive(Clone, Copy)]
enum Suite {
    Schedule,
    Sample,
}

fn check(suite: Suite, name: &str, parts: &[&str], steps: &[(usize, usize)], timed: bool) {
    let mut postings = Vec::new();
    let mut groups = [IdSet::new(), IdSet::new()];
    let mut present = IdSet::new();
    // Each part is a disjoint filter posting. The table specifies the run
    // length and next opportunity by hand. Derive the seed and first
    // untouched ID from these lengths before building the ordered sets.
    let mut expected = Vec::new();
    // With more than eight candidates, only the initial singletons can
    // enter the sample. A single verified hit disables all later slots.
    let matched: usize = parts.iter().map(|s| s.len()).sum();
    let slots = if matched > 8 {
        steps.iter().take_while(|&&(run, _)| run == 1).count()
    } else {
        0
    };
    assert!(slots <= 8);
    let mut runs = steps.iter();
    for labels in parts {
        let mut ids = Vec::new();
        for label in labels.chars() {
            let id: Arc<str> = format!("{:07}{label}", present.len()).into();
            groups[usize::from(label == 'b')].insert(id.clone());
            present.insert(id.clone());
            ids.push(id);
        }
        let mut pos = 0;
        while pos < ids.len() {
            let Some(&(len, next)) = runs.next() else {
                assert_eq!(slots, 8);
                break;
            };
            let seed = ids[pos].clone();
            pos += len;
            assert!(pos <= ids.len());
            expected.push((seed, len as u64, next, ids.get(pos).cloned()));
        }
        postings.push(Posting::from_set(&ids.into_iter().collect()));
    }
    assert!(runs.next().is_none());
    let field = FieldIndex {
        kind: ScalarType::Boolean,
        share_strings: false,
        max_posting_len: groups.iter().map(IdSet::len).max().unwrap(),
        equal_pairs: groups.iter().map(|g| posting_pairs(g.len())).sum(),
        entries: groups
            .iter()
            .enumerate()
            .filter(|(_, ids)| !ids.is_empty())
            .map(|(i, ids)| (Scalar::Boolean(i == 1), Posting::from_set(ids)))
            .collect(),
        present,
    };
    let input = Input { postings, field };
    let total = if slots == 8 { 8 } else { matched };
    let mut sampled = [""; 8];
    for (slot, (seed, ..)) in sampled[..slots].iter_mut().zip(&expected) {
        *slot = seed.as_ref();
    }
    let outcome = Walk {
        seeds: steps.len(),
        counted: total as u64,
        opportunity: steps.last().unwrap().1,
        sampled,
        full: slots == 8,
    };
    let cancel = QueryCancellation::default();
    // Counts also switches membership and the verified tail counter.
    let (prefix, components) = match suite {
        Suite::Schedule => (
            "schedule",
            &[
                ("only_walk", CountSchedule),
                ("seed_walk", CountSeed),
                ("walk", Counts),
            ][..],
        ),
        Suite::Sample => (
            "sample",
            &[("only_walk", CountSample), ("walk", Counts)][..],
        ),
    };
    for &(label, component) in components {
        for rust in [true, false] {
            let mut seen = Vec::new();
            let result = component.with_rust(rust, || {
                input.walk(&cancel, |seed, run, next, tail| {
                    seen.push((seed.clone(), run, next, tail.peek().copied().cloned()));
                })
            });
            assert_eq!(seen, expected, "{name} {label} rust={rust}");
            assert_eq!(result, outcome, "{name} {label} rust={rust}");
        }
        if timed {
            component.compare(
                &format!("{prefix}_{label}_{name}"),
                &[&input],
                match total {
                    1 => 4096,
                    2..=16 => 512,
                    _ => 16,
                },
                |&case| case.walk(&cancel, |_, _, _, _| {}),
            );
        }
    }
}

const MISSES: &[(usize, usize)] = &[
    (1, 2),
    (1, 3),
    (1, 4),
    (1, 5),
    (1, 6),
    (1, 7),
    (1, 8),
    (1, 9),
];

fn run(suite: Suite, timed: bool) {
    let case =
        |name, parts: &[&str], steps: &[(usize, usize)]| check(suite, name, parts, steps, timed);
    if let Suite::Sample = suite {
        case(
            "seven",
            &["abababa"],
            &[(1, 2), (1, 3), (1, 4), (1, 5), (1, 6), (1, 7), (1, 7)],
        );
        case("nine", &["ababababa"], MISSES);
        // The first hit prevents fallback even after ten later singletons.
        case(
            "early",
            &["aabababababa"],
            &[
                (2, 1),
                (1, 2),
                (1, 3),
                (1, 4),
                (1, 5),
                (1, 6),
                (1, 7),
                (1, 8),
                (1, 9),
                (1, 10),
                (1, 10),
            ],
        );
        // Fill slot seven on the last ID of a posting. Leave the entire
        // final posting for the caller's merge.
        case(
            "split",
            &["aba", "b", "ab", "a", "b", "aa"],
            &[
                (1, 2),
                (1, 3),
                (1, 3),
                (1, 3),
                (1, 4),
                (1, 4),
                (1, 4),
                (1, 4),
            ],
        );
    } else {
        case("single", &["a"], &[(1, 1)]);
        case("long", &[&"a".repeat(257)], &[(257, 1)]);
        // The third seed has a matching neighbour, but probing resumes at four.
        case(
            "skipped",
            &["abaaab"],
            &[(1, 2), (1, 3), (1, 4), (2, 1), (1, 1)],
        );
        case(
            "reset",
            &["ababbaaabbaa"],
            &[(1, 2), (1, 3), (1, 4), (2, 1), (3, 1), (2, 1), (2, 1)],
        );
    }
    // Exactly eight rows do not enable the fallback. The final empty
    // tail leaves opportunity eight pending.
    case(
        match suite {
            Suite::Schedule => "miss",
            Suite::Sample => "eight",
        },
        &["abababab"],
        &[
            (1, 2),
            (1, 3),
            (1, 4),
            (1, 5),
            (1, 6),
            (1, 7),
            (1, 8),
            (1, 8),
        ],
    );
    // Preserve the pending opportunity across two empty tails.
    case(
        "postings",
        &["aba", "b", "aaabbaa"],
        &[
            (1, 2),
            (1, 3),
            (1, 3),
            (1, 3),
            (1, 4),
            (2, 1),
            (2, 1),
            (2, 1),
        ],
    );
    case(
        "eighth",
        &["ababababbaa"],
        &[
            (1, 2),
            (1, 3),
            (1, 4),
            (1, 5),
            (1, 6),
            (1, 7),
            (1, 8),
            (2, 1),
            (2, 1),
        ],
    );
    case("fallback", &["ababababaaaa"], MISSES);
}

#[test]
fn probes_preserve_seed_positions_and_pending_opportunities() {
    run(Suite::Schedule, false);
}

#[test]
#[ignore = "paired release-mode probe scheduling and seed counts in posting walks"]
fn bench_makoto_schedule_walk() {
    run(Suite::Schedule, true);
}

#[test]
fn sample_saves_exact_singleton_prefix_across_postings() {
    run(Suite::Sample, false);
}

#[test]
#[ignore = "paired release-mode eight-seed sampling in posting walks"]
fn bench_makoto_sample_walk() {
    run(Suite::Sample, true);
}
