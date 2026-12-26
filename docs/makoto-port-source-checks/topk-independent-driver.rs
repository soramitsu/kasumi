//! Differential driver of the checker of milestone 56. The two crates are built as
//! a server builds them, outside `cfg(test)`, so the port makes the few checks that
//! production makes. Both log every check, reservation and release.
//!
//! The claim under test: the two logs are equal once each run of checks counts as
//! one, and the port has at least one check wherever Rust has one or more. Then a
//! flag that never clears gives both the same set of outcomes, and a flag that is
//! set from inside a reservation gives both the same outcome.
use kasumi_types::*;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct Random(pub u64);
impl Random {
    pub fn next(&mut self) -> u64 {
        // PCG-like: a 64-bit LCG with an xorshift-multiply output.
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let x = (self.0 ^ (self.0 >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93);
        x ^ (x >> 32)
    }
    pub fn below(&mut self, n: usize) -> usize { ((self.next() as u128 * n as u128) >> 64) as usize }
    pub fn chance(&mut self, one_in: usize) -> bool { self.below(one_in) == 0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step { Check, Reserve(u64), Release(u64), Ask(u64) }
type Outcome = (std::result::Result<String, String>, u64, u64);

struct Case { limit_bytes: u64, cancel_at: usize }

macro_rules! side {
    ($m:ident, $c:ident) => {
        mod $m {
            use super::*;
            use $c::probe::{self, AT, Event, LOG, TOKEN};
            use $c::*;
            pub struct Ledger { limit: u64, calls: Vec<u64> }
            impl QueryWorkspace for Ledger {
                fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
                    self.calls.push(bytes);
                    if bytes > self.limit { return Err(Error::new(ErrorCode::ResourceExhausted, "ledger refused")); }
                    Ok(())
                }
            }
            /// The outcome and the log. `cancel_at` cancels before that event.
            pub fn observe(case: &Case, run: impl FnOnce(&QueryCancellation, &mut QueryMemory<Ledger>) -> Result<String>) -> (Outcome, Vec<Step>, Vec<u64>) {
                let token = QueryCancellation::default();
                LOG.with_borrow_mut(Vec::clear);
                AT.set(case.cancel_at);
                TOKEN.set(Some(token.clone()));
                let mut memory = QueryMemory::empty(Ledger { limit: case.limit_bytes, calls: vec![] });
                let result = run(&token, &mut memory).map_err(|e| format!("{:?} {}", e.code, e.message));
                let steps = LOG.with_borrow(|log| log.iter().map(|e| match *e {
                    Event::Check => Step::Check, Event::Reserve(n) => Step::Reserve(n), Event::Release(n) => Step::Release(n),
                }).collect());
                ((result, memory.live_bytes(), memory.peak_bytes()), steps, memory.workspace().calls.clone())
            }
            pub struct Page { field: probe::Field, order: probe::Order, limits: Limits, charge: bool }
            impl Page {
                pub fn new(counts: &[usize], keys: &[String], stale: usize, matched: usize, request: &QueryRequest, limits: &Limits, charge: bool) -> Self {
                    Self { field: probe::Field::new(counts, |i| keys[i].clone(), stale, matched), order: probe::Order::new(request.clone()), limits: limits.clone(), charge }
                }
                pub fn run(&self, case: &Case) -> (Outcome, Vec<Step>, Vec<u64>) {
                    observe(case, |token, memory| probe::collect(&self.field, &self.order, self.charge, &self.limits, token, memory).map(|(g, n)| format!("{n} {:?}", g.rows())))
                }
            }
            pub struct Ranked { groups: probe::Groups, order: probe::Order }
            impl Ranked {
                pub fn new(counts: &[u64], others: &[u64], fields: usize, request: &QueryRequest) -> Self {
                    let order = probe::Order::new(request.clone());
                    Self { groups: probe::Groups::new(counts, others, fields, &order), order }
                }
                pub fn run(&self, case: &Case) -> (Outcome, Vec<Step>, Vec<u64>) {
                    let groups = self.groups.clone();
                    observe(case, |token, memory| probe::rank(groups, &self.order, token, memory).map(|r| format!("{r:?}")))
                }
            }
            pub struct Source<'a> { pub collection: &'a CollectionState, pub indexes: &'a QueryIndexes }
            pub struct Records<'a> { pub collection: &'a CollectionState }
            fn visit(c: &CollectionState, mut lend: impl for<'x> FnMut(&'x str, Record<'x>) -> Result<()>) -> Result<()> {
                for (id, slot) in &c.documents {
                    let DocumentSlot::Pending(document) = &**slot else { panic!() };
                    lend(id, Record::Live(document))?;
                }
                Ok(())
            }
            impl CollectionRecords for Records<'_> {
                type Failure = std::convert::Infallible;
                fn identity(&self) -> SourceIdentity<'_> { SourceIdentity::new(self.collection, "t", "i", &self.collection.definition.name) }
                fn definition(&self) -> &CollectionDefinition { &self.collection.definition }
                fn visit_records(&self, lend: impl for<'x> FnMut(&'x str, Record<'x>) -> Result<()>) -> ReadResult<(), Self::Failure> { visit(self.collection, lend).map_err(Into::into) }
            }
            impl CollectionRecords for Source<'_> {
                type Failure = std::convert::Infallible;
                fn identity(&self) -> SourceIdentity<'_> { SourceIdentity::new(self.collection, "t", "i", &self.collection.definition.name) }
                fn definition(&self) -> &CollectionDefinition { &self.collection.definition }
                fn visit_records(&self, lend: impl for<'x> FnMut(&'x str, Record<'x>) -> Result<()>) -> ReadResult<(), Self::Failure> { visit(self.collection, lend).map_err(Into::into) }
            }
            impl DocumentSource for Source<'_> {
                fn indexes(&self) -> &QueryIndexes { self.indexes }
                fn with_record<T>(&self, id: &str, version: Option<u64>, token: &QueryCancellation, lend: impl for<'x> FnOnce(Option<Record<'x>>) -> Result<T>) -> ReadResult<T, Self::Failure> {
                    token.check()?;
                    let record = self.collection.documents.get(id).map(|slot| {
                        let DocumentSlot::Pending(document) = &**slot else { panic!() };
                        Record::Live(document)
                    });
                    if version.is_some_and(|v| record.is_none_or(|r| r.version() != v)) { return Err(Error::new(ErrorCode::Corruption, "version").into()); }
                    Ok(lend(record)?)
                }
                fn header_after<T>(&self, after: Option<&str>, token: &QueryCancellation, lend: impl for<'x> FnOnce(Option<Header<'x>>) -> Result<T>) -> ReadResult<T, Self::Failure> {
                    use std::ops::Bound::*;
                    token.check()?;
                    let next = self.collection.documents.range::<_, str>((after.map_or(Unbounded, Excluded), Unbounded)).next();
                    Ok(lend(next.map(|(id, slot)| Header { id, version: slot.version(), kind: RecordKind::Live }))?)
                }
            }
            pub fn index(collection: &CollectionState) -> QueryIndexes {
                match QueryIndexes::build([Records { collection }]) { Ok(i) => i, Err(e) => panic!("{}", e.into_query_error().message) }
            }
            pub fn query(collection: &CollectionState, indexes: &QueryIndexes, request: &QueryRequest, limits: &Limits, case: &Case) -> (Outcome, Vec<Step>, Vec<u64>) {
                let source = Source { collection, indexes };
                observe(case, |token, memory| indexes.execute_with_cancellation(&source, request, limits, token, memory).map_err(|e| e.into_query_error()).map(|r| serde_json::to_string(&r).unwrap()))
            }
        }
    };
}
side!(rust, ev_off);
side!(port, ev_on);

