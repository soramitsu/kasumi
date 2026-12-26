#!/usr/bin/env python3
"""Check the Makoto field model with its contracts and generated code, its Rust
binding and planner, the Rust reference and the tests that compare them."""

import ast
import re

import makoto_package
from group_request import QUERY
from makoto_package import Package, closing, common_edits, declarations, fence
from mutation import Fragment, exactly
from publication import at
from rust_source import body, tokens, write_or_check

MAKOTO = QUERY + "makoto/field/src/field.mkt"
SPEC = QUERY + "makoto/field/src/field.spec.mkt"
INLINE = QUERY + "makoto/field/inline.rs"
BINDING = QUERY + "src/learned/field.rs"
REFERENCE = QUERY + "src/learned/reference.rs"
PLANNER = QUERY + "src/learned.rs"
FILTER = QUERY + "src/structured.rs"
BUILD = QUERY + "build.rs"
PROOF = QUERY + "makoto/field/src/field.proof.mkt"
MANIFEST = QUERY + "makoto/field/Kamotsu.toml"
C = QUERY + "makoto/field/field.c"
REGENERATE = QUERY + "makoto/regenerate.py"
CARGO = QUERY + "Cargo.toml"
CRATE = QUERY + "src/lib.rs"
SNAPSHOT = QUERY + "src/snapshot_indexes.rs"
SOURCE = QUERY + "src/document_source.rs"
LOGICAL = QUERY + "src/logical_ids.rs"
STEPS = QUERY + "src/learned/steps.rs"
QUERIES = QUERY + "src/learned/queries.rs"
TESTS = QUERY + "src/learned/tests.rs"
DOCUMENTS = QUERY + "src/document_source_tests.rs"
DOCUMENT_TEST = "fn learned_windows_obey_primary_selection_version_and_native_failure()"
PROOFS = tuple(f"verification/lean/Kasumi/LearnedField{part}.lean" for part in ("Merge", "Fit", ""))
LEAN = ("verification/lean/Kasumi/LearnedFieldSource.lean", *PROOFS)
AUDIT = "verification/lean/Audit.lean"
LIBRARY = "verification/lean/Kasumi.lean"


def text(relative):
    return makoto_package.text_of(relative)


def read(relative):
    return tokens(text(relative))


def listed():
    return makoto_package.files()


def executable(items):
    """Drop the contracts, loop invariants, ghost bindings and proof blocks."""
    result = []
    i = 0
    while i < len(items):
        if items[i] in ("requires", "ensures"):
            # A clause may hold braces. The body is the last group before the
            # next function.
            while True:
                i = items.index("{", i)
                end = closing(items, i)
                if end == len(items) or items[end] in ("fn", "pub"):
                    break
                i = end
        elif items[i] in ("invariant", "decreases"):
            i = items.index("{", i)
        elif items[i:i + 2] == ["ghost", "let"]:
            i = items.index(";", i) + 1
        elif items[i:i + 2] == ["proof", "{"]:
            i = closing(items, i + 1)
        else:
            result.append(items[i])
            i += 1
    return result


def check_makoto():
    # The arrays and lengths in the order of the C structure.
    at(read(SPEC), """
        pub struct Field {
            pub value_lo: [u32; 64],
            pub value_hi: [u32; 64],
            pub id_lo: [u32; 64],
            pub id_hi: [u32; 64],
            pub points: [u32; 16],
            pub owners: [u32; 16],
            pub leaves: u32,
            pub exceptions: u32,
        }
    """)
    exactly(executable(read(MAKOTO)), """
        fn up(a: &mut [u32], from: usize, to: usize, x: u32) {
            let mut k = to;
            while k > from {
                k = k - 1;
                a[k + 1] = a[k];
            }
            a[from] = x;
        }
        fn down(a: &mut [u32], from: usize, to: usize, x: u32) {
            let mut k = from;
            while k < to {
                a[k] = a[k + 1];
                k = k + 1;
            }
            a[to] = x;
        }
        fn lower(a: u32, b: u32) -> u32 {
            if a < b { a } else { b }
        }
        fn upper(a: u32, b: u32) -> u32 {
            if a > b { a } else { b }
        }
        fn cost(lo: u32, hi: u32, next_lo: u32, next_hi: u32) -> u32 {
            let start = lower(lo, next_lo);
            let end = upper(hi, next_hi);
            if end > start { end - start } else { 0 }
        }
        fn costs(lo: &[u32], hi: &[u32], out: &mut [u32], pairs: usize) {
            let mut k = 0usize;
            while k < pairs {
                let a = lo[k];
                let b = lo[k + 1];
                let c = hi[k];
                let d = hi[k + 1];
                let w = cost(a, c, b, d);
                out[k] = w;
                k = k + 1;
            }
        }
        fn least(a: &[u32], n: usize) -> u32 {
            let mut best = u32::MAX;
            let mut k = 0usize;
            while k < n {
                let v = a[k];
                if v < best {
                    best = v;
                }
                k = k + 1;
            }
            best
        }
        fn first(a: &[u32], n: usize, x: u32) -> usize {
            let mut k = 0usize;
            while k < n {
                if a[k] == x {
                    return k;
                }
                k = k + 1;
            }
            n
        }
        fn lowest(a: &[u32], n: usize) -> usize {
            let best = least(&a, n);
            let at = first(&a, n, best);
            at
        }
        fn choose(lo: &[u32; 64], hi: &[u32; 64], at: usize, id: u32) -> [u32; 2] {
            let mut prices = [0u32; 64];
            costs(&lo, &hi, &mut prices, 63);
            let mut before = u32::MAX;
            let mut after = u32::MAX;
            if at > 0 {
                before = cost(lo[at - 1], hi[at - 1], id, id);
                prices[at - 1] = u32::MAX;
            }
            if at < 64 {
                after = cost(id, id, lo[at], hi[at]);
            }
            let cut = lowest(&prices, 63);
            let best = prices[cut];
            let edge = lower(before, after);
            if edge < best || (edge == best && at <= cut + 1) {
                let step = if at > 0 && before <= after { at as u32 - 1 } else { at as u32 };
                return [step, edge];
            }
            if cut < at {
                return [cut as u32, best];
            }
            return [cut as u32 + 1, best];
        }
        fn pick(a: &[u32; 64], at: usize, x: u32, k: usize) -> u32 {
            if k < at { a[k] } else if k == at { x } else { a[k - 1] }
        }
        fn smallest(a: &[u32; 64], at: usize, id: u32, cut: usize) -> u32 {
            lower(pick(&a, at, id, cut), pick(&a, at, id, cut + 1))
        }
        fn largest(a: &[u32; 64], at: usize, id: u32, cut: usize) -> u32 {
            upper(pick(&a, at, id, cut), pick(&a, at, id, cut + 1))
        }
        fn join(a: &mut [u32; 64], at: usize, x: u32, cut: usize, joint: u32) {
            if cut + 1 < at {
                down(&mut a, cut + 1, at - 1, x);
            } else if cut > at {
                up(&mut a, at, cut, x);
            }
            a[cut] = joint;
        }
        fn merge(f: &mut Field, at: usize, x: u32, id: u32) -> [u32; 2] {
            let choice = choose(&f.id_lo, &f.id_hi, at, id);
            let cut = choice[0] as usize;
            let start = pick(&f.value_lo, at, x, cut);
            let end = pick(&f.value_hi, at, x, cut + 1);
            let lo = smallest(&f.id_lo, at, id, cut);
            let hi = largest(&f.id_hi, at, id, cut);
            join(&mut f.value_lo, at, x, cut, start);
            join(&mut f.value_hi, at, x, cut, end);
            join(&mut f.id_lo, at, id, cut, lo);
            join(&mut f.id_hi, at, id, cut, hi);
            choice
        }
        fn below(a: &[u32], n: usize, x: u32) -> usize {
            let mut at = 0usize;
            let mut k = 0usize;
            while k < n {
                if a[k] < x {
                    at = at + 1;
                }
                k = k + 1;
            }
            at
        }
        fn few(hi: &[u32; 64], n: usize, x: u32) -> usize {
            let one = if hi[0] < x { 1usize } else { 0 };
            if hi[1] < x { 2 } else { one }
        }
        fn locate(hi: &[u32; 64], n: usize, x: u32) -> usize {
            if n < 3 {
                return few(&hi, n, x);
            }
            if n <= 8 {
                let at = below(&hi, 8, x);
                return at;
            }
            let at = below(&hi, 64, x);
            at
        }
        fn outlier(id: u32, lo: u32, hi: u32) -> bool {
            if lo > hi {
                return false;
            }
            let gap = if id < lo { lo - id } else if id > hi { id - hi } else { 0 };
            gap > 4096 && (gap as u64) > 4 * ((hi - lo) as u64)
        }
        fn open(a: &mut [u32; 64], n: usize, at: usize, x: u32) {
            up(&mut a, at, n, x);
        }
        pub fn insert(f: &mut Field, at: usize, x: u32, id: u32) -> [u32; 3] {
            let n = f.leaves as usize;
            if n > 64 || at > n {
                return [0, 67, 0];
            }
            if n == 64 {
                let step = merge(&mut f, at, x, id);
                return [at as u32, step[0], step[1]];
            }
            open(&mut f.value_lo, n, at, x);
            open(&mut f.value_hi, n, at, x);
            open(&mut f.id_lo, n, at, id);
            open(&mut f.id_hi, n, at, id);
            f.leaves = f.leaves + 1;
            [at as u32, 64, 0]
        }
        fn shrink(a: &mut [u32; 64], at: usize, x: u32) {
            if x >= a[at] {
                return;
            }
            a[at] = x;
        }
        fn extend(a: &mut [u32; 64], at: usize, x: u32) {
            if x <= a[at] {
                return;
            }
            a[at] = x;
        }
        fn widen(f: &mut Field, at: usize, id: u32) {
            shrink(&mut f.id_lo, at, id);
            extend(&mut f.id_hi, at, id);
        }
        fn record(f: &mut Field, x: u32, id: u32) {
            let m = f.exceptions as usize;
            f.points[m] = x;
            f.owners[m] = id;
            f.exceptions = f.exceptions + 1;
        }
        pub fn fit(f: &mut Field, x: u32, id: u32) -> [u32; 3] {
            if f.leaves > 64 || f.exceptions > 16 {
                return [0, 67, 0];
            }
            let n = f.leaves as usize;
            let at = locate(&f.value_hi, n, x);
            if at < n && f.value_lo[at] <= x {
                if f.exceptions < 16 && outlier(id, f.id_lo[at], f.id_hi[at]) {
                    record(&mut f, x, id);
                    return [at as u32, 66, 0];
                }
                widen(&mut f, at, id);
                return [at as u32, 65, 0];
            }
            insert(&mut f, if at > n { n } else { at }, x, id)
        }
        fn reached(a: &[u32], n: usize, x: u32) -> usize {
            let mut at = 0usize;
            let mut k = 0usize;
            while k < n {
                if a[k] <= x {
                    at = at + 1;
                }
                k = k + 1;
            }
            at
        }
        fn hull(lo: &[u32], hi: &[u32], from: usize, to: usize) -> [u32; 2] {
            let mut start = u32::MAX;
            let mut end = 0u32;
            let mut k = from;
            while k < to {
                let a = lo[k];
                let b = hi[k];
                if a < start {
                    start = a;
                }
                if b > end {
                    end = b;
                }
                k = k + 1;
            }
            [start, end]
        }
        fn masked(start: u32, end: u32, lo: u32, hi: u32, yes: u32, no: u32) -> u32 {
            let above = if lo <= end { yes } else { no };
            if start <= hi { above } else { no }
        }
        fn sweep(f: &Field, at: usize, lo: u32, hi: u32) -> [u32; 2] {
            let n = f.leaves as usize;
            let stop = past(&f.value_lo, n, hi);
            if stop <= at {
                return [u32::MAX, 0];
            }
            let found = hull(&f.id_lo, &f.id_hi, at, stop);
            found
        }
        fn past(a: &[u32; 64], n: usize, x: u32) -> usize {
            if n <= 8 {
                let at = reached(&a, 8, x);
                return if at > n { n } else { at };
            }
            let at = reached(&a, 64, x);
            if at > n { n } else { at }
        }
        fn pair(f: &Field, lo: u32, hi: u32) -> [u32; 2] {
            if lo > f.value_hi[1] || f.value_lo[0] > hi {
                return [u32::MAX, 0];
            }
            let a = masked(f.value_lo[0], f.value_hi[0], lo, hi, f.id_lo[0], u32::MAX);
            let b = masked(f.value_lo[1], f.value_hi[1], lo, hi, f.id_lo[1], u32::MAX);
            let c = masked(f.value_lo[0], f.value_hi[0], lo, hi, f.id_hi[0], 0);
            let d = masked(f.value_lo[1], f.value_hi[1], lo, hi, f.id_hi[1], 0);
            let start = lower(a, b);
            let end = upper(c, d);
            [start, end]
        }
        fn enclose(f: &Field, lo: u32, hi: u32) -> [u32; 2] {
            let n = f.leaves as usize;
            if n < 3 {
                return pair(&f, lo, hi);
            }
            let at = locate(&f.value_hi, n, lo);
            let start = f.value_lo[if at < 63 { at } else { 63 }];
            if start > hi || at >= n {
                return [u32::MAX, 0];
            }
            let next = if at < 63 { at + 1 } else { at };
            if at == next || f.value_lo[next] > hi {
                let start = f.id_lo[at];
                let end = f.id_hi[at];
                return [start, end];
            }
            sweep(&f, at, lo, hi)
        }
        pub fn predict(f: &Field, lo: u32, hi: u32) -> [u32; 2] {
            if f.leaves > 64 {
                return [u32::MAX, 0];
            }
            if lo > hi {
                return [u32::MAX, 0];
            }
            if f.leaves == 1 {
                if f.value_lo[0] <= hi && lo <= f.value_hi[0] {
                    return [f.id_lo[0], f.id_hi[0]];
                }
                return [u32::MAX, 0];
            }
            let found = enclose(&f, lo, hi);
            found
        }
        fn seek(ids: &[u32; 16], n: usize, id: u32) -> usize {
            let mut j = n;
            while j > 0 && ids[j - 1] > id {
                j = j - 1;
            }
            j
        }
        fn put(a: &mut [u32; 16], n: usize, at: usize, x: u32) {
            let mut j = n;
            while j > at {
                a[j] = a[j - 1];
                j = j - 1;
            }
            a[at] = x;
        }
        fn add(ids: &mut [u32; 16], n: usize, front: usize, first: u32, last: u32, id: u32) -> [usize; 2] {
            let at = seek(&ids, n, id);
            if at > 0 && ids[at - 1] == id {
                return [n, front];
            }
            put(&mut ids, n, at, id);
            let next = if id < first { front + 1 } else { front };
            [n + 1, next]
        }
        pub fn windows(
            f: &Field,
            lo: u32,
            hi: u32,
            first: u32,
            last: u32,
            ids: &mut [u32; 16],
        ) -> [u32; 2] {
            let m = f.exceptions as usize;
            if m > 16 {
                return [17, 0];
            }
            let mut n = 0usize;
            let mut front = 0usize;
            let mut k = 0usize;
            while k < m {
                let x = f.points[k];
                let id = f.owners[k];
                if lo <= x && x <= hi && (id < first || id > last) {
                    let step = add(&mut ids, n, front, first, last, id);
                    n = step[0];
                    front = step[1];
                } else {
                }
                k = k + 1;
            }
            [n as u32, front as u32]
        }
        pub fn domain(
            lower_kind: u32,
            start: u32,
            upper_kind: u32,
            end: u32,
            lo: &mut u32,
            hi: &mut u32,
        ) -> u8 {
            if lower_kind > 2 || upper_kind > 2 {
                return 0;
            }
            if lower_kind == 2 && start == u32::MAX {
                return 0;
            }
            if upper_kind == 2 && end == 0 {
                return 0;
            }
            let first = if lower_kind == 0 { 0 } else if lower_kind == 1 { start } else { start + 1 };
            let last = if upper_kind == 0 { u32::MAX } else if upper_kind == 1 { end } else { end - 1 };
            lo = first;
            hi = last;
            1
        }
        pub fn allowance(rows: u64, cap: u64, first: u32, last: u32) -> u32 {
            if rows < 256 || rows > cap {
                return 0;
            }
            let extent = if first <= last { last - first } else { 0 };
            extent / 2 + 1
        }
        pub fn prefer(first: u32, last: u32, limit: &mut u32) -> u8 {
            let span = if first <= last { last - first } else { 0 };
            if span >= limit {
                return 0;
            }
            limit = span;
            1
        }
    """)
    # The three functions that Rust inlines, with their machine arithmetic.
    exactly(read(INLINE), """
        const _: () = assert!(usize::BITS == 64);
        #[inline(always)]
        #[allow(unused_mut, unused_variables, unused_assignments)]
        #[allow(clippy::needless_return, clippy::too_many_arguments)]
        pub fn makoto_6kasumi_5field_allowance(v0: u64, v1: u64, v2: u32, v3: u32) -> u32 {
            let mut v4: bool;
            let mut v5: bool;
            let mut v6: bool;
            let mut v7: bool;
            let mut v8: u32;
            let mut v9: u32;
            let mut v10: u32;
            let mut v11: u32;
            v4 = v0 < 256u64;
            if v4 {
                v5 = true;
            }
            else {
                v6 = v0 > v1;
                v5 = v6;
            }
            if v5 {
                return 0u32;
            }
            v7 = v2 <= v3;
            if v7 {
                v8 = (v3).wrapping_sub(v2);
            }
            else {
                v8 = 0u32;
            }
            v9 = v8;
            v10 = v9 / 2u32;
            v11 = (v10).wrapping_add(1u32);
            return v11;
        }
        const _: () = assert!(usize::BITS == 64);
        #[inline(always)]
        #[allow(unused_mut, unused_variables, unused_assignments)]
        #[allow(clippy::needless_return, clippy::too_many_arguments)]
        pub fn makoto_6kasumi_5field_domain(v0: u32, v1: u32, v2: u32, v3: u32, v4: &mut u32, v5: &mut u32) -> u8 {
            let mut v6: bool;
            let mut v7: bool;
            let mut v8: bool;
            let mut v9: bool;
            let mut v10: bool;
            let mut v11: bool;
            let mut v12: bool;
            let mut v13: bool;
            let mut v14: bool;
            let mut v15: bool;
            let mut v16: u32;
            let mut v17: bool;
            let mut v18: u32;
            let mut v19: u32;
            let mut v20: bool;
            let mut v21: u32;
            let mut v22: bool;
            let mut v23: u32;
            let mut v24: u32;
            v6 = v0 > 2u32;
            if v6 {
                v7 = true;
            }
            else {
                v8 = v2 > 2u32;
                v7 = v8;
            }
            if v7 {
                return 0u8;
            }
            v9 = v0 == 2u32;
            if v9 {
                v11 = v1 == 4294967295u32;
                v10 = v11;
            }
            else {
                v10 = false;
            }
            if v10 {
                return 0u8;
            }
            v12 = v2 == 2u32;
            if v12 {
                v14 = v3 == 0u32;
                v13 = v14;
            }
            else {
                v13 = false;
            }
            if v13 {
                return 0u8;
            }
            v15 = v0 == 0u32;
            if v15 {
                v16 = 0u32;
            }
            else {
                v17 = v0 == 1u32;
                if v17 {
                    v18 = v1;
                }
                else {
                    v18 = (v1).wrapping_add(1u32);
                }
                v16 = v18;
            }
            v19 = v16;
            v20 = v2 == 0u32;
            if v20 {
                v21 = 4294967295u32;
            }
            else {
                v22 = v2 == 1u32;
                if v22 {
                    v23 = v3;
                }
                else {
                    v23 = (v3).wrapping_sub(1u32);
                }
                v21 = v23;
            }
            v24 = v21;
            *v4 = v19;
            *v5 = v24;
            return 1u8;
        }
        const _: () = assert!(usize::BITS == 64);
        #[inline(always)]
        #[allow(unused_mut, unused_variables, unused_assignments)]
        #[allow(clippy::needless_return, clippy::too_many_arguments)]
        pub fn makoto_6kasumi_5field_prefer(v0: u32, v1: u32, v2: &mut u32) -> u8 {
            let mut v3: bool;
            let mut v4: u32;
            let mut v5: u32;
            let mut v6: bool;
            v3 = v0 <= v1;
            if v3 {
                v4 = (v1).wrapping_sub(v0);
            }
            else {
                v4 = 0u32;
            }
            v5 = v4;
            v6 = v5 >= *v2;
            if v6 {
                return 0u8;
            }
            *v2 = v5;
            return 1u8;
        }
    """)


