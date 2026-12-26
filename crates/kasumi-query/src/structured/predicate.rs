//! Filters as flat programs. Makoto tests the values of a document and
//! follows the jumps of `and`, `or` and `not`. Rust reads the fields, makes
//! the cancellation checks and evaluates the tests that need more than a word
//! or a text: membership in an array and long numbers.
use super::{PreparedTest, Scan};
use crate::{QueryCancellation, scalar::Scalar};
use kasumi_types::{Result, ScalarType};
use serde_json::Value;
use std::{marker::PhantomData, ops::Bound};

/// The next instruction times 2^32 plus the checks that are due before it.
type Jump = u64;

// A slice as the generated C describes it, borrowed for one call.
#[repr(C)]
struct Lent<'a, T> {
    data: *const T,
    len: u64,
    slice: PhantomData<&'a [T]>,
}

impl<'a, T> From<&'a [T]> for Lent<'a, T> {
    fn from(slice: &'a [T]) -> Self {
        Self {
            data: slice.as_ptr(),
            len: slice.len() as u64,
            slice: PhantomData,
        }
    }
}

// SAFETY: Each generated function is total on every word and slice. It reads
// only the lent ranges and retains no pointer.
unsafe extern "C" {
    safe fn makoto_6kasumi_9predicate_number(text: &Lent<'_, u8>) -> u64;
    safe fn makoto_6kasumi_9predicate_step(
        program: &Lent<'_, u64>,
        count: u64,
        texts: &Lent<'_, u8>,
        value: &Lent<'_, u8>,
        kind: u32,
        at: u64,
    ) -> Jump;
    safe fn makoto_6kasumi_9predicate_decide(
        program: &Lent<'_, u64>,
        count: u64,
        at: u64,
        pass: u8,
    ) -> Jump;
}

/// The word of a number, or 0.
fn word(text: &[u8]) -> u64 {
    makoto_6kasumi_9predicate_number(&text.into())
}

/// A program and its texts, lent to the kernel.
struct Loan<'a> {
    program: Lent<'a, u64>,
    count: u64,
    texts: Lent<'a, u8>,
}

impl Loan<'_> {
    /// Test a value of a kind at an instruction. Zero for a number without a word.
    #[inline]
    fn step(&self, value: &[u8], kind: u32, at: u64) -> Jump {
        let Self {
            program,
            count,
            texts,
        } = self;
        makoto_6kasumi_9predicate_step(program, *count, texts, &value.into(), kind, at)
    }

    /// Follow the jump for a result that Rust found.
    #[inline]
    fn decide(&self, at: u64, pass: bool) -> Jump {
        makoto_6kasumi_9predicate_decide(&self.program, self.count, at, pass.into())
    }
}

/// Words of an instruction: the test, four operands, and the jump for each
/// result, which is a target times 2^16 plus the checks on the way.
const WORDS: usize = 7;
const PRESENT: u64 = 0;
const BETWEEN: u64 = 1;
const SAME: u64 = 2;
const ORDERED: u64 = 3;
const LISTED: u64 = 4;
/// Longer constants stay with the Rust test, so that a program is small.
const TEXTS: usize = 1 << 16;

/// What it costs to build a program, counted in the documents that repay it:
/// about 90 ns, and 110 to 200 ns for each number. A document saves 8 to 50 ns
/// for each test that runs, and a filter may end after its first.
const START: usize = 12;
const TEST: usize = 1;
const TEXT: usize = 1;
const NUMBER: usize = 20;
/// The values decide what the search of a list saves, down to nothing.
const LISTED_NUMBER: usize = 40;

/// What a value is for the tests of a program, and its bytes.
#[inline]
fn lend(value: Option<&Value>, kind: Option<ScalarType>) -> (u32, &[u8]) {
    use ScalarType::{Boolean, Decimal, Number, NumberArray, String, StringArray};
    match (value, kind) {
        (None, _) => (0, &[]),
        (Some(Value::Null), _) => (1, &[]),
        (Some(Value::Bool(value)), None | Some(Boolean)) => (2 + u32::from(*value), &[]),
        (Some(Value::Number(number)), None | Some(Number | NumberArray)) => {
            (4, number.as_str().as_bytes())
        }
        (Some(Value::String(text)), Some(Decimal)) => (4, text.as_bytes()),
        (Some(Value::String(text)), None | Some(String | StringArray)) => (5, text.as_bytes()),
        _ => (6, &[]),
    }
}

