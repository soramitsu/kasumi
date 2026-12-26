//! Added by the checker of milestone 56 to private copies only: what a careful Rust
//! programmer could write for the same two places, with the same reservations.
//! Level 1 keeps a check before every entry and comparison and only packs the count
//! and the place into one integer. Level 2 also checks once per 128 entries and once
//! per 1,024 steps, as the port does. Level 3 sorts with the standard library.
use crate::cancellation::smallest;
use crate::groups::{GroupOrder, GroupSort};
use crate::{Accumulator, GroupEntry, QueryCancellation};
use kasumi_types::{AggregateFunction, Aggregation, Result};

fn by_count(aggregates: &[&Aggregation], order: &GroupOrder) -> Option<(usize, bool, bool)> {
    let ((GroupSort::Value(index), descending), ties) = order.keys.split_first()? else { return None };
    if aggregates[*index].function != AggregateFunction::Count { return None; }
    for (key, reverse) in ties {
        match key {
            GroupSort::Value(other) if other == index => {}
            GroupSort::Group(_) if order.layout.len() == 1 => return Some((*index, *descending, *reverse)),
            _ => return None,
        }
    }
    Some((*index, *descending, false))
}

pub(crate) fn rank(entries: &[GroupEntry], aggregates: &[&Aggregation], order: &GroupOrder, token: &QueryCancellation) -> Result<Option<Vec<usize>>> {
    let Some((index, descending, reverse)) = by_count(aggregates, order) else { return Ok(None) };
    let len = entries.len();
    if len == 0 || len > u32::MAX as usize { return Ok(None); }
    let last = (len - 1) as u32;
    let returned = order.limit.unwrap_or(len).min(len);
    let mut words = Vec::with_capacity(len);
    for (place, (_, accumulators)) in entries.iter().enumerate() {
        if LEVEL == 1 || place % 1024 == 0 { token.check()?; }
        let Accumulator::Count(count) = accumulators[index] else { return Ok(None) };
        let Ok(count) = u32::try_from(count) else { return Ok(None) };
        let key = if descending { !count } else { count };
        let place = if reverse { last - place as u32 } else { place as u32 };
        words.push(u64::from(key) << 32 | u64::from(place));
    }
    match LEVEL {
        1 => smallest(&mut words, returned, token, u64::cmp)?,
        3 if len <= 1 << 14 => {
            token.check()?;
            if returned > 0 && returned < len { words.select_nth_unstable(returned - 1); }
            words[..returned].sort_unstable();
            token.check()?;
        }
        _ => heapsort(&mut words, returned, token)?,
    }
    words.truncate(returned);
    Ok(Some(words.into_iter().map(|word| (if reverse { last - word as u32 } else { word as u32 }) as usize).collect()))
}

/// The bottom-up heapsort of `cancellation::smallest` on complemented words.
fn heapsort(words: &mut [u64], returned: usize, token: &QueryCancellation) -> Result<()> {
    let len = words.len();
    for word in words.iter_mut() { *word = !*word; }
    let mut steps = 0;
    for root in (0..len / 2).rev() {
        steps += sift(words, root);
        if steps >= 1024 { token.check()?; steps = 0; }
    }
    for end in (len - returned..len).rev() {
        words.swap(0, end);
        steps += 1 + sift(&mut words[..end], 0);
        if steps >= 1024 { token.check()?; steps = 0; }
    }
    for word in words.iter_mut() { *word = !*word; }
    words[len - returned..].reverse();
    words.copy_within(len - returned.., 0);
    token.check()
}
fn sift(words: &mut [u64], root: usize) -> usize {
    let end = words.len();
    if root >= end { return 0; }
    let (item, mut node, mut steps) = (words[root], root, 0);
    // Move the greater children up while going down, then put the item back.
    while 2 * node + 2 < end {
        let left = 2 * node + 1;
        let child = left + usize::from(words[left] < words[left + 1]);
        words[node] = words[child];
        node = child;
        steps += 1;
    }
    if 2 * node + 1 < end { words[node] = words[2 * node + 1]; node = 2 * node + 1; }
    while node > root {
        let up = (node - 1) / 2;
        steps += 1;
        if words[up] >= item { break; }
        words[node] = words[up];
        node = up;
    }
    words[node] = item;
    steps
}
