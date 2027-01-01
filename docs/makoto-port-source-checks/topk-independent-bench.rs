//! Independent benchmark of milestone 56. Nine sides run in one process, each a copy
//! of kasumi-query as a server builds it (no `cfg(test)`): `off` and `off2` without
//! the feature, `on` and `on2` with it (`on2` has its own copy of the C), `l1`, `l2`
//! and `l3` improved Rust without it, and `tr` and `tm`, the Rust and the Makoto side
//! of a build that has the hooks `cfg(test)` adds. Every round times all sides on the
//! same inputs, in an order that rotates and reverses, after an untimed pass that
//! reads the inputs. A round has inputs that no earlier round used, up to a limit on
//! memory for the largest.
use kasumi_types::*;
use serde_json::json;
use std::hint::black_box;
use std::sync::Arc;

const SIDES: usize = 9;
const NAMES: [&str; SIDES] = ["off", "on", "off2", "on2", "l1", "l2", "l3", "tr", "tm"];
const WARM: usize = 4;
const ROUNDS: usize = 30;

struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let x = (self.0 ^ (self.0 >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93);
        x ^ (x >> 32)
    }
    fn below(&mut self, n: usize) -> usize { ((self.next() as u128 * n as u128) >> 64) as usize }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Usage { instructions: u64, cycles: u64, user: u64, system: u64, energy: u64 }
fn usage() -> [Usage; 2] {
    #[derive(Default)]
    #[repr(C)]
    struct Counts { types: u16, reserved: [u16; 3], usage: [Usage; 2] }
    let mut counts = Counts::default();
    let size = size_of::<Counts>() as libc::c_int;
    let mut thread = 0;
    let written = unsafe {
        libc::pthread_threadid_np(0, &mut thread);
        libc::proc_pidinfo(libc::getpid(), 34, thread, (&raw mut counts).cast(), size)
    };
    assert!(written == size && counts.types == 2);
    counts.usage
}
fn thread_ns() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }, 0);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}
#[derive(Clone, Copy)]
struct Timing { ns: f64, instructions: f64, fast: bool }

/// One batch of one side. `prepare` runs before the clock starts.
#[inline(never)]
fn time(run: &mut dyn FnMut(usize) -> u64, operations: usize) -> (Timing, u64) {
    let before = usage();
    let start = thread_ns();
    let mut sum = 0u64;
    for i in 0..operations { sum = sum.rotate_left(1) ^ black_box(run(black_box(i))); }
    let ns = thread_ns() - start;
    let after = usage();
    let n = operations as f64;
    let spent = |i: usize| (after[i].user + after[i].system - before[i].user - before[i].system) as f64;
    let (p, e) = (spent(0), spent(1));
    let instructions = (0..2).map(|i| after[i].instructions - before[i].instructions).sum::<u64>() as f64 / n;
    (Timing { ns: ns as f64 / n, instructions, fast: e <= 0.01 * (p + e) }, sum)
}
fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() { return f64::NAN; }
    v.sort_unstable_by(f64::total_cmp);
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
}

/// What a side offers. An operation returns a digest of its result.
trait Side {
    fn page(&self, input: usize, order: usize) -> u64;
    fn prepare(&self, input: usize, order: usize, copies: usize);
    fn rank(&self, order: usize) -> u64;
    fn query(&self, input: usize, request: &QueryRequest) -> u64;
    fn touch(&self, input: usize) -> u64;
    /// The complete result, to compare the sides once.
    fn rows(&self, input: usize, order: usize) -> Vec<(String, String)>;
}

