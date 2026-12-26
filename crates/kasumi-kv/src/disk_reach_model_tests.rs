// Included beneath disk_state::tests::disk_maintenance: a publication decides
// from generations alone which superseded identities a pinned root still
// reaches. Here every such decision is compared with complete walks of the
// selected and of all captured roots, over random histories of commits,
// compaction, pins, refused and failed publications, crashes and reopenings.

use super::super::super::publication::REACH_CHECK;
use super::*;
use crate::cache::CacheCursor;
use crate::directory::{DirectoryKey, DirectoryReader, DirectoryValue};
use crate::page_cache::NativeIdentity;
use crate::snapshot_pins::SnapshotRoots;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

type Version = (Vec<u8>, u64);
type Model = BTreeMap<u32, Vec<u8>>;

/// Everything one immutable root reaches, by physical identity, and the
/// logical versions of its rows.
#[derive(Default)]
struct Reach {
    identities: HashSet<NativeIdentity>,
    versions: HashSet<Version>,
}

/// Complete walks, on its own admission so that a refusal injected into the
/// engine under test never reaches them.
struct Walks {
    admission: Arc<Admission>,
    roots: Vec<(DirectoryRoot, Rc<Reach>)>,
    known: HashMap<NativeIdentity, Version>,
    dropped: usize,
    kept: usize,
    /// Kept although only an earlier copy of the same version is pinned.
    delayed: HashSet<NativeIdentity>,
    /// Copies of a value that maintenance replaced by a later one. Its
    /// publications record pages only: the old copy shares the payload of the
    /// new one and leaves with a warm pass or the file it lies in.
    moved: HashSet<NativeIdentity>,
    selected: Option<Rc<Reach>>,
}

impl Walks {
    fn new() -> Self {
        Self {
            admission: Admission::new(64 << 20),
            roots: Vec::new(),
            known: HashMap::new(),
            dropped: 0,
            kept: 0,
            delayed: HashSet::new(),
            moved: HashSet::new(),
            selected: None,
        }
    }

    fn reach(&mut self, state: &DiskState, root: DirectoryRoot) -> Rc<Reach> {
        if let Some((_, reach)) = self.roots.iter().find(|(walked, _)| *walked == root) {
            return reach.clone();
        }
        let backend = state.arena.as_ref();
        let reader = DirectoryReader::new(backend, self.admission.clone());
        let mut walker = DirectoryWalker::new(root, self.admission.clone()).unwrap();
        let mut pages = Vec::new();
        let mut rows = Vec::new();
        loop {
            let progress = walker
                .step_with_keys(
                    backend,
                    1024,
                    |page| {
                        pages.push(NativeIdentity::Page {
                            group_id: GROUP,
                            arena_id: page.arena_id,
                            page_index: page.page_index,
                            sha256: page.sha256,
                        });
                        Ok(())
                    },
                    |key, location| {
                        let row = key.row.unwrap();
                        rows.push((
                            NativeIdentity::value(GROUP, location, key.table, row)?,
                            row.to_vec(),
                        ));
                        Ok(())
                    },
                )
                .unwrap();
            if progress.complete {
                break;
            }
        }
        let mut reach = Reach::default();
        for (identity, row) in rows {
            let version = self.known.entry(identity).or_insert_with(|| {
                let key = DirectoryKey::row("accounts", &row);
                let Some(DirectoryValue::Row { batch_seq, .. }) = reader.get(root, key).unwrap()
                else {
                    panic!("a walked row is missing");
                };
                (row, batch_seq)
            });
            reach.versions.insert(version.clone());
            reach.identities.insert(identity);
        }
        reach.identities.extend(pages);
        let reach = Rc::new(reach);
        self.roots.push((root, reach.clone()));
        reach
    }

