//! Benchmark hook of the independent check. Not part of the crate.
use super::super::{PreparedTest, Scan, plan};
use super::Filter;
use crate::{QueryCancellation, scalar::{Scalar, rust_short_parts_m57 as short}};
use kasumi_types::{Filter as Json, Result};
use serde_json::Value;
use std::{cmp::Ordering, collections::BTreeMap, hint::black_box, ops::Bound, sync::atomic::AtomicBool};

pub static RUST: AtomicBool = AtomicBool::new(false);

/// A normalized coefficient below 10^18 and its scale.
type Short = (i64, i64);

fn order(a: Short, b: Short) -> Ordering {
    if a.1 == b.1 {
        return a.0.cmp(&b.0);
    }
    let sign = a.0.signum().cmp(&b.0.signum());
    if sign.is_ne() {
        return sign;
    }
    // Scale the one with fewer places. An overflow has the larger magnitude.
    let up = |n: i64, by: i64| 10i128.checked_pow(by as u32).and_then(|f| f.checked_mul(n.into()));
    if a.1 < b.1 {
        match up(a.0, b.1 - a.1) {
            Some(a) => a.cmp(&b.0.into()),
            None => a.0.cmp(&0),
        }
    } else {
        match up(b.0, a.1 - b.1) {
            Some(b) => i128::from(a.0).cmp(&b),
            None => 0.cmp(&b.0),
        }
    }
}

enum Leaf<'a> {
    Exists(bool),
    Null,
    Flag(bool),
    Number(Short),
    Text(&'a str),
    Set { null: bool, flags: [bool; 2], numbers: Vec<Short>, texts: Vec<&'a str> },
    Numbers(Bound<Short>, Bound<Short>),
    Texts(Bound<&'a str>, Bound<&'a str>),
    Slow(&'a PreparedTest),
}

fn constant(scalar: &Scalar) -> Option<Short> {
    match scalar {
        Scalar::Number(number) => short(&number.to_plain_string()),
        _ => None,
    }
}

impl<'a> Leaf<'a> {
    fn new(test: &'a PreparedTest) -> Self {
        Self::fast(test).unwrap_or(Self::Slow(test))
    }
    fn fast(test: &'a PreparedTest) -> Option<Self> {
        Some(match test {
            PreparedTest::Exists(exists) => Self::Exists(*exists),
            PreparedTest::Eq(Scalar::Null) => Self::Null,
            PreparedTest::Eq(Scalar::Boolean(flag)) => Self::Flag(*flag),
            PreparedTest::Eq(Scalar::String(text)) => Self::Text(text),
            PreparedTest::Eq(number) => Self::Number(constant(number)?),
            PreparedTest::In(set) => {
                let (mut null, mut flags, mut numbers, mut texts) = (false, [false; 2], Vec::new(), Vec::new());
                for scalar in set {
                    match scalar {
                        Scalar::Null => null = true,
                        Scalar::Boolean(flag) => flags[usize::from(*flag)] = true,
                        Scalar::String(text) => texts.push(&**text),
                        number => numbers.push(constant(number)?),
                    }
                }
                Self::Set { null, flags, numbers, texts }
            }
            PreparedTest::Range { lower, upper } => {
                let kind = |b: &Bound<Scalar>| match b {
                    Bound::Included(s) | Bound::Excluded(s) => match s {
                        Scalar::Number(_) => 1,
                        Scalar::String(_) => 2,
                        _ => 3,
                    },
                    Bound::Unbounded => 0,
                };
                match (kind(lower), kind(upper)) {
                    (1, 0 | 1) | (0, 1) => {
                        let one = |b: &Bound<Scalar>| Some(match b {
                            Bound::Included(s) => Bound::Included(constant(s)?),
                            Bound::Excluded(s) => Bound::Excluded(constant(s)?),
                            Bound::Unbounded => Bound::Unbounded,
                        });
                        Self::Numbers(one(lower)?, one(upper)?)
                    }
                    (2, 0 | 2) | (0, 2) => {
                        let one = |b: &'a Bound<Scalar>| Some(match b {
                            Bound::Included(Scalar::String(s)) => Bound::Included(&**s),
                            Bound::Excluded(Scalar::String(s)) => Bound::Excluded(&**s),
                            Bound::Unbounded => Bound::Unbounded,
                            _ => return None,
                        });
                        Self::Texts(one(lower)?, one(upper)?)
                    }
                    _ => return None,
                }
            }
            PreparedTest::Contains(_) => return None,
        })
    }
}