macro_rules! side {
    ($m:ident, $c:ident, $before:expr) => {
        mod $m {
            use super::*;
            use $c::probe;
            use $c::*;
            pub struct Space;
            impl QueryWorkspace for Space {
                fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
                    if black_box(bytes) > 1 << 40 { return Err(Error::new(ErrorCode::ResourceExhausted, "space")); }
                    Ok(())
                }
            }
            fn memory() -> QueryMemory<Space> { QueryMemory::empty(Space) }
            pub struct Pages { pub fields: Vec<probe::Field>, pub orders: Vec<probe::Order>, token: QueryCancellation, limits: Limits }
            impl Pages {
                pub fn new((inputs, sets): &(Vec<Vec<usize>>, probe::Sets), orders: &[QueryRequest]) -> Self {
                    Self { fields: inputs.iter().map(|c| probe::Field::shared(c, |i| format!("k{i:06}"), sets)).collect(),
                        orders: orders.iter().map(|q| probe::Order::new(q.clone())).collect(), token: Default::default(), limits: Limits { max_query_groups: 1 << 20, ..Limits::default() } }
                }
            }
            impl Side for Pages {
                fn page(&self, input: usize, order: usize) -> u64 {
                    $before;
                    let (groups, _) = probe::collect(&self.fields[input], &self.orders[order], false, &self.limits, &self.token, &mut memory()).unwrap();
                    groups.len() as u64
                }
                fn prepare(&self, _: usize, _: usize, _: usize) { unreachable!() }
                fn rank(&self, _: usize) -> u64 { unreachable!() }
                fn query(&self, _: usize, _: &QueryRequest) -> u64 { unreachable!() }
                fn touch(&self, input: usize) -> u64 { self.fields[input].touch() }
                fn rows(&self, input: usize, order: usize) -> Vec<(String, String)> {
                    probe::collect(&self.fields[input], &self.orders[order], false, &self.limits, &self.token, &mut memory()).unwrap().0.rows()
                }
            }
            pub struct Ranks { pub inputs: Vec<Vec<u64>>, pub orders: Vec<probe::Order>, fields: usize, ready: std::cell::RefCell<Vec<probe::Groups>>, token: QueryCancellation }
            impl Ranks {
                pub fn new(inputs: &[Vec<usize>], orders: &[QueryRequest], fields: usize) -> Self {
                    Self { inputs: inputs.iter().map(|c| c.iter().map(|&n| n as u64).collect()).collect(), orders: orders.iter().map(|q| probe::Order::new(q.clone())).collect(), fields, ready: Default::default(), token: Default::default() }
                }
            }
            impl Side for Ranks {
                fn page(&self, _: usize, _: usize) -> u64 { unreachable!() }
                fn prepare(&self, input: usize, order: usize, copies: usize) {
                    let one = probe::Groups::new(&self.inputs[input], &self.inputs[input], self.fields, &self.orders[order]);
                    let mut ready = self.ready.borrow_mut();
                    for _ in 0..copies { ready.push(one.clone()); }
                }
                fn rank(&self, order: usize) -> u64 {
                    $before;
                    let groups = self.ready.borrow_mut().pop().unwrap();
                    let (n, chosen, _) = probe::rank(groups, &self.orders[order], &self.token, &mut memory()).unwrap();
                    chosen.iter().fold(n as u64, |s, &i| s.wrapping_mul(31).wrapping_add(i as u64))
                }
                fn query(&self, _: usize, _: &QueryRequest) -> u64 { unreachable!() }
                fn touch(&self, _: usize) -> u64 { 0 }
                fn rows(&self, _: usize, _: usize) -> Vec<(String, String)> { unreachable!() }
            }
            struct Source<'a> { collection: &'a CollectionState, indexes: &'a QueryIndexes }
            struct Records<'a> { collection: &'a CollectionState }
            fn visit(c: &CollectionState, mut lend: impl for<'x> FnMut(&'x str, Record<'x>) -> Result<()>) -> Result<()> {
                for (id, slot) in &c.documents { let DocumentSlot::Pending(document) = &**slot else { panic!() }; lend(id, Record::Live(document))?; }
                Ok(())
            }
            macro_rules! records { ($t:ident) => { impl CollectionRecords for $t<'_> {
                type Failure = std::convert::Infallible;
                fn identity(&self) -> SourceIdentity<'_> { SourceIdentity::new(self.collection, "t", "i", &self.collection.definition.name) }
                fn definition(&self) -> &CollectionDefinition { &self.collection.definition }
                fn visit_records(&self, lend: impl for<'x> FnMut(&'x str, Record<'x>) -> Result<()>) -> ReadResult<(), Self::Failure> { visit(self.collection, lend).map_err(Into::into) }
            } } }
            records!(Source); records!(Records);
            impl DocumentSource for Source<'_> {
                fn indexes(&self) -> &QueryIndexes { self.indexes }
                fn with_record<T>(&self, id: &str, _: Option<u64>, token: &QueryCancellation, lend: impl for<'x> FnOnce(Option<Record<'x>>) -> Result<T>) -> ReadResult<T, Self::Failure> {
                    token.check()?;
                    let record = self.collection.documents.get(id).map(|slot| { let DocumentSlot::Pending(d) = &**slot else { panic!() }; Record::Live(d) });
                    Ok(lend(record)?)
                }
                fn header_after<T>(&self, after: Option<&str>, token: &QueryCancellation, lend: impl for<'x> FnOnce(Option<Header<'x>>) -> Result<T>) -> ReadResult<T, Self::Failure> {
                    use std::ops::Bound::*;
                    token.check()?;
                    let next = self.collection.documents.range::<_, str>((after.map_or(Unbounded, Excluded), Unbounded)).next();
                    Ok(lend(next.map(|(id, slot)| Header { id, version: slot.version(), kind: RecordKind::Live }))?)
                }
            }
            pub struct Queries { states: Arc<Vec<CollectionState>>, indexes: Vec<QueryIndexes>, limits: Limits, token: QueryCancellation }
            impl Queries {
                pub fn new(states: &Arc<Vec<CollectionState>>) -> Self {
                    let indexes = states.iter().map(|collection| match QueryIndexes::build([Records { collection }]) { Ok(i) => i, Err(_) => panic!() }).collect();
                    Self { states: states.clone(), indexes, limits: Limits::default(), token: Default::default() }
                }
            }
            impl Side for Queries {
                fn page(&self, _: usize, _: usize) -> u64 { unreachable!() }
                fn prepare(&self, _: usize, _: usize, _: usize) { unreachable!() }
                fn rank(&self, _: usize) -> u64 { unreachable!() }
                fn query(&self, input: usize, request: &QueryRequest) -> u64 {
                    $before;
                    let source = Source { collection: &self.states[input], indexes: &self.indexes[input] };
                    match self.indexes[input].execute_with_cancellation(&source, request, &self.limits, &self.token, &mut memory()) {
                        Ok(r) => r.aggregates.len() as u64, Err(e) => panic!("{}", e.into_query_error().message) }
                }
                fn touch(&self, _: usize) -> u64 { 0 }
                fn rows(&self, _: usize, _: usize) -> Vec<(String, String)> { unreachable!() }
            }
        }
    };
}
side!(off, q_off, ()); side!(on, q_on, ()); side!(off2, q_off2, ()); side!(on2, q_on2, ());
side!(l1, q_l1, ()); side!(l2, q_l2, ()); side!(l3, q_l3, ());
side!(tr, q_tst, q_tst::probe::RUST.set(true)); side!(tm, q_tst, q_tst::probe::RUST.set(false));
macro_rules! sides { ($t:ident, $($a:expr),*) => { { let v: [Box<dyn Side>; SIDES] = [Box::new(off::$t::new($($a),*)), Box::new(on::$t::new($($a),*)), Box::new(off2::$t::new($($a),*)), Box::new(on2::$t::new($($a),*)),
    Box::new(l1::$t::new($($a),*)), Box::new(l2::$t::new($($a),*)), Box::new(l3::$t::new($($a),*)), Box::new(tr::$t::new($($a),*)), Box::new(tm::$t::new($($a),*))]; v } } }

