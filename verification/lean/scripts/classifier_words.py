#!/usr/bin/env python3
"""Check the classifier's big-endian word operations against their Lean projection."""

from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check

QUERY = "crates/kasumi-query/"


def host():
    src = read(QUERY + "src/group_counts/classify.rs")

    guard = {
        "SuffixId": "RUST_ELIGIBILITY", "PrefixId": "RUST_ELIGIBILITY",
        "TinyId": "RUST_TINY", "FixedTiny": "RUST_TINY", "ShortId": "RUST_SHORT",
    }

    def args(name):
        base = "N, RUST" if name == "FixedTiny" else "RUST"
        return f"{base}, {guard[name]}"

    def params(name):
        base = "const N: usize, const RUST: bool" if name == "FixedTiny" else "const RUST: bool"
        return f"{base}, const {guard[name]}: bool"

    for name in guard:
        fields = "(TinyId<'a, RUST, RUST_TINY>,);" if name == "FixedTiny" else ""
        at(src, f"struct {name}<'a, {params(name)} = RUST>{fields}")
        impl = body(src, f"equivalent::Equivalent<Arc<str>> for {name}<'_, {args(name)}>")
        exactly(body(impl, "fn equivalent(&self, key: &Arc<str>) -> bool"),
                "self.0.equivalent(key)" if name == "FixedTiny" else "self.text == key.as_ref()")

    def comparator(name):
        impl = body(src, f"equivalent::Comparable<Arc<str>> for {name}<'_, {args(name)}>")
        return body(impl, "fn compare(&self, key: &Arc<str>) -> std::cmp::Ordering")

    def constructor(name):
        impl = body(src, f"impl<'a, {params(name)}> {name}<'a, {args(name)}>")
        return body(impl, "fn new(")

    exactly(constructor("FixedTiny"), "TinyId::<RUST, RUST_TINY>::new(text).map(Self)")
    exactly(constructor("TinyId"), """
        tiny::admit::<RUST_TINY>(text.len()).then(|| Self { text, word: Self::word(text.as_bytes()), })
    """)
    exactly(constructor("ShortId"), """
        let bytes = text.as_bytes();
        short_key(bytes.len()).then(|| Self {
            text, first: u64::from_be_bytes(*bytes.first_chunk().unwrap()),
            last: u64::from_be_bytes(*bytes.last_chunk().unwrap()),
        })
    """)
    exactly(constructor("SuffixId"), """
        eligibility::exact::<RUST_ELIGIBILITY>(text.len(), width).then(|| Self {
            text, word: u64::from_be_bytes(*text.as_bytes().last_chunk().unwrap()),
        })
    """)
    exactly(constructor("PrefixId"), """
        let word = eligibility::word::<RUST_ELIGIBILITY>(text.as_bytes(), offset)?;
        Some(Self { text, offset, word: u64::from_be_bytes(*word), })
    """)

    chunks = """
        let first = u32::from_be_bytes(*bytes.first_chunk().unwrap());
        let last = u32::from_be_bytes(*bytes.last_chunk().unwrap());
    """
    exactly(body(src, "fn word(bytes: &[u8]) -> u64"), """
        match bytes {
            [] => 0,
            [a] => u64::from(*a),
            [a, b] => u64::from(u16::from_be_bytes([*a, *b])),
            [a, b, c] => u64::from(u32::from_be_bytes([0, *a, *b, *c])),
            _ => {""" + chunks + """words::join::<RUST>(first, last) }
        }
    """)
    exactly(comparator("FixedTiny"), """
        if tiny::fixed::<RUST_TINY>(self.0.text.len(), key.len(), N) {
            let bytes = <&[u8; N]>::try_from(key.as_bytes()).unwrap();
            """ + chunks + """
            words::word::<RUST>(self.0.word, words::join::<RUST>(first, last))
        } else { self.0.compare(key) }
    """)
    exactly(comparator("TinyId"), """
        if eligibility::exact::<RUST_TINY>(self.text.len(), key.len()) {
            words::word::<RUST>(self.word, Self::word(key.as_bytes()))
        } else { self.text.cmp(key) }
    """)
    exactly(comparator("SuffixId"), """
        if eligibility::exact::<RUST_ELIGIBILITY>(key.len(), self.text.len()) {
            words::word::<RUST>(self.word, u64::from_be_bytes(*key.as_bytes().last_chunk().unwrap()),)
        } else { self.text.cmp(key) }
    """)
    exactly(comparator("PrefixId"), """
        let Some(word) = eligibility::word::<RUST_ELIGIBILITY>(key.as_bytes(), self.offset)
            else { return self.text.cmp(key); };
        words::word::<RUST>(self.word, u64::from_be_bytes(*word)).then_with(|| {
            if std::ptr::eq(self.text, key.as_ref()) {
                std::cmp::Ordering::Equal
            } else { self.text.cmp(key) }
        })
    """)
    exactly(comparator("ShortId"), """
        let bytes = key.as_bytes();
        if !eligibility::exact::<RUST_SHORT>(bytes.len(), self.text.len()) { return self.text.cmp(key); }
        words::window::<RUST>(self.first, self.last, bytes)
    """)