/// The Rust evaluation without copies: the same tree and the same checks.
pub(crate) enum Tree<'a> {
    All,
    Leaf(&'a str, Leaf<'a>, &'a PreparedTest),
    And(Vec<Self>),
    Or(Vec<Self>),
    Not(Box<Self>),
}
impl<'a> Tree<'a> {
    fn new(scan: &'a Scan<'a>) -> Self {
        match scan {
            Scan::All => Self::All,
            Scan::Leaf(path, test) => Self::Leaf(path, Leaf::new(test), test),
            Scan::And(children) => Self::And(children.iter().map(Self::new).collect()),
            Scan::Or(children) => Self::Or(children.iter().map(Self::new).collect()),
            Scan::Not(child) => Self::Not(Box::new(Self::new(child))),
        }
    }
    fn evaluate(&self, document: &Value, cancellation: &QueryCancellation, quiet: &QueryCancellation) -> Result<bool> {
        cancellation.check()?;
        match self {
            Self::All => Ok(true),
            Self::Leaf(path, leaf, test) => leaf_test(leaf, test, crate::allocation::pointer(document, path), cancellation, quiet),
            Self::Not(child) => Ok(!child.evaluate(document, cancellation, quiet)?),
            Self::And(children) => {
                for child in children {
                    if !child.evaluate(document, cancellation, quiet)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Self::Or(children) => {
                for child in children {
                    if child.evaluate(document, cancellation, quiet)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}
fn leaf_test(leaf: &Leaf<'_>, test: &PreparedTest, actual: Option<&Value>, cancellation: &QueryCancellation, quiet: &QueryCancellation) -> Result<bool> {
    if let Leaf::Slow(test) = leaf {
        return test.evaluate(actual, None, cancellation);
    }
    cancellation.check()?;
    Ok(match (leaf, actual) {
        (Leaf::Exists(exists), actual) => actual.is_some() == *exists,
        (_, None) => false,
        (Leaf::Null, Some(Value::Null)) => true,
        (Leaf::Flag(flag), Some(Value::Bool(value))) => flag == value,
        (Leaf::Text(text), Some(Value::String(value))) => value == text,
        (Leaf::Texts(low, high), Some(Value::String(value))) => { let value = value.as_str(); (match low { Bound::Included(low) => value >= *low, Bound::Excluded(low) => value > *low, Bound::Unbounded => true }) && match high { Bound::Included(high) => value <= *high, Bound::Excluded(high) => value < *high, Bound::Unbounded => true } },
        (Leaf::Set { null, .. }, Some(Value::Null)) => *null,
        (Leaf::Set { flags, .. }, Some(Value::Bool(value))) => flags[usize::from(*value)],
        (Leaf::Set { texts, .. }, Some(Value::String(value))) => texts.binary_search(&value.as_str()).is_ok(),
        (Leaf::Number(_) | Leaf::Numbers(..) | Leaf::Set { .. }, Some(Value::Number(value))) => {
            let Some(value) = short(value.as_str()) else {
                return test.evaluate(actual, None, quiet);
            };
            match leaf {
                Leaf::Number(number) => value == *number,
                Leaf::Set { numbers, .. } => numbers.binary_search_by(|each| order(*each, value)).is_ok(),
                Leaf::Numbers(low, high) => {
                    (match low {
                        Bound::Included(low) => order(value, *low).is_ge(),
                        Bound::Excluded(low) => order(value, *low).is_gt(),
                        Bound::Unbounded => true,
                    }) && match high {
                        Bound::Included(high) => order(value, *high).is_le(),
                        Bound::Excluded(high) => order(value, *high).is_lt(),
                        Bound::Unbounded => true,
                    }
                }
                _ => unreachable!(),
            }
        }
        _ => false,
    })
}

fn cpu() -> u64 {
    let mut t = libc_time { sec: 0, nsec: 0 };
    unsafe { clock_gettime(16, &mut t) };
    t.sec as u64 * 1_000_000_000 + t.nsec as u64
}
#[repr(C)]
#[allow(non_camel_case_types)]
struct libc_time { sec: i64, nsec: i64 }
unsafe extern "C" { fn clock_gettime(clock: i32, time: *mut libc_time) -> i32; }

/// What evaluates: 0 the port, 1 the Rust of the crate, 2 the improved Rust.
#[inline(never)]
fn pass(mode: u8, scan: &Scan<'_>, filter: &Filter<'_>, tree: &Tree<'_>, documents: &[&Value], reps: usize, token: &QueryCancellation, quiet: &QueryCancellation) -> (u64, usize) {
    let start = cpu();
    let mut hits = 0;
    for _ in 0..reps {
        for document in black_box(documents) {
            hits += usize::from(match mode {
                0 => filter.evaluate(document, token),
                1 => scan.evaluate(document, token),
                _ => tree.evaluate(document, token, quiet),
            }.unwrap());
        }
    }
    (cpu() - start, hits)
}

/// Paired CPU nanoseconds of modes `a` and `b` over the documents.
pub fn rows(json: &Json, documents: &[&Value], [a, b]: [u8; 2], pairs: usize) -> (Vec<(u64, u64)>, usize) {
    let node = plan(json).unwrap();
    let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
    RUST.store(false, std::sync::atomic::Ordering::Relaxed);
    let filter = Filter::new(&scan, documents.len().max(1));
    let tree = Tree::new(&scan);
    let (token, quiet) = (QueryCancellation::default(), QueryCancellation::default());
    let run = |mode, reps| pass(mode, &scan, &filter, &tree, documents, reps, &token, &quiet);
    let once = (0..5).map(|_| run(1, 1).0).min().unwrap().max(1);
    let reps = (1_000_000 / once).max(1) as usize;
    let expected = run(1, 1).1;
    for mode in 0..3 { assert_eq!(run(mode, 1).1, expected, "mode {mode}"); }
    let mut out = Vec::new();
    for pair in 0..pairs {
        let (x, y) = if pair % 2 == 0 { let x = run(a, reps); (x, run(b, reps)) } else { let y = run(b, reps); (run(a, reps), y) };
        assert_eq!(x.1, y.1);
        out.push((x.0, y.0));
    }
    (out, reps * documents.len())
}

/// The same for preparing a filter and scanning, as `Structured::candidates` does.
pub fn scans(json: &Json, documents: &[&Value], [a, b]: [u8; 2], pairs: usize) -> (Vec<(u64, u64)>, usize) {
    let node = plan(json).unwrap();
    let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
    let (token, quiet) = (QueryCancellation::default(), QueryCancellation::default());
    let run = |mode: u8, reps: usize| {
        let start = cpu();
        let mut hits = 0;
        for _ in 0..reps {
            let documents = black_box(documents);
            hits += match mode {
                0 | 1 => {
                    RUST.store(mode == 1, std::sync::atomic::Ordering::Relaxed);
                    let filter = Filter::new(&scan, documents.len());
                    documents.iter().filter(|d| filter.evaluate(d, &token).unwrap()).count()
                }
                _ => {
                    let tree = Tree::new(&scan);
                    documents.iter().filter(|d| tree.evaluate(d, &token, &quiet).unwrap()).count()
                }
            };
        }
        (cpu() - start, hits)
    };
    let once = (0..5).map(|_| run(1, 1).0).min().unwrap().max(1);
    let reps = (1_000_000 / once).max(1) as usize;
    let mut out = Vec::new();
    for pair in 0..pairs {
        let (x, y) = if pair % 2 == 0 { let x = run(a, reps); (x, run(b, reps)) } else { let y = run(b, reps); (run(a, reps), y) };
        assert_eq!(x.1, y.1);
        out.push((x.0, y.0));
    }
    RUST.store(false, std::sync::atomic::Ordering::Relaxed);
    (out, reps * documents.len().max(1))
}

/// CPU time of `n` preparations of a filter for one row, and of the plan's own constants.
pub fn preparation(json: &Json, n: usize) -> [u64; 3] {
    let node = plan(json).unwrap();
    let scan = Scan::prepare(&node, &BTreeMap::new()).unwrap().unwrap();
    RUST.store(false, std::sync::atomic::Ordering::Relaxed);
    let time = |f: &dyn Fn()| (0..5).map(|_| { let s = cpu(); for _ in 0..n { f(); } cpu() - s }).min().unwrap() / n as u64;
    [
        time(&|| { black_box(Filter::new(black_box(&scan), 1)); }),
        time(&|| { black_box(Scan::prepare(black_box(&node), &BTreeMap::new()).unwrap()); }),
        time(&|| { black_box(plan(black_box(json)).unwrap()); }),
    ]
}
pub fn cpu_now() -> u64 { cpu() }
/// Short scans. Mode 0: the port as shipped. 1: Rust as a build without the feature. 2: Rust as the
/// implementer's harness times it, with the program built and dropped. `whole` adds `Scan::prepare`.
pub fn short_scan(json: &Json, documents: &[&Value], [a, b]: [u8; 2], whole: bool, pairs: usize) -> (Vec<(u64, u64)>, usize) {
    let node = plan(json).unwrap();
    let fields = BTreeMap::new();
    let ready = Scan::prepare(&node, &fields).unwrap().unwrap();
    let token = QueryCancellation::default();
    let run = |mode: u8, reps: usize| {
        RUST.store(mode == 1, std::sync::atomic::Ordering::Relaxed);
        let start = cpu();
        let mut hits = 0;
        for _ in 0..reps {
            let documents = black_box(documents);
            let own = if whole { Scan::prepare(black_box(&node), &fields).unwrap() } else { None };
            let scan = own.as_ref().unwrap_or(&ready);
            let mut filter = Filter::new(scan, documents.len());
            if mode == 2 { filter.code = None; }
            hits += documents.iter().filter(|d| filter.evaluate(d, &token).unwrap()).count();
        }
        (cpu() - start, hits)
    };
    let once = (0..5).map(|_| run(1, 1).0).min().unwrap().max(1);
    let reps = (400_000 / once).clamp(1, 4000) as usize;
    let mut out = Vec::new();
    for pair in 0..pairs {
        let (x, y) = if pair % 2 == 0 { let x = run(a, reps); (x, run(b, reps)) } else { let y = run(b, reps); (run(a, reps), y) };
        assert_eq!(x.1, y.1);
        out.push((x.0, y.0));
    }
    RUST.store(false, std::sync::atomic::Ordering::Relaxed);
    (out, reps)
}