def check_binding():
    # Everything before the accessors that only tests use.
    src = read(BINDING)
    exactly(src[:at(src, "#[cfg(test)] impl State")], """
        use super::{EXCEPTIONS, Interval, LEAVES};
        mod inline {
            include!("../../makoto/field/inline.rs");
        }
        #[repr(C)]
        struct Words<const N: usize>([u32; N]);
        unsafe extern "C" {
            safe fn makoto_6kasumi_5field_fit(field: &mut State, x: u32, id: u32) -> Words<3>;
            safe fn makoto_6kasumi_5field_predict(field: &State, lo: u32, hi: u32) -> Words<2>;
            safe fn makoto_6kasumi_5field_windows(
                field: &State,
                lo: u32,
                hi: u32,
                first: u32,
                last: u32,
                ids: &mut [u32; EXCEPTIONS],
            ) -> Words<2>;
        }
        #[derive(Clone, Debug)]
        #[repr(C)]
        pub(super) struct State {
            value_lo: [u32; LEAVES],
            value_hi: [u32; LEAVES],
            id_lo: [u32; LEAVES],
            id_hi: [u32; LEAVES],
            points: [u32; EXCEPTIONS],
            owners: [u32; EXCEPTIONS],
            leaves: u32,
            exceptions: u32,
        }
        const _: () = assert!(size_of::<State>() == 4 * (4 * LEAVES + 2 * EXCEPTIONS + 2));
        pub(super) const INVALID: u32 = 67;
        impl State {
            pub(super) fn new() -> Self {
                Self {
                    value_lo: [u32::MAX; LEAVES],
                    value_hi: [u32::MAX; LEAVES],
                    id_lo: [u32::MAX; LEAVES],
                    id_hi: [0; LEAVES],
                    points: [0; EXCEPTIONS],
                    owners: [0; EXCEPTIONS],
                    leaves: 0,
                    exceptions: 0,
                }
            }
            #[inline]
            pub(super) fn fit(&mut self, x: u32, id: u32) {
                let Words([_, action, _]) = makoto_6kasumi_5field_fit(self, x, id);
                debug_assert_ne!(action, INVALID);
            }
            #[inline]
            pub(super) fn predict(&self, values: Interval) -> Option<Interval> {
                let Words([lo, hi]) = makoto_6kasumi_5field_predict(self, values.lo, values.hi);
                (lo <= hi).then_some(Interval { lo, hi })
            }
            #[inline]
            pub(super) fn windows<'a>(
                &self,
                values: Interval,
                main: Option<Interval>,
                ids: &'a mut [u32; EXCEPTIONS],
            ) -> Windows<'a> {
                let Words([count, front]) = if self.exceptions == 0 {
                    Words([0, 0])
                } else {
                    let outer = main.unwrap_or(Interval { lo: 1, hi: 0 });
                    makoto_6kasumi_5field_windows(self, values.lo, values.hi, outer.lo, outer.hi, ids)
                };
                Windows {
                    ids: &ids[..count as usize],
                    next: 0,
                    front: front as usize,
                    main,
                }
            }
        }
        pub(super) struct Windows<'a> {
            ids: &'a [u32],
            next: usize,
            front: usize,
            main: Option<Interval>,
        }
        impl Iterator for Windows<'_> {
            type Item = Interval;
            #[inline]
            fn next(&mut self) -> Option<Interval> {
                if self.next == self.front
                    && let Some(main) = self.main.take()
                {
                    return Some(main);
                }
                let id = *self.ids.get(self.next)?;
                self.next += 1;
                Some(Interval::point(id))
            }
        }
        #[derive(Clone, Copy)]
        pub(super) enum End {
            Unbounded,
            Included(u32),
            Excluded(u32),
        }
        impl End {
            fn parts(self) -> (u32, u32) {
                match self {
                    Self::Unbounded => (0, 0),
                    Self::Included(x) => (1, x),
                    Self::Excluded(x) => (2, x),
                }
            }
        }
        #[inline]
        pub(super) fn domain(lower: End, upper: End) -> Option<Interval> {
            let ((lower, start), (upper, end)) = (lower.parts(), upper.parts());
            let (mut lo, mut hi) = (0, 0);
            let known = inline::makoto_6kasumi_5field_domain(lower, start, upper, end, &mut lo, &mut hi);
            (known != 0).then_some(Interval { lo, hi })
        }
        #[inline]
        pub(super) fn allowance(rows: usize, cap: usize, extent: Interval) -> u32 {
            inline::makoto_6kasumi_5field_allowance(rows as u64, cap as u64, extent.lo, extent.hi)
        }
        #[inline]
        pub(super) fn prefer(main: Option<Interval>, limit: &mut u32) -> bool {
            let main = main.unwrap_or(Interval::point(0));
            inline::makoto_6kasumi_5field_prefer(main.lo, main.hi, limit) != 0
        }
    """)
    at(read(BUILD), """
        #[cfg(feature = "learned-scan")]
        ("field", "makoto/field/field.c"),
    """)


def check_planner():
    src = read(PLANNER)
    for fragment in (
        """
            const FIELDS: usize = 4;
            const LEAVES: usize = 64;
            const EXCEPTIONS: usize = 16;
        """,
        """
            fn number(value: &Value) -> Option<u32> {
                value.as_u64()?.try_into().ok()
            }
        """,
        """
            fn domain(test: &Test<'_>) -> Option<Interval> {
                let end = |bound: &Bound<&Value>| {
                    Some(match bound {
                        Bound::Unbounded => End::Unbounded,
                        Bound::Included(v) => End::Included(number(v)?),
                        Bound::Excluded(v) => End::Excluded(number(v)?),
                    })
                };
                match test {
                    Test::Eq(v) => Some(Interval::point(number(v)?)),
                    Test::Range { lower, upper } => field::domain(end(lower)?, end(upper)?),
                    _ => None,
                }
            }
        """,
        """
            struct Field {
                path: String,
                state: State,
            }
        """,
        """
            pub(super) struct Model {
                prefix: String,
                width: usize,
                extent: Interval,
                rows: usize,
                fields: Vec<Field>,
            }
        """,
        """
            fn start(id: &str, body: &Value) -> Option<Self> {
                let prefix = id.trim_end_matches(|c: char| c.is_ascii_digit());
                let width = id.len() - prefix.len();
                if !(1..=10).contains(&width) {
                    return None;
                }
                let first = id[prefix.len()..].parse::<u32>().ok()?;
                let fields: Vec<_> = body
                    .as_object()?
                    .iter()
                    .take(32)
                    .filter(|(key, v)| key.len() <= 64 && !key.contains(['/', '~']) && number(v).is_some())
                    .take(FIELDS)
                    .map(|(key, _)| Field {
                        path: format!("/{key}"),
                        state: State::new(),
                    })
                    .collect();
                (!fields.is_empty()).then(|| Self {
                    prefix: prefix.to_owned(),
                    width,
                    extent: Interval::point(first),
                    rows: 0,
                    fields,
                })
            }
        """,
        """
            fn add(&mut self, id: &str, body: &Value) -> Option<()> {
                let suffix = id.strip_prefix(&self.prefix)?;
                if suffix.len() != self.width || !suffix.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let id = suffix.parse::<u32>().ok()?;
                self.extent = self.extent.union(Interval::point(id));
                self.rows = self.rows.checked_add(1)?;
                self.fields.retain_mut(|field| {
                    let Some(actual) = allocation::pointer(body, &field.path) else {
                        return true;
                    };
                    if let Some(x) = number(actual) {
                        field.state.fit(x, id);
                    } else if actual.is_number() {
                        return false;
                    }
                    true
                });
                (!self.fields.is_empty()).then_some(())
            }
        """,
        """
            pub(super) fn observe(&mut self, id: &str, record: Record<'_>) {
                let Record::Live(document) = record else {
                    *self = Self::Disabled;
                    return;
                };
                if matches!(self, Self::Pending) {
                    *self = match Model::start(id, &document.body) {
                        Some(model) => Self::Active(Arc::new(model)),
                        None => Self::Disabled,
                    };
                }
                if let Self::Active(model) = self
                    && Arc::make_mut(model).add(id, &document.body).is_none()
                {
                    *self = Self::Disabled;
                }
            }
        """,
        """
            pub(super) fn update(&mut self, delta: DocumentDelta<'_>) {
                if delta.old.is_some()
                    && let Self::Active(model) = self
                {
                    let m = Arc::make_mut(model);
                    let Some(rows) = m.rows.checked_sub(1) else {
                        *self = Self::Disabled;
                        return;
                    };
                    m.rows = rows;
                }
                if let Some(record) = delta.new {
                    self.observe(delta.id, record);
                }
            }
        """,
        """
            pub(super) fn plan(&self, node: &Node<'_>, cap: usize) -> Option<Prediction<'_>> {
                let Self::Active(model) = self else {
                    return None;
                };
                #[cfg(test)]
                if model.fields[0].state.is_rust() {
                    return reference::plan(model, node, cap);
                }
                let mut limit = field::allowance(model.rows, cap, model.extent);
                if limit == 0 {
                    return None;
                }
                let mut best = None;
                model.predict(node, &mut limit, &mut best);
                best
            }
        """,
        """
            pub(super) struct Prediction<'a> {
                model: &'a Model,
                field: &'a State,
                main: Option<Interval>,
                values: Interval,
            }
        """,
        """
            fn predict<'a>(
                &'a self,
                filter: &Node<'_>,
                limit: &mut u32,
                best: &mut Option<Prediction<'a>>,
            ) {
                match filter {
                    Node::Leaf { path, test } => {
                        if let Some(values) = domain(test)
                            && let Some(field) = self.fields.iter().find(|f| f.path == *path)
                        {
                            let field = &field.state;
                            let main = field.predict(values);
                            if field::prefer(main, limit) {
                                *best = Some(Prediction {
                                    model: self,
                                    field,
                                    main,
                                    values,
                                });
                            }
                        }
                    }
                    Node::And(nodes) => {
                        for node in nodes {
                            self.predict(node, limit, best);
                        }
                    }
                    _ => {}
                }
            }
        """,
        """
            fn windows<'a>(
                &self,
                ids: &'a mut [u32; EXCEPTIONS],
            ) -> impl Iterator<Item = Interval> + use<'a> {
                self.field.windows(self.values, self.main, ids)
            }
        """,
        """
            struct Interval {
                lo: u32,
                hi: u32,
            }
            impl Interval {
                fn point(x: u32) -> Self {
                    Self { lo: x, hi: x }
                }
                fn union(self, other: Self) -> Self {
                    Self {
                        lo: model::makoto_6kasumi_5model_lower(self.lo, other.lo),
                        hi: model::makoto_6kasumi_5model_upper(self.hi, other.hi),
                    }
                }
            }
        """,
        # Only the windows select candidates.
        """
            let mut ids = [0; EXCEPTIONS];
            for (i, window) in self.windows(&mut ids).enumerate() {
                cancellation.check()?;
                let lo = self.model.key(window.lo);
                let hi = self.model.key(window.hi);
                if indexes.logical_ids.is_none() {
                    let bounds = (Bound::Included(lo.as_str()), Bound::Included(hi.as_str()));
        """,
    ):
        at(src, fragment)
    # The binding drives the state. No other call changes it.
    if src.count("fit") != 1 or src.count("State") != 5:
        raise ValueError("another use of the field state")
    filters = read(FILTER)
    at(filters, """
        pub(crate) enum Node<'a> {
            All,
            Leaf { path: &'a str, test: Test<'a> },
            And(Vec<Node<'a>>),
            Or(Vec<Node<'a>>),
            Not(Box<Node<'a>>),
        }
    """)
    at(filters, """
        pub(crate) enum Test<'a> {
            Eq(&'a Value),
            In(&'a [Value]),
            Range {
                lower: Bound<&'a Value>,
                upper: Bound<&'a Value>,
            },
            Exists(bool),
            Contains(&'a Value),
        }
    """)