    fn check(
        &mut self,
        state: &DiskState,
        identity: NativeIdentity,
        capture: &SnapshotRoots,
        kept: Option<DirectoryRoot>,
    ) {
        let selected = state.selected;
        assert!(
            !self.reach(state, selected).identities.contains(&identity),
            "{identity:?} counts as superseded but {selected:?} reaches it"
        );
        let pinned: Vec<_> = capture
            .roots()
            .iter()
            .copied()
            .filter(|root| *root != selected)
            .collect();
        let reached = pinned
            .iter()
            .any(|&root| self.reach(state, root).identities.contains(&identity));
        let Some(root) = kept else {
            assert!(
                !reached,
                "dropped {identity:?}, which a pinned root reaches"
            );
            self.dropped += 1;
            self.delayed.remove(&identity);
            return;
        };
        self.kept += 1;
        assert!(pinned.contains(&root), "kept for a root that is not pinned");
        let reach = self.reach(state, root);
        if reach.identities.contains(&identity) {
            return;
        }
        // Only maintenance moves a value, and only a value has an earlier
        // copy: the witness must hold the same version of the same row.
        assert!(matches!(identity, NativeIdentity::Value { .. }));
        assert!(
            reach.versions.contains(&self.known[&identity]),
            "kept {identity:?} for a root that never held its version"
        );
        if !reached {
            self.delayed.insert(identity);
        }
    }

    /// Learn what the last publication changed, and forget old walks.
    fn observe(&mut self, state: &DiskState, pins: &[(SnapshotPin, Model)]) {
        let selected = self.reach(state, state.selected);
        if let Some(before) = self.selected.replace(selected.clone()) {
            for identity in before.identities.difference(&selected.identities) {
                if let Some(version) = self.known.get(identity)
                    && selected.versions.contains(version)
                {
                    self.moved.insert(*identity);
                }
            }
        }
        self.roots.retain(|(root, _)| {
            *root == state.selected || pins.iter().any(|(pin, _)| pin.root() == *root)
        });
    }
}

struct Checking;
impl Drop for Checking {
    fn drop(&mut self) {
        REACH_CHECK.with(|check| *check.borrow_mut() = None);
    }
}

fn row(id: u32) -> Vec<u8> {
    id.to_be_bytes().repeat(170)
}

fn holds(state: &mut DiskState, pin: &SnapshotPin, model: &Model, rows: u32) -> bool {
    (0..rows).all(|id| value(state, pin, &row(id)).as_ref() == model.get(&id))
}

fn open(
    group: &InMemoryGroup,
    admission: &Arc<Admission>,
    cache: CacheConfig,
    policy: MaintenancePolicy,
) -> DiskState {
    let mut state =
        DiskState::open(Arc::new(group.clone()), admission.clone(), GROUP, cache).unwrap();
    geometry_with(&mut state, policy);
    fill(&mut state);
    state
}

/// Complete warm passes.
fn fill(state: &mut DiskState) {
    while !state.warm(4096).unwrap().complete {}
}

fn cached(state: &DiskState) -> Vec<NativeIdentity> {
    let cache = state.cache.lock().unwrap();
    let mut cursor = CacheCursor::default();
    let mut identities = Vec::new();
    loop {
        let step = cache.candidate_step(&mut cursor, usize::MAX).unwrap();
        identities.extend(step.candidate.map(|candidate| candidate.key));
        if step.complete {
            return identities;
        }
    }
}

