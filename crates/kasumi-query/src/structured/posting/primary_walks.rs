//! Replay a primary directory through both callers. A separate model lists
//! every poll and reservation in order, so neither implementation supplies
//! the expected failure, peak or cancellation point of the other.
use super::{
    primary::{FINISH, GROW, LIST, RESIDENT, SET, UNIVERSE, take_primary},
    walks::Capacity,
};
use crate::{
    CollectionRecords, DocumentSource, Header, QueryCancellation, QueryIndexes, QueryMemory,
    QueryWorkspace, ReadFailure, ReadResult, Record, SourceIdentity,
    allocation::{string_clone_bytes, vec_bytes},
    paired_bench::{
        Component, CountPrimaryFinish, CountPrimaryGrow, CountPrimaryList, CountPrimaryResident,
        CountPrimarySet, CountPrimaryUniverse, Counts, compare,
    },
    source_test_utils::{FixtureQueries, ResidentSource, pending},
    structured::{IdSet, Node},
    workspace::imbl_iterator_bytes,
};
use kasumi_types::{
    CollectionDefinition, CollectionState, Document, Error, ErrorCode, Limits, QueryRequest, Result,
};
use std::{cell::RefCell, collections::BTreeMap, io, rc::Rc};

const BASE: u64 = 17;
const ROWS: [&str; 3] = ["r1", "r2", "r3"];
const LIMITED: ErrorCode = ErrorCode::ResourceExhausted;

struct Directory<'a> {
    rows: ResidentSource<'a>,
    ids: &'a [String],
    available: bool,
    fault: bool,
}

impl CollectionRecords for Directory<'_> {
    type Failure = io::Error;
    fn identity(&self) -> SourceIdentity<'_> {
        self.rows.identity()
    }
    fn definition(&self) -> &CollectionDefinition {
        self.rows.definition()
    }
    fn visit_records(
        &self,
        _: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        unreachable!()
    }
}

impl DocumentSource for Directory<'_> {
    fn indexes(&self) -> &QueryIndexes {
        self.rows.indexes
    }
    fn with_record<T>(
        &self,
        _: &str,
        _: Option<u64>,
        _: &QueryCancellation,
        _: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        unreachable!()
    }
    fn header_after<T>(
        &self,
        _: Option<&str>,
        _: &QueryCancellation,
        _: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        unreachable!()
    }
    fn visit_primary_ids(
        &self,
        token: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        for id in self.ids {
            token.check()?;
            lend(id)?;
        }
        if self.fault {
            return Err(ReadFailure::Source(io::Error::other("directory failed")));
        }
        Ok(self.available)
    }
}

// Record each new peak in order. Refuse the first one above the allowance.
struct Ledger(u64, Rc<RefCell<Vec<u64>>>);