def check_reference():
    # The state wrapper between both halves dispatches tests and benchmarks.
    src = read(REFERENCE)
    exactly(src[:at(src, "enum Windows<'a, R>")], """
        use super::{EXCEPTIONS, Interval, LEAVES, Model, Prediction, field, number};
        use crate::{
            paired_bench::Learned,
            structured::{Node, Test},
        };
        use std::ops::Bound;
        pub(super) const MIN_ROWS: usize = 256;
        pub(super) fn union(a: Interval, b: Interval) -> Interval {
            Interval {
                lo: a.lo.min(b.lo),
                hi: a.hi.max(b.hi),
            }
        }
        pub(super) fn span(r: Interval) -> u32 {
            r.hi.saturating_sub(r.lo)
        }
        pub(super) fn overlaps(a: Interval, b: Interval) -> bool {
            a.lo.max(b.lo) <= a.hi.min(b.hi)
        }
        pub(super) fn distance(r: Interval, id: u32) -> u32 {
            if r.lo > r.hi {
                0
            } else {
                id.abs_diff(id.clamp(r.lo, r.hi))
            }
        }
        pub(super) fn outlier(r: Interval, id: u32) -> bool {
            let distance = distance(r, id);
            distance > 4096 && u64::from(distance) > 4 * u64::from(span(r))
        }
        pub(super) fn domain(test: &Test<'_>) -> Option<Interval> {
            match test {
                Test::Eq(v) => Some(Interval::point(number(v)?)),
                Test::Range { lower, upper } => Some(Interval {
                    lo: match lower {
                        Bound::Unbounded => 0,
                        Bound::Included(v) => number(v)?,
                        Bound::Excluded(v) => number(v)?.checked_add(1)?,
                    },
                    hi: match upper {
                        Bound::Unbounded => u32::MAX,
                        Bound::Included(v) => number(v)?,
                        Bound::Excluded(v) => number(v)?.checked_sub(1)?,
                    },
                }),
                _ => None,
            }
        }
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(super) struct Leaf {
            pub(super) values: Interval,
            pub(super) ids: Interval,
        }
        #[derive(Clone, Debug, Default)]
        pub(super) struct Field {
            pub(super) leaves: Vec<Leaf>,
            pub(super) exceptions: Vec<(u32, u32)>,
        }
        impl Field {
            pub(super) fn fit(&mut self, x: u32, id: u32) {
                let leaves = &mut self.leaves;
                let at = leaves.partition_point(|leaf| leaf.values.hi < x);
                if let Some(leaf) = leaves.get_mut(at).filter(|leaf| leaf.values.lo <= x) {
                    if self.exceptions.len() < EXCEPTIONS && outlier(leaf.ids, id) {
                        self.exceptions.push((x, id));
                    } else {
                        leaf.ids = union(leaf.ids, Interval::point(id));
                    }
                    return;
                }
                leaves.insert(
                    at,
                    Leaf {
                        values: Interval::point(x),
                        ids: Interval::point(id),
                    },
                );
                if leaves.len() > LEAVES {
                    let at = (0..LEAVES)
                        .min_by_key(|&i| span(union(leaves[i].ids, leaves[i + 1].ids)))
                        .expect("at least two leaves");
                    let right = leaves.remove(at + 1);
                    let left = &mut leaves[at];
                    left.values = union(left.values, right.values);
                    left.ids = union(left.ids, right.ids);
                }
            }
            pub(super) fn predict(&self, values: Interval) -> Option<Interval> {
                self.leaves
                    .iter()
                    .filter(|leaf| overlaps(leaf.values, values))
                    .map(|leaf| leaf.ids)
                    .reduce(union)
            }
            pub(super) fn windows(
                &self,
                values: Interval,
                main: Option<Interval>,
            ) -> impl Iterator<Item = Interval> + use<> {
                let mut all = [Interval::point(0); EXCEPTIONS + 1];
                let mut used = 0;
                if let Some(range) = main {
                    all[0] = range;
                    used = 1;
                }
                for &(value, id) in &self.exceptions {
                    if overlaps(values, Interval::point(value))
                        && !all[..used].iter().any(|&r| distance(r, id) == 0)
                    {
                        all[used] = Interval::point(id);
                        used += 1;
                    }
                }
                all[..used].sort_unstable_by_key(|r| r.lo);
                all.into_iter().take(used)
            }
        }
    """)
    exactly(src[at(src, "pub(super) fn plan<'a>"):], """
        pub(super) fn plan<'a>(model: &'a Model, node: &Node<'_>, cap: usize) -> Option<Prediction<'a>> {
            if !(MIN_ROWS..=cap).contains(&model.rows) {
                return None;
            }
            let best = predict(model, node)?;
            if width(&best) > span(model.extent) / 2 {
                return None;
            }
            Some(best)
        }
        fn width(prediction: &Prediction<'_>) -> u32 {
            prediction.main.map_or(0, span)
        }
        fn predict<'a>(model: &'a Model, filter: &Node<'_>) -> Option<Prediction<'a>> {
            match filter {
                Node::Leaf { path, test } => {
                    let values = domain(test)?;
                    let field = &model.fields.iter().find(|f| f.path == *path)?.state;
                    Some(Prediction {
                        model,
                        field,
                        main: field.predict(values),
                        values,
                    })
                }
                Node::And(nodes) => nodes
                    .iter()
                    .filter_map(|node| predict(model, node))
                    .min_by_key(width),
                _ => None,
            }
        }
    """)


# ---- The contracts and what the Lean model says about them ----

FIRST = f"""
        const FIRST: Field = Field {{
            value_lo: [5, {"4294967295, " * 63}],
            value_hi: [5, {"4294967295, " * 63}],
            id_lo: [7, {"4294967295, " * 63}],
            id_hi: [7, {"0, " * 63}],
            points: [0; 16],
            owners: [0; 16],
            leaves: 1,
            exceptions: 0,
        }};
"""