/// `one(side, input)` runs one operation; `ready(side, input, n)` prepares `n` of them.
fn measure(name: &str, sides: &[Box<dyn Side>; SIDES], distinct: usize, per_round: usize, ready: &dyn Fn(&dyn Side, usize, usize), one: &dyn Fn(&dyn Side, usize) -> u64) {
    // About a millisecond for the slowest side, and at least the inputs of a round once.
    let inputs = |round: usize| (0..per_round).map(move |i| (round * per_round + i) % distinct);
    for i in inputs(0) { ready(&*sides[0], i, 1); }
    let (warm, _) = { let list: Vec<usize> = inputs(0).collect(); time(&mut |i| one(&*sides[0], list[i % list.len()]), per_round) };
    let repeat = ((400_000.0 / (warm.ns * per_round as f64)) as usize).clamp(1, 4000);
    let mut kept: Vec<[Timing; SIDES]> = Vec::new();
    for round in 0..WARM + ROUNDS {
        let list: Vec<usize> = inputs(round).collect();
        let mut row = [None; SIDES];
        let mut sums = [0; SIDES];
        for step in 0..SIDES {
            let turn = if round / SIDES % 2 == 0 { step } else { SIDES - 1 - step };
            let v = (turn + round) % SIDES;
            let side = &*sides[v];
            for &i in list.iter().rev() { ready(side, i, repeat); black_box(side.touch(i)); }
            let (timing, sum) = time(&mut |i| one(side, list[i / repeat]), list.len() * repeat);
            row[v] = Some(timing);
            sums[v] = sum;
        }
        assert!(sums.iter().all(|s| *s == sums[0]), "{name}: the sides disagree in round {round}: {sums:?}");
        if round >= WARM { kept.push(row.map(Option::unwrap)); }
    }
    let ratio = |a: usize, b: usize| median(kept.iter().filter(|r| r[a].fast && r[b].fast).map(|r| r[a].ns / r[b].ns).collect());
    let fast = kept.iter().filter(|r| r[0].fast && r[1].fast).count();
    let mut line = format!("CASE {name} ops={} fast={fast} ratio={:.3}", per_round * repeat, ratio(0, 1));
    for (label, a, b) in [("rust_control", 2, 0), ("makoto_control", 3, 1), ("l1", 4, 1), ("l2", 5, 1), ("l3", 6, 1), ("hooked", 7, 8), ("hook_rust", 7, 0), ("hook_makoto", 8, 1)] {
        line += &format!(" {label}={:.3}", ratio(a, b));
    }
    for v in 0..SIDES { line += &format!(" {}_ns={:.1}", NAMES[v], median(kept.iter().filter(|r| r[v].fast).map(|r| r[v].ns).collect())); }
    for v in 0..2 { line += &format!(" {}_ins={:.0}", NAMES[v], median(kept.iter().map(|r| r[v].instructions).collect())); }
    println!("{line}");
}

