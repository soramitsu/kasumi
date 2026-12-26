//! Page validation, entry search and rank selection from `makoto/directory`.
//! Rust owns every buffer. The calls use the slice descriptors of the checked
//! Makoto C header synchronously and keep no pointer.
//!
//! The searches answer `None` when the page is damaged, which a validated page
//! never is. The caller then runs the Rust reference, which names the error.
//! Unit tests of this crate run the reference as well and compare each result.
use super::*;

#[cfg(test)]
#[path = "directory_makoto_shadow.rs"]
pub(super) mod shadow;

#[repr(C)]
struct Bytes {
    data: *mut u8,
    len: u64,
}

impl Bytes {
    fn of(bytes: &[u8]) -> Self {
        Self {
            data: bytes.as_ptr().cast_mut(),
            len: bytes.len() as u64,
        }
    }
}

unsafe extern "C" {
    fn makoto_6kasumi_9directory_validate(
        page: *const Bytes,
        group: *const [u8; 16],
        ceiling: u64,
    ) -> u64;
    fn makoto_6kasumi_9directory_floor(
        page: *const Bytes,
        sampled: u64,
        table: *const Bytes,
        row: *const Bytes,
        kind: u8,
        exclusive: u8,
    ) -> u64;
    fn makoto_6kasumi_9directory_nth(page: *const Bytes, sampled: u64, index: u64) -> u64;
    fn makoto_6kasumi_9directory_pick(page: *const Bytes, ordinal: *mut u64) -> u64;
    fn makoto_6kasumi_9directory_preceding(page: *const Bytes, index: u64) -> u64;
    fn makoto_6kasumi_9directory_within(
        page: *const Bytes,
        sampled: u64,
        lower: *const Bytes,
        upper: *const Bytes,
    ) -> u64;
}

/// Results below the header size are status codes.
const FIRST_PLACE: u64 = HEADER_BYTES as u64;
/// The search found the key itself.
const EQUAL: u64 = 1 << 32;

/// Whether the caller must run the Rust reference. Only benchmarks and
/// differential tests ask for it.
#[inline]
fn reference() -> bool {
    #[cfg(test)]
    return shadow::REFERENCE.get();
    #[cfg(all(not(test), feature = "test-utils"))]
    return REFERENCE.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(any(test, feature = "test-utils")))]
    false
}
#[cfg(all(not(test), feature = "test-utils"))]
pub(super) static REFERENCE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The messages of the Rust validator by status. `directory.spec.mkt` defines
/// the codes and the order in which a page fails them.
#[cold]
fn reject(status: u64) -> CoreError {
    CoreError::new(crate::CoreErrorCause::Corrupt(match status {
        1 => "directory page digest differs",
        2 => "directory page header is invalid",
        3 => "directory page bounds are invalid",
        4 => "directory key header is truncated",
        5 => "directory key is invalid",
        6 => "directory table name is not UTF-8",
        7 => "directory value exceeds page",
        8 => "directory page keys are not strictly ordered",
        9 => "directory table value is noncanonical",
        10 => "value location is out of bounds",
        11 => "directory version exceeds its page",
        12 => "directory page reference is invalid",
        13 => "directory child is empty",
        14 => "directory entry count overflows",
        15 => "directory page totals differ",
        _ => "directory page has an unknown status",
    }))
}

/// Everything that `validate_checked_page` checks after the digest.
pub(super) fn validate(bytes: &[u8], root: DirectoryRoot) -> Result<PageInfo, CoreError> {
    #[cfg(any(test, feature = "test-utils"))]
    if reference() {
        return validate_entries(bytes, root);
    }
    let result = validate_slice(bytes, root);
    #[cfg(test)]
    shadow::validated(bytes, root, &result);
    result
}

/// `validate` for a slice of any length.
#[inline]
pub(super) fn validate_slice(bytes: &[u8], root: DirectoryRoot) -> Result<PageInfo, CoreError> {
    // SAFETY: the descriptor covers `bytes`, which the function only reads.
    let status = unsafe {
        makoto_6kasumi_9directory_validate(&Bytes::of(bytes), &root.group_id, root.generation)
    };
    if status < FIRST_PLACE {
        Err(reject(status))
    } else {
        Ok(PageInfo::header(bytes, status))
    }
}

/// The validated offsets as `validate_resident_page` stores them.
fn sampled(info: &PageInfo) -> u64 {
    u64::from(info.last)
        | u64::from(info.quartiles[0]) << 16
        | u64::from(info.quartiles[1]) << 32
        | u64::from(info.quartiles[2]) << 48
}

/// An entry that a search selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) index: usize,
    pub(super) at: usize,
    /// The entry has the key sought.
    pub(super) equal: bool,
}

fn found(place: u64) -> Found {
    Found {
        index: (place >> 16) as u16 as usize,
        at: place as u16 as usize,
        equal: place & EQUAL != 0,
    }
}

