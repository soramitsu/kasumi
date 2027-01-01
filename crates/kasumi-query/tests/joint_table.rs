//! Grouped counts and writes with a joint table through the library as other
//! crates build it, without `cfg(test)`. The expected results come from the
//! documents. The expected reads and reservations are those of the Rust table.
//! They hold with and without `makoto-joint`.
mod joint;

use joint::*;
use kasumi_query::{QueryCancellation, QueryIndexes};
use serde_json::{Value, json};
use std::rc::Rc;

fn pair(row: usize, class: usize) -> (Value, Value) {
    (json!(format!("r{row:02}")), json!(class))
}

fn run(
    from: &Documents,
    indexes: &QueryIndexes,
    filter: &Value,
    group: &str,
    stop: Stop,
) -> Outcome {
    let token = QueryCancellation::default();
    count(from, indexes, filter, group, stop, &token)
}

/// Whether a filter of `filters` selects a pair.
fn selects(filter: &Value, row: &Value, class: &Value) -> bool {
    if let Some(filter) = filter.get("not") {
        return !selects(filter, row, class);
    }
    if let Some(filters) = filter.get("or") {
        let mut filters = filters.as_array().unwrap().iter();
        return filters.any(|filter| selects(filter, row, class));
    }
    let (path, key) = match filter.get(ROW) {
        Some(_) => (ROW, row),
        None => (CLASS, class),
    };
    match filter[path].get("eq") {
        Some(operand) => operand == key,
        None => filter[path]["in"].as_array().unwrap().contains(key),
    }
}

type Case = (Value, &'static str, &'static [u64]);

/// Single keys, sets, unions and complements on both fields, and what a query
/// reserves in bytes above the first reservation before it has a group.
fn cases() -> Vec<Case> {
    let rows = |keys: &[usize]| -> Value { keys.iter().map(|&r| pair(r, 0).0).collect() };
    let every: Vec<_> = (0..20).collect();
    let one = json!({ROW: {"eq": "r03"}});
    let some = json!({ROW: {"in": rows(&[0, 1, 5, 5, 19, 77])}});
    let all = json!({ROW: {"in": rows(&every)}});
    let or = json!({"or": [{ROW: {"eq": "r01"}}, {ROW: {"in": rows(&[1, 2])}}]});
    let class = json!({CLASS: {"eq": 2}});
    let classes = json!({CLASS: {"in": [0, 1, 4, 99]}});
    let not = |filter: &Value| json!({"not": filter});
    vec![
        (not(&one), CLASS, &[0, 192, 322, 2498]),
        (not(&some), CLASS, &[0, 192, 322, 2498]),
        (not(&all), CLASS, &[0, 192, 322, 2498]),
        (not(&or), CLASS, &[0, 512, 642, 2818]),
        (one, CLASS, &[0, 130, 2306]),
        (some, CLASS, &[0, 130, 2306]),
        (all, CLASS, &[0, 130, 2306]),
        (or, CLASS, &[0, 320, 450, 2626]),
        (not(&class), ROW, &[0, 192, 322, 2498]),
        (not(&classes), ROW, &[0, 192, 322, 2498]),
        (class, ROW, &[0, 130, 2306]),
        (classes, ROW, &[0, 130, 2306]),
    ]
}

#[test]
fn counts_reserve_and_stop_like_the_rust_table() {
    let from = Documents::new((0..160).map(|i| pair(i % 20, i / 20 % 5)));
    let indexes = from.build();
    for (filter, group, first) in cases() {
        let Outcome { groups, events } = run(&from, &indexes, &filter, group, Stop::Never);
        let expected = from.groups(group, |row, class| selects(&filter, row, class));
        assert_eq!(groups.unwrap(), expected, "{filter}");
        // No document is read. Each group reserves its own bytes.
        let each = if group == ROW { 196 } else { 384 };
        let last = first.last().unwrap();
        let later = (1..=expected.len() as u64).map(|n| last + n * each);
        let reserved: Vec<_> = (first.iter().copied().chain(later))
            .map(|bytes| Event::Reserve(40_205_824 + bytes))
            .collect();
        assert_eq!(events, reserved, "{filter}");
        // The first check follows the reservations of the plan.
        let checked = first.len() - 2;
        for at in 0..events.len() {
            let seen = run(&from, &indexes, &filter, group, Stop::Cancel(at));
            assert_eq!(seen.groups.unwrap_err(), CANCELLED, "{filter} at {at}");
            assert_eq!(seen.events, events[..=at.max(checked)], "{filter} at {at}");
            let refused = run(&from, &indexes, &filter, group, Stop::Refuse(at));
            assert_eq!(refused.groups.unwrap_err(), "refused");
            assert_eq!(refused.events, events[..=at]);
        }
    }
}

/// Repeatable choices.
fn choices(mut state: u64) -> impl FnMut(usize) -> usize {
    move |n| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as usize % n
    }
}

/// Every generation of a series of writes counts its own documents. Rows and
/// classes come and go, also beyond the 64 rows and 8 classes of a table.
#[test]
fn writes_keep_the_counts_of_every_generation() {
    for (seed, rows, classes) in [(3, 5, 3), (4, 20, 8), (5, 65, 8), (6, 30, 9)] {
        let mut below = choices(0x9e37_79b9_7f4a_7c15 ^ seed);
        let first = |i: usize| pair(i % rows.min(63), i / 7 % classes.min(7));
        let mut from = Documents::new((0..190).map(first));
        let mut indexes = Rc::new(from.build());
        let mut kept = Vec::new();
        for step in 0..250 {
            let before = from.clone();
            let i = below(200);
            let class = below(classes).min(below(classes));
            let next = (below(6) != 0).then(|| pair(below(rows), class));
            if next.is_none() && i >= 190 {
                continue;
            }
            from.put(i, next);
            indexes = Rc::new(from.update(&indexes, &before, i));
            if step % 25 == 0 {
                kept.push((from.clone(), indexes.clone()));
            }
        }
        kept.push((from, indexes));
        for (from, indexes) in &kept {
            for (filter, group, _) in cases() {
                let expected = from.groups(group, |row, class| selects(&filter, row, class));
                let found = run(from, indexes, &filter, group, Stop::Never);
                assert_eq!(found.groups.unwrap(), expected, "{filter}");
            }
        }
    }
}