#[derive(Default, Debug)]
struct Totals { cases: u64, comparisons: u64, rust_checks: u64, port_checks: u64, cancelled: u64, refused: u64, errors: u64, longest: usize }

/// Each run of checks as one step, with its length and the index of its last check.
fn runs(steps: &[Step]) -> (Vec<Step>, Vec<(usize, usize)>) {
    let (mut out, mut lengths) = (Vec::new(), Vec::new());
    for (i, step) in steps.iter().enumerate() {
        if *step == Step::Check {
            if out.last() == Some(&Step::Check) { let l: &mut (usize, usize) = lengths.last_mut().unwrap(); l.0 += 1; l.1 = i; }
            else { out.push(*step); lengths.push((1, i)); }
        } else { out.push(*step); }
    }
    (out, lengths)
}

fn agree(t: &mut Totals, r: &mut Random, deep: bool, label: &dyn Fn() -> String,
    a: &dyn Fn(&Case) -> (Outcome, Vec<Step>, Vec<u64>), b: &dyn Fn(&Case) -> (Outcome, Vec<Step>, Vec<u64>)) {
    let both = |t: &mut Totals, limit_bytes, at: (usize, usize)| {
        let x = a(&Case { limit_bytes, cancel_at: at.0 });
        let y = b(&Case { limit_bytes, cancel_at: at.1 });
        assert_eq!(x.0, y.0, "outcome: {} limit {limit_bytes} at {at:?}", label());
        assert_eq!(x.2, y.2, "requests: {}", label());
        let (p, q) = (runs(&x.1), runs(&y.1));
        if p.0 != q.0 { panic!("log: {}\n{:?}\n{:?}", label(), p, q); }
        if at.0 == usize::MAX { for (l, m) in p.1.iter().zip(&q.1) { assert!(m.0 <= l.0, "more checks: {}", label()); } }
        t.comparisons += 1;
        (x, y, p.1, q.1)
    };
    let none = (usize::MAX, usize::MAX);
    let (x, y, p, q) = both(t, u64::MAX, none);
    t.cases += 1;
    t.errors += u64::from(x.0.0.is_err());
    t.rust_checks += p.iter().map(|l| l.0 as u64).sum::<u64>();
    t.port_checks += q.iter().map(|l| l.0 as u64).sum::<u64>();
    t.longest = t.longest.max(p.iter().map(|l| l.0).max().unwrap_or(0));
    if !deep { return; }
    // Refuse each growth of the peak.
    for &ask in &x.2 { both(t, ask - 1, none); t.refused += 1; }
    // The flag appears during run `i`: Rust sees it at some check of the run, the
    // port at the last one it makes there.
    let (steps, other) = (&x.1, &y.1);
    for (l, m) in p.iter().zip(&q) {
        for at in [l.1, l.1 + 1 - l.0, l.1 - r.below(l.0)] {
            let got = both(t, u64::MAX, (at, m.1));
            assert!(got.0.0.0.as_ref().is_err_and(|e| e.contains("cancelled")), "{}", label());
            t.cancelled += 1;
        }
    }
    // The flag is set from inside a reservation or release.
    let calls = |s: &[Step]| s.iter().enumerate().filter(|(_, s)| **s != Step::Check).map(|(i, _)| i).collect::<Vec<_>>();
    for (i, j) in calls(steps).into_iter().zip(calls(other)) { both(t, u64::MAX, (i, j)); t.cancelled += 1; }
}