fn run(seed: u64, percent: u32, cache: CacheConfig) {
    const ROWS: u32 = 480;
    let policy = MaintenancePolicy {
        retained_garbage_percent: percent,
        ..policy()
    };
    let mut rng = seed;
    let admission = Admission::new(128 << 20);
    let mut group = InMemoryGroup::new();
    let mut state = create(Arc::new(group.clone()), admission.clone(), cache);
    geometry_with(&mut state, policy);
    let mut model = Model::new();
    let mut setup = vec![Operation::create_table("accounts")];
    for id in 0..ROWS {
        model.insert(id, vec![id as u8; 64]);
        setup.push(Operation::put("accounts", row(id), vec![id as u8; 64]));
    }
    state.commit(&setup).unwrap();
    fill(&mut state);
    assert!(state.selected.height >= 3, "{:?}", state.selected);

    let walks = Rc::new(RefCell::new(Walks::new()));
    let _checking = Checking;
    REACH_CHECK.with(|check| {
        let walks = walks.clone();
        *check.borrow_mut() = Some(Box::new(move |state, identity, capture, kept| {
            walks.borrow_mut().check(state, identity, capture, kept)
        }));
    });

    let mut pins: Vec<(SnapshotPin, Model)> = Vec::new();
    let (mut refused, mut failed, mut unknown, mut crashed) = (0, 0, 0, 0);
    for iteration in 0..900 {
        let context = || format!("{seed:x}/{percent}/{iteration}");
        let roll = splitmix(&mut rng) % 100;
        let deny = splitmix(&mut rng).is_multiple_of(5);
        let before = state.selected;
        // What a failure leaves behind must be one of these two.
        let mut next = model.clone();
        if (96..98).contains(&roll) {
            let op = [
                GroupOp::Write,
                GroupOp::Sync,
                GroupOp::RootWrite,
                GroupOp::RootSync,
            ][(splitmix(&mut rng) % 4) as usize];
            let timing = if splitmix(&mut rng).is_multiple_of(2) {
                FaultTiming::BeforeEffect
            } else {
                FaultTiming::AfterEffect
            };
            group.fail(op, 1 + (splitmix(&mut rng) % 2) as usize, timing);
        }
        if deny {
            admission.deny_nth(1 + (splitmix(&mut rng) % 48) as usize);
        }
        let result = match roll {
            0..=49 | 96..=97 => {
                let mut operations = Vec::new();
                let mut used = HashSet::new();
                for _ in 0..1 + splitmix(&mut rng) % 6 {
                    // Half of the writes meet sixteen hot rows.
                    let id = if splitmix(&mut rng).is_multiple_of(2) {
                        (splitmix(&mut rng) % 16) as u32 * 29
                    } else {
                        (splitmix(&mut rng) % u64::from(ROWS)) as u32
                    };
                    if !used.insert(id) {
                        continue;
                    }
                    if splitmix(&mut rng).is_multiple_of(4) {
                        next.remove(&id);
                        operations.push(Operation::delete("accounts", row(id)));
                    } else {
                        let len = 1 + (splitmix(&mut rng) % 600) as usize;
                        next.insert(id, vec![(iteration % 251) as u8; len]);
                        operations.push(Operation::put("accounts", row(id), next[&id].clone()));
                    }
                }
                state.commit(&operations).map(|_| ())
            }
            50..=74 => {
                if splitmix(&mut rng).is_multiple_of(6) {
                    state.request_compaction().unwrap();
                }
                let budget = MaintenanceBudget {
                    units: 1 + (splitmix(&mut rng) % 64) as usize,
                    mutations: 1,
                };
                state.maintenance_step(budget).map(|_| ())
            }
            75..=86 => {
                if pins.len() < 12
                    && let Ok(pin) = state.snapshot()
                {
                    pins.push((pin, model.clone()));
                }
                Ok(())
            }
            87..=93 => {
                if !pins.is_empty() {
                    let index = (splitmix(&mut rng) % pins.len() as u64) as usize;
                    pins.swap_remove(index);
                }
                Ok(())
            }
            94..=95 => state.warm((splitmix(&mut rng) % 64) as usize).map(|_| ()),
            _ => {
                crashed += 1;
                pins.clear();
                drop(state);
                group = group.crash();
                admission.deny_at.store(usize::MAX, Ordering::Release);
                state = open(&group, &admission, cache, policy);
                Ok(())
            }
        };
        admission.deny_at.store(usize::MAX, Ordering::Release);
        match result {
            Ok(()) => model = next,
            Err(error) if error.is_capacity_denied() => {
                refused += 1;
                assert_eq!(state.selected, before, "{}", context());
            }
            Err(error) => {
                // The owner is fenced: only a new opening tells the outcome.
                failed += 1;
                unknown += usize::from(error.is_unknown_commit());
                pins.clear();
                drop(state);
                group = group.crash();
                state = open(&group, &admission, cache, policy);
                let pin = state.snapshot().unwrap();
                if !holds(&mut state, &pin, &model, ROWS) {
                    assert!(error.is_unknown_commit(), "{}: {error:?}", context());
                    assert!(holds(&mut state, &pin, &next, ROWS), "{}", context());
                    model = next;
                }
            }
        }
        walks.borrow_mut().observe(&state, &pins);
        if iteration % 30 == 0 {
            if iteration % 60 == 0 {
                state.cache.lock().unwrap().clear();
            }
            for (pin, expected) in &pins {
                assert!(holds(&mut state, pin, expected, ROWS), "{}", context());
            }
            check_rows(&mut state, &model, ROWS);
        }
    }

    // Once every pin is gone, two publications later nothing that a
    // publication superseded is left in the cache, whatever was kept before.
    let finish = |state: &mut DiskState, model: &mut Model| {
        for round in 0..2u8 {
            state
                .commit(&[Operation::put("accounts", row(7), vec![round; 9])])
                .unwrap();
            model.insert(7, vec![round; 9]);
        }
    };
    pins.clear();
    finish(&mut state, &mut model);
    fill(&mut state);
    let from = walks.borrow().delayed.len();
    for _ in 0..4 {
        pins.push((state.snapshot().unwrap(), model.clone()));
        for id in 0..24 {
            state
                .commit(&[Operation::put("accounts", row(id * 17), vec![id as u8; 33])])
                .unwrap();
            model.insert(id * 17, vec![id as u8; 33]);
            walks.borrow_mut().observe(&state, &pins);
        }
        state.request_compaction().unwrap();
        for _ in 0..60 {
            step(
                &mut state,
                MaintenanceBudget {
                    units: 64,
                    mutations: 1,
                },
            );
            walks.borrow_mut().observe(&state, &pins);
        }
    }
    for (pin, expected) in &pins {
        assert!(holds(&mut state, pin, expected, ROWS));
    }
    pins.clear();
    finish(&mut state, &mut model);
    assert_eq!(state.auto_warm.deferred.len(), 0);
    if cache.byte_limit == LARGE_CACHE.byte_limit {
        assert_eq!(state.cache_stats().unwrap().evictions, 0);
        let mut walks = walks.borrow_mut();
        walks.observe(&state, &pins);
        let selected = walks.reach(&state, state.selected);
        for identity in cached(&state) {
            assert!(
                selected.identities.contains(&identity) || walks.moved.contains(&identity),
                "unreachable {identity:?} stayed cached"
            );
        }
    }
    check_rows(&mut state, &model, ROWS);
    let status = state.maintenance_status().unwrap();
    let walks = walks.borrow();
    eprintln!(
        "reach model seed={seed:x} percent={percent} limit={} dropped={} kept={} delayed={}+{} refused={refused} failed={failed} unknown={unknown} crashed={crashed} cycles={}",
        cache.byte_limit,
        walks.dropped,
        walks.kept,
        from,
        walks.delayed.len() - from.min(walks.delayed.len()),
        status.cycles_completed,
    );
    assert!(walks.dropped > 100 && walks.kept > 100);
    assert!(refused > 0 && failed > 0 && crashed > 0);
}

fn check_rows(state: &mut DiskState, model: &Model, rows: u32) {
    let pin = state.snapshot().unwrap();
    assert!(holds(state, &pin, model, rows));
}

#[test]
fn every_reachability_decision_matches_complete_walks_of_random_histories() {
    for (seed, percent) in [(0x0dec_0001, 25), (0x0dec_0002, 0), (0x0dec_0003, 25)] {
        run(seed, percent, LARGE_CACHE);
    }
}

#[test]
fn every_reachability_decision_matches_complete_walks_under_cache_pressure() {
    for (seed, percent) in [(0x0dec_0011, 25), (0x0dec_0012, 0), (0x0dec_0013, 25)] {
        run(
            seed,
            percent,
            CacheConfig {
                byte_limit: 256 << 10,
            },
        );
    }
}
