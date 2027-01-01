//! Block encoding, decoding and search from `makoto/blocks`. Rust owns every
//! buffer. The calls use the slice descriptors of the checked Makoto C header
//! synchronously and keep no pointer.
//!
//! A function answers `None` when its inputs are outside the limits that the
//! Makoto function accepts, or damaged. The caller then runs the Rust reference.
//! No block that a writer or the directory admits leads there.
use super::*;
#[cfg(test)]
use crate::read::shadow;

#[repr(C)]
struct Slice<T> {
    data: *mut T,
    len: u64,
}

impl<T> Slice<T> {
    fn of(items: &[T]) -> Self {
        Self {
            data: items.as_ptr().cast_mut(),
            len: items.len() as u64,
        }
    }

    /// The first `len` elements of the allocation of an empty vector. They need
    /// not be initialized. A short copy can move bytes behind the row that
    /// nothing has written yet, but no result depends on them, and the functions
    /// write every element that they report.
    fn room(items: &mut Vec<T>, len: usize) -> Self {
        assert!(items.is_empty() && items.capacity() >= len);
        Self {
            data: items.as_mut_ptr(),
            len: len as u64,
        }
    }
}

unsafe extern "C" {
    fn makoto_6kasumi_6blocks_encode(rows: *const Slice<u8>, out: *mut Slice<u8>) -> u64;
    fn makoto_6kasumi_6blocks_decode(
        input: *const Slice<u8>,
        first: *const Slice<u8>,
        last: *const Slice<u8>,
        rows: *mut Slice<u8>,
        offsets: *mut Slice<u16>,
    ) -> u64;
    fn makoto_6kasumi_6blocks_index(
        bytes: *const Slice<u8>,
        first: *const Slice<u8>,
        last: *const Slice<u8>,
        offsets: *mut Slice<u16>,
    ) -> u64;
    fn makoto_6kasumi_6blocks_heads(
        bytes: *const Slice<u8>,
        offsets: *const Slice<u16>,
        out: *mut Slice<u32>,
    ) -> u64;
    fn makoto_6kasumi_6blocks_find(
        bytes: *const Slice<u8>,
        offsets: *const Slice<u16>,
        heads: *const Slice<u32>,
        shared: u64,
        key: *const Slice<u8>,
    ) -> u64;
}

/// Smaller results of `encode`, `decode` and `index` are status codes.
const DONE: u64 = 8;
/// `find` met no row with the key.
const ABSENT: u64 = 1 << 16;

/// Whether the caller must run the Rust reference. Only benchmarks and
/// differential tests ask for it.
#[inline]
fn reference() -> bool {
    #[cfg(test)]
    if shadow::REFERENCE.get() {
        return true;
    }
    #[cfg(feature = "test-utils")]
    return REFERENCE.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "test-utils"))]
    false
}
#[cfg(feature = "test-utils")]
pub(crate) static REFERENCE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(super) fn encode_into(rows: &[u8], encoded: &mut Vec<u8>) -> io::Result<()> {
    if reference() {
        return prefix::encode_into(rows, encoded);
    }
    encoded.clear();
    let bound = prefix::max_encoded_len(rows.len());
    encoded.reserve_exact(bound);
    // SAFETY: the descriptors cover `rows`, which the function only reads, and
    // the allocation of `encoded`, which nothing else uses during the call.
    let result = unsafe {
        makoto_6kasumi_6blocks_encode(&Slice::of(rows), &mut Slice::room(encoded, bound))
    };
    let result = match result {
        1 => Err(invalid("truncated sorted run")),
        2 => Err(invalid("sorted-run row exceeds limits")),
        ..DONE => return prefix::encode_into(rows, encoded),
        _ => {
            // SAFETY: the function wrote this many bytes, at most `bound`.
            unsafe { encoded.set_len((result - DONE) as usize) };
            Ok(())
        }
    };
    #[cfg(test)]
    shadow::encoded(rows, &result, encoded);
    result
}