fn counts(shape: &str, n: usize, r: &mut Random) -> Vec<usize> {
    let period = 7 + r.below(90);
    let outlier = r.below(n);
    (0..n).map(|i| match shape {
        "uniform" => 1 + r.below(30),
        "wide" => 1 + r.below(3000),
        // About the counts of words in text.
        "zipf" => 1 + 2000 / (1 + r.below(n.max(50))),
        "two" => 3 + r.below(2),
        "equal" => 4,
        // Every group is better than all before it, or worse.
        "rising" => 1 + i,
        "falling" => n - i,
        "saw" => 1 + i % period,
        "last" => if i + 1 == n { 90 } else if i + 2 == n { 1 } else { 9 },
        "outlier" => if i == outlier { 500 } else { 1 + usize::from(r.below(3) == 0) },
        // The page fills with good groups, so nearly every later one is rejected.
        "settled" => if i < n / 10 { 40 + r.below(20) } else { 1 + r.below(30) },
        // Almost sorted, with a small disturbance.
        "drift" => 1 + (i / 4 + r.below(9)).min(5000),
        _ => panic!("{shape}"),
    }).collect()
}
fn request(fields: usize, sort: &[&str], limit: Option<usize>) -> QueryRequest {
    let mut q = json!({"collection": "docs", "group_by": (["/a", "/c"][..fields].to_vec()), "aggregate": {"n": {"count": "*"}}, "sort": sort});
    if let Some(l) = limit { q["limit"] = json!(l); }
    serde_json::from_value(q).unwrap()
}
const HIGH: &[&str] = &["-/values/n"];
const LOW: &[&str] = &["/values/n"];