# The complete contract file in order. Each group names the declaration of
# Kasumi.LearnedField that states or proves its counterpart over the model.
# A changed clause leaves the generated code alone and still verifies, so no
# other tool reports it. Review the Lean statement before changing a group.
CONTRACT = (
    ("Source.State", """
        pub struct Field {
            pub value_lo: [u32; 64],
            pub value_hi: [u32; 64],
            pub id_lo: [u32; 64],
            pub id_hi: [u32; 64],
            pub points: [u32; 16],
            pub owners: [u32; 16],
            pub leaves: u32,
            pub exceptions: u32,
        }
    """),
    ("Ordered", """
        pub spec fn ascending(lo: Seq<u32>, hi: Seq<u32>, n: int) -> bool
            requires 0 <= n && n <= lo.len() && n <= hi.len()
        {
            (forall |k in 0..n| lo[k] <= hi[k]) && (forall |k in 1..n| hi[k - 1] < lo[k])
        }
        pub spec fn upright(lo: Seq<u32>, hi: Seq<u32>, n: int) -> bool
            requires 0 <= n && n <= lo.len() && n <= hi.len()
        {
            forall |k in 0..n| lo[k] <= hi[k]
        }
        pub spec fn vacant(a: Seq<u32>, n: int, x: int) -> bool
            requires 0 <= n
        {
            forall |k in n..a.len()| a[k] == x
        }
    """),
    ("Valid", """
        pub spec fn valid(f: Field) -> bool {
            f.leaves <= 64
                && f.exceptions <= 16
                && ascending(f.value_lo@, f.value_hi@, f.leaves as int)
                && upright(f.id_lo@, f.id_hi@, f.leaves as int)
                && vacant(f.value_lo@, f.leaves as int, 4294967295)
                && vacant(f.value_hi@, f.leaves as int, 4294967295)
                && vacant(f.id_lo@, f.leaves as int, 4294967295)
                && vacant(f.id_hi@, f.leaves as int, 0)
        }
    """),
    ("Ordered.rising", """
        pub spec fn rising(a: Seq<u32>, n: int) -> bool
            requires 0 <= n && n <= a.len()
        {
            forall |k in 1..n| a[k - 1] <= a[k]
        }
    """),
    ("Source.below", """
        pub spec fn under(a: Seq<u32>, n: int, x: int) -> int
            requires 0 <= n && n <= a.len()
            decreases n
        {
            if n <= 0 { 0 } else if a[n - 1] < x { under(a, n - 1, x) + 1 } else { under(a, n - 1, x) }
        }
    """),
    ("locate_spec", """
        pub spec fn splits(a: Seq<u32>, n: int, x: int, at: int) -> bool
            requires 0 <= at && at <= n && n <= a.len()
        {
            (forall |k in 0..at| a[k] < x) && (forall |k in at..n| x <= a[k])
        }
    """),
    ("Effect", """
        pub spec fn same(a: Seq<u32>, b: Seq<u32>) -> bool
            requires a.len() == b.len()
        {
            forall |k in 0..a.len()| a[k] == b[k]
        }
    """),
    ("cost_eq", """
        pub spec fn spans(w: int, lo: int, hi: int, next_lo: int, next_hi: int) -> bool {
            0 <= w
                && hi - lo <= w
                && hi - next_lo <= w
                && next_hi - lo <= w
                && next_hi - next_lo <= w
                && (w == 0
                    || w == hi - lo
                    || w == hi - next_lo
                    || w == next_hi - lo
                    || w == next_hi - next_lo)
        }
    """),
    ("First", """
        pub spec fn reaches(w: int, lo: int, hi: int, next_lo: int, next_hi: int) -> bool {
            w <= 0 || w <= hi - lo || w <= hi - next_lo || w <= next_hi - lo || w <= next_hi - next_lo
        }
    """),
    ("price", """
        pub spec fn priced(lo: Seq<u32>, hi: Seq<u32>, at: int, id: int, cut: int, w: int) -> bool
            requires 0 <= at && at <= 64 && 0 <= cut && cut < 64 && lo.len() == 64 && hi.len() == 64
        {
            (cut + 1 < at
                ==> spans(w, lo[cut] as int, hi[cut] as int, lo[cut + 1] as int, hi[cut + 1] as int))
                && (cut + 1 == at ==> spans(w, lo[cut] as int, hi[cut] as int, id, id))
                && (cut == at ==> spans(w, id, id, lo[cut] as int, hi[cut] as int))
                && (cut > at
                    ==> spans(w, lo[cut - 1] as int, hi[cut - 1] as int, lo[cut] as int, hi[cut] as int))
        }
    """),
    ("First", """
        pub spec fn ahead(lo: Seq<u32>, hi: Seq<u32>, at: int, cut: int, w: int) -> bool
            requires lo.len() == 64 && hi.len() == 64
        {
            forall |k in 0..63|
                k + 1 < at
                    ==> reaches(w, lo[k] as int, hi[k] as int, lo[k + 1] as int, hi[k + 1] as int)
                        && (k < cut
                            ==> reaches(
                                w + 1,
                                lo[k] as int,
                                hi[k] as int,
                                lo[k + 1] as int,
                                hi[k + 1] as int,
                            ))
        }
        pub spec fn behind(lo: Seq<u32>, hi: Seq<u32>, at: int, cut: int, w: int) -> bool
            requires lo.len() == 64 && hi.len() == 64
        {
            forall |k in 0..63|
                k >= at
                    ==> reaches(w, lo[k] as int, hi[k] as int, lo[k + 1] as int, hi[k + 1] as int)
                        && (k + 1 < cut
                            ==> reaches(
                                w + 1,
                                lo[k] as int,
                                hi[k] as int,
                                lo[k + 1] as int,
                                hi[k + 1] as int,
                            ))
        }
        pub spec fn beside(lo: Seq<u32>, hi: Seq<u32>, at: int, id: int, cut: int, w: int) -> bool
            requires 0 <= at && at <= 64 && lo.len() == 64 && hi.len() == 64
        {
            (at > 0
                ==> reaches(w, lo[at - 1] as int, hi[at - 1] as int, id, id)
                    && (at - 1 < cut ==> reaches(w + 1, lo[at - 1] as int, hi[at - 1] as int, id, id)))
                && (at < 64
                    ==> reaches(w, id, id, lo[at] as int, hi[at] as int)
                        && (at < cut ==> reaches(w + 1, id, id, lo[at] as int, hi[at] as int)))
        }
    """),
    ("glue", """
        pub spec fn merged(a: Seq<u32>, b: Seq<u32>, at: int, x: int, cut: int) -> bool
            requires 0 <= at && at <= 64 && 0 <= cut && cut < 64 && a.len() == 64 && b.len() == 64
        {
            (forall |k in 0..cut| k < at ==> b[k] == a[k])
                && (forall |k in 0..cut| k > at ==> b[k] == a[k - 1])
                && (at < cut ==> b[at] == x)
                && (forall |k in cut + 1..64| k + 1 < at ==> b[k] == a[k + 1])
                && (forall |k in cut + 1..64| k + 1 > at ==> b[k] == a[k])
                && (cut + 1 < at ==> b[at - 1] == x)
        }
    """),
    ("Source.pick", """
        pub spec fn entry(a: Seq<u32>, at: int, x: int, k: int, v: int) -> bool
            requires 0 <= at && at <= 64 && 0 <= k && k <= 64 && a.len() == 64
        {
            (k < at ==> v == a[k]) && (k == at ==> v == x) && (k > at ==> v == a[k - 1])
        }
    """),
    ("joined", """
        pub spec fn smaller(a: Seq<u32>, at: int, x: int, cut: int, v: int) -> bool
            requires 0 <= at && at <= 64 && 0 <= cut && cut < 64 && a.len() == 64
        {
            (cut + 1 < at ==> v <= a[cut] && v <= a[cut + 1] && (v == a[cut] || v == a[cut + 1]))
                && (cut + 1 == at ==> v <= a[cut] && v <= x && (v == a[cut] || v == x))
                && (cut == at ==> v <= x && v <= a[cut] && (v == x || v == a[cut]))
                && (cut > at ==> v <= a[cut - 1] && v <= a[cut] && (v == a[cut - 1] || v == a[cut]))
        }
        pub spec fn larger(a: Seq<u32>, at: int, x: int, cut: int, v: int) -> bool
            requires 0 <= at && at <= 64 && 0 <= cut && cut < 64 && a.len() == 64
        {
            (cut + 1 < at ==> v >= a[cut] && v >= a[cut + 1] && (v == a[cut] || v == a[cut + 1]))
                && (cut + 1 == at ==> v >= a[cut] && v >= x && (v == a[cut] || v == x))
                && (cut == at ==> v >= x && v >= a[cut] && (v == x || v == a[cut]))
                && (cut > at ==> v >= a[cut - 1] && v >= a[cut] && (v == a[cut - 1] || v == a[cut]))
        }
    """),
    ("least_spec", """
        pub spec fn floor(a: Seq<u32>, n: int) -> int
            requires 0 <= n && n <= a.len()
            decreases n
        {
            if n <= 0 {
                4294967295
            } else if a[n - 1] < floor(a, n - 1) {
                a[n - 1] as int
            } else {
                floor(a, n - 1)
            }
        }
    """),
    ("inserted", """
        pub spec fn opened(a: Seq<u32>, b: Seq<u32>, n: int, at: int, x: int) -> bool
            requires 0 <= at && at <= n && n < 64 && a.len() == 64 && b.len() == 64
        {
            b[at] == x
                && (forall |k in 0..at| b[k] == a[k])
                && (forall |k in at..n| b[k + 1] == a[k])
                && (forall |k in n + 1..64| b[k] == a[k])
        }
    """),
    ("Far", """
        pub spec fn distant(id: int, lo: int, hi: int) -> bool {
            lo <= hi
                && ((lo - id > 4096 && lo - id > 4 * (hi - lo))
                    || (id - hi > 4096 && id - hi > 4 * (hi - lo)))
        }
    """),
    ("Slot", """
        pub spec fn hit(f: Field, x: int, at: int) -> bool
            requires 0 <= at && at <= 64
        {
            at < f.leaves && at < 64 && f.value_lo[at] <= x
        }
    """),
    ("joined_held", """
        pub spec fn nested(
            lo: Seq<u32>,
            hi: Seq<u32>,
            new_lo: Seq<u32>,
            new_hi: Seq<u32>,
            n: int,
            at: int,
            step: int,
        ) -> bool
            requires 0 <= n && n <= 64 && 0 <= step && (step == 64 ==> n < 64)
            requires lo.len() == 64 && hi.len() == 64 && new_lo.len() == 64 && new_hi.len() == 64
        {
            (forall |k in 0..n|
                step > 64
                    || (step == 64 && k < at)
                    || (step < 64 && k < at && k <= step)
                    || (step < 64 && k >= at && k >= step)
                    ==> new_lo[k] <= lo[k] && hi[k] <= new_hi[k])
                && (forall |k in 0..n|
                    (step == 64 && k >= at) || (step < 64 && k >= at && k < step)
                        ==> new_lo[k + 1] <= lo[k] && hi[k] <= new_hi[k + 1])
                && (forall |k in 0..n|
                    step < 64 && k < at && k > step ==> new_lo[k - 1] <= lo[k] && hi[k] <= new_hi[k - 1])
        }
    """),
    ("effect_new", """
        pub spec fn home(lo: Seq<u32>, hi: Seq<u32>, at: int, step: int, x: int) -> bool
            requires 0 <= at && at <= 64 && 0 <= step && (at == 64 ==> step < 64)
            requires lo.len() == 64 && hi.len() == 64
        {
            (at <= step ==> lo[at] <= x && x <= hi[at])
                && (at > step ==> lo[at - 1] <= x && x <= hi[at - 1])
        }
    """),
    (None, """
        const EMPTY: Field = Field {
            value_lo: [4294967295; 64],
            value_hi: [4294967295; 64],
            id_lo: [4294967295; 64],
            id_hi: [0; 64],
            points: [0; 16],
            owners: [0; 16],
            leaves: 0,
            exceptions: 0,
        };
    """),
    ("Effect", """
        pub spec fn same_leaves(a: Field, b: Field) -> bool {
            a.leaves == b.leaves
                && same(a.value_lo@, b.value_lo@)
                && same(a.value_hi@, b.value_hi@)
                && same(a.id_lo@, b.id_lo@)
                && same(a.id_hi@, b.id_hi@)
        }
        pub spec fn same_exceptions(a: Field, b: Field) -> bool {
            a.exceptions == b.exceptions && same(a.points@, b.points@) && same(a.owners@, b.owners@)
        }
    """),
    ("Source.record", """
        pub spec fn recorded(a: Field, b: Field, x: int, id: int) -> bool {
            a.exceptions < 16
                && b.exceptions == a.exceptions + 1
                && b.points[a.exceptions] == x
                && b.owners[a.exceptions] == id
                && (forall |k in 0..16| k != a.exceptions ==> b.points[k] == a.points[k])
                && (forall |k in 0..16| k != a.exceptions ==> b.owners[k] == a.owners[k])
        }
    """),
    ("widen_apply", """
        pub spec fn widened(a: Field, b: Field, at: int, id: int) -> bool
            requires 0 <= at && at < 64
        {
            a.leaves == b.leaves
                && same(a.value_lo@, b.value_lo@)
                && same(a.value_hi@, b.value_hi@)
                && (forall |k in 0..64| k != at ==> b.id_lo[k] == a.id_lo[k])
                && (forall |k in 0..64| k != at ==> b.id_hi[k] == a.id_hi[k])
                && b.id_lo[at] <= id
                && b.id_lo[at] <= a.id_lo[at]
                && (b.id_lo[at] == id || b.id_lo[at] == a.id_lo[at])
                && b.id_hi[at] >= id
                && b.id_hi[at] >= a.id_hi[at]
                && (b.id_hi[at] == id || b.id_hi[at] == a.id_hi[at])
        }
    """),
    ("Held", """
        pub spec fn covered(
            value_lo: Seq<u32>,
            value_hi: Seq<u32>,
            id_lo: Seq<u32>,
            id_hi: Seq<u32>,
            n: int,
            x: int,
            id: int,
        ) -> bool
            requires 0 <= n && n <= value_lo.len() && n <= value_hi.len()
            requires n <= id_lo.len() && n <= id_hi.len()
            decreases n
        {
            if n <= 0 {
                false
            } else {
                (value_lo[n - 1] <= x && x <= value_hi[n - 1] && id_lo[n - 1] <= id && id <= id_hi[n - 1])
                    || covered(value_lo, value_hi, id_lo, id_hi, n - 1, x, id)
            }
        }
        pub spec fn listed(points: Seq<u32>, owners: Seq<u32>, n: int, x: int, id: int) -> bool
            requires 0 <= n && n <= points.len() && n <= owners.len()
            decreases n
        {
            if n <= 0 {
                false
            } else {
                (points[n - 1] == x && owners[n - 1] == id) || listed(points, owners, n - 1, x, id)
            }
        }
    """),
    ("Valid", """
        pub spec fn sized(f: Field) -> bool {
            f.leaves <= 64 && f.exceptions <= 16
        }
    """),
    ("Held", """
        pub spec fn leaf_holds(f: Field, x: int, id: int) -> bool
            requires sized(f)
        {
            covered(f.value_lo@, f.value_hi@, f.id_lo@, f.id_hi@, f.leaves as int, x, id)
        }
        pub spec fn exception_holds(f: Field, x: int, id: int) -> bool
            requires sized(f)
        {
            listed(f.points@, f.owners@, f.exceptions as int, x, id)
        }
    """),
    ("effect_keeps", """
        pub spec fn keeps(a: Field, b: Field) -> bool
            requires sized(a) && sized(b)
        {
            (forall |x: int, id: int| leaf_holds(a, x, id) ==> leaf_holds(b, x, id))
                && (forall |x: int, id: int| exception_holds(a, x, id) ==> exception_holds(b, x, id))
        }
    """),
    ("Meets", """
        pub spec fn meets(start: int, end: int, lo: int, hi: int) -> bool {
            lo <= hi && start <= hi && lo <= end
        }
    """),
    ("Bounds", """
        pub spec fn low(f: Field, n: int, lo: int, hi: int) -> int
            requires 0 <= n && n <= 64
            decreases n
        {
            if n <= 0 {
                4294967295
            } else if meets(f.value_lo[n - 1] as int, f.value_hi[n - 1] as int, lo, hi)
                && f.id_lo[n - 1] < low(f, n - 1, lo, hi) {
                f.id_lo[n - 1] as int
            } else {
                low(f, n - 1, lo, hi)
            }
        }
        pub spec fn high(f: Field, n: int, lo: int, hi: int) -> int
            requires 0 <= n && n <= 64
            decreases n
        {
            if n <= 0 {
                0
            } else if meets(f.value_lo[n - 1] as int, f.value_hi[n - 1] as int, lo, hi)
                && f.id_hi[n - 1] > high(f, n - 1, lo, hi) {
                f.id_hi[n - 1] as int
            } else {
                high(f, n - 1, lo, hi)
            }
        }
    """),
    ("hull_spec", """
        pub spec fn dip(a: Seq<u32>, from: int, to: int) -> int
            requires 0 <= from && 0 <= to && to <= a.len()
            decreases to
        {
            if to <= from {
                4294967295
            } else if a[to - 1] < dip(a, from, to - 1) {
                a[to - 1] as int
            } else {
                dip(a, from, to - 1)
            }
        }
        pub spec fn peak(a: Seq<u32>, from: int, to: int) -> int
            requires 0 <= from && 0 <= to && to <= a.len()
            decreases to
        {
            if to <= from {
                0
            } else if a[to - 1] > peak(a, from, to - 1) {
                a[to - 1] as int
            } else {
                peak(a, from, to - 1)
            }
        }
    """),
    (None, FIRST),
    (None, """
        const TOO_LONG: Field = Field {
            value_lo: [0; 64],
            value_hi: [0; 64],
            id_lo: [0; 64],
            id_hi: [0; 64],
            points: [0; 16],
            owners: [0; 16],
            leaves: 65,
            exceptions: 17,
        };
    """),
    ("Source.insert", """
        pub fn insert(f: &mut Field, at: usize, x: u32, id: u32) -> [u32; 3]
            ensures result[1] != 67 ==> result[0] == at
            ensures result[1] == 67 <==> old(f).leaves > 64 || at > old(f).leaves
            ensures result[1] <= 64 || result[1] == 67
            ensures result[1] == 67 ==> same_leaves(old(f), f)
            ensures same_exceptions(old(f), f)
            ensures result[1] == 64 <==> old(f).leaves < 64 && at <= old(f).leaves
    """),
    ("inserted", """
            ensures result[1] == 64 ==> old(f).leaves < 64 && f.leaves == old(f).leaves + 1
            ensures result[1] == 64
                ==> opened(old(f).value_lo@, f.value_lo@, old(f).leaves as int, at as int, x as int)
            ensures result[1] == 64
                ==> opened(old(f).value_hi@, f.value_hi@, old(f).leaves as int, at as int, x as int)
            ensures result[1] == 64
                ==> opened(old(f).id_lo@, f.id_lo@, old(f).leaves as int, at as int, id as int)
            ensures result[1] == 64
                ==> opened(old(f).id_hi@, f.id_hi@, old(f).leaves as int, at as int, id as int)
    """),
    ("merge_eq", """
            ensures result[1] < 64 ==> f.leaves == 64
    """),
    ("choose_first", """
            ensures result[1] < 64
                ==> priced(
                    old(f).id_lo@,
                    old(f).id_hi@,
                    at as int,
                    id as int,
                    result[1] as int,
                    result[2] as int,
                )
            ensures result[1] < 64
                ==> ahead(old(f).id_lo@, old(f).id_hi@, at as int, result[1] as int, result[2] as int)
            ensures result[1] < 64
                ==> behind(old(f).id_lo@, old(f).id_hi@, at as int, result[1] as int, result[2] as int)
            ensures result[1] < 64
                ==> beside(
                    old(f).id_lo@,
                    old(f).id_hi@,
                    at as int,
                    id as int,
                    result[1] as int,
                    result[2] as int,
                )
    """),
    ("merge_eq", """
            ensures result[1] < 64
                ==> merged(old(f).value_lo@, f.value_lo@, at as int, x as int, result[1] as int)
            ensures result[1] < 64
                ==> merged(old(f).value_hi@, f.value_hi@, at as int, x as int, result[1] as int)
            ensures result[1] < 64
                ==> merged(old(f).id_lo@, f.id_lo@, at as int, id as int, result[1] as int)
            ensures result[1] < 64
                ==> merged(old(f).id_hi@, f.id_hi@, at as int, id as int, result[1] as int)
            ensures result[1] < 64
                ==> entry(
                    old(f).value_lo@,
                    at as int,
                    x as int,
                    result[1] as int,
                    f.value_lo[result[1]] as int,
                )
            ensures result[1] < 64
                ==> entry(
                    old(f).value_hi@,
                    at as int,
                    x as int,
                    result[1] + 1,
                    f.value_hi[result[1]] as int,
                )
            ensures result[1] < 64
                ==> smaller(
                    old(f).id_lo@,
                    at as int,
                    id as int,
                    result[1] as int,
                    f.id_lo[result[1]] as int,
                )
            ensures result[1] < 64
                ==> larger(old(f).id_hi@, at as int, id as int, result[1] as int, f.id_hi[result[1]] as int)
    """),
    ("effect_keeps", """
            ensures valid(old(f))
                && at <= old(f).leaves
                && splits(old(f).value_hi@, old(f).leaves as int, x as int, at as int)
                && !hit(old(f), x as int, at as int)
                ==> valid(f) && keeps(old(f), f) && leaf_holds(f, x as int, id as int);
    """),
    (None, """
        example insert(TOO_LONG => TOO_LONG, 0, 5, 7) admits [0, 67, 0];
        example insert(EMPTY => FIRST, 0, 5, 8) forbids [0, 64, 0];
        example insert(FIRST => FIRST, 2, 5, 8) forbids [0, 64, 0];
    """),
    ("Source.fit", """
        pub fn fit(f: &mut Field, x: u32, id: u32) -> [u32; 3]
            ensures !sized(old(f))
                ==> result[1] == 67 && same_leaves(old(f), f) && same_exceptions(old(f), f)
    """),
    ("fit_effect", """
            ensures sized(old(f)) ==> result[0] <= old(f).leaves && result[1] <= 66 && sized(f)
    """),
    ("fit_valid", """
            ensures valid(old(f)) ==> valid(f)
    """),
    ("locate_spec", """
            ensures valid(old(f))
                ==> splits(old(f).value_hi@, old(f).leaves as int, x as int, result[0] as int)
    """),
    ("fit_effect", """
            ensures sized(old(f)) ==> (result[1] > 64 <==> hit(old(f), x as int, result[0] as int))
            ensures result[1] == 66
                ==> distant(id as int, old(f).id_lo[result[0]] as int, old(f).id_hi[result[0]] as int)
            ensures result[1] == 65 && old(f).exceptions < 16
                ==> !distant(id as int, old(f).id_lo[result[0]] as int, old(f).id_hi[result[0]] as int)
    """),
    ("Source.record", """
            ensures result[1] == 66 ==> recorded(old(f), f, x as int, id as int) && same_leaves(old(f), f)
    """),
    ("fit_effect", """
            ensures result[1] != 66 ==> same_exceptions(old(f), f)
    """),
    ("widen_apply", """
            ensures result[1] == 65 ==> widened(old(f), f, result[0] as int, id as int)
    """),
    ("inserted", """
            ensures result[1] == 64 ==> old(f).leaves < 64 && f.leaves == old(f).leaves + 1
            ensures result[1] == 64
                ==> opened(old(f).value_lo@, f.value_lo@, old(f).leaves as int, result[0] as int, x as int)
            ensures result[1] == 64
                ==> opened(old(f).value_hi@, f.value_hi@, old(f).leaves as int, result[0] as int, x as int)
            ensures result[1] == 64
                ==> opened(old(f).id_lo@, f.id_lo@, old(f).leaves as int, result[0] as int, id as int)
            ensures result[1] == 64
                ==> opened(old(f).id_hi@, f.id_hi@, old(f).leaves as int, result[0] as int, id as int)
    """),
    ("fit_effect", """
            ensures result[1] < 64 ==> old(f).leaves == 64 && f.leaves == 64
    """),
    ("choose_first", """
            ensures result[1] < 64
                ==> priced(
                    old(f).id_lo@,
                    old(f).id_hi@,
                    result[0] as int,
                    id as int,
                    result[1] as int,
                    result[2] as int,
                )
            ensures result[1] < 64
                ==> ahead(
                    old(f).id_lo@,
                    old(f).id_hi@,
                    result[0] as int,
                    result[1] as int,
                    result[2] as int,
                )
            ensures result[1] < 64
                ==> behind(
                    old(f).id_lo@,
                    old(f).id_hi@,
                    result[0] as int,
                    result[1] as int,
                    result[2] as int,
                )
            ensures result[1] < 64
                ==> beside(
                    old(f).id_lo@,
                    old(f).id_hi@,
                    result[0] as int,
                    id as int,
                    result[1] as int,
                    result[2] as int,
                )
    """),
    ("merge_eq", """
            ensures result[1] < 64
                ==> merged(old(f).value_lo@, f.value_lo@, result[0] as int, x as int, result[1] as int)
            ensures result[1] < 64
                ==> merged(old(f).value_hi@, f.value_hi@, result[0] as int, x as int, result[1] as int)
            ensures result[1] < 64
                ==> merged(old(f).id_lo@, f.id_lo@, result[0] as int, id as int, result[1] as int)
            ensures result[1] < 64
                ==> merged(old(f).id_hi@, f.id_hi@, result[0] as int, id as int, result[1] as int)
            ensures result[1] < 64
                ==> entry(
                    old(f).value_lo@,
                    result[0] as int,
                    x as int,
                    result[1] as int,
                    f.value_lo[result[1]] as int,
                )
            ensures result[1] < 64
                ==> entry(
                    old(f).value_hi@,
                    result[0] as int,
                    x as int,
                    result[1] + 1,
                    f.value_hi[result[1]] as int,
                )
            ensures result[1] < 64
                ==> smaller(
                    old(f).id_lo@,
                    result[0] as int,
                    id as int,
                    result[1] as int,
                    f.id_lo[result[1]] as int,
                )
            ensures result[1] < 64
                ==> larger(
                    old(f).id_hi@,
                    result[0] as int,
                    id as int,
                    result[1] as int,
                    f.id_hi[result[1]] as int,
                )
    """),
    ("effect_new", """
            ensures valid(old(f))
                ==> leaf_holds(f, x as int, id as int) || exception_holds(f, x as int, id as int)
    """),
    ("effect_keeps", """
            ensures valid(old(f))
                ==> forall |a: int, b: int| leaf_holds(old(f), a, b) ==> leaf_holds(f, a, b)
            ensures valid(old(f))
                ==> forall |a: int, b: int| exception_holds(old(f), a, b) ==> exception_holds(f, a, b);
    """),
    (None, """
        example fit(TOO_LONG => TOO_LONG, 5, 7) admits [0, 67, 0];
        example fit(EMPTY => EMPTY, 5, 7) forbids [0, 64, 0];
        example fit(EMPTY => FIRST, 5, 8) forbids [0, 64, 0];
        example fit(EMPTY => FIRST, 5, 7) forbids [0, 65, 0];
        example fit(FIRST => FIRST, 6, 7) forbids [1, 64, 0];
        example fit(FIRST => FIRST, 5, 9000) forbids [0, 65, 0];
    """),
    ("Source.predict", """
        pub fn predict(f: &Field, lo: u32, hi: u32) -> [u32; 2]
            ensures f.leaves > 64 ==> result[0] == 4294967295 && result[1] == 0
    """),
    ("predict_bounds", """
            ensures valid(f) ==> result[0] == low(f, f.leaves as int, lo as int, hi as int)
            ensures valid(f) ==> result[1] == high(f, f.leaves as int, lo as int, hi as int)
    """),
    ("windows_hold", """
            ensures valid(f)
                ==> forall |x: int, id: int|
                    lo <= x && x <= hi && leaf_holds(f, x, id) ==> result[0] <= id && id <= result[1];
    """),
    (None, """
        example predict(EMPTY, 9, 0) forbids [0, 0];
        example predict(FIRST, 0, 9) forbids [7, 8];
        example predict(TOO_LONG, 0, 9) admits [4294967295, 0];
    """),
    ("singles", """
        pub spec fn has(a: Seq<u32>, n: int, x: int) -> bool
            requires 0 <= n && n <= a.len()
            decreases n
        {
            if n <= 0 { false } else { a[n - 1] == x || has(a, n - 1, x) }
        }
    """),
    ("singles_ascending", """
        pub spec fn distinct(a: Seq<u32>, n: int) -> bool
            requires 0 <= n && n <= a.len()
        {
            forall |k in 1..n| a[k - 1] < a[k]
        }
    """),
    ("Chosen", """
        pub spec fn parted(a: Seq<u32>, n: int, at: int, first: int, last: int) -> bool
            requires 0 <= at && at <= n && n <= a.len()
        {
            (forall |k in 0..at| a[k] < first) && (forall |k in at..n| a[k] > last)
        }
    """),
    ("Listed", """
        pub spec fn matched(points: Seq<u32>, owners: Seq<u32>, n: int, lo: int, hi: int, id: int) -> bool
            requires 0 <= n && n <= points.len() && n <= owners.len()
            decreases n
        {
            if n <= 0 {
                false
            } else {
                (owners[n - 1] == id && lo <= points[n - 1] && points[n - 1] <= hi)
                    || matched(points, owners, n - 1, lo, hi, id)
            }
        }
    """),
    ("Source.windows", """
        pub fn windows(f: &Field, lo: u32, hi: u32, first: u32, last: u32, ids: &mut [u32; 16]) -> [u32; 2]
            ensures f.exceptions > 16 <==> result[0] == 17
    """),
    ("select_chosen", """
            ensures result[0] <= 17 && result[1] <= 16
            ensures result[0] <= 16 ==> result[0] <= f.exceptions && result[1] <= result[0]
    """),
    ("windows_exact", """
            ensures result[0] <= 16 ==> distinct(ids@, result[0] as int)
    """),
    ("select_chosen", """
            ensures result[0] <= 16 && first <= last
                ==> parted(ids@, result[0] as int, result[1] as int, first as int, last as int)
    """),
    ("windows_exact", """
            ensures result[0] <= 16
                ==> forall |id: int|
                    matched(f.points@, f.owners@, f.exceptions as int, lo as int, hi as int, id)
                        ==> (first <= id && id <= last) || has(ids@, result[0] as int, id)
            ensures result[0] <= 16
                ==> forall |id: int|
                    has(ids@, result[0] as int, id)
                        ==> matched(f.points@, f.owners@, f.exceptions as int, lo as int, hi as int, id)
    """),
    ("select_chosen", """
            ensures result[0] <= 16
                ==> forall |id: int| has(ids@, result[0] as int, id) ==> id < first || last < id
    """),
    ("windows_exact", """
            ensures result[0] <= 16
                ==> forall |x: int, id: int|
                    lo <= x && x <= hi && listed(f.points@, f.owners@, f.exceptions as int, x, id)
                        ==> (first <= id && id <= last) || has(ids@, result[0] as int, id);
    """),
    (None, """
        example windows(TOO_LONG, 0, 9, 1, 0, [0; 16] => [0; 16]) admits [17, 0];
        example windows(EMPTY, 0, 9, 1, 0, [0; 16] => [0; 16]) forbids [17, 0];
        example windows(EMPTY, 0, 9, 1, 0, [0; 16] => [0; 16]) forbids [1, 0];
    """),
    ("Above", """
        pub spec fn above(kind: int, start: int, x: int) -> bool {
            kind == 0 || (kind == 1 && start <= x) || (kind == 2 && start < x)
        }
    """),
    ("Below", """
        pub spec fn beneath(kind: int, end: int, x: int) -> bool {
            kind == 0 || (kind == 1 && x <= end) || (kind == 2 && x < end)
        }
    """),
    ("Source.domain", """
        pub fn domain(
            lower_kind: u32,
            start: u32,
            upper_kind: u32,
            end: u32,
            lo: &mut u32,
            hi: &mut u32,
        ) -> u8
    """),
    ("ends_eq", """
            ensures result <= 1
            ensures result == 0
                <==> lower_kind > 2
                    || upper_kind > 2
                    || (lower_kind == 2 && start == 4294967295)
                    || (upper_kind == 2 && end == 0)
            ensures result == 0 ==> lo == old(lo) && hi == old(hi)
            ensures result == 1 && lower_kind == 0 ==> lo == 0
            ensures result == 1 && lower_kind == 1 ==> lo == start
            ensures result == 1 && lower_kind == 2 ==> lo == start + 1
            ensures result == 1 && upper_kind == 0 ==> hi == 4294967295
            ensures result == 1 && upper_kind == 1 ==> hi == end
            ensures result == 1 && upper_kind == 2 ==> hi == end - 1
    """),
    ("interval_exact", """
            ensures result == 1
                ==> forall |x: int|
                    0 <= x && x <= 4294967295 ==> (lo <= x <==> above(lower_kind as int, start as int, x))
            ensures result == 1
                ==> forall |x: int|
                    0 <= x && x <= 4294967295 ==> (x <= hi <==> beneath(upper_kind as int, end as int, x));
    """),
    (None, """
        example domain(1, 5, 2, 9, 0 => 0, 0 => 0) forbids 0;
        example domain(0, 5, 0, 9, 7 => 7, 7 => 7) forbids 0;
        example domain(2, 4294967295, 0, 0, 7 => 7, 7 => 7) admits 0;
        example domain(1, 0, 2, 0, 7 => 7, 7 => 7) admits 0;
        example domain(1, 5, 2, 9, 0 => 5, 0 => 9) forbids 1;
        example domain(2, 5, 1, 9, 0 => 5, 0 => 9) forbids 1;
    """),
    ("Reference.span", """
        pub spec fn width(first: int, last: int) -> int {
            if first <= last { last - first } else { 0 }
        }
    """),
    ("Source.allowance", """
        pub fn allowance(rows: u64, cap: u64, first: u32, last: u32) -> u32
    """),
    ("allowance_eq", """
            ensures result == 0 <==> rows < 256 || rows > cap
            ensures result > 0 ==> 2 * (result - 1) <= width(first as int, last as int)
            ensures result > 0 ==> width(first as int, last as int) < 2 * result;
    """),
    (None, """
        example allowance(256, 256, 0, 9) admits 5;
        example allowance(255, 256, 0, 9) admits 0;
        example allowance(257, 256, 0, 9) admits 0;
        example allowance(256, 256, 0, 4294967295) admits 2147483648;
        example allowance(256, 256, 0, 9) forbids 4;
        example allowance(256, 256, 0, 9) forbids 6;
    """),
    ("Source.prefer", """
        pub fn prefer(first: u32, last: u32, limit: &mut u32) -> u8
    """),
    ("prefer_eq", """
            ensures result <= 1
            ensures result == 1 <==> width(first as int, last as int) < old(limit)
            ensures result == 1 ==> limit == width(first as int, last as int)
            ensures result == 0 ==> limit == old(limit);
    """),
    (None, """
        example prefer(3, 9, 7 => 6) admits 1;
        example prefer(3, 9, 6 => 6) admits 0;
        example prefer(4294967295, 0, 1 => 0) admits 1;
        example prefer(4294967295, 0, 0 => 0) admits 0;
        example prefer(3, 9, 6 => 6) forbids 1;
        example prefer(3, 9, 7 => 7) forbids 0;
    """),
)

