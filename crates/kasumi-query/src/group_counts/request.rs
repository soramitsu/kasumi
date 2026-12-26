//! Request eligibility before the planner has materialized candidate IDs.
use super::{QueryRequest, classify, cutoff, document_cost, ordered_upper};

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The byte exports accompany the specialized Boolean entries.
mod inline {
    include!("../../makoto/request/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;
#[cfg(all(test, feature = "makoto-counts"))]
mod runpage;

#[inline]
fn rust_reference() -> bool {
    #[cfg(all(test, feature = "makoto-counts"))]
    {
        use crate::paired_bench::{CountRequest, Counts};
        Counts.use_rust() || CountRequest.use_rust()
    }
    #[cfg(not(all(test, feature = "makoto-counts")))]
    {
        !cfg!(feature = "makoto-counts")
    }
}

#[inline]
fn ranked<const RUST: bool>(request: &QueryRequest) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::prefix_makoto_6kasumi_7request_ranks(request.limit.is_some(), || {
            request.sort.first().map(|key| key.field.as_bytes())
        });
    }
    request.limit.is_none()
        || request
            .sort
            .first()
            .is_some_and(|key| key.field.starts_with("/values/"))
}

#[inline]
fn complete<const RUST: bool>(n: usize, universe: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_7request_complete(n as u64, universe as u64) == 1;
    }
    n == 0 || n == universe
}

#[inline]
fn within<const RUST: bool>(cost: usize, budget: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_7request_within(cost as u64, budget as u64);
    }
    cost <= budget
}

#[inline]
fn selective<const RUST: bool>(n: usize, universe: usize, ranked: bool) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_7request_selective(
            n as u64,
            universe as u64,
            ranked,
        );
    }
    ranked && n <= universe / 2
}

#[inline]
fn ready<const RUST: bool>(
    request: &QueryRequest,
    n: usize,
    values: usize,
    universe: usize,
) -> bool {
    if complete::<RUST>(n, universe) {
        return true;
    }
    let budget = document_cost(n, universe);
    let upper = ordered_upper(values, n, universe);
    if within::<RUST>(upper, budget) {
        return true;
    }
    // Packed and hashed membership depend on ID shape or workspace admission.
    // Defer those cases to the posting planner.
    selective::<RUST>(n, universe, ranked::<RUST>(request))
        && classify::cost(values, n, universe)
            .is_some_and(|cost| within::<RUST>(cost, cutoff::budget(budget, upper, 1, values)))
}

#[inline]
pub(super) fn ranks(request: &QueryRequest) -> bool {
    if rust_reference() {
        ranked::<true>(request)
    } else {
        ranked::<false>(request)
    }
}

#[inline]
pub(super) fn posting(request: &QueryRequest, n: usize, values: usize, universe: usize) -> bool {
    if rust_reference() {
        ready::<true>(request, n, values, universe)
    } else {
        ready::<false>(request, n, values, universe)
    }
}

// Keep the allocator's byte quote and the prepaid allowance at full width.
#[inline]
pub(super) fn prepaid(bytes: u64, allowance: u64, _rust: bool) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        return inline::predicate_makoto_6kasumi_7request_within(bytes, allowance);
    }
    bytes <= allowance
}

#[inline]
pub(super) fn small_page(ids: usize, _rust: bool) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        return inline::predicate_makoto_6kasumi_7request_small_page(ids as u64);
    }
    ids <= 1024
}