/// The word of a constant that is not a text. Words order like the scalars.
fn key(scalar: &Scalar) -> Option<u64> {
    match scalar {
        Scalar::Null => Some(0),
        Scalar::Boolean(value) => Some(1 + u64::from(*value)),
        Scalar::Number(number) => {
            let key = word(number.to_plain_string().as_bytes());
            (key != 0).then_some(key)
        }
        Scalar::Missing | Scalar::String(_) | Scalar::UpperBound => None,
    }
}

/// Who evaluates a test.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// The program compares the value.
    Value,
    /// The program only asks whether there is a value.
    Presence,
    /// Rust evaluates the test and makes its checks.
    Direct,
}

struct Leaf<'a> {
    path: &'a str,
    test: &'a PreparedTest,
    side: Side,
}

/// A program and its constants.
struct Code<'a> {
    /// The tests in the order of the program.
    leaves: Vec<Leaf<'a>>,
    /// The instructions, and behind them the operands of lists.
    program: Vec<u64>,
    texts: Vec<u8>,
    start: Jump,
    /// Never cancelled. A test that the program returns has made its check.
    quiet: QueryCancellation,
}

fn bound(bound: &Bound<Scalar>) -> (u64, Option<&Scalar>) {
    match bound {
        Bound::Unbounded => (0, None),
        Bound::Included(scalar) => (1, Some(scalar)),
        Bound::Excluded(scalar) => (2, Some(scalar)),
    }
}

impl<'a> Code<'a> {
    /// Room for all words, so that the program does not move while it grows.
    fn new(count: usize, listed: usize) -> Self {
        let mut program = Vec::with_capacity(count * WORDS + listed);
        program.resize(count * WORDS, 0);
        Self {
            leaves: Vec::with_capacity(count),
            program,
            texts: Vec::new(),
            start: 0,
            quiet: QueryCancellation::default(),
        }
    }

    /// Where a text lies among the constants: its start times 2^32 plus its end.
    fn text(&mut self, text: &str) -> Option<u64> {
        let start = self.texts.len();
        let end = start + text.len();
        if end > TEXTS {
            return None;
        }
        self.texts.extend_from_slice(text.as_bytes());
        Some((start as u64) << 32 | end as u64)
    }

    /// The test and its operands, or `None` for a test that stays in Rust.
    fn operands(&mut self, test: &PreparedTest) -> Option<[u64; 5]> {
        Some(match test {
            PreparedTest::Exists(exists) => [PRESENT, u64::from(*exists), 0, 0, 0],
            PreparedTest::Eq(Scalar::String(text)) => [SAME, 0, 0, self.text(text)?, 0],
            PreparedTest::Eq(scalar) => {
                let key = key(scalar)?;
                [BETWEEN, key, key, 0, 0]
            }
            PreparedTest::In(set) => {
                // The set ascends, and texts come last.
                let start = self.program.len() as u64;
                let mut middle = start;
                for scalar in set {
                    let word = if let Scalar::String(text) = scalar {
                        self.text(text)?
                    } else {
                        middle += 1;
                        key(scalar)?
                    };
                    self.program.push(word);
                }
                [LISTED, start, middle, middle, self.program.len() as u64]
            }
            PreparedTest::Range { lower, upper } => {
                let ((from, low), (to, high)) = (bound(lower), bound(upper));
                // The words of each type are adjacent, and 3 stands for no word.
                let (least, greatest) = match (low, high) {
                    (Some(Scalar::String(_)) | None, Some(Scalar::String(_)))
                    | (Some(Scalar::String(_)), None) => {
                        let mut text = |scalar: Option<&Scalar>| match scalar {
                            Some(Scalar::String(text)) => self.text(text),
                            _ => Some(0),
                        };
                        let low = text(low)?;
                        return Some([ORDERED, from, to, low, text(high)?]);
                    }
                    (Some(Scalar::Boolean(_)) | None, Some(Scalar::Boolean(_)))
                    | (Some(Scalar::Boolean(_)), None) => (1, 2),
                    (Some(Scalar::Number(_)) | None, Some(Scalar::Number(_)))
                    | (Some(Scalar::Number(_)), None) => (4, u64::MAX),
                    _ => return None,
                };
                let low = match low {
                    Some(low) => key(low)? + u64::from(from == 2),
                    None => least,
                };
                let high = match high {
                    Some(high) => key(high)? - u64::from(to == 2),
                    None => greatest,
                };
                [BETWEEN, low, high, 0, 0]
            }
            PreparedTest::Contains(_) => return None,
        })
    }