/// The sets of the first ids whose sizes the lists need, which share their nodes.
fn prefixes(lists: &[Vec<usize>]) -> std::collections::BTreeMap<usize, imbl::OrdSet<Arc<str>>> {
    let sizes: std::collections::BTreeSet<usize> = lists.iter().flatten().copied().chain(lists.iter().map(|c| c.iter().sum())).collect();
    let (mut set, mut held) = (imbl::OrdSet::new(), 0);
    sizes.into_iter().map(|size| {
        for id in held..size { set.insert(format!("{id:07}").into()); }
        held = size;
        (size, set.clone())
    }).collect()
}
fn pages(r: &mut Random) {
    for (n, inputs, round, limits) in [(3, 128, 16, &[1, 2][..]), (40, 128, 16, &[1, 10, 33]), (300, 68, 4, &[1, 10, 100]), (2_000, 34, 1, &[1, 10, 64, 1_000]), (10_000, 10, 1, &[1, 10, 100, 5_000])] {
        for shape in ["uniform", "zipf", "two", "rising", "falling", "saw", "outlier", "settled"] {
            let lists: Vec<_> = (0..inputs).map(|_| {
                let mut c = counts(shape, n, r);
                // The sets of all documents are built, so the longest are cut.
                c.iter_mut().for_each(|c| *c = (*c).min(if n > 2_000 { 300 } else { 3_000 }));
                c
            }).collect();
            let sets = prefixes(&lists);
            let lists = (lists, sets);
            let list: Vec<(&str, &[&str], usize)> = limits.iter().flat_map(|&l| [("high", HIGH, l), ("low", LOW, l)]).collect();
            let orders: Vec<_> = list.iter().map(|(_, s, l)| request(1, s, Some(*l))).collect();
            let sides = sides!(Pages, &lists, &orders);
            for (o, (label, _, limit)) in list.iter().enumerate() {
                for i in 0..inputs {
                    let rows = sides[0].rows(i, o);
                    assert!(sides.iter().all(|s| s.rows(i, o) == rows), "{n} {shape} {label} {limit}");
                }
                measure(&format!("page/{n}/{shape}/{label}/{limit}"), &sides, inputs, round, &|_, _, _| {}, &|s, i| s.page(i, o));
            }
        }
    }
}
fn ranks(r: &mut Random) {
    for (n, inputs, round, limits) in [(2, 128, 16, &[None, Some(1)][..]), (10, 128, 16, &[None, Some(3)]), (40, 128, 8, &[None, Some(1), Some(10)]), (300, 68, 2, &[None, Some(10)]), (2_000, 34, 1, &[None, Some(10), Some(1_000)]), (10_000, 10, 1, &[None, Some(10)])] {
        for shape in ["uniform", "wide", "two", "rising", "falling", "saw", "drift"] {
            let lists: Vec<_> = (0..inputs).map(|_| counts(shape, n, r)).collect();
            for fields in [1, 2] {
                if fields == 2 && shape != "uniform" { continue; }
                let list: Vec<(&str, &[&str], Option<usize>)> = limits.iter().flat_map(|&l| [("high", HIGH, l), ("low", LOW, l)]).collect();
                let orders: Vec<_> = list.iter().map(|(_, s, l)| request(fields, s, *l)).collect();
                let sides = sides!(Ranks, &lists, &orders, fields);
                for (o, (label, _, limit)) in list.iter().enumerate() {
                    let page = limit.map_or("all".into(), |l| l.to_string());
                    measure(&format!("rank{fields}/{n}/{shape}/{label}/{page}"), &sides, inputs, round, &|s, i, copies| s.prepare(i, o, copies), &|s, _| s.rank(o));
                }
            }
        }
    }
}
fn collection(counts: &[usize], r: &mut Random) -> CollectionState {
    let definition = CollectionDefinition {
        name: "docs".into(), retention_class: CollectionRetentionClass::Operational, write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type": "object"}), strict_read_audit: false,
        indexes: serde_json::from_value(json!([{"name": "a", "fields": [{"path": "/a", "kind": "string"}]}, {"name": "b", "fields": [{"path": "/b", "kind": "number"}]}, {"name": "c", "fields": [{"path": "/c", "kind": "number"}]}])).unwrap() };
    let mut owners: Vec<usize> = counts.iter().enumerate().flat_map(|(k, &n)| std::iter::repeat_n(k, n)).collect();
    for i in (1..owners.len()).rev() { owners.swap(i, r.below(i + 1)); }
    let documents = owners.into_iter().enumerate().map(|(i, k)| {
        let id = format!("d{i:06}");
        (id.clone(), Arc::new(DocumentSlot::Pending(Arc::new(Document { id, version: 1, body: json!({"a": format!("k{k:05}"), "b": i % 10, "c": i % 4}) }))))
    }).collect();
    CollectionState { definition: definition.into(), documents, data_epoch: 1, archived_documents: Default::default(), archived_document_bytes: 0 }
}
fn queries(r: &mut Random) {
    for (n, inputs, shapes) in [(5, 8, ["uniform", "two", "saw", "zipf"]), (50, 8, ["uniform", "zipf", "saw", "drift"]), (1_000, 4, ["uniform", "zipf", "two", "drift"]), (5_000, 4, ["uniform", "two", "outlier", "settled"])] {
        let states: Vec<_> = (0..inputs).map(|i| { let c = counts(shapes[i % 4], n, r); let c: Vec<_> = c.iter().map(|&c| c.min(60)).collect(); collection(&c, r) }).collect();
        let states = Arc::new(states);
        let sides = sides!(Queries, &states);
        for (label, fields, sort, filter, limit) in [
            ("top1", 1, HIGH, json!({}), Some(1)), ("top10", 1, HIGH, json!({}), Some(10)), ("top100", 1, HIGH, json!({}), Some(100)), ("all", 1, HIGH, json!({}), None),
            ("low1", 1, LOW, json!({}), Some(1)), ("low10", 1, LOW, json!({}), Some(10)),
            ("in_top10", 1, HIGH, json!({"/b": {"in": [1, 2, 8]}}), Some(10)), ("in_all", 1, HIGH, json!({"/b": {"in": [1, 2, 8]}}), None),
            ("pairs_top10", 2, HIGH, json!({}), Some(10)), ("pairs_all", 2, HIGH, json!({"/b": 3}), None),
        ] {
            if label == "pairs_top10" && n > 1_000 { continue; }
            let mut q = serde_json::to_value(request(fields, sort, limit)).unwrap();
            q["filter"] = filter;
            let q: QueryRequest = serde_json::from_value(q).unwrap();
            measure(&format!("query/{n}/{label}"), &sides, inputs, inputs, &|_, _, _| {}, &|s, i| s.query(i, &q));
        }
    }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut r = Random(args[2].parse().unwrap());
    match args[1].as_str() { "pages" => pages(&mut r), "ranks" => ranks(&mut r), "queries" => queries(&mut r), _ => panic!() }
}
