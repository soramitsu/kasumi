//! What a library with `makoto-joint` calls. This test defines the compiled
//! functions itself, so the linker leaves those of the library out. A build that
//! uses the Rust table, or part of it, makes other calls than the expected ones.
#![cfg(feature = "makoto-joint")]
#[allow(dead_code)]
mod joint;

use joint::*;
use kasumi_query::{QueryCancellation, QueryIndexes};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

thread_local! {
    static CALLS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    /// Cancels a query in the call with this number.
    static CANCEL: Cell<usize> = const { Cell::new(usize::MAX) };
    static TOKEN: RefCell<QueryCancellation> = RefCell::default();
}

fn called(name: &'static str) {
    let calls = CALLS.with_borrow_mut(|calls| {
        calls.push(name);
        calls.len()
    });
    if calls == CANCEL.get() {
        TOKEN.with_borrow(|token| token.cancel());
    }
}

fn calls() -> Vec<&'static str> {
    CALLS.take()
}

/// The contracts of the package in Rust, for the tables of these tests.
mod kernels {
    use super::called;

    #[repr(C)]
    pub struct Words {
        data: *mut u64,
        len: u64,
    }
    impl Words {
        fn rows(&mut self) -> &mut [[u64; 9]] {
            assert_eq!(self.len % 9, 0);
            unsafe { std::slice::from_raw_parts_mut(self.data.cast(), self.len as usize / 9) }
        }
    }
    #[repr(C)]
    pub struct Rows {
        data: *const [u64; 9],
        len: u64,
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_place(totals: &[u64; 8], known: u64) -> u64 {
        called("place");
        let free = totals.iter().position(|&total| total == 0);
        if known < 8 {
            known
        } else {
            free.unwrap_or(8) as u64
        }
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_load(counts: &Words, table: &mut Words) -> u8 {
        called("load");
        let counts = unsafe { std::slice::from_raw_parts(counts.data, counts.len as usize) };
        let table = table.rows();
        assert_eq!(counts.len(), 8 * table.len());
        for (row, counts) in table.iter_mut().zip(counts.chunks(8)) {
            row[..8].copy_from_slice(counts);
            row[8] = counts.iter().sum();
        }
        1
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_open(table: &mut Words, row: u64) -> u8 {
        called("open");
        let table = &mut table.rows()[row as usize..];
        table.rotate_right(1);
        table[0] = [0; 9];
        1
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_close(table: &mut Words, row: u64) -> u8 {
        called("close");
        table.rows()[row as usize..].rotate_left(1);
        1
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_add(
        table: &mut Words,
        totals: &mut [u64; 8],
        ranks: &mut [u8; 8],
        row: u64,
        class: u64,
        rank: u64,
    ) -> u8 {
        called("add");
        let (row, class, rank) = (
            &mut table.rows()[row as usize],
            class as usize,
            rank as usize,
        );
        row[class] += 1;
        row[8] += 1;
        totals[class] += 1;
        if totals[class] > 1 {
            return 1;
        }
        assert_eq!(ranks[7], 8);
        ranks[rank..].rotate_right(1);
        ranks[rank] = class as u8;
        3
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_remove(
        table: &mut Words,
        totals: &mut [u64; 8],
        ranks: &mut [u8; 8],
        row: u64,
        class: u64,
    ) -> u8 {
        called("remove");
        let (row, class) = (&mut table.rows()[row as usize], class as usize);
        if row[class] == 0 {
            return 0;
        }
        row[class] -= 1;
        row[8] -= 1;
        totals[class] -= 1;
        if totals[class] == 0 {
            let rank = ranks.iter().position(|&c| usize::from(c) == class).unwrap();
            ranks[rank..].rotate_left(1);
            ranks[7] = 8;
        }
        1 + 2 * u8::from(totals[class] == 0) + 4 * u8::from(row[8] == 0)
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_shift(
        table: &mut Words,
        totals: &mut [u64; 8],
        row: u64,
        from: u64,
        to: u64,
    ) -> u8 {
        called("shift");
        let row = &mut table.rows()[row as usize];
        let (from, to) = (from as usize, to as usize);
        if row[from] == 0 || totals[from] < 2 || totals[to] == 0 {
            return 0;
        }
        for counts in [&mut row[..8], totals] {
            counts[from] -= 1;
            counts[to] += 1;
        }
        1
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_settle(
        sums: &[u64; 9],
        ranks: &[u8; 8],
        used: u64,
        bins: &mut [u64; 64],
    ) -> u64 {
        called("settle");
        for (bin, &class) in bins[..used as usize].iter_mut().zip(ranks) {
            *bin = sums[usize::from(class)];
        }
        sums[8]
    }

    #[unsafe(no_mangle)]
    extern "C" fn makoto_6kasumi_5joint_fold_class(
        table: &Rows,
        totals: &[u64; 8],
        mask: u64,
        bins: &mut [u64; 64],
        matched: &mut u64,
    ) -> u64 {
        called("fold_class");
        let class = mask.ilog2() as usize;
        let rows = unsafe { std::slice::from_raw_parts(table.data, table.len as usize) };
        for (bin, row) in bins.iter_mut().zip(rows) {
            *bin += row[class];
        }
        *matched += totals[class];
        mask & !(1 << class)
    }
}

fn pair(row: usize, class: usize) -> (Value, Value) {
    (json!(format!("r{row}")), json!(class))
}

/// 130 documents in rows 0 to 8 and classes 0 to 6. Row 9 and class 7 have the
/// last document for themselves.
fn documents() -> Documents {
    Documents::new((0..131).map(|i| match i {
        130 => pair(9, 7),
        _ => pair(i % 9, i % 7),
    }))
}

fn check(from: &Documents, indexes: &QueryIndexes, expected: &[&str]) {
    assert_eq!(calls(), expected);
    let every = |_: &Value, _: &Value| true;
    for (path, group) in [(ROW, CLASS), (CLASS, ROW)] {
        let filter = json!({"not": {path: {"in": []}}});
        let token = QueryCancellation::default();
        let found = count(from, indexes, &filter, group, Stop::Never, &token);
        assert_eq!(found.groups.unwrap(), from.groups(group, every));
    }
    calls();
}

#[test]
fn every_change_is_one_of_the_compiled_functions() {
    let mut from = documents();
    let mut indexes = from.build();
    check(&from, &indexes, &["load"]);
    let mut write = |i: usize, next: Option<(Value, Value)>, expected: &[&str]| {
        let before = from.clone();
        from.put(i, next);
        indexes = from.update(&indexes, &before, i);
        check(&from, &indexes, expected);
    };
    // Another class of the same row, another row, a new and a deleted document.
    write(0, Some(pair(0, 1)), &["shift"]);
    write(0, Some(pair(1, 1)), &["remove", "add"]);
    write(200, Some(pair(1, 1)), &["add"]);
    write(200, None, &["remove"]);
    // The last document of a class and a row, and their return.
    write(130, None, &["remove", "close"]);
    write(130, Some(pair(20, 8)), &["place", "open", "add"]);
    // The last document of its class moves to a class in use and back.
    write(130, Some(pair(20, 3)), &["shift", "remove", "add"]);
    write(
        130,
        Some(pair(9, 9)),
        &["remove", "close", "place", "open", "add"],
    );
    // A write that leaves both fields alone.
    write(3, Some(pair(3, 3)), &[]);
}

#[test]
fn sums_are_folded_by_the_compiled_functions_after_each_check() {
    let from = documents();
    let indexes = from.build();
    calls();
    let run = |filter: Value, group| {
        TOKEN.take();
        let token = TOKEN.with_borrow(QueryCancellation::clone);
        let found = count(&from, &indexes, &filter, group, Stop::Never, &token);
        (found.groups, calls())
    };
    // The rows are added inline, and one call puts the sums in order.
    for filter in [
        json!({ROW: {"eq": "r1"}}),
        json!({ROW: {"in": ["r0", "r1", "r4", "r1"]}}),
        json!({"not": {ROW: {"eq": "r1"}}}),
    ] {
        let (groups, calls) = run(filter, CLASS);
        assert!(groups.is_ok());
        assert_eq!(calls, ["settle"]);
    }
    // One call for each class, and none after the check that notices.
    for (filter, classes) in [
        (json!({CLASS: {"eq": 1}}), 1),
        (json!({CLASS: {"in": [6, 1, 1, 77, 3]}}), 3),
        (json!({"not": {CLASS: {"eq": 1}}}), 7),
        (json!({"not": {CLASS: {"in": []}}}), 8),
    ] {
        CANCEL.set(usize::MAX);
        let (groups, calls) = run(filter.clone(), ROW);
        assert!(groups.is_ok());
        assert_eq!(calls, vec!["fold_class"; classes]);
        for stop in 1..=classes {
            CANCEL.set(stop);
            let (groups, calls) = run(filter.clone(), ROW);
            assert_eq!(groups.unwrap_err(), CANCELLED);
            assert_eq!(calls.len(), stop, "{filter}");
        }
    }
}