    /// Put a test at position `at`.
    fn leaf(&mut self, at: usize, path: &'a str, test: &'a PreparedTest, exits: [Edge; 2]) {
        let (words, texts) = (self.program.len(), self.texts.len());
        let operands = self.operands(test);
        if operands.is_none() {
            self.program.truncate(words);
            self.texts.truncate(texts);
        }
        let side = match operands {
            None => Side::Direct,
            Some([PRESENT, ..]) => Side::Presence,
            Some(_) => Side::Value,
        };
        let [test_word, a, b, c, d] = operands.unwrap_or([u64::MAX; 5]);
        let [hit, miss] = exits.map(|edge| edge.at << 16 | edge.owed);
        self.program[at * WORDS..][..WORDS].copy_from_slice(&[test_word, a, b, c, d, hit, miss]);
        self.leaves.push(Leaf { path, test, side });
    }

    /// Put a filter before position `end`. `exits` lead to what follows a
    /// match and a mismatch. Entering a node costs its check.
    fn node(&mut self, node: &'a Scan<'a>, end: &mut usize, [hit, miss]: [Edge; 2]) -> Edge {
        let mut entry = match node {
            Scan::All => hit,
            Scan::Leaf(path, test) => {
                *end -= 1;
                self.leaf(*end, path, test, [hit, miss]);
                Edge {
                    at: *end as u64,
                    owed: 0,
                }
            }
            Scan::Not(child) => self.node(child, end, [miss, hit]),
            Scan::And(children) => children
                .iter()
                .rfold(hit, |next, child| self.node(child, end, [next, miss])),
            Scan::Or(children) => children
                .iter()
                .rfold(miss, |next, child| self.node(child, end, [hit, next])),
        };
        entry.owed += 1;
        entry
    }

    fn filter(scan: &'a Scan<'a>) -> Self {
        let count = count(scan);
        let mut code = Self::new(count, listed(scan));
        let entry = code.node(scan, &mut { count }, exits(count));
        code.leaves.reverse();
        code.start = entry.at << 32 | entry.owed;
        code
    }

    fn test(test: &'a PreparedTest) -> Self {
        let listed = if let PreparedTest::In(set) = test {
            set.len()
        } else {
            0
        };
        let mut code = Self::new(1, listed);
        code.leaf(0, "", test, exits(1));
        code
    }

    /// Whether the program compares numbers or texts, once it is known which
    /// constants have words.
    fn gains(&self) -> bool {
        self.leaves
            .iter()
            .any(|leaf| leaf.side == Side::Value && gains(leaf.test))
    }

    /// As the Rust evaluation, with each check at the same place: those of
    /// the nodes before a field is read, and that of a test after it.
    #[inline]
    fn run<'v>(
        &self,
        kind: Option<ScalarType>,
        cancellation: &QueryCancellation,
        value: impl Fn(&str) -> Option<&'v Value>,
    ) -> Result<bool> {
        let loan = Loan {
            program: self.program.as_slice().into(),
            count: self.leaves.len() as u64,
            texts: self.texts.as_slice().into(),
        };
        let mut jump = self.start;
        loop {
            for _ in 0..jump as u32 {
                cancellation.check()?;
            }
            let at = jump >> 32;
            let Some(leaf) = self.leaves.get(at as usize) else {
                return Ok(at == loan.count);
            };
            let actual = value(leaf.path);
            let pass = if leaf.side == Side::Direct {
                leaf.test.evaluate(actual, kind, cancellation)?
            } else {
                cancellation.check()?;
                let (sort, bytes) = match (leaf.side, actual) {
                    (Side::Presence, Some(_)) => (6, &[][..]),
                    _ => lend(actual, kind),
                };
                jump = loan.step(bytes, sort, at);
                if jump != 0 {
                    continue;
                }
                // A number without a word.
                leaf.test.evaluate(actual, kind, &self.quiet)?
            };
            jump = loan.decide(at, pass);
        }
    }
}

/// An instruction or a result, and the checks that are due on the way.
#[derive(Clone, Copy)]
struct Edge {
    at: u64,
    owed: u64,
}

/// The positions behind a program that stand for a match and a mismatch.
fn exits(count: usize) -> [Edge; 2] {
    [0, 1].map(|miss| Edge {
        at: count as u64 + miss,
        owed: 0,
    })
}

/// Whether a test compares numbers or texts, which Rust copies. Tests of
/// presence, of booleans and of the elements of an array are as fast in Rust.
fn gains(test: &PreparedTest) -> bool {
    let flag = |scalar: &Scalar| matches!(scalar, Scalar::Boolean(_));
    match test {
        PreparedTest::Eq(scalar) => !flag(scalar),
        PreparedTest::In(set) => !set.iter().all(flag),
        PreparedTest::Range { lower, upper } => ![lower, upper]
            .iter()
            .any(|side| bound(side).1.is_some_and(flag)),
        PreparedTest::Exists(_) | PreparedTest::Contains(_) => false,
    }
}

