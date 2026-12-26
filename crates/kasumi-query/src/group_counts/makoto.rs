//! Makoto estimates work, chooses a plan and ranks grouped counts.
//! The host owns key inspection, cancellation, admission and execution.
use super::{
    Allowance, Alternative, Decision, Endpoint, Frontier, Intersect, Lookup, Prefix, Route,
};

mod inline {
    include!("../../makoto/cost/inline.rs");
}

#[cfg(test)]
pub(super) mod heap_pages;
#[cfg(test)]
pub(super) mod ordered_pages;
#[cfg(test)]
mod ordering;
#[cfg(test)]
pub(super) mod packed_queries;
#[cfg(test)]
pub(super) mod query_bench;
#[cfg(test)]
mod tests;

// Production estimates inline their own width calculation. The standalone
// export remains a differential test and benchmark target.
#[cfg_attr(not(test), allow(dead_code))]
#[inline]
pub(super) fn bits(n: usize) -> usize {
    inline::makoto_6kasumi_4cost_width(n as u64) as usize
}

// Keep tag decoding next to its producer across codegen units. Inline
// exports construct only valid tags, so the host can fold these matches.
#[inline(always)]
fn choice(strategy: u32, cost: u64) -> (Intersect, usize) {
    let strategy = match strategy {
        0 => Intersect::Posting,
        1 => Intersect::Candidates,
        2 => Intersect::Merge,
        _ => unreachable!("invalid posting intersection strategy"),
    };
    (strategy, cost as usize)
}

#[inline]
pub(crate) fn intersect(p: usize, n: usize) -> (Intersect, usize) {
    let mut cost = 0;
    let strategy = inline::makoto_6kasumi_4cost_intersection(p as u64, n as u64, &mut cost);
    choice(strategy, cost)
}

#[inline]
pub(crate) fn document_cost(n: usize, universe: usize) -> usize {
    inline::makoto_6kasumi_4cost_documents(n as u64, universe as u64) as usize
}

#[inline]
pub(super) fn hash_steps(values: usize, n: usize, universe: usize) -> usize {
    inline::makoto_6kasumi_4cost_hash_steps(values as u64, n as u64, universe as u64) as usize
}

#[inline]
pub(super) fn packed_size(values: usize, n: usize, universe: usize) -> bool {
    inline::makoto_6kasumi_4cost_packed(values as u64, n as u64, universe as u64) == 1
}

#[inline]
pub(super) fn ordered_upper(values: usize, n: usize, universe: usize) -> usize {
    inline::makoto_6kasumi_4cost_ordered(values as u64, n as u64, universe as u64) as usize
}

#[inline(always)]
fn decode_route(code: u8) -> Route {
    match code {
        0 => Route::Documents,
        1 => Route::Whole,
        2 => Route::Packed,
        3 => Route::Selective,
        4 => Route::Compare,
        _ => unreachable!("invalid initial count plan"),
    }
}

#[inline]
pub(super) fn route(n: usize, universe: usize, whole: bool, ranked: bool, packable: bool) -> Route {
    decode_route(inline::makoto_6kasumi_4cost_route(
        n as u64,
        universe as u64,
        whole.into(),
        ranked.into(),
        packable.into(),
    ))
}

#[inline(always)]
fn decode_alternative(code: u8) -> Alternative {
    match code {
        0 => Alternative::Documents,
        1 => Alternative::Hash,
        2 => Alternative::Classify,
        3 => Alternative::CheckShape,
        _ => unreachable!("invalid alternative to ordered intersections"),
    }
}

#[inline]
pub(super) fn alternative(
    values: usize,
    classify: usize,
    hash: usize,
    budget: usize,
    upper: usize,
) -> Alternative {
    decode_alternative(inline::makoto_6kasumi_4cost_alternative(
        values as u64,
        classify as u64,
        hash as u64,
        budget as u64,
        upper as u64,
    ))
}

#[inline]
pub(super) fn ordered_lower(values: usize, n: usize, universe: usize) -> usize {
    inline::makoto_6kasumi_4cost_lower(values as u64, n as u64, universe as u64) as usize
}

#[inline(always)]
fn decode_decision(code: u8) -> Decision {
    match code {
        0 => Decision::Fallback,
        1 => Decision::Ordered,
        2 => Decision::Inspect,
        _ => unreachable!("invalid ordered intersection decision"),
    }
}

#[inline]
pub(super) fn decision(lower: usize, upper: usize, cutoff: usize) -> Decision {
    decode_decision(inline::makoto_6kasumi_4cost_decision(
        lower as u64,
        upper as u64,
        cutoff as u64,
    ))
}

#[inline]
pub(super) fn classification(values: usize, n: usize, universe: usize) -> Option<usize> {
    let cost =
        inline::makoto_6kasumi_4cost_classification(values as u64, n as u64, universe as u64);
    (cost != 0).then_some(cost as usize)
}