pub(super) fn decode_into(
    input: &[u8],
    raw_len: usize,
    first: &[u8],
    last: &[u8],
    rows: &mut Vec<u8>,
    offsets: &mut Vec<u16>,
) -> io::Result<()> {
    if reference() {
        return prefix::decode_into(input, raw_len, first, last, rows, offsets);
    }
    debug_assert!(raw_len <= BLOCK_TARGET);
    rows.clear();
    rows.reserve_exact(raw_len);
    offsets.clear();
    let most = raw_len / ROW_HEADER;
    offsets.reserve_exact(most);
    // SAFETY: the descriptors cover borrowed bytes, which the function only
    // reads, and the allocations of `rows` and `offsets`.
    let result = unsafe {
        makoto_6kasumi_6blocks_decode(
            &Slice::of(input),
            &Slice::of(first),
            &Slice::of(last),
            &mut Slice::room(rows, raw_len),
            &mut Slice::room(offsets, most),
        )
    };
    let result = match result {
        1 => Err(invalid("truncated sorted run")),
        2 => Err(invalid("invalid sorted-run key prefix or row length")),
        3 => Err(invalid(
            "sorted-run prefix expands past the authenticated length",
        )),
        4 => Err(invalid("sorted-run keys or first boundary differ")),
        5 => Err(invalid("sorted-run prefix expanded length differs")),
        6 => Err(invalid("sorted-run last boundary differs")),
        ..DONE => return prefix::decode_into(input, raw_len, first, last, rows, offsets),
        _ => {
            // SAFETY: the function wrote every row byte and this many offsets.
            unsafe {
                rows.set_len(raw_len);
                offsets.set_len((result - DONE) as usize);
            }
            Ok(())
        }
    };
    #[cfg(test)]
    shadow::decoded((input, raw_len, first, last), &result, rows, offsets);
    result
}

/// Everything that `Decoded::index_plain` checks.
pub(super) fn index_plain(
    bytes: &[u8],
    first: &[u8],
    last: &[u8],
    offsets: &mut Vec<u16>,
) -> Option<io::Result<()>> {
    if reference() {
        return None;
    }
    offsets.clear();
    // An oversized block has one row.
    let most = if bytes.len() > BLOCK_TARGET {
        1
    } else {
        bytes.len() / ROW_HEADER
    };
    offsets.reserve_exact(most);
    // SAFETY: the descriptors cover borrowed bytes, which the function only
    // reads, and the allocation of `offsets`.
    let result = unsafe {
        makoto_6kasumi_6blocks_index(
            &Slice::of(bytes),
            &Slice::of(first),
            &Slice::of(last),
            &mut Slice::room(offsets, most),
        )
    };
    let result = match result {
        1 => Err(invalid("truncated sorted run")),
        2 => Err(invalid("sorted-run row exceeds limits")),
        4 => Err(invalid("sorted-run keys or first boundary differ")),
        5 => Err(invalid("oversized sorted-run block must contain one row")),
        6 => Err(invalid("sorted-run last boundary differs")),
        ..DONE => return None,
        _ => {
            // SAFETY: the function wrote this many offsets.
            unsafe { offsets.set_len((result - DONE) as usize) };
            Ok(())
        }
    };
    #[cfg(test)]
    shadow::indexed(bytes, first, last, &result, offsets);
    Some(result)
}

/// The bytes that every key of a decoded block shares, and the next four of
/// every eighth key.
pub(super) fn heads(bytes: &[u8], offsets: &[u16]) -> Option<(u16, Box<[u32]>)> {
    if reference() {
        return None;
    }
    let count = offsets.len() / 8;
    let mut heads = Vec::with_capacity(count);
    // SAFETY: the descriptors cover borrowed items, which the function only
    // reads, and the allocation of `heads`.
    let shared = unsafe {
        makoto_6kasumi_6blocks_heads(
            &Slice::of(bytes),
            &Slice::of(offsets),
            &mut Slice::room(&mut heads, count),
        )
    };
    let shared = u16::try_from(shared).ok()?;
    // SAFETY: the function wrote every head.
    unsafe { heads.set_len(count) };
    #[cfg(test)]
    shadow::headed(bytes, offsets, shared, &heads);
    Some((shared, heads.into_boxed_slice()))
}

/// The offset of the row with `key`, whose first `shared` bytes are those of
/// every key in the block.
#[inline]
pub(super) fn find(
    bytes: &[u8],
    offsets: &[u16],
    heads: &[u32],
    shared: u16,
    key: &[u8],
) -> Option<Option<u16>> {
    if reference() {
        return None;
    }
    // SAFETY: the descriptors cover borrowed items, which the function only
    // reads. It accepts every offset, head and key.
    let result = unsafe {
        makoto_6kasumi_6blocks_find(
            &Slice::of(bytes),
            &Slice::of(offsets),
            &Slice::of(heads),
            u64::from(shared),
            &Slice::of(key),
        )
    };
    let found = match result {
        ..ABSENT => Some(result as u16),
        ABSENT => None,
        _ => return None,
    };
    #[cfg(test)]
    shadow::found((bytes, offsets, heads, shared), key, found);
    Some(found)
}
