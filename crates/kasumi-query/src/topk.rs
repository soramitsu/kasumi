//! Bindings of the Makoto ranking kernels, and the order of counted groups.
//! `offer` selects the best counts of a scan for `group_counts`. `drain` is a
//! heapsort that stops after a number of steps and continues later.
use crate::groups::{GroupOrder, GroupSort};
use crate::{Accumulator, GroupEntry, QueryCancellation};
use kasumi_types::{AggregateFunction, Aggregation, Result};
use std::{marker::PhantomData, mem::MaybeUninit};

/// A selection between two calls of [`offer`]: groups wanted, whether the
/// greatest counts win, groups held, documents that are not counted yet,
/// offers of the batch that are finished and notes that the call wrote.
#[derive(Debug, Default)]
#[repr(C)]
pub(crate) struct Scan {
    pub(crate) limit: u64,
    pub(crate) descending: u64,
    pub(crate) len: u64,
    pub(crate) left: u64,
    pub(crate) used: u64,
    pub(crate) placed: u64,
}

/// A heapsort between two calls of [`drain`]: nodes to sift before the words
/// form a heap, words in the heap and words that can stay in it.
#[repr(C)]
struct Drain {
    build: u64,
    end: u64,
    rest: u64,
}

// A slice as the generated C describes it, borrowed for one call.
#[repr(C)]
struct Lent<'a, T> {
    data: *const T,
    len: u64,
    slice: PhantomData<&'a [T]>,
}
#[repr(C)]
struct Lease<'a, T> {
    data: *mut T,
    len: u64,
    slice: PhantomData<&'a mut [T]>,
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
impl<'a, T> From<&'a mut [T]> for Lease<'a, T> {
    fn from(slice: &'a mut [T]) -> Self {
        Self {
            data: slice.as_mut_ptr(),
            len: slice.len() as u64,
            slice: PhantomData,
        }
    }
}

// SAFETY: Each generated function is total on every state and word. It keeps
// to the lent ranges, which the two slice types describe, and to the fields of
// the state, and it retains no pointer. `offer` reads only the words that the
// heap holds, and no notes.
unsafe extern "C" {
    safe fn makoto_6kasumi_4topk_offer(
        heap: &mut Lease<'_, MaybeUninit<u64>>,
        offers: &Lent<'_, u64>,
        notes: &mut Lease<'_, MaybeUninit<u32>>,
        scan: &mut Scan,
    ) -> u8;
    safe fn makoto_6kasumi_4topk_drain(
        words: &mut Lease<'_, u64>,
        state: &mut Drain,
        budget: u64,
    ) -> u64;
}

#[cfg(test)]
use self::makoto_6kasumi_4topk_drain as drain;

/// Offer a batch of groups to a heap whose first `scan.len` words are written.
/// Returns the code that the contract explains and the notes of the call.
#[inline]
pub(crate) fn offer<'a>(
    heap: &mut [MaybeUninit<u64>],
    offers: &[u64],
    notes: &'a mut [MaybeUninit<u32>],
    scan: &mut Scan,
) -> (u8, &'a [u32]) {
    let mut lease = (&mut *notes).into();
    let code = makoto_6kasumi_4topk_offer(&mut heap.into(), &offers.into(), &mut lease, scan);
    // It leaves an invalid state as it is.
    let placed = if code == 4 { 0 } else { scan.placed };
    // SAFETY: The call wrote this many notes.
    (code, unsafe { notes[..placed as usize].assume_init_ref() })
}

/// Make `checks` cancellation checks at a point where no effect lies between
/// them. The flag never becomes clear again, so the last one speaks for all.
#[inline]
pub(crate) fn observe(token: &QueryCancellation, checks: usize) -> Result<()> {
    #[cfg(test)]
    if crate::cancellation::checks_left(token).is_some() {
        for _ in 1..checks {
            token.check()?;
        }
    }
    if checks > 0 { token.check() } else { Ok(()) }
}

/// Comparisons and extractions between two cancellation checks.
const BUDGET: u64 = 1024;

/// How the places of groups with equal counts follow, if a document count and
/// the ascending map order decide everything: the count's position among the
/// aggregates, whether counts descend and whether equal counts do.
fn by_count(aggregates: &[&Aggregation], order: &GroupOrder) -> Option<(usize, bool, bool)> {
    let ((GroupSort::Value(index), descending), ties) = order.keys.split_first()? else {
        return None;
    };
    if aggregates[*index].function != AggregateFunction::Count {
        return None;
    }
    for (key, reverse) in ties {
        match key {
            GroupSort::Value(other) if other == index => {}
            // One group field alone tells all groups apart.
            GroupSort::Group(_) if order.layout.len() == 1 => {
                return Some((*index, *descending, *reverse));
            }
            _ => return None,
        }
    }
    Some((*index, *descending, false))
}

/// The positions of the groups that an order starting with a count returns, as
/// `cancellation::smallest` selects and sorts them, or `None` for other orders.
/// `entries` are in ascending key order.
pub(crate) fn rank(
    entries: &[GroupEntry],
    aggregates: &[&Aggregation],
    order: &GroupOrder,
    cancellation: &QueryCancellation,
) -> Result<Option<Vec<usize>>> {
    #[cfg(test)]
    if crate::paired_bench::TopK.use_rust() {
        return Ok(None);
    }
    let Some((index, descending, reverse)) = by_count(aggregates, order) else {
        return Ok(None);
    };
    let len = entries.len();
    let returned = order.limit.unwrap_or(len).min(len);
    let Some(last) = u32::try_from(len).ok().and_then(|len| len.checked_sub(1)) else {
        return Ok(None);
    };
    // Flipping every bit reverses the order of the words. A partial sort
    // drains the smallest ones, and a full one the greatest ones, last first.
    let partial = returned < len;
    let mut words = Vec::with_capacity(len);
    for (place, (_, accumulators)) in (0..=last).zip(entries) {
        let Accumulator::Count(count) = accumulators[index] else {
            return Ok(None);
        };
        let Ok(count) = u32::try_from(count) else {
            return Ok(None);
        };
        let key = if descending { u32::MAX - count } else { count };
        let place = if reverse { last - place } else { place };
        let word = u64::from(key) << 32 | u64::from(place);
        words.push(if partial { !word } else { word });
    }
    // One check for each position, and one before the sort.
    observe(cancellation, len + 1)?;
    let mut state = Drain {
        build: len as u64 / 2,
        end: len as u64,
        rest: if partial { (len - returned) as u64 } else { 1 },
    };
    loop {
        let mut lease = words.as_mut_slice().into();
        let steps = makoto_6kasumi_4topk_drain(&mut lease, &mut state, BUDGET);
        if steps == 0 {
            break;
        }
        observe(cancellation, steps as usize)?;
    }
    if partial {
        words[len - returned..].reverse();
        words.copy_within(len - returned.., 0);
        words.truncate(returned);
    }
    cancellation.check()?;
    let place = |word: u64| {
        let place = (if partial { !word } else { word }) as u32;
        (if reverse { last - place } else { place }) as usize
    };
    Ok(Some(words.into_iter().map(place).collect()))
}

#[cfg(test)]
pub(crate) mod tests;
