//! In unit tests every call of the binding also runs the Rust reference and
//! compares the results, so the tests of the run and of the live database
//! compare every block that they write and read.
use super::*;
use std::cell::Cell;

std::thread_local! {
    /// Makes the binding use the reference on this thread.
    pub(crate) static REFERENCE: Cell<bool> = const { Cell::new(false) };
    /// Set while a test searches damaged blocks. The reference then panics or
    /// answers for keys out of order, so the test itself checks the answer.
    pub(crate) static DAMAGED: Cell<bool> = const { Cell::new(false) };
    /// Compared calls by kind: encode, decode, index, heads, find.
    pub(crate) static CALLS: Cell<[u64; 5]> = const { Cell::new([0; 5]) };
}

fn count(kind: usize) {
    let mut calls = CALLS.get();
    calls[kind] += 1;
    CALLS.set(calls);
}

/// A block that is searched with these heads, if any.
fn block(bytes: &[u8], offsets: &[u16], heads: &[u32], shared: u16) -> Decoded {
    Decoded {
        bytes: bytes.to_vec(),
        offsets: offsets.to_vec(),
        heads: heads.into(),
        shared,
        point_reads: INDEX_AFTER_READS,
        ..Decoded::default()
    }
}

/// Runs `operation` on the Rust reference.
fn on_reference<T>(operation: impl FnOnce() -> T) -> T {
    assert!(!REFERENCE.replace(true));
    let result = operation();
    REFERENCE.set(false);
    result
}

/// Both succeeded, or both failed with the same kind and message.
fn same(actual: &io::Result<()>, expected: &io::Result<()>) -> bool {
    match (actual, expected) {
        (Ok(()), Ok(())) => true,
        (Err(actual), Err(expected)) => {
            assert_eq!(actual.kind(), expected.kind());
            assert_eq!(actual.to_string(), expected.to_string());
            false
        }
        _ => panic!("Makoto {actual:?}, Rust {expected:?}"),
    }
}

pub(crate) fn encoded(rows: &[u8], result: &io::Result<()>, actual: &[u8]) {
    count(0);
    let mut expected = Vec::new();
    if same(result, &prefix::encode_into(rows, &mut expected)) {
        assert!(actual == expected, "encoded blocks differ");
    }
}

pub(crate) fn decoded(
    (input, raw_len, first, last): (&[u8], usize, &[u8], &[u8]),
    result: &io::Result<()>,
    rows: &[u8],
    offsets: &[u16],
) {
    count(1);
    let (mut bytes, mut starts) = (Vec::new(), Vec::new());
    let expected = prefix::decode_into(input, raw_len, first, last, &mut bytes, &mut starts);
    if same(result, &expected) {
        assert!(rows == bytes && offsets == starts, "decoded blocks differ");
    }
}

pub(crate) fn indexed(
    bytes: &[u8],
    first: &[u8],
    last: &[u8],
    result: &io::Result<()>,
    offsets: &[u16],
) {
    count(2);
    let mut starts = Vec::new();
    let expected = on_reference(|| Decoded::index_plain(bytes, first, last, &mut starts));
    if same(result, &expected) {
        assert_eq!(offsets, starts);
    }
}

pub(crate) fn headed(bytes: &[u8], offsets: &[u16], shared: u16, heads: &[u32]) {
    if DAMAGED.get() {
        return;
    }
    count(3);
    let mut block = block(bytes, offsets, &[], 0);
    on_reference(|| block.build_heads());
    assert_eq!((shared, heads), (block.shared, &block.heads[..]));
}

pub(crate) fn found(
    (bytes, offsets, heads, shared): (&[u8], &[u16], &[u32], u16),
    key: &[u8],
    found: Option<u16>,
) {
    if DAMAGED.get() {
        return;
    }
    count(4);
    let mut block = block(bytes, offsets, heads, shared);
    assert_eq!(found, on_reference(|| block.find(key)));
}
