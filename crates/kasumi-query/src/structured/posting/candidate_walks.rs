//! Exercise the candidate collector with the dictionary and universe already built.
use super::{
    take_candidate,
    walks::{fixture, key},
};
use crate::{
    QueryCancellation, QueryMemory, QueryWorkspace,
    paired_bench::{
        CountCandidateEstimate, CountCandidateLimit, CountCandidateReplace, CountCandidateShorter,
        Counts, compare,
    },
    scalar::{exhausted, scalar},
    structured::{DocumentPostings, FieldIndex, IdSet, Test},
};
use kasumi_types::{ErrorCode, Result, ScalarType};
use std::{ops::Range, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Space {
    Unused,
    Merge,
    Fallback,
}

impl QueryWorkspace for Space {
    fn ensure_peak(&mut self, _: u64) -> Result<()> {
        match self {
            Self::Unused => panic!("unexpected second cursor"),
            Self::Merge => Ok(()),
            Self::Fallback => Err(exhausted("no space for a second cursor")),
        }
    }
}

// Use a second allocation for equal IDs so returning an owner from the
// wrong side of an intersection cannot pass by comparing string contents.
fn ids(range: Range<usize>) -> IdSet {
    range.map(|i| Arc::from(format!("d{i:04}"))).collect()
}

fn owners(source: &IdSet, range: Range<usize>) -> IdSet {
    range
        .map(|i| Arc::clone(source.get(format!("d{i:04}").as_str()).unwrap()))
        .collect()
}

struct Walk<'a> {
    field: &'a FieldIndex,
    test: Test<'a>,
    universe: &'a IdSet,
    whole: bool,
    resident: bool,
    space: Space,
    expected: IdSet,
    polls: usize,
    mask: u8,
}

impl Walk<'_> {
    fn collect(
        &self,
        cap: usize,
        cancel: &QueryCancellation,
        memory: &mut QueryMemory<Space>,
    ) -> Result<IdSet> {
        self.field.candidates(
            &self.test,
            self.universe,
            self.whole,
            self.resident,
            cap,
            cancel,
            memory,
        )
    }

    fn check(&self, label: &str) {
        let cap = self.expected.len();
        let _ = take_candidate();
        let cancel = QueryCancellation::after_checks(self.polls);
        let mut memory = QueryMemory::empty(self.space);
        let actual = self.collect(cap, &cancel, &mut memory).unwrap();
        assert_eq!(take_candidate(), self.mask, "{label}");
        assert_eq!(actual, self.expected, "{label}");
        for id in &actual {
            assert!(Arc::ptr_eq(id, self.expected.get(id).unwrap()), "{label}");
        }
        assert!(cancel.check().is_err(), "{label}");
        assert_eq!(
            memory.peak_bytes() > 0,
            self.space == Space::Merge,
            "{label}"
        );
        assert_eq!(memory.live_bytes(), 0);

        if cap > 0 {
            // A whole union preflights the second posting after three
            // input polls and two key polls, before reinserting any IDs.
            let polls = if self.whole {
                self.polls.min(5)
            } else {
                self.polls
            };
            let token = QueryCancellation::after_checks(polls);
            let mut memory = QueryMemory::empty(self.space);
            let error = self.collect(cap - 1, &token, &mut memory).unwrap_err();
            assert_eq!(error.code, ErrorCode::ResourceExhausted);
            assert_eq!(error.message, "query candidate budget exceeded", "{label}");
            assert_eq!(memory.live_bytes(), 0);
            if self.whole {
                assert!(token.check().is_err(), "{label}");
            }
        }
        if self.polls > 0 {
            let stop = QueryCancellation::after_checks(self.polls - 1);
            let mut memory = QueryMemory::empty(self.space);
            let error = self.collect(cap, &stop, &mut memory).unwrap_err();
            assert_eq!(error.message, "query work cancelled", "{label}");
            assert_eq!(memory.live_bytes(), 0);
        }
    }

    fn run(&self, label: &str, timed: bool) {
        let cancel = QueryCancellation::default();
        for (scope, component, bit) in [
            ("estimate_walk", CountCandidateEstimate, 1),
            ("replace_walk", CountCandidateReplace, 2),
            ("shorter_walk", CountCandidateShorter, 4),
            ("limit_walk", CountCandidateLimit, 8),
            ("walk", Counts, self.mask),
        ] {
            if self.mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || self.check(label));
            }
            if timed {
                let execute = |walk: &Self, rust| {
                    component.with_rust(rust, || {
                        walk.collect(
                            walk.expected.len(),
                            &cancel,
                            &mut QueryMemory::empty(walk.space),
                        )
                        .unwrap()
                    })
                };
                compare(
                    &format!("candidate_{scope}_{label}"),
                    std::slice::from_ref(self),
                    16,
                    |walk| execute(walk, false),
                    |walk| execute(walk, true),
                );
            }
        }
    }
}