def binding():
    src = read(QUERY + "src/group_counts/classify/words.rs")
    exactly(body(src, "mod inline"), 'include!("../../../makoto/words/inline.rs");')
    exactly(body(src, "fn window<const RUST: bool>"), """
        let right = u64::from_be_bytes(*bytes.first_chunk().unwrap());
        let end = || u64::from_be_bytes(*bytes.last_chunk().unwrap());
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            let tails = (bytes.len() != 8).then_some(|| (tail, end()));
            return inline::lazy_ordering_makoto_6kasumi_5words_pair(left, right, tails);
        }
        pair::<true>(left, tail, right, end)
    """)
    exactly(body(src, "fn order(tag: u8) -> Ordering"), """
        match tag {
            0 => Ordering::Less,
            1 => Ordering::Equal,
            2 => Ordering::Greater,
            _ => unreachable!("invalid ID order {tag}"),
        }
    """)
    # Keep the generated call and its Rust reference in the same operand order.
    for name, call, reference in [
        ("join", "inline::makoto_6kasumi_5words_join(first, last)",
         "(u64::from(first) << 32) | u64::from(last)"),
        ("word", "inline::ordering_makoto_6kasumi_5words_word(left, right)", "left.cmp(&right)"),
        ("pair", "order(inline::makoto_6kasumi_5words_pair(left, tail, right, end()))",
         "left.cmp(&right).then_with(|| tail.cmp(&end()))"),
    ]:
        exactly(body(src, f"fn {name}<const RUST: bool>"), f"""
            #[cfg(feature = "makoto-counts")]
            if !RUST {{ return {call}; }}
            {reference}
        """)


def generate():
    host()
    binding()
    inline = read(QUERY + "makoto/words/inline.rs")
    exactly(body(inline, """pub fn ordering_makoto_6kasumi_5words_word(
        v0: u64, v1: u64) -> ::core::cmp::Ordering"""), "v0.cmp(&v1)")
    exactly(body(inline, """pub fn ordering_makoto_6kasumi_5words_pair(
        v0: u64, v2: u64, tails: Option<(u64, u64)>) -> ::core::cmp::Ordering"""), """
        let Some((v1, v3)) = tails else { return v0.cmp(&v2); };
        let tied = v0 == v2;
        let left = if tied { v1 } else { v0 };
        let right = if tied { v3 } else { v2 };
        left.cmp(&right)
    """)
    exactly(body(inline, """pub fn lazy_ordering_makoto_6kasumi_5words_pair(
        v0: u64, v2: u64, tails: Option<impl FnOnce() -> (u64, u64)>) -> ::core::cmp::Ordering"""), """
        let order = v0.cmp(&v2);
        let Some(tails) = tails else { return order; };
        if order.is_ne() { return order; }
        let (v1, v3) = tails();
        v1.cmp(&v3)
    """)
    src = read(QUERY + "makoto/words/src/words.mkt")
    exactly(body(src, "pub fn join(first: u32, last: u32) -> u64"),
            "((first as u64) << 32) | (last as u64)")
    exactly(body(src, "pub fn word(left: u64, right: u64) -> u8"),
            "if left < right { 0 } else if left == right { 1 } else { 2 }")
    exactly(body(src, "pub fn pair(left: u64, tail: u64, right: u64, end: u64) -> u8"),
            "if left == right { word(tail, end) } else { word(left, right) }")
    return """-- Checked against the classifier's Makoto word operations.
import Std
namespace Kasumi.ClassifierWords.Source

def join (first last : BitVec 32) : BitVec 64 :=
  first.setWidth 64 <<< 32 ||| last.setWidth 64

def word (left right : BitVec 64) : Nat :=
  if left < right then 0 else if left = right then 1 else 2

def pair (left tail right last : BitVec 64) : Nat :=
  if left = right then word tail last else word left right

def nativeWord (x y : BitVec 64) : Ordering := compare x.toNat y.toNat

def nativePair (x y : BitVec 64) : Option (BitVec 64 × BitVec 64) → Ordering
  | none => nativeWord x y
  | some (a, b) => nativeWord (if x = y then a else x) (if x = y then b else y)

/-- The last words are an unread result. Only the tie arm forces it. -/
def latePair (x y : BitVec 64) : Option (Unit → BitVec 64 × BitVec 64) → Ordering
  | none => nativeWord x y
  | some tails =>
    if nativeWord x y ≠ .eq then nativeWord x y
    else nativeWord (tails ()).1 (tails ()).2

end Kasumi.ClassifierWords.Source
"""


if __name__ == "__main__":
    write_or_check("ClassifierWordsSource", generate())
