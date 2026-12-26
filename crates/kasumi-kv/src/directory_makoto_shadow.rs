//! In unit tests every call of the binding also runs the Rust reference and
//! compares the results. Tests that limit the entries of a read count them in
//! `page_entry`. Here the reference decodes the entries that Makoto reads, and
//! `floored` adds the reads of a search, so these limits hold for both.
use super::*;
use std::cell::Cell;

std::thread_local! {
    /// Makes the binding use the reference on this thread.
    pub(in crate::directory) static REFERENCE: Cell<bool> = const { Cell::new(false) };
    /// Set while a test reads damaged pages. The reference then decides more
    /// than the search needs, so only its success is comparable.
    pub(in crate::directory) static DAMAGED: Cell<bool> = const { Cell::new(false) };
    /// Compared calls by kind: validate, floor, nth, pick, preceding, within.
    pub(in crate::directory) static CALLS: Cell<[u64; 6]> = const { Cell::new([0; 6]) };
}

fn count(kind: usize) {
    let mut calls = CALLS.get();
    calls[kind] += 1;
    CALLS.set(calls);
}

/// The reference's answer, or nothing if it finds damage that a test caused.
fn expected<T>(result: Result<T, CoreError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(_) if DAMAGED.get() => None,
        Err(error) => panic!("a search met an invalid page: {error}"),
    }
}

pub(super) fn validated(bytes: &[u8], root: DirectoryRoot, result: &Result<PageInfo, CoreError>) {
    count(0);
    match (result, validate_entries(bytes, root)) {
        (Ok(actual), Ok(expected)) => assert!(*actual == expected, "page fields differ"),
        (Err(actual), Err(expected)) => assert_eq!(actual.to_string(), expected.to_string()),
        (actual, expected) => panic!(
            "Makoto {:?}, Rust {:?}",
            actual.as_ref().err(),
            expected.as_ref().err()
        ),
    }
}

/// The Rust code slices the page to the used length without a check, because
/// validation made it. It would panic where a damaged header exceeds the page.
fn unreadable(bytes: &[u8], info: &PageInfo) -> bool {
    DAMAGED.get() && info.used > bytes.len()
}

/// A test can also damage the stored offsets. Makoto refuses one that points
/// into the header, where the reference decodes whatever it finds.
fn misplaced(info: &PageInfo) -> bool {
    let first = info.quartiles.iter().chain([&info.last]).min();
    DAMAGED.get() && first.is_some_and(|&at| usize::from(at) < HEADER_BYTES)
}

/// The search of `DirectoryReader::get_in` and `previous`.
fn reference_floor(
    bytes: &[u8],
    info: &PageInfo,
    key: DirectoryKey<'_>,
    exclusive: bool,
) -> Result<Option<Found>, CoreError> {
    let mut last = None;
    let (indices, mut at) = info.floor_window(bytes, key, exclusive)?;
    for index in indices {
        let (entry, end) = page_entry(bytes, at, info.used)?;
        if entry.key > key || (exclusive && entry.key == key) {
            break;
        }
        last = Some(Found {
            index,
            at,
            equal: entry.key == key,
        });
        if entry.key == key {
            break;
        }
        at = end;
    }
    Ok(last)
}

/// The entries whose key `floor` compares: up to two samples, each once, and
/// the entries after the last sample below the key up to the first one past it.
fn floor_reads(
    bytes: &[u8],
    info: &PageInfo,
    key: DirectoryKey<'_>,
    exclusive: bool,
    found: Option<Found>,
) -> usize {
    let Ok((window, _)) = info.floor_window(bytes, key, exclusive) else {
        return 0;
    };
    let samples = if key.row.is_none() || info.count < 16 {
        0
    } else {
        2
    };
    let first = window.start + usize::from(window.start != 0);
    let last = match found {
        None => window.start,
        Some(found) if found.equal => found.index,
        Some(found) => (found.index + 1).min(window.end - 1),
    };
    samples + (last + 1).saturating_sub(first)
}

pub(super) fn floored(
    bytes: &[u8],
    info: &PageInfo,
    key: DirectoryKey<'_>,
    exclusive: bool,
    result: Option<Option<Found>>,
) {
    count(1);
    if unreadable(bytes, info) {
        assert_eq!(result, None);
        return;
    }
    if misplaced(info) {
        return;
    }
    let count = PARSED_ENTRIES.take();
    let mut reads = 0;
    if let Some(expected) = expected(reference_floor(bytes, info, key, exclusive)) {
        assert_eq!(
            result,
            Some(expected),
            "floor of {key:?}, exclusive {exclusive}"
        );
        reads = floor_reads(bytes, info, key, exclusive, expected);
    }
    PARSED_ENTRIES.set(count.map(|count| count + reads));
}