fn whole_walks(timed: bool) {
    let kind = ScalarType::String;
    let a = key(kind, 0);
    let b = key(kind, 1);
    let tree = fixture(kind, 32, 1, 48);
    Walk {
        field: &tree.fields["/bucket"],
        test: Test::Eq(&a),
        universe: &tree.ids,
        whole: true,
        resident: true,
        space: Space::Unused,
        expected: owners(&tree.ids, 0..32),
        polls: 0,
        mask: 1 | 2 | 8,
    }
    .run("first", timed);

    let values = [b.clone(), a.clone(), a.clone()];
    for (label, first_end, second_start, inserts) in [
        ("grow", 16, 16, 16),
        ("equal", 24, 24, 24),
        ("keep", 32, 32, 16),
        ("overlap", 32, 16, 32),
    ] {
        // The final case calls the private union directly on two array
        // postings. Public validation rejects IN on an array. Here 64
        // posting entries cover 48 distinct IDs and the cap is exactly 48.
        let kind = if first_end > second_start {
            ScalarType::StringArray
        } else {
            kind
        };
        let mut field = FieldIndex {
            kind,
            share_strings: false,
            max_posting_len: 1,
            equal_pairs: 0,
            entries: Default::default(),
            present: tree.ids.clone(),
        };
        for (i, id) in tree.ids.iter().enumerate() {
            let mut row = DocumentPostings::new(id, 1);
            if i < first_end {
                field.insert(scalar(Some(&a), Some(kind)).unwrap(), &mut row);
            }
            if i >= second_start {
                field.insert(scalar(Some(&b), Some(kind)).unwrap(), &mut row);
            }
        }
        Walk {
            field: &field,
            test: Test::In(&values),
            universe: &tree.ids,
            whole: true,
            resident: true,
            space: Space::Unused,
            expected: tree.ids.clone(),
            polls: 5 + inserts,
            mask: 1 | 2 | 8,
        }
        .run(label, timed);
    }
}

fn subset_walks(timed: bool) {
    use Space::{Fallback, Merge, Unused};
    let kind = ScalarType::String;
    let value = key(kind, 0);
    // Equal sizes keep the posting on the left. Denial of a second
    // cursor adds a cancellation poll before the fallback probes.
    for (label, posted, selected, matched, space, polls) in [
        ("posting", 64, 32..112, 32..64, Merge, 64),
        ("tie", 64, 32..96, 32..64, Merge, 64),
        ("universe", 64, 32..80, 32..64, Merge, 64),
        ("fallback", 64, 32..96, 32..64, Fallback, 65),
        ("probe", 8, 4..260, 4..8, Unused, 8),
        ("single", 1, 0..5, 0..1, Unused, 0),
        ("miss", 1, 1..6, 0..0, Unused, 0),
    ] {
        let tree = fixture(kind, posted, 1, 260);
        let universe = ids(selected);
        let source = if posted <= universe.len() {
            &tree.ids
        } else {
            &universe
        };
        Walk {
            field: &tree.fields["/bucket"],
            test: Test::Eq(&value),
            universe: &universe,
            whole: false,
            resident: true,
            space,
            expected: owners(source, matched),
            polls,
            mask: if posted == 1 { 8 } else { 4 | 8 },
        }
        .run(label, timed);
    }

    // An independent source may include IDs absent from the resident index.
    let tree = fixture(kind, 64, 1, 64);
    let universe = ids(32..80);
    Walk {
        field: &tree.fields["/bucket"],
        test: Test::Exists(false),
        universe: &universe,
        whole: false,
        resident: false,
        space: Unused,
        expected: owners(&universe, 64..80),
        polls: 48,
        mask: 8,
    }
    .run("absent", timed);
}

#[test]
fn whole_candidates_preserve_owners_poll_order_and_saturated_caps() {
    whole_walks(false);
}

#[test]
fn subset_candidates_preserve_owners_cursor_fallback_and_caps() {
    subset_walks(false);
}

#[test]
#[ignore = "paired release-mode prepared candidate collection"]
fn bench_makoto_candidate_walks() {
    whole_walks(true);
    subset_walks(true);
}