# The declarations of the private functions with their contracts, by digest.
HELPERS = {
    "up": "a6727e2dc5e31f6f",
    "down": "3b5bee31dd774f8f",
    "lower": "0ec431cb70f0264a",
    "upper": "dd2d6f4c83541880",
    "cost": "c1b8b66568b9db06",
    "costs": "e2c219bdfd17ea2d",
    "least": "c512a88b38035ef2",
    "first": "e62a2c7cfe6f32b1",
    "lowest": "8a032039842dbc81",
    "choose": "ee82e3a52209752f",
    "pick": "59669fe7e507ca7a",
    "smallest": "ef40be7ac4e0ccf6",
    "largest": "dcdf6f71ddc421fb",
    "join": "ab88f731eaf53a0b",
    "merge": "41fa1bcee1ccdfca",
    "below": "adfa25a80074c15b",
    "few": "e002bc1888dff753",
    "locate": "8ae8573cd2b4194a",
    "outlier": "00aeb3c53686d1ed",
    "open": "8e81460dc6fec07f",
    "insert": "72000f00286fd320",
    "shrink": "8a89dda56d933964",
    "extend": "aa677f30e89e506e",
    "widen": "30dd783775a3a087",
    "record": "8a0a63eff61efbbc",
    "fit": "f36382c4dc0aa47d",
    "reached": "0f76ad1ced581ce5",
    "hull": "465910e14f9c4ec8",
    "masked": "110dabfd02d68dd3",
    "sweep": "545c6ed6d65108b1",
    "past": "eaf4f3d964ee5618",
    "pair": "797530d5da75cb01",
    "enclose": "68489028936499b0",
    "predict": "9ecc8eccd9a72ed9",
    "seek": "c2ae74e6c81e96e1",
    "put": "c8791893c62f1b1d",
    "add": "5708cbfebcc99b97",
    "windows": "c50bdc4ca9eb359f",
    "domain": "a5eee9f54325fe1e",
    "allowance": "616f7ed08d0d62f1",
    "prefer": "2cc395707958d76a",
}

# Statements of the proof, without their proofs. The axiom audit requires the
# theorems by name only.
MODULES = {
    "LearnedFieldMerge": {
        "glue": "6c30540dcd9737be",
        "least_spec": "de5d2b4b82059c48",
        "First": "1272341d4385fe53",
        "cost_eq": "7dcc5419c087e891",
        "price": "7e928fc2bf13acb2",
        "choose_first": "7923af7ab4f2ec18",
    },
    "LearnedFieldFit": {
        "Ordered": "540af96fbc1592cf",
        "Valid": "0581e111bee236f5",
        "leafOf": "91a369e26e2e1157",
        "view": "25676c4371b33270",
        "Held": "e9ec388ec6d7092f",
        "locate_spec": "2e2a50e2382c1dc3",
        "Far": "e22086200a2bc4a4",
        "Slot": "384d763bdb084166",
        "inserted": "a6753be71d55e339",
        "joined": "4f72858fd1c11a6a",
        "common": "4b5e0007550ed4a3",
        "Effect": "79fb3fff732d4576",
        "merge_eq": "9def1290a3233c02",
        "fit_effect": "a4c45e1253317e2b",
        "widen_apply": "b962bc48d44fb379",
        "joined_held": "5312aa4b316874be",
        "effect_keeps": "1c7e78a5c0ed0812",
        "effect_new": "54bfc10a7ac0b04f",
        "fit_eq": "814d19bef509d759",
        "fit_valid": "28ae19f51e0d8c10",
        "Pairs": "72a632dd23d09b3b",
        "run": "8aa2f128dc6bce5f",
        "runReference": "da2c3e5b55f83ac1",
        "Fits": "91babdae57485b4c",
        "run_valid": "24adb9d54456323a",
        "run_eq": "8f643da4776365bf",
        "coverage": "779ad7dcc0c033f1",
    },
    "LearnedField": {
        "Meets": "0750b44cdfc23907",
        "Bounds": "6188d7ddd5012694",
        "hull_spec": "51810bc5feac8650",
        "predict_bounds": "0252e0467eefcf6e",
        "predict_exact": "d6a4c7f61423122e",
        "predict_eq": "fedc0215a6d3db14",
        "Listed": "a24f227ce61f2aae",
        "Outside": "098d64dd8b3c77a0",
        "Chosen": "1261e23ecafee0a9",
        "select_chosen": "17c9996c4d57ff43",
        "singles": "6e9a7cb9fb415b3c",
        "singles_ascending": "6f1d50e287a18519",
        "Exact": "9ff6da6fadc27a4b",
        "cursor_eq": "e536f9044539e72a",
        "cursor_exact": "19fe7af3c770a47c",
        "windows_exact": "6c1e2e913ef7cfe5",
        "windows_unique": "4a6a812b9c600bae",
        "windows_eq": "b8b38c0d6d9225d7",
        "Within": "30f8cc79e3b6616e",
        "windows_hold": "a86555308d370109",
        "scan_sound": "0df395c092b6f56c",
        "scan_eq": "06fe311595ee2395",
        "Numbers": "5ad029a6b5cc6272",
        "Above": "6d71c140577a4e43",
        "Below": "cea80e016bde6478",
        "Passes": "0423b174ee044ab1",
        "startOf": "c8e3028f37e37cdd",
        "stopOf": "2bdba6065b387535",
        "ends_eq": "c0e255bbbc224b9c",
        "interval_eq": "adb7dff14d4ab6fa",
        "interval_exact": "9dbb5c7df5ba18eb",
        "allowance_eq": "d6c6702d4bbb1fb0",
        "prefer_eq": "cd58aca11240243d",
        "inline_allowance": "9f1f70c308d23f63",
        "inline_prefer": "04673576d4fed4eb",
        "inline_domain": "7ea4bdfd3b5f4d47",
        "viewed": "ab4cb2ed9f034e71",
        "Walked": "d1dc327341c2925e",
        "Sound": "3b9812c950f4aeab",
        "plan_eq": "5871d021f34277e4",
        "Required": "5ccac67a80eb037b",
        "Answers": "528d43dcc2f6c7c9",
        "plan_required": "453d784a9a40bcec",
        "plan_sound": "faab3ecc1027157b",
        "image": "585c8c3b3eb59eb8",
        "image_bytes": "bd084b325a703581",
        "image_words": "c2667dfe51b16db8",
        "image_view": "7239be5fdb61b5bf",
    },
}

# One regeneration run proved these sources and emitted these files. After an
# intended change run makoto/regenerate.py --field, then review and pin again.
# Sources are digested as tokens, so their comments may change.
SOURCES = {
    MANIFEST: "745f0cd6a94c0a10",
    MAKOTO: "017d6518460fda03",
    SPEC: "41399c56051d3262",
    PROOF: "cf1bbaf01ca0f16b",
}
GENERATED = {
    C: "42db79c4d923af11108627f555486d5e2891c1323703f372f2577c01e547b18d",
    INLINE: "783fd2968eff13eb09fbc8f3699c4a15e12ff068401b1c36df02379bd7da0d01",
}

# The controls and the interface that regenerate.py applies to this package.
REGENERATION = {
    "library_sources": "c77eda77f6c7960b",
    "main": "7dee2c1ed3ec06d9",
    "prepare_field": "432c3aeeaba36e8f",
    "regenerate": "ca924c92981db971",
}

# The comparisons of the Makoto path with the Rust reference. An empty name
# stands for everything before the first item.
COMPARISONS = {
    STEPS: {
        "": "5d689416fb1a4123",
        "impl Random": "161ae6b8cb45e2a6",
        "impl Pair": "bacf143400963fb1",
        "fn permutations(": "de43630ac79915d2",
        "fn every_short_sequence_at_the_word_boundaries_matches()": "6b4a255798db5455",
        "fn random_sequences_match_after_every_fit()": "d6ce0e910dad4df0",
        "fn ordered_and_clustered_sequences_match()": "4c7b9013298c951c",
        "fn a_full_field_merges_the_first_cheapest_pair()": "6a42385d057af2e6",
        "fn exceptions_stop_at_capacity_and_outliers_are_exact()": "97c64f71e69a35f1",
        "fn sixteen_exceptions_sort_in_every_order()": "d0a782277281f83d",
        "fn lengths_out_of_range_change_and_predict_nothing()": "858e4b7ceddfc023",
        "fn domains_and_limits_match_at_the_word_boundaries()": "f0b617aa1310c5c4",
    },
    QUERIES: {
        "": "19125af0ba00b2c8",
        "fn definition(": "0b8347b46d0b29b1",
        "fn document(": "bc86f0b8aaa83532",
        "fn state(": "03510067829ca880",
        "fn body(": "b59fdffc18cf2aeb",
        "fn rows(": "a5c25d8b3cfcdc7d",
        "fn condition(": "285d4b2241066419",
        "fn filter(": "ec4ff48ea03ed04e",
        "fn request(": "1974e522934ee38b",
        "fn learner(": "eea13efee33a872f",
        "fn model(": "d130205c7e784332",
        "fn fitted(": "1af6678ac008654d",
        "fn planned(": "3fde760595cd7de0",
        "fn expected(": "b9baae7d20837039",
        "fn conjuncts<": "752d0550958cbed0",
        "impl Both": "9fcb5b88005ff119",
        "fn random_filters_choose_the_same_plan_and_match_scans()": "bc7be59d4e1ce3be",
        "fn equal_widths_keep_the_first_conjunct()": "358a18c6214cced5",
        "fn updates_match_and_leave_older_generations_unchanged()": "a6d5e5c40f166f28",
        "fn field_discovery_and_retirement_are_unchanged()": "2450dc4d3219d78a",
        "fn a_model_reports_the_memory_that_it_holds()": "a6df92652a429306",
    },
    TESTS: {
        "": "ef423643d7160aa4",
        "fn slot(": "483d7f5a464b0f15",
        "fn fixture(": "bbc062f78574d264",
        "fn query(": "1974e522934ee38b",
        "fn planned(": "219b9d2224103dbd",
        "fn compare(": "efb46d1f915508d2",
        "fn generated_arithmetic_matches_rust_at_boundaries()": "4fdc931f7e089f5f",
        "fn compacted_leaves_and_complete_filters_match_scan()": "c6734ed60f801b68",
        "fn changes_keep_old_snapshots_and_cover_exceptions_and_holes()": "f8bc48b18f41824a",
        "fn unsupported_values_and_logical_owners_fall_back()": "d9d608c52d426ac7",
        "fn admission_cancellation_and_index_requirement_are_preserved()": "e60e3bcf6d825d27",
    },
}
TEST_HELPERS = {
    "binding": "28da49d969532952",
    "reference": "9488db8720d3d5cd",
    "documents": "5b1fe61cc6fa0c2c",
}


