//! Private measurement: the Rust evaluation without copies. Texts stay
//! borrowed and numbers compare as words. The tree and its checks stay.
use super::*;

/// The Makoto function `number` in Rust.
fn word(text: &[u8]) -> u64 {
    if text.is_empty() || text.len() > 19 {
        return 0;
    }
    let negative = text[0] == b'-';
    let (mut n, mut digits, mut point) = (0u64, 0u64, 0u64);
    for &b in &text[usize::from(negative)..] {
        if b.is_ascii_digit() {
            n = n.wrapping_mul(10).wrapping_add(u64::from(b - b'0'));
            digits += 1;
        } else if b == b'.' && point == 0 && digits > 0 {
            point = digits;
        } else {
            return 0;
        }
    }
    let scale = if point == 0 { 0 } else { digits - point };
    if point == digits || scale > 16 || n >= 100_000_000_000_000_000 {
        return 0;
    }
    if n == 0 {
        return 1 << 63;
    }
    let (mut m, mut places) = (n, scale);
    for (limit, factor, more) in [
        (1_000_000_000, 100_000_000, 8),
        (10_000_000_000_000, 10_000, 4),
        (1_000_000_000_000_000, 100, 2),
        (10_000_000_000_000_000, 10, 1),
        (10_000_000_000_000_000, 10, 1),
    ] {
        if m < limit {
            m *= factor;
            places += more;
        }
    }
    let size = (32 - places) * 144_115_188_075_855_872 + m;
    if negative { (1 << 63) - size } else { (1 << 63) + size }
}

enum Plain<'a> {
    Present(bool),
    Between(u64, u64),
    Same(&'a str),
    Ordered(Bound<&'a str>, Bound<&'a str>),
    Listed(Vec<u64>, Vec<&'a str>),
    Direct,
}

pub(super) struct Leaf<'a> {
    path: &'a str,
    test: &'a PreparedTest,
    plain: Plain<'a>,
    quiet: QueryCancellation,
}

pub(super) enum Tree<'a> {
    All,
    Leaf(Leaf<'a>),
    Not(Box<Tree<'a>>),
    And(Vec<Tree<'a>>),
    Or(Vec<Tree<'a>>),
}

fn text(bound: &Bound<Scalar>) -> Option<Bound<&str>> {
    Some(match bound {
        Bound::Unbounded => Bound::Unbounded,
        Bound::Included(Scalar::String(text)) => Bound::Included(text),
        Bound::Excluded(Scalar::String(text)) => Bound::Excluded(text),
        _ => return None,
    })
}

impl<'a> Leaf<'a> {
    pub(super) fn new(path: &'a str, test: &'a PreparedTest) -> Self {
        let plain = match test {
            PreparedTest::Eq(Scalar::String(text)) => Some(Plain::Same(text)),
            PreparedTest::In(set) => {
                let (mut words, mut texts, mut all) = (Vec::new(), Vec::new(), true);
                for scalar in set {
                    match scalar {
                        Scalar::String(text) => texts.push(&**text),
                        _ => match key(scalar) {
                            Some(key) => words.push(key),
                            None => all = false,
                        },
                    }
                }
                all.then_some(Plain::Listed(words, texts))
            }
            PreparedTest::Range { lower, upper }
                if [lower, upper].iter().any(|b| matches!(text(b), Some(Bound::Included(_) | Bound::Excluded(_)))) =>
            {
                text(lower).zip(text(upper)).map(|(low, high)| Plain::Ordered(low, high))
            }
            _ => Code::new(0).operands(test).map(|[test, a, b, ..]| match test {
                PRESENT => Plain::Present(a != 0),
                _ => Plain::Between(a, b),
            }),
        };
        Self { path, test, plain: plain.unwrap_or(Plain::Direct), quiet: QueryCancellation::default() }
    }

    #[inline]
    pub(super) fn evaluate(
        &self,
        actual: Option<&Value>,
        kind: Option<ScalarType>,
        cancellation: &QueryCancellation,
    ) -> Result<bool> {
        if matches!(self.plain, Plain::Direct) {
            return self.test.evaluate(actual, kind, cancellation);
        }
        cancellation.check()?;
        if let Plain::Present(expected) = self.plain {
            return Ok(actual.is_some() == expected);
        }
        let (sort, bytes) = lend(actual, kind);
        let key = match sort {
            0 | 6 => return Ok(false),
            4 => match word(bytes) {
                0 => return self.test.evaluate(actual, kind, &self.quiet),
                key => key,
            },
            5 => {
                // SAFETY: `lend` gives the bytes of a `str` for a text.
                let value = unsafe { std::str::from_utf8_unchecked(bytes) };
                return Ok(match &self.plain {
                    Plain::Same(text) => value == *text,
                    Plain::Ordered(low, high) => {
                        (match low {
                            Bound::Unbounded => true,
                            Bound::Included(low) => value >= *low,
                            Bound::Excluded(low) => value > *low,
                        }) && match high {
                            Bound::Unbounded => true,
                            Bound::Included(high) => value <= *high,
                            Bound::Excluded(high) => value < *high,
                        }
                    }
                    Plain::Listed(_, texts) => texts.binary_search(&value).is_ok(),
                    _ => false,
                });
            }
            sort => u64::from(sort) - 1,
        };
        Ok(match &self.plain {
            Plain::Between(low, high) => *low <= key && key <= *high,
            Plain::Listed(words, _) => words.binary_search(&key).is_ok(),
            _ => false,
        })
    }
}

impl<'a> Tree<'a> {
    pub(super) fn new(scan: &'a Scan<'a>) -> Self {
        match scan {
            Scan::All => Self::All,
            Scan::Leaf(path, test) => Self::Leaf(Leaf::new(path, test)),
            Scan::Not(child) => Self::Not(Box::new(Self::new(child))),
            Scan::And(children) => Self::And(children.iter().map(Self::new).collect()),
            Scan::Or(children) => Self::Or(children.iter().map(Self::new).collect()),
        }
    }

    pub(super) fn evaluate(&self, document: &Value, cancellation: &QueryCancellation) -> Result<bool> {
        cancellation.check()?;
        match self {
            Self::All => Ok(true),
            Self::Leaf(leaf) => {
                leaf.evaluate(crate::allocation::pointer(document, leaf.path), None, cancellation)
            }
            Self::Not(child) => Ok(!child.evaluate(document, cancellation)?),
            Self::And(children) => {
                for child in children {
                    if !child.evaluate(document, cancellation)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Self::Or(children) => {
                for child in children {
                    if child.evaluate(document, cancellation)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}