fn counts(r: &mut Random, n: usize) -> Vec<usize> {
    let shape = r.below(16);
    let m = 1 + r.below(6);
    let cut = r.below(n + 1);
    (0..n).map(|i| match shape {
        0 => 1, 1 => 5, 2 => i % 90 + 1, 3 => (n - i) % 90 + 1, 4 => 1 + r.below(m), 5 => 1 + r.below(90),
        6 => usize::from(i >= cut) + 1, 7 => usize::from(i < cut) + 1, 8 => if r.chance(20) { 80 } else { 1 + r.below(2) },
        9 => r.below(3), 10 => if r.chance(9) { 1 } else { 40 }, 11 => i / 32 % 5 + 1, 12 => i / 128 + 1,
        // Straight into and out of the batch limits.
        13 => if i % 32 == 31 { 60 } else { 7 }, 14 => if i % 128 == 0 { 1 } else { 2 + i % 3 },
        _ => [3, 1, 4, 1, 5, 9, 2, 6][r.below(8)],
    }).collect()
}
fn length(r: &mut Random) -> usize {
    match r.below(12) { 0 => 1 + r.below(4), 1 => [31, 32, 33, 34, 63, 64, 65][r.below(7)], 2 => [127, 128, 129, 159, 160, 161, 162][r.below(7)], 3 => 200 + r.below(300), 4 if r.chance(8) => 2048 + r.below(300), _ => 2 + r.below(90) }
}
fn sorts(r: &mut Random) -> Vec<&'static str> {
    let all: [&[&str]; 14] = [&["-/values/n"], &["/values/n"], &["-/values/n", "-/group/a"], &["/values/n", "-/group/a"], &["-/values/n", "/group/a"], &["/values/n", "/group/a"],
        &["/values/n", "-/values/n", "-/group/a"], &["-/values/n", "/values/m"], &["/values/m", "-/group/a"], &["-/values/m"], &["-/group/a"], &["/values/n", "/values/m", "-/group/a"],
        &["-/values/n", "-/group/a", "/group/a", "-/values/m"], &["-/values/n", "-/values/n"]];
    all[r.below(14)].to_vec()
}
fn request(fields: usize, two: bool, sort: &[&str], limit: Option<usize>) -> QueryRequest {
    let mut aggregate = json!({"n": {"count": "*"}});
    if two { aggregate["m"] = json!({"count": "*"}); }
    let mut q = json!({"collection": "docs", "group_by": (["/a", "/c"][..fields].to_vec()), "aggregate": aggregate, "sort": sort});
    if let Some(l) = limit { q["limit"] = json!(l); }
    serde_json::from_value(q).unwrap()
}

