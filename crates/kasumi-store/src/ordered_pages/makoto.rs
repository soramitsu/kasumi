//! The structural page decoder from `makoto/pages`. Rust owns the page and the
//! offsets. Both calls use the slice descriptors of the checked Makoto C header
//! synchronously and keep no pointer.
use super::*;

#[repr(C)]
struct Bytes {
    data: *mut u8,
    len: u64,
}

#[repr(C)]
struct Offsets {
    data: *mut u32,
    len: u64,
}

unsafe extern "C" {
    fn makoto_6kasumi_4page_header(page: *const Bytes, tree: *const [u8; 16], level: u8) -> u32;
    fn makoto_6kasumi_4page_entries(
        page: *const Bytes,
        level: u8,
        count: u64,
        bytes: u64,
        offsets: *mut Offsets,
    ) -> u32;
}

/// The messages of the Rust decoder by status. `page.spec.mkt` defines the
/// codes and the order in which a page fails them.
#[cold]
fn reject(status: u32) -> anyhow::Error {
    anyhow::Error::msg(match status {
        200 => "ordered page exceeds its bound",
        201 => "truncated ordered page",
        202 => "unsupported ordered page format",
        203 => "ordered page tree differs",
        204 => "ordered page level differs",
        205 => "ordered page entry count is out of bounds",
        206 => "ordered page key exceeds bound",
        207 => "ordered page keys are not strictly increasing",
        208 => "inline value exceeds bound",
        209 => "overflow value length is out of bounds",
        210 => "invalid ordered value tag",
        211 => "ordered child subtree is empty",
        212 => "page count overflow",
        213 => "page bytes overflow",
        214 => "ordered page has trailing bytes",
        215 => "ordered page aggregates differ from its reference",
        _ => "ordered page has an unknown status",
    })
}

pub(super) fn offsets(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Result<Vec<u32>> {
    #[cfg(test)]
    if crate::paired_bench::rust() {
        return Page::offsets(bytes, tree, expected);
    }
    parse(bytes, tree, expected)
}

/// Same contract as `Page::offsets`, whose allocation also comes after the
/// header checks and before the entry checks.
pub(super) fn parse(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Result<Vec<u32>> {
    let page = Bytes {
        data: bytes.as_ptr().cast_mut(),
        len: bytes.len() as u64,
    };
    // SAFETY: page describes `bytes`, which the function only reads.
    let count = unsafe { makoto_6kasumi_4page_header(&page, tree, expected.level) };
    let len = count as usize;
    if !(1..=MAX_PAGE_ENTRIES).contains(&len) {
        return Err(reject(count));
    }
    let mut offsets = Vec::new();
    offsets.try_reserve_exact(len)?;
    let mut out = Offsets {
        data: offsets.as_mut_ptr(),
        len: len as u64,
    };
    // SAFETY: the accepted header establishes the bounds that `entries`
    // requires of the page and of `len`. The reservation holds `len` elements
    // that nothing else borrows, and the function only writes them.
    let status = unsafe {
        makoto_6kasumi_4page_entries(
            &page,
            expected.level,
            expected.count,
            expected.bytes,
            &mut out,
        )
    };
    if status != 0 {
        return Err(reject(status));
    }
    // SAFETY: on status zero the contract fixes the value of all `len`
    // offsets, so the function has written each of them.
    unsafe { offsets.set_len(len) };
    Ok(offsets)
}