/// The documents that repay the constants of a test.
fn price(test: &PreparedTest) -> usize {
    let one = |scalar: &Scalar| match scalar {
        Scalar::Number(_) => NUMBER,
        Scalar::String(text) => TEXT + text.len() / 256,
        _ => 0,
    };
    let side = |side| bound(side).1.map_or(0, one);
    TEST + match test {
        PreparedTest::Exists(_) | PreparedTest::Contains(_) => 0,
        PreparedTest::Eq(scalar) => one(scalar),
        PreparedTest::Range { lower, upper } => side(lower) + side(upper),
        // Null, booleans, numbers and texts, in this order.
        PreparedTest::In(set) => match (set.first(), set.last()) {
            (Some(Scalar::String(_)), _) => set.len() * TEXT,
            (_, Some(Scalar::Number(_) | Scalar::String(_))) => set.len() * LISTED_NUMBER,
            _ => 0,
        },
    }
}

/// Whether a test of a filter gains, and the documents that repay all tests.
fn tally(scan: &Scan<'_>) -> (bool, usize) {
    match scan {
        Scan::All => (false, 0),
        Scan::Leaf(_, test) => (gains(test), price(test)),
        Scan::Not(child) => tally(child),
        Scan::And(children) | Scan::Or(children) => {
            children.iter().map(tally).fold((false, 0), |all, child| {
                (all.0 | child.0, all.1.saturating_add(child.1))
            })
        }
    }
}

/// Build a program for `rows` documents if they repay it. This is decided
/// before the first document, so none is built between two of them.
fn built<'a>(
    rows: usize,
    tally: impl FnOnce() -> (bool, usize),
    build: impl FnOnce() -> Code<'a>,
) -> Option<Code<'a>> {
    let repaid = rows > START && {
        let (gains, price) = tally();
        gains && rows - START >= price
    };
    #[cfg(test)]
    let repaid = tests::selected(repaid);
    let code = repaid.then(build).filter(Code::gains);
    #[cfg(test)]
    tests::used(code.is_some());
    code
}

/// The words behind the instructions.
fn listed(scan: &Scan<'_>) -> usize {
    match scan {
        Scan::Leaf(_, PreparedTest::In(set)) => set.len(),
        Scan::All | Scan::Leaf(..) => 0,
        Scan::Not(child) => listed(child),
        Scan::And(children) | Scan::Or(children) => children.iter().map(listed).sum(),
    }
}

fn count(scan: &Scan<'_>) -> usize {
    match scan {
        Scan::All => 0,
        Scan::Leaf(..) => 1,
        Scan::Not(child) => count(child),
        Scan::And(children) | Scan::Or(children) => children.iter().map(count).sum(),
    }
}

/// A filter that reads its fields from a document.
pub(super) struct Filter<'a> {
    scan: &'a Scan<'a>,
    code: Option<Code<'a>>,
}

impl<'a> Filter<'a> {
    /// Prepare a filter for a scan of exactly `rows` documents.
    pub(super) fn new(scan: &'a Scan<'a>, rows: usize) -> Self {
        let code = built(rows, || tally(scan), || Code::filter(scan));
        Self { scan, code }
    }

    /// As `Scan::evaluate`, with the same checks before each field is read.
    #[inline]
    pub(super) fn evaluate(
        &self,
        document: &Value,
        cancellation: &QueryCancellation,
    ) -> Result<bool> {
        let Some(code) = &self.code else {
            return self.scan.evaluate(document, cancellation);
        };
        code.run(None, cancellation, |path| {
            crate::allocation::pointer(document, path)
        })
    }
}

/// One test of a value that the caller reads.
pub(super) struct Test<'a> {
    test: &'a PreparedTest,
    code: Option<Code<'a>>,
}

impl<'a> Test<'a> {
    /// Prepare a test for a scan of exactly `rows` documents.
    pub(super) fn new(test: &'a PreparedTest, rows: usize) -> Self {
        let code = built(rows, || (gains(test), price(test)), || Code::test(test));
        Self { test, code }
    }

    /// As `PreparedTest::evaluate`.
    #[inline]
    pub(super) fn evaluate(
        &self,
        actual: Option<&Value>,
        kind: Option<ScalarType>,
        cancellation: &QueryCancellation,
    ) -> Result<bool> {
        let Some(code) = &self.code else {
            return self.test.evaluate(actual, kind, cancellation);
        };
        code.run(kind, cancellation, |_| actual)
    }
}

#[cfg(test)]
mod bench;
#[cfg(test)]
pub(crate) mod tests;
