"""Instrument a private copy of the tree: every flag read, reservation, release, charge, and the row,
class or operand that both forms of the joint table turn to after a flag read. Marks are added to both
forms at the same logical places and change nothing that a caller sees.   usage: instrument.py TREE"""
import sys
from pathlib import Path
T = Path(sys.argv[1]) / 'crates/kasumi-query'

def edit(p, *pairs):
    f = T / p; s = f.read_text()
    for a, b, n in pairs:
        assert s.count(a) == n, (p, s.count(a), a)
        s = s.replace(a, b)
    f.write_text(s)

(T / 'src/trace.rs').write_text('''//! Raw log of one query on this thread. Not part of the product.
use std::cell::{Cell, RefCell};
use std::panic::Location;

pub const TICKS: usize = 700;
thread_local! {
    static MODE: Cell<u8> = const { Cell::new(0) };
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static POLLS: Cell<usize> = const { Cell::new(0) };
    static STOP: Cell<usize> = const { Cell::new(usize::MAX) };
    static TIMES: RefCell<([u64; TICKS], usize)> = const { RefCell::new(([0; TICKS], 0)) };
}

#[inline(always)]
pub fn now() -> u64 {
    let t: u64;
    // SAFETY: Reads the virtual counter.
    unsafe { std::arch::asm!("isb", "mrs {}, cntvct_el0", out(reg) t, options(nomem, nostack)) };
    t
}
/// 0: off, 1: log, 2: times of the flag reads only.
pub fn start(mode: u8, stop: usize) {
    MODE.set(mode);
    STOP.set(stop);
    POLLS.set(0);
    LOG.with_borrow_mut(Vec::clear);
    TIMES.with_borrow_mut(|t| t.1 = 0);
}
pub fn finish() -> (Vec<String>, usize) {
    MODE.set(0);
    (LOG.take(), POLLS.get())
}
pub fn ticks() -> Vec<u64> {
    MODE.set(0);
    TIMES.with_borrow(|t| t.0[..t.1].to_vec())
}
#[inline(always)]
fn tick() {
    TIMES.with_borrow_mut(|t| {
        if t.1 < TICKS {
            t.0[t.1] = now();
            t.1 += 1;
        }
    });
}
/// A flag read. True if the flag shall be set just before it.
#[inline(always)]
pub(crate) fn poll(at: &Location<'_>) -> bool {
    match MODE.get() {
        0 => false,
        2 => {
            tick();
            false
        }
        _ => {
            let n = POLLS.replace(POLLS.get() + 1);
            LOG.with_borrow_mut(|log| log.push(format!("poll {n} {}:{}", at.file(), at.line())));
            n == STOP.get()
        }
    }
}
#[inline(always)]
pub(crate) fn mark(event: impl FnOnce() -> String) {
    if MODE.get() == 1 {
        LOG.with_borrow_mut(|log| log.push(event()));
    }
}
/// The end of the work of a table for a query.
#[inline(always)]
pub(crate) fn end() {
    if MODE.get() == 2 {
        tick();
    }
}
pub fn note(event: String) {
    mark(|| event);
}
''')
edit('src/lib.rs', ('mod joint_counts;', 'mod joint_counts;\npub mod trace;', 1))
edit('src/cancellation.rs',
     ('    pub fn is_cancelled(&self) -> bool {\n', '    #[track_caller]\n    pub fn is_cancelled(&self) -> bool {\n        if crate::trace::poll(std::panic::Location::caller()) {\n            self.cancel();\n        }\n', 1),
     ('    pub fn check(&self) -> Result<()> {\n', '    #[track_caller]\n    pub fn check(&self) -> Result<()> {\n', 1))
edit('src/workspace.rs',
     ('        let live = self\n            .live\n            .checked_add(additional_bytes)', '        crate::trace::mark(|| format!("reserve {additional_bytes} at {}", self.live));\n        let live = self\n            .live\n            .checked_add(additional_bytes)', 1),
     ('        let live = self\n            .live\n            .checked_sub(bytes)', '        crate::trace::mark(|| format!("release {bytes} at {}", self.live));\n        let live = self\n            .live\n            .checked_sub(bytes)', 1))
edit('src/structured.rs',
     ('pub(crate) fn check_size(size: usize, limit: usize) -> Result<()> {\n', 'pub(crate) fn check_size(size: usize, limit: usize) -> Result<()> {\n    crate::trace::mark(|| format!("charge {size} of {limit}"));\n', 1))
operand = ('            for value in operands {\n                cancellation.check()?;\n',
           '            for (nth, value) in operands.iter().enumerate() {\n                cancellation.check()?;\n                crate::trace::mark(|| format!("  operand {nth} {value}"));\n', 1)
end = ('        if complement {\n            // The ordinary', '        crate::trace::end();\n        if complement {\n            // The ordinary', 1)
edit('src/joint_counts.rs', operand, end,
     ('            cancellation.check()?;\n            if by_row {\n', '            cancellation.check()?;\n            crate::trace::mark(|| format!("  {} {i}", if by_row { "row" } else { "class" }));\n            if by_row {\n', 1),
     ('            } else {\n                for (bin, row) in bins.iter_mut()', '            } else {\n                for (bin, row) in bins.iter_mut()', 1))
edit('src/joint_counts/makoto.rs', operand, end,
     ('inline::makoto_6kasumi_5joint_highest(mask) as usize;\n', 'inline::makoto_6kasumi_5joint_highest(mask) as usize;\n                crate::trace::mark(|| format!("  row {row}"));\n', 1),
     ('                cancellation.check()?;\n                mask = makoto', '                cancellation.check()?;\n                crate::trace::mark(|| format!("  class {}", 63 - mask.leading_zeros()));\n                mask = makoto', 1))
edit('src/joint_counts/table.rs',
     ('    Kept::build(index)\n', '    let table = Kept::build(index);\n    crate::trace::mark(|| format!("table built: {}", table.is_some()));\n    table\n', 1),
     ('    Kept::should_build(old, new, changes)\n', '    let build = Kept::should_build(old, new, changes);\n    crate::trace::mark(|| format!("table due after {old} {new} {changes}: {build}"));\n    build\n', 1),
     ('    Kept::update(table, before, after)\n', '    let result = Kept::update(table, before, after);\n    crate::trace::mark(|| format!("table changed {before:?} {after:?}: {} {result:?}", table.is_some()));\n    result\n', 1),
     ('        *table = None;\n    }\n', '        *table = None;\n    }\n    crate::trace::mark(|| format!("table bound: {}", table.is_some()));\n', 1))