# The files of the binding, its planner, its reference and their comparisons.
FILES = {
    BINDING: "d1296088bd1ae5fb",
    REFERENCE: "f94073b45f8b1b4b",
    PLANNER: "e80f3cc3ec72dd33",
    STEPS: "25fa54addf6d9976",
    QUERIES: "6ce8e69fdc475867",
    TESTS: "a68631dc32fdd0d7",
}

# The callers by the rule in verification/lean/README.md. PLANNER holds the
# functions that call the binding. The rest of the crate reaches them through
# the `learned` field of an index: these functions create it, let it observe
# records and take its prediction in place of a scan.
RECEIVERS = {
    (SOURCE, "DocumentSource::visit_primary_window"): "9636129d72a3f358",
    (FILTER, "check_size"): "422297051570ba03",
    (SOURCE, "BoundSource::visit_primary_window"): "dd6cee1902b26701",
}
STATEMENTS_OF_CALLERS = {
    (CRATE, ""): "b7cc186fd5c261bd",
    (CRATE, "CollectionIndexes::empty"): "0ed16762b82d5892",
    (CRATE, "CollectionIndexes::prepare"): "891ae0c7baba51d0",
    (CRATE, "CollectionIndexes::revalidate"): "4463a0305598c8e4",
    (CRATE, "QueryIndexes::update_with_residency"): "cc85a6f4090a69bb",
    (LOGICAL, "QueryIndexes::for_query_collection_with_primary"): "1384415c12b7bf43",
    (SNAPSHOT, "SnapshotIndexBuilder::add_document"): "d50f54eeed7a30ed",
    (FILTER, "CollectionIndexes::fallback_candidates"): "9a204e817a6e76d1",
    (FILTER, "Structured::build"): "e9876c90b0c7fb90",
}
SCOPES = {
    CRATE: "babcefe11cae49c3",
}

PACKAGED = Package(
    name="learned_field", crate=QUERY, feature="learned-scan", symbols="makoto_6kasumi_5field",
    binding=BINDING, sources=SOURCES, generated=GENERATED,
    forwarded={
        CARGO: ["dep:cc"],
        "crates/kasumi-engine/Cargo.toml": ["kasumi-query/learned-scan"],
        "crates/kasumi-server/Cargo.toml": ["kasumi-engine/learned-scan"],
    },
    calls=("learned", "Learner", '"learned-scan"', "field::State"),
    whole=tuple(FILES), receivers=RECEIVERS, statements=STATEMENTS_OF_CALLERS, scopes=SCOPES,
    namespace="Kasumi.LearnedField", modules=MODULES,
    regeneration=REGENERATION, module="field", component="Learned",
)


def check_contracts():
    lean = "\n".join(text(path) for path in LEAN)
    fragment = Fragment(read(SPEC))
    for name, clauses in CONTRACT:
        try:
            fragment.take(clauses)
        except (ValueError, IndexError) as error:
            raise ValueError(f"contract differs from Kasumi.LearnedField.{name}: {error}") from None
        if name is None:
            continue
        # The prefix is a namespace within the source module.
        last = re.sub(r"^(Source|Reference)\.", "", name)
        if not re.search(rf"^(theorem|def|structure|inductive|abbrev) {re.escape(last)}(?![\w.'])", lean, re.M):
            raise ValueError(f"no Lean declaration {name}")
    fragment.end()
    found = declarations(read(MAKOTO))
    if list(found) != list(HELPERS):
        raise ValueError(f"other Makoto functions: {sorted(set(found) ^ set(HELPERS))}")
    for name, expected in HELPERS.items():
        fence(f"declaration or contract of {name}", found[name], expected)


def check_package():
    makoto_package.check_package(PACKAGED, text, listed())
    at(read(BUILD), '#[cfg(feature = "learned-scan")] ("field", "makoto/field/field.c"),')


def check_gate():
    makoto_package.check_surroundings(PACKAGED, text, listed())
    src = read(PLANNER)
    at(src, """
        mod field;
        #[cfg(test)]
        mod reference;
        use field::End;
        #[cfg(not(test))]
        use field::State;
        #[cfg(test)]
        use reference::State;
    """)
    crate = read(CRATE)
    for fragment in (
        """
            #[cfg(feature = "learned-scan")]
            mod learned;
        """,
        """
            #[cfg(feature = "learned-scan")]
            learned: learned::Learner::new(definition),
        """,
        # Installed rows, collection builds and updates observe every record.
        """
            source.visit_records(|id, record| {
                #[cfg(feature = "learned-scan")]
                indexes.learned.observe(id, record);
        """,
        """
            indexes.structured.build(
                source,
                &indexes.validator,
                #[cfg(feature = "learned-scan")]
                &mut indexes.learned,
            )?;
        """,
        """
            #[cfg(feature = "learned-scan")]
            let mut learned = previous.learned.clone();
            source.visit_changes(|delta| {
                #[cfg(feature = "learned-scan")]
                learned.update(delta);
        """,
        """
            let indexes = CollectionIndexes {
                #[cfg(feature = "learned-scan")]
                learned,
        """,
    ):
        at(crate, fragment)
    at(read(SNAPSHOT), """
        #[cfg(feature = "learned-scan")]
        entry
            .indexes
            .learned
            .observe(&document.id, crate::Record::Live(document));
    """)
    filters = read(FILTER)
    at(filters, """
        source.visit_records(|id, record| {
            #[cfg(feature = "learned-scan")]
            learned.observe(id, record);
    """)
    at(filters, """
        #[cfg(feature = "learned-scan")]
        if allow_scan
            && restricted.is_none()
            && let Some(prediction) = self.learned.plan(filter, cap)
            && let Some(scan) = Scan::prepare(filter, &self.structured.fields)?
            && let Some(ids) =
                prediction.candidates(self, source, cap, cancellation, memory, |body| {
                    scan.evaluate(body, cancellation)
                })?
        {
            return Ok(ids);
        }
    """)


def check_callers():
    makoto_package.check_callers(PACKAGED, text, listed())


def check_comparisons():
    for path, expected in FILES.items():
        fence(path, read(path), expected)
    at(read(PLANNER), """
        }
        #[cfg(test)]
        mod bench;
        #[cfg(test)]
        mod queries;
        #[cfg(test)]
        mod steps;
        #[cfg(test)]
        mod tests;
    """)
    src = read(BINDING)
    fence("accessors for tests", src[at(src, "#[cfg(test)] impl State"):], TEST_HELPERS["binding"])
    src = read(REFERENCE)
    fence("choice of the implementation", src[at(src, "enum Windows<'a, R>"):at(src, "pub(super) fn plan<'a>")],
          TEST_HELPERS["reference"])
    for path, items in COMPARISONS.items():
        src = read(path)
        for decl, expected in items.items():
            if not decl:
                end = src.index("{", at(src, next(name for name in items if name)))
                fence(f"start of {path}", src[:end], expected)
                continue
            # No other attribute may stand before or after the test marker.
            if decl.endswith("()"):
                at(src, f"}} #[test] {decl} {{")
            fence(f"{path}: {decl}", body(src, decl), expected)
    at(read(DOCUMENTS), f'}} #[cfg(feature = "learned-scan")] #[test] {DOCUMENT_TEST} {{')
    fence(DOCUMENT_TEST, body(read(DOCUMENTS), DOCUMENT_TEST), TEST_HELPERS["documents"])


def check_statements():
    makoto_package.check_statements(PACKAGED, text)


# Each edit changes one operation, constant, field or argument.
MUTATIONS = (
    (MAKOTO, (
        ("a[k + 1] = a[k];", "a[k + 1] = a[k + 1];"),
        ("a[k] = a[k + 1]; k = k + 1;", "a[k + 1] = a[k]; k = k + 1;"),
        ("if end > start { end - start }", "if end > start { start - end }"),
        ("if v < best { best = v; }", "if v > best { best = v; }"),
        ("if a[k] == x { return k; }", "if a[k] == x { return n; }"),
        ("costs(&lo, &hi, &mut prices, 63);", "costs(&lo, &hi, &mut prices, 62);"),
        ("prices[at - 1] = u32::MAX;", "prices[at - 1] = 0;"),
        ("(edge == best && at <= cut + 1)", "(edge == best && at <= cut)"),
        ("if at > 0 && before <= after", "if at > 0 && before < after"),
        ("return [cut as u32 + 1, best];", "return [cut as u32, best];"),
        ("if k < at { a[k] } else if k == at { x }", "if k <= at { a[k] } else if k == at { x }"),
        ("let end = pick(&f.value_hi, at, x, cut + 1);", "let end = pick(&f.value_hi, at, x, cut);"),
        ("let hi = largest(&f.id_hi, at, id, cut);", "let hi = smallest(&f.id_hi, at, id, cut);"),
        ("if cut + 1 < at { down", "if cut < at { down"),
        ("if a[k] < x { at = at + 1; }", "if a[k] <= x { at = at + 1; }"),
        ("if n < 3 { return few", "if n < 4 { return few"),
        ("let at = below(&hi, 64, x);", "let at = below(&hi, 32, x);"),
        ("gap > 4096 &&", "gap >= 4096 &&"),
        ("4 * ((hi - lo) as u64)", "2 * ((hi - lo) as u64)"),
        ("if n == 64 { let step", "if n == 63 { let step"),
        ("if x >= a[at] { return; }", "if x <= a[at] { return; }"),
        ("if at < n && f.value_lo[at] <= x {", "if at < n && f.value_lo[at] < x {"),
        ("if f.exceptions < 16 && outlier(", "if f.exceptions <= 16 && outlier("),
        ("if a[k] <= x { at = at + 1; }", "if a[k] < x { at = at + 1; }"),
        ("if b > end { end = b; }", "if a > end { end = b; }"),
        ("if stop <= at {", "if stop < at {"),
        ("let above = if lo <= end { yes }", "let above = if lo < end { yes }"),
        ("if at == next || f.value_lo[next] > hi {", "if at == next || f.value_lo[next] >= hi {"),
        ("if f.value_lo[0] <= hi && lo <= f.value_hi[0] {",
         "if f.value_lo[0] < hi && lo <= f.value_hi[0] {"),
        ("while j > 0 && ids[j - 1] > id", "while j > 0 && ids[j - 1] >= id"),
        ("if id < first { front + 1 }", "if id <= first { front + 1 }"),
        ("(id < first || id > last)", "(id < first && id > last)"),
        ("else { start + 1 }", "else { start }"),
        ("if upper_kind == 2 && end == 0 {", "if upper_kind == 2 && end == 1 {"),
        ("rows < 256 ||", "rows <= 256 ||"),
        ("extent / 2 + 1", "extent / 2"),
        ("if span >= limit {", "if span > limit {"),
    )),
    (SPEC, (
        ("pub points: [u32; 16], pub owners: [u32; 16],",
         "pub owners: [u32; 16], pub points: [u32; 16],"),
    )),
    (INLINE, (
        ("(v1).wrapping_add(1u32)", "(v1).wrapping_add(0u32)"),
        ("v10 = v9 / 2u32;", "v10 = v9 / 4u32;"),
        ("v6 = v5 >= *v2;", "v6 = v5 > *v2;"),
    )),
    (BINDING, (
        ("value_hi: [u32; LEAVES], id_lo: [u32; LEAVES],",
         "id_lo: [u32; LEAVES], value_hi: [u32; LEAVES],"),
        ("id_hi: [0; LEAVES]", "id_hi: [u32::MAX; LEAVES]"),
        ("(lo <= hi).then_some", "(lo < hi).then_some"),
        ("Interval { lo: 1, hi: 0 }", "Interval { lo: 0, hi: 0 }"),
        ("if self.exceptions == 0 {", "if self.exceptions <= 1 {"),
        ("if self.exceptions == 0 {", "if self.leaves == 0 {"),
        ("Words([0, 0])", "Words([0, 1])"),
        ("&ids[..count as usize]", "&ids[..front as usize]"),
        ("self.next == self.front", "self.next == self.ids.len()"),
        ("self.next += 1;", "self.next += 2;"),
        ("Self::Excluded(x) => (2, x)", "Self::Excluded(x) => (1, x)"),
        ("(known != 0).then_some", "(known == 0).then_some"),
        ("main.unwrap_or(Interval::point(0))", "main.unwrap_or(Interval { lo: 0, hi: u32::MAX })"),
    )),
    (REFERENCE, (
        ("const MIN_ROWS: usize = 256;", "const MIN_ROWS: usize = 255;"),
        ("distance > 4096 &&", "distance >= 4096 &&"),
        ("4 * u64::from(span(r))", "2 * u64::from(span(r))"),
        ("number(v)?.checked_add(1)?", "number(v)?.checked_add(0)?"),
        ("|leaf| leaf.values.hi < x", "|leaf| leaf.values.hi <= x"),
        ("self.exceptions.len() < EXCEPTIONS && outlier",
         "self.exceptions.len() <= EXCEPTIONS && outlier"),
        ("if leaves.len() > LEAVES {", "if leaves.len() >= LEAVES {"),
        ("leaves[i + 1].ids", "leaves[i].ids"),
        ("left.values = union(left.values, right.values);", "left.values = right.values;"),
        ("distance(r, id) == 0", "distance(r, id) == 1"),
        ("sort_unstable_by_key(|r| r.lo)", "sort_unstable_by_key(|r| r.hi)"),
        ("> span(model.extent) / 2", ">= span(model.extent) / 2"),
        (".min_by_key(width)", ".max_by_key(width)"),
    )),
    (PLANNER, (
        ("const LEAVES: usize = 64;", "const LEAVES: usize = 63;"),
        ("const EXCEPTIONS: usize = 16;", "const EXCEPTIONS: usize = 17;"),
        ("value.as_u64()?.try_into().ok()", "value.as_u64().map(|x| x as u32)"),
        ("Bound::Excluded(v) => End::Excluded(number(v)?)",
         "Bound::Excluded(v) => End::Included(number(v)?)"),
        ("field.state.fit(x, id);", "field.state.fit(id, x);"),
        ("} else if actual.is_number() { return false; }", "} else if actual.is_number() { return true; }"),
        ("if limit == 0 { return None; }", "if limit == 1 { return None; }"),
        ("if field::prefer(main, limit) {", "if main.is_some() {"),
        ("Node::And(nodes) => { for node in nodes",
         "Node::And(nodes) | Node::Or(nodes) => { for node in nodes"),
        ("self.field.windows(self.values, self.main, ids)", "self.field.windows(self.values, None, ids)"),
        ("self.windows(&mut ids).enumerate()", "self.windows(&mut ids).skip(1).enumerate()"),
        ("Bound::Included(hi.as_str())", "Bound::Excluded(hi.as_str())"),
    )),
    (FILTER, (
        ("Range { lower: Bound<&'a Value>, upper: Bound<&'a Value>, }",
         "Range { upper: Bound<&'a Value>, lower: Bound<&'a Value>, }"),
    )),
    (BUILD, (
        ('("field", "makoto/field/field.c")', '("field", "makoto/model.c")'),
    )),
)