#[inline(always)]
fn decode_allowance(code: u8) -> Allowance {
    match code {
        0 => Allowance::Reject,
        1 => Allowance::Accept,
        2 => Allowance::CheckShape,
        _ => unreachable!("invalid classification allowance"),
    }
}

#[inline]
pub(super) fn allowance(values: usize, cost: usize, cutoff: usize) -> Allowance {
    decode_allowance(inline::makoto_6kasumi_4cost_allowance(
        values as u64,
        cost as u64,
        cutoff as u64,
    ))
}

#[inline(always)]
fn decode_endpoint(code: u8) -> Endpoint {
    match code {
        0 => Endpoint::Mismatch,
        1 => Endpoint::Fits,
        2 => Endpoint::CheckPrefix,
        _ => unreachable!("invalid endpoint decision"),
    }
}

#[inline]
pub(super) fn endpoint(width: usize, other: usize) -> Endpoint {
    decode_endpoint(inline::makoto_6kasumi_4cost_endpoint(
        width as u64,
        other as u64,
    ))
}

#[inline(always)]
fn decode_lookup(code: u8) -> Lookup {
    match code {
        0 => Lookup::Tiny,
        1 => Lookup::FixedTiny,
        2 => Lookup::Inspect,
        3 => Lookup::Short,
        _ => unreachable!("invalid dictionary lookup"),
    }
}

#[inline]
pub(super) fn lookup(first: usize, lo: usize, hi: usize, total: usize) -> Lookup {
    decode_lookup(inline::makoto_6kasumi_4cost_lookup(
        first as u64,
        lo as u64,
        hi as u64,
        total as u64,
    ))
}

#[inline]
pub(super) fn short_key(width: usize) -> bool {
    inline::makoto_6kasumi_4cost_short_key(width as u64) == 1
}

#[inline]
pub(super) fn bins(distinct: usize, remaining: usize, strings: bool, ranked: bool) -> bool {
    inline::makoto_6kasumi_4cost_bins(
        distinct as u64,
        remaining as u64,
        strings.into(),
        ranked.into(),
    ) == 1
}

#[inline]
pub(super) fn bin_record(i: usize, count: u64, ranked: bool) -> bool {
    inline::makoto_6kasumi_4cost_record(i as u64, count, ranked.into()) == 1
}

#[inline]
pub(super) fn bin_pending(i: usize, count: u64, ranked: bool) -> u64 {
    inline::makoto_6kasumi_4cost_pending(i as u64, count, ranked.into())
}

#[inline]
pub(super) fn count_key(count: usize, descending: bool) -> usize {
    inline::makoto_6kasumi_4cost_count_key(count as u64, descending.into()) as usize
}

#[inline]
pub(super) fn priority(count: u64, i: u8, descending: bool, reverse: bool) -> (u64, u8) {
    let mut tie = 0;
    let key = inline::makoto_6kasumi_4cost_priority(
        count,
        i,
        descending.into(),
        reverse.into(),
        &mut tie,
    );
    (key, tie)
}

#[inline(always)]
fn decode_frontier(code: u8) -> Frontier {
    match code {
        0 => Frontier::Count,
        1 => Frontier::Skip,
        2 => Frontier::Stop,
        _ => unreachable!("invalid grouped-count cutoff decision"),
    }
}

#[inline(always)]
fn decode_prefix(code: u8, probe: u64, best: u64) -> Prefix {
    match code {
        0 => Prefix::Scan,
        1 => Prefix::Uniform,
        2 => Prefix::Inspect {
            probe: probe as usize,
            best: best as usize,
        },
        _ => unreachable!("invalid grouped-count prefix decision"),
    }
}

#[inline]
pub(super) fn prefix(
    values: usize,
    limit: usize,
    low: usize,
    high: usize,
    descending: bool,
) -> Prefix {
    let (mut probe, mut best) = (0, 0);
    let code = inline::makoto_6kasumi_4cost_prefix(
        values as u64,
        limit as u64,
        low as u64,
        high as u64,
        descending.into(),
        &mut probe,
        &mut best,
    );
    decode_prefix(code, probe, best)
}

#[inline]
pub(super) fn frontier(
    remaining: usize,
    posting: usize,
    cutoff: usize,
    descending: bool,
) -> Frontier {
    decode_frontier(inline::makoto_6kasumi_4cost_frontier(
        remaining as u64,
        posting as u64,
        cutoff as u64,
        descending.into(),
    ))
}

#[inline]
pub(super) fn rankable(bound: usize, budget: usize, possible: usize, limit: usize) -> bool {
    inline::makoto_6kasumi_4cost_rankable(
        bound as u64,
        budget as u64,
        possible as u64,
        limit as u64,
    ) == 1
}