/// The last entry of a validated page at or before `key`, or strictly before it
/// when `exclusive`.
pub(super) fn floor(
    bytes: &[u8],
    info: &PageInfo,
    key: DirectoryKey<'_>,
    exclusive: bool,
) -> Option<Option<Found>> {
    if reference() {
        return None;
    }
    // SAFETY: the descriptors cover borrowed bytes, which the function only
    // reads. It accepts every page, offset and key.
    let place = unsafe {
        makoto_6kasumi_9directory_floor(
            &Bytes::of(bytes),
            sampled(info),
            &Bytes::of(key.table.as_bytes()),
            &Bytes::of(key.row.unwrap_or_default()),
            u8::from(key.row.is_some()),
            u8::from(exclusive),
        )
    };
    let result = match place {
        0 => Some(None),
        1..FIRST_PLACE => None,
        _ => Some(Some(found(place))),
    };
    #[cfg(test)]
    shadow::floored(bytes, info, key, exclusive, result);
    result
}

/// The index and the offset of the first entry of a validated page at or after
/// `key`, or strictly after it when `exclusive`. An index equal to the entry
/// count means that there is none.
pub(super) fn successor(
    bytes: &[u8],
    info: &PageInfo,
    key: DirectoryKey<'_>,
    exclusive: bool,
) -> Option<(usize, usize)> {
    let Some(found) = floor(bytes, info, key, !exclusive)? else {
        return Some((0, HEADER_BYTES));
    };
    let end = found.at + key_len(bytes, found.at) + value_bytes(info.level);
    Some((found.index + 1, end))
}

/// The length of the encoded key at `at`, where a search found an entry.
pub(super) fn key_len(bytes: &[u8], at: usize) -> usize {
    let header = &bytes[at..at + KEY_HEADER_BYTES];
    KEY_HEADER_BYTES + usize::from(le_u16(&header[..2])) + usize::from(le_u16(&header[2..4]))
}

/// Where entry `index` of a validated page starts.
pub(super) fn nth(bytes: &[u8], info: &PageInfo, index: usize) -> Option<usize> {
    if reference() {
        return None;
    }
    // SAFETY: the descriptor covers `bytes`, which the function only reads.
    let at =
        unsafe { makoto_6kasumi_9directory_nth(&Bytes::of(bytes), sampled(info), index as u64) };
    let result = (at >= FIRST_PLACE).then_some(at as usize);
    #[cfg(test)]
    shadow::reached(bytes, info, index, result);
    result
}

/// The child of a validated branch that holds the entry with rank `ordinal`.
/// `ordinal` becomes the rank below that child.
pub(super) fn pick(bytes: &[u8], ordinal: &mut u64) -> Option<(usize, usize)> {
    if reference() {
        return None;
    }
    let mut rest = *ordinal;
    // SAFETY: the descriptor covers `bytes`, which the function only reads. It
    // writes only `rest`.
    let place = unsafe { makoto_6kasumi_9directory_pick(&Bytes::of(bytes), &mut rest) };
    #[cfg(test)]
    shadow::picked(bytes, *ordinal, place, rest);
    if place < FIRST_PLACE {
        return None;
    }
    *ordinal = rest;
    let child = found(place);
    Some((child.index, child.at))
}

/// The number of entries below the children before child `index`.
pub(super) fn preceding(bytes: &[u8], index: usize) -> Option<u64> {
    // SAFETY: the descriptor covers `bytes`, which the function only reads.
    let sum = unsafe { makoto_6kasumi_9directory_preceding(&Bytes::of(bytes), index as u64) };
    let result = (sum != u64::MAX).then_some(sum);
    #[cfg(test)]
    shadow::summed(bytes, index, result);
    result
}

/// Compares the first and the last key of a validated page with the encoded keys
/// that its parent gives. An empty key does not restrict.
pub(super) fn within(
    bytes: &[u8],
    info: &PageInfo,
    lower: &[u8],
    upper: &[u8],
) -> Option<Result<(), CoreError>> {
    if reference() {
        return None;
    }
    // SAFETY: the descriptors cover borrowed bytes, which the function only
    // reads.
    let status = unsafe {
        makoto_6kasumi_9directory_within(
            &Bytes::of(bytes),
            sampled(info),
            &Bytes::of(lower),
            &Bytes::of(upper),
        )
    };
    let result = match status {
        0 => Some(Ok(())),
        16 => Some(Err(CoreError::new(crate::CoreErrorCause::Corrupt(
            "directory child minimum differs from parent",
        )))),
        17 => Some(Err(CoreError::new(crate::CoreErrorCause::Corrupt(
            "directory child exceeds parent range",
        )))),
        _ => None,
    };
    #[cfg(test)]
    shadow::ranged(bytes, info, lower, upper, &result);
    result
}