# Each entry edits the text of one or more files. None deletes the test that
# starts at the given line. These changes keep the executable tokens above.
EDITS = {
    "a changed limit on candidates": (
        ((FILTER, "    if size > limit {\n        Err(exhausted(\"query candidate", "    if size >= limit {\n        Err(exhausted(\"query candidate"),),
    ),
    "a weakened or changed contract": (
        ((SPEC, "ensures valid(old(f)) ==> valid(f)\n", "\n"),),
        ((SPEC, "ensures valid(old(f))\n        ==> leaf_holds(f, x as int, id as int) || exception_holds(f, x as int, id as int)\n", "\n"),),
        ((SPEC, "ensures result[0] <= 17 && result[1] <= 16\n", "ensures result[0] <= 17\n"),),
        ((SPEC, "ensures result[0] <= 16 ==> distinct(", "ensures result[0] < 16 ==> distinct("),),
        ((SPEC, "lo: u32, hi: u32) -> [u32; 2]\n    ensures f.leaves > 64", "lo: u32, hi: u32) -> [u32; 2]\n    requires lo <= hi\n    ensures f.leaves > 64"),),
        ((SPEC, "result[0] == low(f, f.leaves as int, lo as int, hi as int)\n", "result[0] == low(f, f.leaves as int, lo as int, hi as int) || true\n"),),
        ((SPEC, "lower_kind == 2 ==> lo == start + 1", "lower_kind == 2 ==> lo <= start + 1"),),
        ((SPEC, "ensures result == 0 <==> rows < 256", "ensures result == 0 ==> rows < 256"),),
        ((SPEC, "ensures result == 1 ==> limit == width(first as int, last as int)\n", "\n"),),
        ((SPEC, "        && vacant(f.id_hi@, f.leaves as int, 0)\n", ""),),
        ((SPEC, "pub spec fn valid(f: Field) -> bool {", "pub spec fn valid(f: Field) -> bool requires f.leaves < 64 {"),),
        ((SPEC, "{ a[n - 1] == x || has(a, n - 1, x) }", "{ true || has(a, n - 1, x) }"),),
        ((SPEC, "example fit(EMPTY => FIRST, 5, 8) forbids [0, 64, 0];\n", ""),),
        ((SPEC, "example prefer(3, 9, 7 => 7) forbids 0;", "example prefer(3, 9, 7 => 6) admits 1;"),),
        ((MAKOTO, "ensures a[at] <= x && a[at] <= old(a)[at] && (a[at] == x || a[at] == old(a)[at])\n", "\n"),),
        ((MAKOTO, "requires f.leaves <= 64 && lo <= hi && at < f.leaves", "requires f.leaves <= 63 && lo <= hi && at < f.leaves"),),
        ((MAKOTO, "    ensures result <==> distant(id as int, lo as int, hi as int)\n", ""),),
    ),
    "an exchanged parameter": (
        ((SPEC, "pub fn fit(f: &mut Field, x: u32, id: u32)", "pub fn fit(f: &mut Field, id: u32, x: u32)"),),
        ((SPEC, "pub fn fit(f: &mut Field, x: u32, id: u32)", "pub fn fit(f: &mut Field, id: u32, x: u32)"),
         (MAKOTO, "pub fn fit(f: &mut Field, x: u32, id: u32)", "pub fn fit(f: &mut Field, id: u32, x: u32)")),
        ((SPEC, "pub fn windows(f: &Field, lo: u32, hi: u32, first: u32, last: u32,", "pub fn windows(f: &Field, lo: u32, hi: u32, last: u32, first: u32,"),),
        ((BINDING, "makoto_6kasumi_5field_fit(self, x, id);\n        debug", "makoto_6kasumi_5field_fit(self, id, x);\n        debug"),),
        ((BINDING, "predict(field: &State, lo: u32, hi: u32)", "predict(field: &State, hi: u32, lo: u32)"),),
        ((BINDING, "values.lo, values.hi, outer.lo, outer.hi, ids", "outer.lo, outer.hi, values.lo, values.hi, ids"),),
    ),
    "a constant changed together with its contract": (
        ((SPEC, "((lo - id > 4096", "((lo - id > 4095"), (SPEC, "(id - hi > 4096", "(id - hi > 4095"),
         (MAKOTO, "gap > 4096", "gap > 4095")),
        ((SPEC, "((lo - id > 4096", "((lo - id > 4095"), (SPEC, "(id - hi > 4096", "(id - hi > 4095"),
         (MAKOTO, "gap > 4096", "gap > 4095"), (REFERENCE, "distance > 4096", "distance > 4095")),
        ((SPEC, "result == 0 <==> rows < 256", "result == 0 <==> rows < 255"), (MAKOTO, "rows < 256", "rows < 255")),
        ((SPEC, "((lo - id > 4096", "((lo - id > 4095"), (SPEC, "(id - hi > 4096", "(id - hi > 4095")),
    ),
    "a changed proof or package": (
        ((MAKOTO, "        if at == n {\n            attained(a@, n as int, best as int);\n        }\n", "        assume at < n;\n"),),
        ((MAKOTO, "        invariant best == floor(a@, k as int)\n", ""),),
        ((PROOF, "", "axiom cheat(a: int, b: int)\n    ensures a == b;\n"),),
        ((MANIFEST, "makoto-linear/4", "makoto-linear/3"),),
        ((REGENERATE, '        ("outlier", "gap > 4096", "gap >= 4096", post),\n', ""),),
        ((REGENERATE, '("allowance", half, [word, word, half, half])', '("allowance", half, [word, word, half])'),),
        ((REGENERATE, 'subprocess.run([*build, "--locked"], check=True)', "subprocess.run(build, check=True)"),),
        ((REGENERATE, '    elif module == "field":\n        prepare_field(kamotsu, fitted)\n', ""),),
    ),
    "an edited generated file": (
        ((C, "return mk_fn8((mk_s0 *)v0, v1, v2);", "return mk_fn8((mk_s0 *)v0, v2, v1);"),),
        ((C, "", "/* edited */\n"),),
        ((C, "static mk_unit mk_fn5(void) {\n", "static mk_unit mk_fn5(void) {\r\n"),),
        ((INLINE, "v6 = v5 >= *v2;", "v6 = v5 > *v2;"),),
        ((INLINE, "", "// edited\n"),),
    ),
    "a changed layout": (
        ((BINDING, "#[derive(Clone, Debug)]\n#[repr(C)]\n", "#[derive(Clone, Debug)]\n"),),
        ((BINDING, "#[derive(Clone, Debug)]\n#[repr(C)]\n", "#[derive(Clone, Debug)]\n#[repr(C, align(16))]\n"),),
        ((BINDING, "#[repr(C)]\nstruct Words", "struct Words"),),
        ((BINDING, "    points: [u32; EXCEPTIONS],\n    owners: [u32; EXCEPTIONS],\n    leaves", "    owners: [u32; EXCEPTIONS],\n    points: [u32; EXCEPTIONS],\n    leaves"),),
        ((SPEC, "    pub leaves: u32,\n    pub exceptions: u32,\n", "    pub exceptions: u32,\n    pub leaves: u32,\n"),),
        ((BINDING, "const _: () = assert!(size_of::<State>() == 4 * (4 * LEAVES + 2 * EXCEPTIONS + 2));\n", ""),),
    ),
    "a changed feature gate": (
        ((CARGO, 'learned-scan = ["dep:cc"]', 'default = ["learned-scan"]\nlearned-scan = ["dep:cc"]'),),
        ((CARGO, 'learned-scan = ["dep:cc"]', 'learned-scan = ["dep:cc", "makoto-counts"]'),),
        ((CARGO, "[features]\n", "[lib]\ntest = false\n\n[features]\n"),),
        ((CARGO, 'makoto-seek = ["makoto-tuples"]', 'makoto-seek = ["makoto-tuples", "learned-scan"]'),),
        (("Cargo.toml", 'kasumi-query = { path = "crates/kasumi-query" }', 'kasumi-query = { path = "crates/kasumi-query", features = ["learned-scan"] }'),),
        ((CRATE, '#[cfg(feature = "learned-scan")]\nmod learned;', '#[cfg(feature = "makoto-counts")]\nmod learned;'),),
        ((BUILD, '#[cfg(feature = "learned-scan")]\n        ("field"', '#[cfg(feature = "makoto-counts")]\n        ("field"'),),
        ((BUILD, '.std("c11")\n', '.std("c11")\n            .define("mk_fn7", "mk_fn6")\n'),),
        ((PLANNER, "#[cfg(test)]\nmod reference;", "mod reference;"),
         (PLANNER, "#[cfg(not(test))]\nuse field::State;\n#[cfg(test)]\nuse reference::State;", "use reference::State;")),
    ),
    "a call that no longer reaches Makoto": (
        ((BINDING, "        let Words([_, action, _]) = makoto_6kasumi_5field_fit(self, x, id);\n        debug_assert_ne!(action, INVALID);\n", "        self.leaves = x.min(id);\n"),),
        ((BINDING, "        let Words([count, front]) = if self.exceptions == 0 {\n", "        let Words([count, front]) = if self.exceptions <= 16 {\n"),),
        ((REFERENCE, "Self::Makoto(field::State::new())", "Self::Rust(Field::default())"),),
        ((REFERENCE, "Self::Makoto(state) => state.predict(values),", "Self::Makoto(state) => state.reference().predict(values),"),),
        ((FILTER, '            #[cfg(feature = "learned-scan")]\n            learned.observe(id, record);\n', ""),),
        ((FILTER, "self.learned.plan(filter, cap)", "self.learned.plan(filter, 0)"),),
        ((CRATE, '                        #[cfg(feature = "learned-scan")]\n                        learned.update(delta);\n', ""),),
        ((SNAPSHOT, "            .observe(&document.id, crate::Record::Live(document));", "            .clone();"),),
    ),
    "a missing or weaker comparison": (
        ((STEPS, "#[test]\nfn random_sequences_match_after_every_fit() {", None),),
        ((QUERIES, "#[test]\nfn random_filters_choose_the_same_plan_and_match_scans() {", None),),
        ((TESTS, "#[test]\nfn compacted_leaves_and_complete_filters_match_scan() {", None),),
        ((DOCUMENTS, '#[cfg(feature = "learned-scan")]\n#[test]\nfn learned_windows', '#[cfg(any())]\n#[test]\nfn learned_windows'),),
        ((STEPS, "#[test]\nfn random_sequences_match", "#[test]\n#[ignore]\nfn random_sequences_match"),),
        ((STEPS, "#[test]\nfn random_sequences_match", "#[cfg(any())]\n#[test]\nfn random_sequences_match"),),
        ((STEPS, "//! Compare every", "#![cfg(any())]\n//! Compare every"),),
        ((PLANNER, "#[cfg(test)]\nmod steps;\n", ""),),
        ((STEPS, "        assert_eq!(leaves, self.rust.leaves);\n", ""),),
        ((STEPS, "            assert_eq!((counts, ids), ([0, 0], [7; EXCEPTIONS]));\n", ""),),
        ((STEPS, "for id_range in [1, 3, 50, 5_000, 200_000, MAX] {", "for id_range in [1] {"),),
        ((QUERIES, "planned(learner(&self.rust).plan(&node, cap))", "planned(learner(&self.makoto).plan(&node, cap))"),),
        ((BINDING, "        (0..self.leaves as usize)\n", "        (0..0)\n"),),
    ),
    "a weaker Lean statement": (
        ((PROOFS[1], "∀ p ∈ pairs, Held (run pairs) p.1 p.2 := by", "∀ p ∈ pairs, p ∈ pairs := by"),),
        ((PROOFS[2], "    (hlo : values.lo ≤ maxWord) :\n    ∀ p ∈ pairs, Within values p.1 →", "    (hlo : values.lo ≤ maxWord) (_ : pairs.length < 5) :\n    ∀ p ∈ pairs, Within values p.1 →"),),
        ((PROOFS[1], "    ∃ k, k < f.exceptions ∧ f.points k = x ∧ f.owners k = id\n", "    ∃ k, k < f.exceptions ∧ f.points k = x\n"),),
        ((PROOFS[2], "theorem plan_sound", "axiom plan_sound"),),
        ((PROOFS[2], "open Source\n", "open Source\nlocal notation:50 a \" ≤ \" b => a = a ∨ b = b\n"),),
        ((PROOFS[2], "open Source\n", "open Source\nvariable (never : False)\ninclude never\n"),),
        ((PROOFS[1], "open Source\n", "open Source\n def Fits (_ : Nat × Nat) : Prop := False\n"),),
        ((AUDIT, "``Kasumi.LearnedField.coverage,", ""),),
        ((AUDIT, "``Kasumi.LearnedField.coverage,", "/- ``Kasumi.LearnedField.coverage, -/"),),
        ((LIBRARY, "import Kasumi.LearnedField\n", ""),),
        ((LIBRARY, "import Kasumi.LearnedField\n", "/-\nimport Kasumi.LearnedField\n-/\n"),),
    ),
}


CHECKS = (
    check_makoto, check_binding, check_planner, check_reference, check_contracts,
    check_package, check_gate, check_callers, check_comparisons, check_statements,
)


def check():
    for step in CHECKS:
        step()


def check_mutations():
    tokens_changed = [(path, before, after) for path, edits in MUTATIONS for before, after in edits]
    shared = common_edits(PACKAGED, "theorem coverage", "windows")
    makoto_package.self_test(globals(), "learned field", tokens_changed, EDITS | shared)