pub(super) fn reached(bytes: &[u8], info: &PageInfo, index: usize, result: Option<usize>) {
    count(2);
    if unreadable(bytes, info) {
        assert_eq!(result, None);
        return;
    }
    if misplaced(info) {
        return;
    }
    let previous = REFERENCE.replace(true);
    let reference = info.entry_offset(bytes, index);
    REFERENCE.set(previous);
    match reference {
        Err(_) if index >= info.count => assert_eq!(result, None),
        reference => {
            if let Some(expected) = expected(reference) {
                assert_eq!(result, Some(expected), "entry {index}");
            }
        }
    }
}

/// The walk of `DirectoryReader::at_ordinal`: the child and the rank below it.
fn reference_pick(
    bytes: &[u8],
    info: &PageInfo,
    mut ordinal: u64,
) -> Result<(Option<Found>, u64), CoreError> {
    let mut at = HEADER_BYTES;
    for index in 0..info.count {
        let (entry, end) = page_entry(bytes, at, info.used)?;
        let count = le_u64(&entry.value[PAGE_REF_BYTES..]);
        if ordinal < count {
            let child = Found {
                index,
                at,
                equal: false,
            };
            return Ok((Some(child), ordinal));
        }
        ordinal -= count;
        at = end;
    }
    Ok((None, ordinal))
}

pub(super) fn picked(bytes: &[u8], ordinal: u64, place: u64, rest: u64) {
    count(3);
    let info = PageInfo::header(bytes, 0);
    if unreadable(bytes, &info) {
        assert!(place < FIRST_PLACE);
        return;
    }
    if let Some((child, expected)) = expected(reference_pick(bytes, &info, ordinal)) {
        assert_eq!(rest, expected, "rank {ordinal}");
        match child {
            Some(child) => assert_eq!(found(place), child, "rank {ordinal}"),
            None => assert_eq!(place, 0, "rank {ordinal}"),
        }
    }
}

fn reference_sum(bytes: &[u8], info: &PageInfo, index: usize) -> Result<Option<u64>, CoreError> {
    let mut at = HEADER_BYTES;
    let mut sum = Some(0u64);
    for _ in 0..index {
        let (entry, end) = page_entry(bytes, at, info.used)?;
        sum = sum.and_then(|sum| sum.checked_add(le_u64(&entry.value[PAGE_REF_BYTES..])));
        at = end;
    }
    Ok(sum)
}

pub(super) fn summed(bytes: &[u8], index: usize, result: Option<u64>) {
    count(4);
    let info = PageInfo::header(bytes, 0);
    if unreadable(bytes, &info) {
        assert_eq!(result, None);
        return;
    }
    if index > info.count {
        assert_eq!(result, None);
    } else if let Some(expected) = expected(reference_sum(bytes, &info, index)) {
        assert_eq!(
            result,
            expected.filter(|&sum| sum != u64::MAX),
            "child {index}"
        );
    }
}

pub(super) fn ranged(
    bytes: &[u8],
    info: &PageInfo,
    lower: &[u8],
    upper: &[u8],
    result: &Option<Result<(), CoreError>>,
) {
    count(5);
    if unreadable(bytes, info) {
        assert!(result.is_none());
        return;
    }
    let mut bounds = Bounds {
        lower: [0; MAX_ENCODED_KEY],
        lower_len: lower.len(),
        upper: [0; MAX_ENCODED_KEY],
        upper_len: upper.len(),
        entries: info.entries,
        level: info.level,
        generation: info.generation,
    };
    bounds.lower[..lower.len()].copy_from_slice(lower);
    bounds.upper[..upper.len()].copy_from_slice(upper);
    let previous = REFERENCE.replace(true);
    let reference = bounds.check(bytes, *info);
    REFERENCE.set(previous);
    match (result, reference) {
        (Some(Ok(())), Ok(())) => {}
        // The reference decodes both keys first, so it can name other damage.
        (Some(Err(_)), Err(_)) if DAMAGED.get() => {}
        (Some(Err(actual)), Err(expected)) => assert_eq!(actual.to_string(), expected.to_string()),
        (None, Err(_)) => {}
        _ if DAMAGED.get() => {}
        (actual, expected) => panic!("Makoto {actual:?}, Rust {expected:?}"),
    }
}