impl QueryWorkspace for Ledger {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        self.1.borrow_mut().push(bytes);
        if bytes > self.0 {
            return Err(Error::new(LIMITED, "directory workspace refused"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Path {
    /// Fill the result vector straight from the selected directory.
    List,
    /// The same request when only the logical row roots are installed.
    Logical,
    /// Collect the candidate set of an unindexed collection.
    Set,
}

type Outcome = std::result::Result<Vec<String>, (Option<ErrorCode>, String)>;

#[derive(Debug, PartialEq, Eq)]
struct Run {
    outcome: Outcome,
    peaks: Vec<u64>,
    live: u64,
    reached: u8,
}

struct Model {
    polls: usize,
    used: usize,
    allowance: u64,
    live: u64,
    peaks: Vec<u64>,
    reached: u8,
}

type Step<T = ()> = std::result::Result<T, (Option<ErrorCode>, String)>;

fn fail<T>(code: ErrorCode, message: &str) -> Step<T> {
    Err((Some(code), message.into()))
}

impl Model {
    fn poll(&mut self) -> Step {
        if self.used == self.polls {
            return fail(LIMITED, "query work cancelled");
        }
        self.used += 1;
        Ok(())
    }

    fn reserve(&mut self, bytes: u64) -> Step {
        let live = self.live + bytes;
        if live > self.peaks.last().copied().unwrap_or(0) {
            self.peaks.push(live);
            if live > self.allowance {
                return fail(LIMITED, "directory workspace refused");
            }
        }
        self.live = live;
        Ok(())
    }

    // Poll, compare with the predecessor, check the limit, then allocate.
    fn admit(
        &mut self,
        path: Path,
        out: &mut Vec<String>,
        slots: &mut usize,
        id: &str,
        cap: usize,
    ) -> Step {
        self.poll()?;
        self.reached |= if path == Path::Set { SET } else { LIST };
        if out
            .last()
            .is_some_and(|last| last.as_bytes() >= id.as_bytes())
        {
            return fail(ErrorCode::Corruption, "unordered primary directory");
        }
        if out.len() as u128 + 1 > cap as u128 {
            return fail(LIMITED, "query candidate budget exceeded");
        }
        let text = string_clone_bytes(id).unwrap();
        if path == Path::Set {
            self.reserve(2048 + 16 + text)?;
        } else {
            if out.len() == *slots {
                self.reached |= GROW;
                let next = cap.min(if *slots < 16 { 32 } else { *slots * 2 });
                self.reserve(vec_bytes::<String>(next).unwrap())?;
                self.live -= vec_bytes::<String>(*slots).unwrap();
                *slots = next;
            }
            self.reserve(text)?;
        }
        out.push(id.to_owned());
        Ok(())
    }

    fn walk(&mut self, case: &Case, path: Path) -> Step<Vec<String>> {
        if path == Path::Set {
            self.reached |= UNIVERSE;
        }
        self.poll()?;
        if path != Path::Set {
            self.reserve(case.cap as u64 * 128)?;
        }
        let (mut out, mut slots) = (Vec::new(), 0);
        for id in &case.ids {
            self.poll()?;
            self.admit(path, &mut out, &mut slots, id, case.cap)?;
        }
        if case.fault {
            return Err((None, "directory failed".into()));
        }
        self.reached |= FINISH;
        if !case.available {
            if !case.ids.is_empty() {
                return fail(ErrorCode::Corruption, "partial primary directory");
            }
            if path == Path::List {
                return self.resident(case.cap);
            }
            for id in ROWS {
                self.admit(path, &mut out, &mut slots, id, case.cap)?;
            }
        }
        if path == Path::Set {
            self.reached |= RESIDENT;
            self.poll()?;
        }
        Ok(out)
    }

    // The source declined before lending. Copy the collection's own ID set.
    fn resident(&mut self, cap: usize) -> Step<Vec<String>> {
        self.poll()?;
        self.reached |= UNIVERSE | RESIDENT;
        self.poll()?;
        if ROWS.len() > cap {
            return fail(LIMITED, "query candidate budget exceeded");
        }
        self.reserve(vec_bytes::<String>(ROWS.len()).unwrap())?;
        let iterator = imbl_iterator_bytes().unwrap();
        self.reserve(iterator)?;
        for id in ROWS {
            self.poll()?;
            self.reserve(string_clone_bytes(id).unwrap())?;
        }
        self.live -= iterator;
        Ok(ROWS.map(String::from).into())
    }

    fn run(case: &Case, path: Path, polls: usize, allowance: u64) -> (Run, usize) {
        let mut model = Self {
            polls,
            used: 0,
            allowance,
            live: BASE,
            peaks: vec![BASE],
            reached: 0,
        };
        let outcome = model.walk(case, path);
        // A failed list belongs to a scope. The candidate set's caller owns
        // the scope for its charges, so this inner function keeps them.
        let live = match (&outcome, path) {
            (Ok(ids), Path::List | Path::Logical) => {
                let slots = if case.available || path == Path::Logical {
                    grown(ids.len(), case.cap)
                } else {
                    ids.len()
                };
                let text: u64 = ids.iter().map(|id| string_clone_bytes(id).unwrap()).sum();
                BASE + vec_bytes::<String>(slots).unwrap() + text
            }
            (Err(_), Path::List | Path::Logical) => BASE,
            _ => model.live,
        };
        let run = Run {
            outcome,
            peaks: model.peaks,
            live,
            reached: model.reached,
        };
        (run, model.used)
    }
}

/// Final slots after the vector fills one page at a time.
fn grown(ids: usize, cap: usize) -> usize {
    let mut slots = 0;
    while slots < ids {
        slots = cap.min(if slots < 16 { 32 } else { slots * 2 });
    }
    slots
}

struct Case {
    label: &'static str,
    ids: Vec<String>,
    cap: usize,
    available: bool,
    fault: bool,
}

struct Fixture {
    rows: BTreeMap<String, CollectionState>,
    resident: QueryIndexes,
    logical: QueryIndexes,
}

impl Fixture {
    fn new() -> Self {
        let definition: CollectionDefinition = serde_json::from_value(serde_json::json!({
            "name": "docs", "schema": {"type": "object"}, "write_mode": "mutable",
            "retention_class": "operational", "strict_read_audit": false, "indexes": []
        }))
        .unwrap();
        let documents = ROWS
            .iter()
            .map(|id| {
                let document = Document {
                    id: (*id).into(),
                    version: 1,
                    body: serde_json::json!({}),
                };
                (id.to_string(), pending(document))
            })
            .collect();
        let rows = BTreeMap::from([(
            "docs".into(),
            CollectionState {
                definition: definition.into(),
                documents,
                archived_documents: Default::default(),
                archived_document_bytes: 0,
                data_epoch: 1,
            },
        )]);
        let resident = QueryIndexes::build_fixture(&rows).unwrap();
        let logical = resident.with_collection_id_sources(&rows).unwrap();
        Self {
            rows,
            resident,
            logical,
        }
    }

    fn source<'a>(&'a self, case: &'a Case, path: Path) -> Directory<'a> {
        Directory {
            rows: ResidentSource {
                collection: &self.rows["docs"],
                indexes: if path == Path::List {
                    &self.resident
                } else {
                    &self.logical
                },
            },
            ids: &case.ids,
            available: case.available,
            fault: case.fault,
        }
    }
}

fn execute<W: QueryWorkspace>(
    source: &Directory<'_>,
    path: Path,
    cap: usize,
    token: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> ReadResult<Vec<String>, io::Error> {
    let indexes = source.indexes();
    if path == Path::Set {
        let ids = candidates(source, &Node::All, None, cap, token, memory)?;
        return Ok(ids.iter().map(|id| id.to_string()).collect());
    }
    let limits = Limits {
        max_query_candidates: cap,
        ..Limits::default()
    };
    indexes.indexed_candidate_ids(source, &QueryRequest::new("docs"), &limits, token, memory)
}

fn candidates<W: QueryWorkspace>(
    source: &Directory<'_>,
    node: &Node<'_>,
    restricted: Option<&IdSet>,
    cap: usize,
    token: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> ReadResult<IdSet, io::Error> {
    source.indexes().collections["docs"]
        .fallback_candidates(source, node, restricted, false, false, cap, token, memory)
}

fn failure(error: ReadFailure<io::Error>) -> (Option<ErrorCode>, String) {
    match error {
        ReadFailure::Query(e) => (Some(e.code), e.message),
        ReadFailure::Source(e) => (None, e.to_string()),
    }
}

fn observe(source: &Directory<'_>, case: &Case, path: Path, polls: usize, allowance: u64) -> Run {
    let peaks = Rc::new(RefCell::new(Vec::new()));
    let mut memory = QueryMemory::new(Ledger(allowance, peaks.clone()), BASE).unwrap();
    let token = QueryCancellation::after_checks(polls);
    let _ = take_primary();
    let outcome = execute(source, path, case.cap, &token, &mut memory).map_err(failure);
    Run {
        outcome,
        peaks: peaks.take(),
        live: memory.live_bytes(),
        reached: take_primary(),
    }
}

fn cases() -> Vec<Case> {
    let numbered = |n: usize| (0..n).map(|i| format!("d{i:05}")).collect::<Vec<_>>();
    let text = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let shared = "p".repeat(1024);
    let long: Vec<_> = (0..40).map(|i| format!("{shared}{i:02}")).collect();
    let swap = |n: usize, i: usize| {
        let mut ids = numbered(n);
        ids.swap(i, i + 1);
        ids
    };
    let repeat = |n: usize, i: usize| {
        let mut ids = numbered(n);
        ids[i + 1] = ids[i].clone();
        ids
    };
    let mut near = long.clone();
    near[39] = near[38].clone();
    let list = |label, ids, cap| Case {
        label,
        ids,
        cap,
        available: true,
        fault: false,
    };
    let declined = |label, ids, cap| Case {
        available: false,
        ..list(label, ids, cap)
    };
    vec![
        list("empty", vec![], 8),
        list("empty_none", vec![], 0),
        list("one", numbered(1), 1),
        list("blank", text(&["", "\0", "a"]), 3),
        list("small", numbered(20), 20),
        list("exact", numbered(32), 32),
        list("edge", numbered(33), 33),
        list("double", numbered(33), 100),
        list("clamp", numbered(70), 70),
        list("wide", numbered(200), 4096),
        list("prefix", long.clone(), 64),
        list(
            "utf8",
            text(&["a", "e\u{301}", "z", "\u{e9}", "\u{732b}", "\u{1f600}"]),
            8,
        ),
        list("none", numbered(1), 0),
        list("over", numbered(33), 32),
        list("short", numbered(21), 20),
        // Corruption wins when a repeated ID also exceeds the limit.
        list("full_equal", repeat(33, 31), 32),
        list("full_reverse", swap(33, 31), 32),
        list("equal", repeat(64, 31), 64),
        list("start", swap(64, 0), 64),
        list("middle", swap(64, 31), 64),
        list("end", swap(64, 62), 64),
        list("near", near, 64),
        list("reverse_prefix", text(&["ab", "a"]), 8),
        list("reverse_utf8", text(&["\u{e9}", "z"]), 8),
        declined("fallback", vec![], 8),
        declined("fallback_exact", vec![], 3),
        declined("fallback_short", vec![], 2),
        declined("partial", numbered(1), 8),
        declined("partial_many", numbered(40), 64),
        declined("partial_full", numbered(8), 8),
        declined("partial_equal", repeat(8, 6), 8),
        Case {
            fault: true,
            ..list("fault", numbered(8), 8)
        },
        Case {
            fault: true,
            ..list("fault_empty", vec![], 8)
        },
    ]
}

// Pair each decision with the single comparison that turns it off.
const CONTROLS: [(Component, &str, u8); 7] = [
    (CountPrimarySet, "set_", SET),
    (CountPrimaryList, "list_", LIST),
    (CountPrimaryGrow, "grow_", GROW),
    (CountPrimaryFinish, "finish_", FINISH),
    (CountPrimaryUniverse, "universe_", UNIVERSE),
    (CountPrimaryResident, "resident_", RESIDENT),
    (Counts, "", u8::MAX),
];

const PATHS: [(Path, &str); 3] = [
    (Path::List, "direct"),
    (Path::Logical, "logical"),
    (Path::Set, "collect"),
];

#[test]
fn directory_steps_match_the_modelled_polls_charges_and_first_failure() {
    let fixture = Fixture::new();
    for case in cases() {
        for (path, scope) in PATHS {
            let source = fixture.source(&case, path);
            let (complete, polls) = Model::run(&case, path, usize::MAX, u64::MAX);
            let peak = *complete.peaks.last().unwrap();
            // Stop at every poll. Then refuse every new peak by one byte.
            let mut limits: Vec<_> = (0..=polls).map(|n| (n, peak)).collect();
            limits.extend(
                complete.peaks[1..]
                    .iter()
                    .map(|&bytes| (usize::MAX, bytes - 1)),
            );
            limits.push((usize::MAX, u64::MAX));
            for (component, op, bit) in CONTROLS {
                if complete.reached & bit == 0 {
                    continue;
                }
                for rust in [false, true] {
                    component.with_rust(rust, || {
                        for &(polls, allowance) in &limits {
                            let (expected, _) = Model::run(&case, path, polls, allowance);
                            assert_eq!(
                                observe(&source, &case, path, polls, allowance),
                                expected,
                                "{op}{scope} {} rust={rust} polls={polls} allowance={allowance}",
                                case.label
                            );
                        }
                    });
                }
            }
        }
    }
}

#[test]
fn directory_cases_reach_every_decision_and_failure() {
    let mut reached = 0;
    let mut messages = std::collections::BTreeSet::new();
    for case in cases() {
        for (path, _) in PATHS {
            let (run, _) = Model::run(&case, path, usize::MAX, u64::MAX);
            reached |= run.reached;
            match run.outcome {
                Ok(ids) => assert!(ids.is_sorted_by(|a, b| a < b), "{}", case.label),
                Err((_, message)) => {
                    messages.insert(message);
                }
            }
        }
    }
    assert_eq!(reached, SET | LIST | GROW | FINISH | UNIVERSE | RESIDENT);
    let expected = [
        "directory failed",
        "partial primary directory",
        "query candidate budget exceeded",
        "unordered primary directory",
    ];
    assert!(messages.iter().eq(expected), "{messages:?}");
}

#[test]
fn a_restriction_or_constant_filter_never_opens_the_directory() {
    let fixture = Fixture::new();
    let case = Case {
        label: "unread",
        ids: vec![],
        cap: 2,
        available: true,
        fault: true, // Any visit would return this source failure.
    };
    let only: IdSet = ["x", "y"].into_iter().collect();
    let none = IdSet::new();
    let all = Node::Not(Box::new(Node::Or(vec![])));
    let never = Node::Not(Box::new(Node::All));
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let token = QueryCancellation::default();
            let run = |path, node: &Node<'_>, restricted, cap| {
                let mut memory = QueryMemory::new(Ledger(BASE, Rc::default()), BASE).unwrap();
                let source = fixture.source(&case, path);
                let _ = take_primary();
                let found = candidates(&source, node, restricted, cap, &token, &mut memory);
                assert_eq!(memory.live_bytes(), BASE);
                (found, take_primary())
            };
            for path in [Path::Set, Path::List] {
                for ids in [&only, &none] {
                    let (found, reached) = run(path, &Node::All, Some(ids), 2);
                    assert!(found.unwrap().ptr_eq(ids));
                    assert_eq!(reached, UNIVERSE | RESIDENT);
                }
            }
            let (found, reached) = run(Path::Set, &never, None, 2);
            assert!(found.unwrap().is_empty());
            assert_eq!(reached, UNIVERSE);
            // A satisfiable constant still needs the complete directory.
            for node in [&all, &Node::All] {
                let (found, reached) = run(Path::Set, node, None, 2);
                assert!(matches!(found, Err(ReadFailure::Source(_))));
                assert_eq!(reached, UNIVERSE);
            }
            // Without logical roots, use the resident set and its size limit.
            let resident = &fixture.resident.collections["docs"].structured.ids;
            let (found, reached) = run(Path::List, &Node::All, None, 3);
            assert!(found.unwrap().ptr_eq(resident));
            assert_eq!(reached, UNIVERSE | RESIDENT);
            let (found, _) = run(Path::List, &Node::All, None, 2);
            let Err(ReadFailure::Query(error)) = found else {
                panic!("expected the candidate limit")
            };
            assert_eq!(error.message, "query candidate budget exceeded");
        });
    }
}

#[test]
#[ignore = "paired release-mode primary directory walks"]
fn bench_makoto_primary_walks() {
    let fixture = Fixture::new();
    let mut cases = cases();
    // These cases only distinguish failures, not workloads.
    let skipped = [
        "empty_none",
        "blank",
        "reverse_prefix",
        "reverse_utf8",
        "fallback_exact",
    ];
    cases.retain(|case| !skipped.contains(&case.label));
    cases.extend([4096, 4095].map(|cap| Case {
        label: if cap == 4096 { "large" } else { "large_over" },
        ids: (0..4096).map(|i| format!("d{i:05}")).collect(),
        cap,
        available: true,
        fault: false,
    }));
    for case in &cases {
        for (path, scope) in PATHS {
            let source = fixture.source(case, path);
            let (run, polls) = Model::run(case, path, usize::MAX, u64::MAX);
            let mut stops = vec![(case.label.to_owned(), usize::MAX)];
            if ["exact", "wide"].contains(&case.label) {
                stops.push((format!("{}_cancel", case.label), polls / 2));
            }
            for (label, polls) in stops {
                for (component, op, bit) in CONTROLS {
                    // Both source selections run once per request. Only
                    // time them where the remaining walk is short.
                    let once = [UNIVERSE, RESIDENT].contains(&bit);
                    let short = ["empty", "one", "exact", "fallback", "partial"];
                    if run.reached & bit == 0 || once && !short.contains(&label.as_str()) {
                        continue;
                    }
                    let execute = |source: &Directory<'_>, rust| {
                        component.with_rust(rust, || walk(source, path, case.cap, polls))
                    };
                    compare(
                        &format!("primary_{op}{scope}_walk_{label}"),
                        std::slice::from_ref(&source),
                        32,
                        |source| execute(source, false),
                        |source| execute(source, true),
                    );
                }
            }
        }
    }
}

// Return the size or failure without copying the candidate set.
fn walk(
    source: &Directory<'_>,
    path: Path,
    cap: usize,
    polls: usize,
) -> std::result::Result<usize, (Option<ErrorCode>, String)> {
    let mut memory = QueryMemory::empty(Capacity(u64::MAX));
    let token = QueryCancellation::after_checks(polls);
    let size = if path == Path::Set {
        candidates(source, &Node::All, None, cap, &token, &mut memory).map(|ids| ids.len())
    } else {
        execute(source, path, cap, &token, &mut memory).map(|ids| ids.len())
    };
    size.map_err(failure)
}