def generate():
    check()
    return """-- Checked against the Makoto field package, its Rust binding, the learned
-- planner and the Rust implementation that they replaced.
namespace Kasumi.LearnedField.Source

/-! Words are natural numbers. The Makoto release proves that no operation of
the package wraps and that every array access is in bounds. -/

abbrev maxWord : Nat := 4294967295

structure Interval where
  lo : Nat
  hi : Nat
  deriving DecidableEq

def point (x : Nat) : Interval := ⟨x, x⟩

/-! What both planners receive from their caller. `other` stands for every
test without a range and for every filter that is not a conjunction. -/

inductive Bound (α : Type) where
  | unbounded | included (v : α) | excluded (v : α)

inductive Test (α : Type) where
  | eq (v : α) | range (lower upper : Bound α) | other

inductive Node (α : Type) where
  | leaf (path : String) (test : Test α) | and (nodes : List (Node α)) | other

structure Prediction (σ : Type) where
  field : σ
  main : Option Interval
  values : Interval

def find (fields : List (String × σ)) (path : String) : Option σ :=
  (fields.find? fun f => f.1 == path).map Prod.snd

/-! The Rust implementation, over lists. -/

namespace Reference

structure Leaf where
  values : Interval
  ids : Interval

structure Field where
  leaves : List Leaf
  exceptions : List (Nat × Nat)

def new : Field := ⟨[], []⟩

def union (a b : Interval) : Interval := ⟨min a.lo b.lo, max a.hi b.hi⟩

def span (r : Interval) : Nat := r.hi - r.lo

def overlaps (a b : Interval) : Bool := max a.lo b.lo ≤ min a.hi b.hi

def distance (r : Interval) (id : Nat) : Nat :=
  if r.lo > r.hi then 0
  else
    let near := if id < r.lo then r.lo else if id > r.hi then r.hi else id
    if id < near then near - id else id - near

def outlier (r : Interval) (id : Nat) : Bool :=
  distance r id > 4096 && distance r id > 4 * span r

-- `partition_point` on a slice whose matching entries come first.
def partition (p : α → Bool) (xs : List α) : Nat := (xs.takeWhile p).length

-- `min_by_key` keeps the first of several smallest items.
def minByKey (key : α → Nat) : List α → Option α
  | [] => none
  | x :: xs => some (xs.foldl (fun best y => if key y < key best then y else best) x)

def reduce (f : α → α → α) : List α → Option α
  | [] => none
  | x :: xs => some (xs.foldl f x)

-- Every index below is in range, since the list then holds 65 leaves.
def leafAt (leaves : List Leaf) (i : Nat) : Leaf := leaves.getD i ⟨point 0, point 0⟩

def price (leaves : List Leaf) (i : Nat) : Nat :=
  span (union (leafAt leaves i).ids (leafAt leaves (i + 1)).ids)

def join (leaves : List Leaf) (i : Nat) : List Leaf :=
  let right := leafAt leaves (i + 1)
  (leaves.eraseIdx (i + 1)).modify i fun left =>
    ⟨union left.values right.values, union left.ids right.ids⟩

def fit (s : Field) (x id : Nat) : Field :=
  let i := partition (fun leaf => leaf.values.hi < x) s.leaves
  match s.leaves[i]?.filter fun leaf => leaf.values.lo ≤ x with
  | some leaf =>
    if s.exceptions.length < 16 && outlier leaf.ids id then
      { s with exceptions := s.exceptions ++ [(x, id)] }
    else { s with leaves := s.leaves.set i { leaf with ids := union leaf.ids (point id) } }
  | none =>
    let leaves := s.leaves.insertIdx i ⟨point x, point id⟩
    if leaves.length > 64 then
      match minByKey (price leaves) (List.range 64) with
      | some cut => { s with leaves := join leaves cut }
      | none => { s with leaves }
    else { s with leaves }

def predict (s : Field) (values : Interval) : Option Interval :=
  reduce union ((s.leaves.filter fun leaf => overlaps leaf.values values).map Leaf.ids)

def gather (values : Interval) (all : List Interval) : List (Nat × Nat) → List Interval
  | [] => all
  | (value, id) :: rest =>
    if overlaps values (point value) && !all.any fun r => distance r id == 0 then
      gather values (all ++ [point id]) rest
    else gather values all rest

-- `sort_unstable_by_key` may return any sorted permutation. LearnedField
-- proves that only one exists.
def windows (s : Field) (values : Interval) (main : Option Interval) : List Interval :=
  (gather values main.toList s.exceptions).mergeSort fun a b => a.lo ≤ b.lo

-- The two field initializers of the interval.
def lowerEnd (number : α → Option Nat) : Bound α → Option Nat
  | .unbounded => some 0
  | .included v => number v
  | .excluded v => (number v).bind fun x => if x + 1 ≤ maxWord then some (x + 1) else none

def upperEnd (number : α → Option Nat) : Bound α → Option Nat
  | .unbounded => some maxWord
  | .included v => number v
  | .excluded v => (number v).bind fun x => if 1 ≤ x then some (x - 1) else none

def domain (number : α → Option Nat) : Test α → Option Interval
  | .eq v => (number v).map point
  | .range lower upper =>
    (lowerEnd number lower).bind fun lo => (upperEnd number upper).map fun hi => ⟨lo, hi⟩
  | .other => none

def width (p : Prediction σ) : Nat := (p.main.map span).getD 0

mutual
def choose (number : α → Option Nat) (fields : List (String × Field)) :
    Node α → Option (Prediction Field)
  | .leaf path test =>
    (domain number test).bind fun values =>
      (find fields path).map fun field => ⟨field, predict field values, values⟩
  | .and nodes => minByKey width (chooseAll number fields nodes)
  | .other => none
def chooseAll (number : α → Option Nat) (fields : List (String × Field)) :
    List (Node α) → List (Prediction Field)
  | [] => []
  | node :: nodes => (choose number fields node).toList ++ chooseAll number fields nodes
end

def plan (number : α → Option Nat) (fields : List (String × Field)) (rows cap : Nat)
    (extent : Interval) (node : Node α) : Option (Prediction Field) :=
  if ¬(256 ≤ rows ∧ rows ≤ cap) then none
  else (choose number fields node).bind fun best =>
    if width best > span extent / 2 then none else some best

end Reference

/-! The Makoto package. Each recursion below is one loop of the source. -/

abbrev Words := Nat → Nat

def write (a : Words) (i x : Nat) : Words := fun k => if k = i then x else a k

structure State where
  valueLo : Words
  valueHi : Words
  idLo : Words
  idHi : Words
  points : Words
  owners : Words
  leaves : Nat
  exceptions : Nat

-- The first argument counts the remaining turns.
def rise : Nat → Nat → Words → Words
  | 0, _, a => a
  | n + 1, start, a => rise n start (write a (start + n + 1) (a (start + n)))

def up (a : Words) (start stop x : Nat) : Words :=
  write (rise (stop - start) start a) start x

def sink : Nat → Nat → Words → Words
  | 0, _, a => a
  | n + 1, k, a => sink n (k + 1) (write a k (a (k + 1)))

def down (a : Words) (start stop x : Nat) : Words :=
  write (sink (stop - start) start a) stop x

def lower (a b : Nat) : Nat := if a < b then a else b
def upper (a b : Nat) : Nat := if a > b then a else b

def cost (lo hi nextLo nextHi : Nat) : Nat :=
  let start := lower lo nextLo
  let stop := upper hi nextHi
  if stop > start then stop - start else 0

def costs (lo hi out : Words) : Nat → Words
  | 0 => out
  | k + 1 => write (costs lo hi out k) k (cost (lo k) (hi k) (lo (k + 1)) (hi (k + 1)))

def least (a : Words) : Nat → Nat
  | 0 => maxWord
  | k + 1 => if a k < least a k then a k else least a k

def firstFrom (a : Words) (x : Nat) : Nat → Nat → Nat
  | 0, k => k
  | n + 1, k => if a k = x then k else firstFrom a x n (k + 1)

def lowest (a : Words) (n : Nat) : Nat := firstFrom a (least a n) n 0

def choose (lo hi : Words) (i id : Nat) : Nat × Nat :=
  let prices := costs lo hi (fun _ => 0) 63
  let before := if i > 0 then cost (lo (i - 1)) (hi (i - 1)) id id else maxWord
  let prices := if i > 0 then write prices (i - 1) maxWord else prices
  let after := if i < 64 then cost id id (lo i) (hi i) else maxWord
  let cut := lowest prices 63
  let best := prices cut
  let edge := lower before after
  if edge < best ∨ (edge = best ∧ i ≤ cut + 1) then
    (if i > 0 ∧ before ≤ after then i - 1 else i, edge)
  else if cut < i then (cut, best)
  else (cut + 1, best)

def pick (a : Words) (i x k : Nat) : Nat :=
  if k < i then a k else if k = i then x else a (k - 1)

def smallest (a : Words) (i id cut : Nat) : Nat := lower (pick a i id cut) (pick a i id (cut + 1))
def largest (a : Words) (i id cut : Nat) : Nat := upper (pick a i id cut) (pick a i id (cut + 1))

def join (a : Words) (i x cut joint : Nat) : Words :=
  write (if cut + 1 < i then down a (cut + 1) (i - 1) x
    else if cut > i then up a i cut x else a) cut joint

def merge (f : State) (i x id : Nat) : State × Nat × Nat :=
  let choice := choose f.idLo f.idHi i id
  let cut := choice.1
  ({ f with
    valueLo := join f.valueLo i x cut (pick f.valueLo i x cut)
    valueHi := join f.valueHi i x cut (pick f.valueHi i x (cut + 1))
    idLo := join f.idLo i id cut (smallest f.idLo i id cut)
    idHi := join f.idHi i id cut (largest f.idHi i id cut) }, choice)

def below (a : Words) (x : Nat) : Nat → Nat
  | 0 => 0
  | k + 1 => if a k < x then below a x k + 1 else below a x k

def few (hi : Words) (x : Nat) : Nat :=
  let one := if hi 0 < x then 1 else 0
  if hi 1 < x then 2 else one

def locate (hi : Words) (n x : Nat) : Nat :=
  if n < 3 then few hi x else if n ≤ 8 then below hi x 8 else below hi x 64

def outlier (id lo hi : Nat) : Bool :=
  if lo > hi then false
  else
    let gap := if id < lo then lo - id else if id > hi then id - hi else 0
    gap > 4096 && gap > 4 * (hi - lo)

-- The position of the leaf, the action and the price of a merge.
abbrev Step := Nat × Nat × Nat

def insert (f : State) (i x id : Nat) : State × Step :=
  let n := f.leaves
  if n > 64 ∨ i > n then (f, 0, 67, 0)
  else if n = 64 then
    let step := merge f i x id
    (step.1, i, step.2.1, step.2.2)
  else
    ({ f with
      valueLo := up f.valueLo i n x
      valueHi := up f.valueHi i n x
      idLo := up f.idLo i n id
      idHi := up f.idHi i n id
      leaves := f.leaves + 1 }, i, 64, 0)

def shrink (a : Words) (i x : Nat) : Words := if x ≥ a i then a else write a i x
def extend (a : Words) (i x : Nat) : Words := if x ≤ a i then a else write a i x

def widen (f : State) (i id : Nat) : State :=
  { f with idLo := shrink f.idLo i id, idHi := extend f.idHi i id }

def record (f : State) (x id : Nat) : State :=
  { f with
    points := write f.points f.exceptions x
    owners := write f.owners f.exceptions id
    exceptions := f.exceptions + 1 }

def fit (f : State) (x id : Nat) : State × Step :=
  if f.leaves > 64 ∨ f.exceptions > 16 then (f, 0, 67, 0)
  else
    let n := f.leaves
    let i := locate f.valueHi n x
    if i < n ∧ f.valueLo i ≤ x then
      if f.exceptions < 16 ∧ outlier id (f.idLo i) (f.idHi i) then (record f x id, i, 66, 0)
      else (widen f i id, i, 65, 0)
    else insert f (if i > n then n else i) x id

def reached (a : Words) (x : Nat) : Nat → Nat
  | 0 => 0
  | k + 1 => if a k ≤ x then reached a x k + 1 else reached a x k

-- Lower and upper bounds, neutral before the first turn.
def hull (lo hi : Words) (start : Nat) : Nat → Nat × Nat
  | 0 => (maxWord, 0)
  | n + 1 =>
    let found := hull lo hi start n
    let a := lo (start + n)
    let b := hi (start + n)
    (if a < found.1 then a else found.1, if b > found.2 then b else found.2)

def masked (start stop lo hi yes no : Nat) : Nat :=
  let above := if lo ≤ stop then yes else no
  if start ≤ hi then above else no

def past (a : Words) (n x : Nat) : Nat :=
  let i := if n ≤ 8 then reached a x 8 else reached a x 64
  if i > n then n else i

def sweep (f : State) (i hi : Nat) : Nat × Nat :=
  let stop := past f.valueLo f.leaves hi
  if stop ≤ i then (maxWord, 0) else hull f.idLo f.idHi i (stop - i)

def pair (f : State) (lo hi : Nat) : Nat × Nat :=
  if lo > f.valueHi 1 ∨ f.valueLo 0 > hi then (maxWord, 0)
  else
    let a := masked (f.valueLo 0) (f.valueHi 0) lo hi (f.idLo 0) maxWord
    let b := masked (f.valueLo 1) (f.valueHi 1) lo hi (f.idLo 1) maxWord
    let c := masked (f.valueLo 0) (f.valueHi 0) lo hi (f.idHi 0) 0
    let d := masked (f.valueLo 1) (f.valueHi 1) lo hi (f.idHi 1) 0
    (lower a b, upper c d)

def enclose (f : State) (lo hi : Nat) : Nat × Nat :=
  let n := f.leaves
  if n < 3 then pair f lo hi
  else
    let i := locate f.valueHi n lo
    let start := f.valueLo (if i < 63 then i else 63)
    if start > hi ∨ i ≥ n then (maxWord, 0)
    else
      let next := if i < 63 then i + 1 else i
      if i = next ∨ f.valueLo next > hi then (f.idLo i, f.idHi i)
      else sweep f i hi

def predict (f : State) (lo hi : Nat) : Nat × Nat :=
  if f.leaves > 64 then (maxWord, 0)
  else if lo > hi then (maxWord, 0)
  else if f.leaves = 1 then
    if f.valueLo 0 ≤ hi ∧ lo ≤ f.valueHi 0 then (f.idLo 0, f.idHi 0) else (maxWord, 0)
  else enclose f lo hi

def seek (ids : Words) (id : Nat) : Nat → Nat
  | 0 => 0
  | j + 1 => if ids j > id then seek ids id j else j + 1

def put (a : Words) (n i x : Nat) : Words := write (rise (n - i) i a) i x

-- The IDs, how many there are and how many lie before the main interval.
abbrev Found := Words × Nat × Nat

def add (ids : Words) (n front first id : Nat) : Found :=
  let i := seek ids id n
  if i > 0 ∧ ids (i - 1) = id then (ids, n, front)
  else (put ids n i id, n + 1, if id < first then front + 1 else front)

def select (f : State) (lo hi first last : Nat) (ids : Words) : Nat → Found
  | 0 => (ids, 0, 0)
  | k + 1 =>
    let found := select f lo hi first last ids k
    let x := f.points k
    let id := f.owners k
    if lo ≤ x ∧ x ≤ hi ∧ (id < first ∨ id > last) then
      add found.1 found.2.1 found.2.2 first id
    else found

def windows (f : State) (lo hi first last : Nat) (ids : Words) : Found :=
  if f.exceptions > 16 then (ids, 17, 0) else select f lo hi first last ids f.exceptions

-- The status, then both outputs.
def domain (lowerKind start upperKind stop lo hi : Nat) : Nat × Nat × Nat :=
  if lowerKind > 2 ∨ upperKind > 2 then (0, lo, hi)
  else if lowerKind = 2 ∧ start = maxWord then (0, lo, hi)
  else if upperKind = 2 ∧ stop = 0 then (0, lo, hi)
  else
    (1, if lowerKind = 0 then 0 else if lowerKind = 1 then start else start + 1,
      if upperKind = 0 then maxWord else if upperKind = 1 then stop else stop - 1)

def allowance (rows cap first last : Nat) : Nat :=
  if rows < 256 ∨ rows > cap then 0
  else (if first ≤ last then last - first else 0) / 2 + 1

-- The answer and the new limit.
def prefer (first last limit : Nat) : Nat × Nat :=
  let span := if first ≤ last then last - first else 0
  if span ≥ limit then (0, limit) else (1, span)

/-! The three functions that Rust inlines, over machine words. -/

def inlineDomain (lowerKind start upperKind stop lo hi : UInt32) : UInt8 × UInt32 × UInt32 :=
  if (if lowerKind > 2 then true else decide (upperKind > 2)) then (0, lo, hi)
  else if (if lowerKind == 2 then start == 4294967295 else false) then (0, lo, hi)
  else if (if upperKind == 2 then stop == 0 else false) then (0, lo, hi)
  else
    (1, if lowerKind == 0 then 0 else if lowerKind == 1 then start else start + 1,
      if upperKind == 0 then 4294967295 else if upperKind == 1 then stop else stop - 1)

def inlineAllowance (rows cap : UInt64) (first last : UInt32) : UInt32 :=
  if (if rows < 256 then true else decide (rows > cap)) then 0
  else (if first ≤ last then last - first else 0) / 2 + 1

def inlinePrefer (first last limit : UInt32) : UInt8 × UInt32 :=
  let span := if first ≤ last then last - first else 0
  if span ≥ limit then (0, limit) else (1, span)

/-! The Rust binding. -/

def new : State where
  valueLo := fun _ => maxWord
  valueHi := fun _ => maxWord
  idLo := fun _ => maxWord
  idHi := fun _ => 0
  points := fun _ => 0
  owners := fun _ => 0
  leaves := 0
  exceptions := 0

def State.fit (f : State) (x id : Nat) : State := (Source.fit f x id).1

def State.predict (f : State) (values : Interval) : Option Interval :=
  let found := Source.predict f values.lo values.hi
  if found.1 ≤ found.2 then some ⟨found.1, found.2⟩ else none

structure Cursor where
  ids : Words
  next : Nat
  front : Nat
  count : Nat
  main : Option Interval

-- The caller lends the buffer `ids`. Without exceptions there is no call.
def State.cursor (f : State) (values : Interval) (main : Option Interval) (ids : Words) : Cursor :=
  let found :=
    if f.exceptions = 0 then (ids, 0, 0)
    else
      let outer := main.getD ⟨1, 0⟩
      windows f values.lo values.hi outer.lo outer.hi ids
  ⟨found.1, 0, found.2.2, found.2.1, main⟩

-- One call of `Iterator::next`.
def Cursor.step (w : Cursor) : Option (Interval × Cursor) :=
  if w.next = w.front ∧ w.main.isSome then
    w.main.map fun main => (main, { w with main := none })
  else if w.next < w.count then
    some (point (w.ids w.next), { w with next := w.next + 1 })
  else none

-- Everything yielded by the first calls, up to the first `None`.
def Cursor.drain : Nat → Cursor → List Interval
  | 0, _ => []
  | n + 1, w =>
    match w.step with
    | some (r, w) => r :: drain n w
    | none => []

-- At most 16 IDs and the main interval precede the first `None`. The scan
-- lends a buffer of zeros.
def State.windows (f : State) (values : Interval) (main : Option Interval) : List Interval :=
  (f.cursor values main fun _ => 0).drain 18

inductive End where
  | unbounded | included (x : Nat) | excluded (x : Nat)

def End.parts : End → Nat × Nat
  | .unbounded => (0, 0)
  | .included x => (1, x)
  | .excluded x => (2, x)

def ends (lower upper : End) : Option Interval :=
  let known := domain lower.parts.1 lower.parts.2 upper.parts.1 upper.parts.2 0 0
  if known.1 ≠ 0 then some ⟨known.2.1, known.2.2⟩ else none

def bound (number : α → Option Nat) : Bound α → Option End
  | .unbounded => some .unbounded
  | .included v => (number v).map .included
  | .excluded v => (number v).map .excluded

def interval (number : α → Option Nat) : Test α → Option Interval
  | .eq v => (number v).map point
  | .range lower upper =>
    (bound number lower).bind fun lower => (bound number upper).bind fun upper => ends lower upper
  | .other => none

/-! The planner. Its state is the limit and the best prediction so far. -/

abbrev Best := Nat × Option (Prediction State)

def offer (field : State) (values : Interval) (s : Best) : Best :=
  let main := field.predict values
  let outer := main.getD (point 0)
  let answer := prefer outer.lo outer.hi s.1
  if answer.1 ≠ 0 then (answer.2, some ⟨field, main, values⟩) else (answer.2, s.2)

mutual
def walk (number : α → Option Nat) (fields : List (String × State)) : Node α → Best → Best
  | .leaf path test, s =>
    match interval number test, find fields path with
    | some values, some field => offer field values s
    | _, _ => s
  | .and nodes, s => walkAll number fields nodes s
  | .other, s => s
def walkAll (number : α → Option Nat) (fields : List (String × State)) :
    List (Node α) → Best → Best
  | [], s => s
  | node :: nodes, s => walkAll number fields nodes (walk number fields node s)
end

def plan (number : α → Option Nat) (fields : List (String × State)) (rows cap : Nat)
    (extent : Interval) (node : Node α) : Option (Prediction State) :=
  let limit := allowance rows cap extent.lo extent.hi
  if limit = 0 then none else (walk number fields node (limit, none)).2

end Kasumi.LearnedField.Source
"""


if __name__ == "__main__":
    write_or_check("LearnedFieldSource", generate())
    check_mutations()