fn pages(t: &mut Totals, r: &mut Random, cases: usize) {
    for case in 0..cases {
        let n = length(r);
        let counts = counts(r, n);
        let long = r.chance(3);
        let keys: Vec<String> = (0..n).map(|i| format!("{i:05}{}", if long { "x".repeat(r.below(40)) } else { String::new() })).collect();
        let sum: usize = counts.iter().sum();
        let matched = match r.below(8) { 0 => n + r.below(sum + 1), 1 => sum.saturating_sub(1).max(1), 2 => sum + 1 + r.below(50), 3 => n.max(1), 4 if n > 1 => n - 1, _ => sum.max(1) };
        let stale = match r.below(10) { 0 => r.below(5), 1 => (1 << 28) - 90 + r.below(180), 2 => 1 << 40, _ => 0 };
        let sort = sorts(r);
        let two = sort.iter().any(|s| s.contains("/m")) || r.chance(4);
        let limit = match r.below(7) { 0 => Some(1), 1 => Some(2), 2 => Some(n), 3 => Some(n.max(2) - 1), 4 if r.chance(3) => None, _ => Some(1 + r.below(n)) };
        let q = request(1, two, &sort, limit);
        let limits = Limits {
            max_query_groups: match r.below(6) { 0 => r.below(n + 2), 1 => n, _ => 10_000 },
            max_result_bytes: if r.chance(4) { r.below(8 * n + 9) } else { 1 << 20 }, ..Limits::default() };
        let charge = r.chance(3);
        let a = rust::Page::new(&counts, &keys, stale, matched, &q, &limits, charge);
        let b = port::Page::new(&counts, &keys, stale, matched, &q, &limits, charge);
        let label = || format!("page {case} {counts:?} matched {matched} stale {stale} {sort:?} {limit:?} groups {} bytes {} {charge}", limits.max_query_groups, limits.max_result_bytes);
        agree(t, r, true, &label, &|c| a.run(c), &|c| b.run(c));
    }
}
fn ranks(t: &mut Totals, r: &mut Random, cases: usize) {
    for case in 0..cases {
        let n = match r.below(10) { 0 => r.below(4), 1 => 300 + r.below(900), _ => r.below(70) };
        let big = r.below(12);
        let values: Vec<u64> = counts(r, n.max(1)).into_iter().take(n).map(|c| match big { 0 => u64::from(u32::MAX) - c as u64, 1 if r.chance(9) => u64::from(u32::MAX), 2 if r.chance(9) => 1 << 32, 3 => u64::MAX - c as u64, 4 => (c as u64) << 25, _ => c as u64 }).collect();
        let others: Vec<u64> = (0..n).map(|_| r.below(3) as u64).collect();
        let fields = 1 + r.below(2);
        let mut sort = sorts(r);
        if fields == 2 && r.chance(2) { sort.push("-/group/c"); }
        let two = sort.iter().any(|s| s.contains("/m")) || r.chance(3);
        let limit = match r.below(6) { 0 => None, 1 => Some(0), 2 => Some(1), 3 => Some(n + r.below(3)), 4 => Some(n.max(1) - 1), _ => Some(r.below(n + 1)) };
        let q = request(fields, two, &sort, limit);
        let (a, b) = (rust::Ranked::new(&values, &others, fields, &q), port::Ranked::new(&values, &others, fields, &q));
        let label = || format!("rank {case} {values:?} {others:?} fields {fields} {sort:?} {limit:?}");
        agree(t, r, true, &label, &|c| a.run(c), &|c| b.run(c));
    }
}
/// Documents whose field `a` has the given counts. `b` and `c` repeat small numbers.
fn collection(counts: &[usize], r: &mut Random) -> CollectionState {
    let definition: CollectionDefinition = CollectionDefinition {
        name: "docs".into(), retention_class: CollectionRetentionClass::Operational, write_mode: CollectionWriteMode::Mutable,
        schema: json!({"type": "object"}), strict_read_audit: false,
        indexes: serde_json::from_value(json!([{"name": "a", "fields": [{"path": "/a", "kind": "string"}]}, {"name": "b", "fields": [{"path": "/b", "kind": "number"}]}])).unwrap() };
    let mut owners: Vec<usize> = counts.iter().enumerate().flat_map(|(k, &n)| std::iter::repeat_n(k, n)).collect();
    for i in (1..owners.len()).rev() { owners.swap(i, r.below(i + 1)); }
    let documents = owners.into_iter().enumerate().map(|(i, k)| {
        let id = format!("d{i:06}");
        let mut body = json!({"a": format!("k{k:05}"), "b": i % 10, "c": i % 4});
        if k == 0 { body.as_object_mut().unwrap().remove("a"); }
        (id.clone(), Arc::new(DocumentSlot::Pending(Arc::new(Document { id, version: 1, body }))))
    }).collect();
    CollectionState { definition: definition.into(), documents, data_epoch: 1, archived_documents: Default::default(), archived_document_bytes: 0 }
}
fn queries(t: &mut Totals, r: &mut Random, cases: usize) {
    for case in 0..cases {
        let most = if r.chance(5) { 300 } else { 50 };
        let n = 1 + r.below(most);
        let counts = counts(r, n);
        let state = collection(&counts, r);
        let (x, y) = (rust::index(&state), port::index(&state));
        for turn in 0..6 {
            let mut sort = sorts(r);
            let fields = if r.chance(5) { 2 } else { 1 };
            if fields == 2 && r.chance(2) { sort.push("-/group/c"); }
            let two = sort.iter().any(|s| s.contains("/m"));
            let limit = if r.chance(4) { None } else { Some(1 + r.below(n + 2)) };
            let mut q = serde_json::to_value(request(fields, two, &sort, limit)).unwrap();
            q["filter"] = match r.below(6) { 0 => json!({"/b": 3}), 1 => json!({"/b": {"in": [1, 2, 8]}}), 2 => json!({"/b": {"gte": 4}}), 3 => json!({"/a": "k00002"}), _ => json!({}) };
            let q: QueryRequest = serde_json::from_value(q).unwrap();
            let limits = Limits { max_query_groups: if r.chance(5) { r.below(n + 2) } else { 10_000 }, max_result_bytes: if r.chance(6) { 100 + r.below(4000) } else { 1 << 20 }, ..Limits::default() };
            let label = || format!("query {case} {turn} {counts:?} {}", serde_json::to_string(&q).unwrap());
            agree(t, r, turn == 0 && case % 4 == 0, &label, &|c| rust::query(&state, &x, &q, &limits, c), &|c| port::query(&state, &y, &q, &limits, c));
        }
    }
}
/// Beyond the widths of the packed word: more than 2^16 slots or 2^20 places.
fn wide(t: &mut Totals, r: &mut Random) {
    for (n, limits_) in [(70_000, vec![1, 40, 65_535, 65_536, 65_537, 69_999]), ((1 << 20) - 1, vec![3, 1000]), (1 << 20, vec![3, 1000]), ((1 << 20) + 1, vec![3, 1000])] {
        let counts: Vec<usize> = (0..n).map(|i| 1 + (r.below(40) + i * 7) % 50).collect();
        let keys: Vec<String> = (0..n).map(|i| format!("{i:08}")).collect();
        let sum = counts.iter().sum();
        for limit in limits_ {
            for sort in ["-/values/n", "/values/n"] {
                let q = request(1, false, &[sort], Some(limit));
                let limits = Limits { max_query_groups: 1 << 21, max_result_bytes: 1 << 40, ..Limits::default() };
                let a = rust::Page::new(&counts, &keys, 0, sum, &q, &limits, false);
                let b = port::Page::new(&counts, &keys, 0, sum, &q, &limits, false);
                agree(t, r, false, &|| format!("wide {n} {limit} {sort}"), &|c| a.run(c), &|c| b.run(c));
            }
        }
    }
    for n in [100_000, 1 << 20] {
        let values: Vec<u64> = (0..n).map(|_| r.below(1000) as u64).collect();
        for limit in [None, Some(10), Some(n / 2)] {
            let q = request(1, false, &["-/values/n", "-/group/a"], limit);
            let (a, b) = (rust::Ranked::new(&values, &values, 1, &q), port::Ranked::new(&values, &values, 1, &q));
            agree(t, r, false, &|| format!("wide rank {n} {limit:?}"), &|c| a.run(c), &|c| b.run(c));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = args[2].parse().unwrap();
    let cases: usize = args[3].parse().unwrap();
    let mut r = Random(seed);
    let mut t = Totals::default();
    match args[1].as_str() {
        "pages" => pages(&mut t, &mut r, cases),
        "ranks" => ranks(&mut t, &mut r, cases),
        "queries" => queries(&mut t, &mut r, cases),
        "wide" => wide(&mut t, &mut r),
        _ => panic!(),
    }
    println!("{} seed {seed}: {t:?}", args[1]);
    let _ = BTreeMap::<u8, u8>::new();
}
