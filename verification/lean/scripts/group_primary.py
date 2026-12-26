#!/usr/bin/env python3
"""Check primary directory admission, both callbacks, growth and completion."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    # GroupLeaf, GroupRefill, GroupRange, GroupRow and GroupProbe project
    # rank::id and the posting operations resume, visit, route and nonempty.
    src = read(QUERY + "makoto/primary/src/primary.mkt")
    exactly(src, """
        pub fn admit(last: &[u8], id: &[u8], count: u64, slots: u64, cap: u64) -> u8 {
            if count != 0 && posting::resume(rank::id(&last, &id)) == 0 {
                return 0;
            }
            if posting::visit(count, cap) == 0 {
                return 1;
            }
            if count == slots { 2 } else { 3 }
        }

        pub fn grow(slots: u64, cap: u64) -> u64 {
            let base = if slots < 16 { 16 } else { slots };
            if base > cap / 2 { cap } else { base * 2 }
        }
    """)
    # GroupPrimary.admit_contract and grow_contract prove these clauses.
    spec = read(QUERY + "makoto/primary/src/primary.spec.mkt")
    at(spec, """
        pub fn admit(last: &[u8], id: &[u8], count: u64, slots: u64, cap: u64) -> u8
            ensures result <= 3
            ensures result == 0 <==> count > 0 && rank::order(last, id, 0, last.len()) != 0
            ensures count > 0 && last.len() == 0 && id.len() == 0 ==> result == 0
            ensures result == 1
                <==> (count == 0 || rank::order(last, id, 0, last.len()) == 0) && count >= cap
            ensures result == 2
                <==> (count == 0 || rank::order(last, id, 0, last.len()) == 0)
                    && count < cap
                    && count == slots
            ensures slots == u64::MAX ==> result != 2;
    """)
    at(spec, """
        pub fn grow(slots: u64, cap: u64) -> u64
            ensures result <= cap
            ensures slots < cap ==> result > slots
            ensures cap < 32 || 2 * slots > cap ==> result == cap
            ensures cap >= 32 && slots <= 16 ==> result == 32
            ensures slots >= 16 && 2 * slots <= cap ==> result == 2 * slots;
    """)
    package = read(QUERY + "makoto/primary/Kamotsu.toml")
    at(package, """
        [dependencies]
        posting = { path = "../posting" }
        rank = { path = "../rank" }
    """)
    # The whole generated file, including both 64-bit length assertions.
    exactly(read(QUERY + "makoto/primary/inline.rs"), """
        const _: () = assert!(usize::BITS == 64);
        #[inline(always)]
        #[allow(unused_mut, unused_variables, unused_assignments)]
        #[allow(clippy::needless_return, clippy::too_many_arguments)]
        pub fn makoto_6kasumi_7primary_admit(
            v0: &[u8], v1: &[u8], v2: u64, v3: u64, v4: u64) -> u8 {
            #[inline(always)]
            #[allow(unused_mut, unused_variables, unused_assignments)]
            #[allow(clippy::needless_return, clippy::too_many_arguments)]
            fn helper12(v0: u8) -> u8 {
                let mut v1: bool;
                let mut v2: u8;
                v1 = v0 == 0u8;
                if v1 { v2 = 1u8; } else { v2 = 0u8; }
                return v2;
            }
            #[inline(always)]
            #[allow(unused_mut, unused_variables, unused_assignments)]
            #[allow(clippy::needless_return, clippy::too_many_arguments)]
            fn helper15(v0: u64, v1: u64) -> u8 {
                let mut v2: bool;
                let mut v3: u8;
                v2 = v0 < v1;
                if v2 { v3 = 1u8; } else { v3 = 0u8; }
                return v3;
            }
            #[inline(always)]
            #[allow(unused_mut, unused_variables, unused_assignments)]
            #[allow(clippy::needless_return, clippy::too_many_arguments)]
            fn helper32(v0: &[u8], v1: &[u8]) -> u8 {
                (v0.cmp(v1) as i8 + 1) as u8
            }
            let mut v5: bool;
            let mut v6: bool;
            let mut v7: u8;
            let mut v8: u8;
            let mut v9: bool;
            let mut v10: u8;
            let mut v11: bool;
            let mut v12: bool;
            let mut v13: u8;
            v5 = v2 != 0u64;
            if v5 {
                v7 = helper32(v0, v1);
                let arg0 = v7;
                v8 = helper12(arg0);
                v9 = v8 == 0u8;
                v6 = v9;
            } else { v6 = false; }
            if v6 { return 0u8; }
            let arg0 = v2;
            let arg1 = v4;
            v10 = helper15(arg0, arg1);
            v11 = v10 == 0u8;
            if v11 { return 1u8; }
            v12 = v2 == v3;
            if v12 { v13 = 2u8; } else { v13 = 3u8; }
            return v13;
        }

        const _: () = assert!(usize::BITS == 64);
        #[inline(always)]
        #[allow(unused_mut, unused_variables, unused_assignments)]
        #[allow(clippy::needless_return, clippy::too_many_arguments)]
        pub fn makoto_6kasumi_7primary_grow(v0: u64, v1: u64) -> u64 {
            let mut v2: bool;
            let mut v3: u64;
            let mut v4: u64;
            let mut v5: u64;
            let mut v6: bool;
            let mut v7: u64;
            v2 = v0 < 16u64;
            if v2 { v3 = 16u64; } else { v3 = v0; }
            v4 = v3;
            v5 = v1 / 2u64;
            v6 = v4 > v5;
            if v6 { v7 = v1; } else { v7 = (v4).wrapping_mul(2u64); }
            return v7;
        }
    """)


def check_binding():
    bridge = read(QUERY + "src/structured/posting.rs")
    at(bridge, "pub(crate) mod primary;")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/posting/inline.rs");')
    primary = read(QUERY + "src/structured/posting/primary.rs")
    at(primary, """
        #[cfg(feature = "makoto-counts")]
        use super::inline as posting;
        #[cfg(feature = "makoto-counts")]
        mod inline {
            include!("../../../makoto/primary/inline.rs");
        }
    """)
    for i, name in enumerate(("SET", "LIST", "GROW", "FINISH", "UNIVERSE", "RESIDENT")):
        at(primary, f"""
            #[cfg(feature = "makoto-counts")]
            pub(crate) const {name}: u8 = {1 << i};
        """)
    exactly(body(primary, "enum Step"), "Unordered, Full, Grow, Append,")
    exactly(body(primary, "enum Visit"), "Declined, Complete, Partial,")
    exactly(body(primary, "enum Universe"), "Resident, Restricted, Directory,")
    at(primary, """
        #[derive(Clone, Copy, Default)]
        pub(crate) struct Policy {
            #[cfg(feature = "makoto-counts")]
            pub(super) rust: u8,
        }
    """)
    exactly(body(primary, "impl Policy"), """
        #[inline]
        pub(crate) fn current() -> Self {
            #[cfg(all(test, feature = "makoto-counts"))]
            {
                use crate::paired_bench::{
                    CountPrimaryFinish, CountPrimaryGrow, CountPrimaryList, CountPrimaryResident,
                    CountPrimarySet, CountPrimaryUniverse, Counts, reference,
                };
                let rust = match reference() {
                    Some(Counts) => u8::MAX,
                    Some(CountPrimarySet) => SET,
                    Some(CountPrimaryList) => LIST,
                    Some(CountPrimaryGrow) => GROW,
                    Some(CountPrimaryFinish) => FINISH,
                    Some(CountPrimaryUniverse) => UNIVERSE,
                    Some(CountPrimaryResident) => RESIDENT,
                    _ => 0,
                };
                Self { rust }
            }
            #[cfg(not(all(test, feature = "makoto-counts")))]
            Self::default()
        }

        #[inline]
        pub(crate) fn insert(self, last: Option<&str>, id: &str, count: usize, cap: usize) -> Step {
            #[cfg(feature = "makoto-counts")]
            if self.rust & SET == 0 {
                return admit(last, id, count, usize::MAX, cap);
            }
            if last.is_some_and(|prior| prior >= id) {
                Step::Unordered
            } else if count >= cap {
                Step::Full
            } else {
                Step::Append
            }
        }

        #[inline]
        pub(crate) fn append(self, ids: &[String], id: &str, slots: usize, cap: usize) -> Step {
            #[cfg(feature = "makoto-counts")]
            if self.rust & LIST == 0 {
                let last = ids.last().map(String::as_str);
                return admit(last, id, ids.len(), slots, cap);
            }
            if ids.last().is_some_and(|prior| prior.as_str() >= id) {
                Step::Unordered
            } else if ids.len() >= cap {
                Step::Full
            } else if ids.len() == slots {
                Step::Grow
            } else {
                Step::Append
            }
        }

        #[inline]
        pub(crate) fn grow(self, slots: usize, cap: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if self.rust & GROW == 0 {
                return inline::makoto_6kasumi_7primary_grow(slots as u64, cap as u64) as usize;
            }
            slots.saturating_mul(2).max(32).min(cap)
        }

        #[inline]
        pub(crate) fn finish(self, available: bool, visited: bool) -> Visit {
            #[cfg(feature = "makoto-counts")]
            if self.rust & FINISH == 0 {
                return match posting::makoto_6kasumi_7posting_route(available.into(), visited.into()) {
                    0 => Visit::Declined,
                    1 => Visit::Complete,
                    2 => Visit::Partial,
                    tag => unreachable!("unexpected directory outcome {tag}"),
                };
            }
            if available {
                Visit::Complete
            } else if visited {
                Visit::Partial
            } else {
                Visit::Declined
            }
        }

        #[inline]
        pub(crate) fn universe(self, restricted: bool, directory: bool) -> Universe {
            #[cfg(feature = "makoto-counts")]
            if self.rust & UNIVERSE == 0 {
                return match posting::makoto_6kasumi_7posting_route(restricted.into(), directory.into())
                {
                    0 => Universe::Resident,
                    1 => Universe::Restricted,
                    2 => Universe::Directory,
                    tag => unreachable!("unexpected candidate universe {tag}"),
                };
            }
            if restricted {
                Universe::Restricted
            } else if directory {
                Universe::Directory
            } else {
                Universe::Resident
            }
        }

        #[inline]
        pub(crate) fn resident(self, shared: bool, ids: usize) -> bool {
            #[cfg(feature = "makoto-counts")]
            if self.rust & RESIDENT == 0 {
                return shared && posting::predicate_makoto_6kasumi_7posting_nonempty(ids as u64);
            }
            shared && ids != 0
        }
    """)
    exactly(body(primary, "fn unordered() -> Error"),
            'Error::new(ErrorCode::Corruption, "unordered primary directory")')
    exactly(body(primary, "fn partial() -> Error"),
            'Error::new(ErrorCode::Corruption, "partial primary directory")')
    exactly(body(primary, "fn full() -> Error"),
            'crate::scalar::exhausted("query candidate budget exceeded")')
    exactly(body(primary, """
        fn admit(last: Option<&str>, id: &str, count: usize, slots: usize, cap: usize) -> Step
    """), """
        debug_assert_eq!(last.is_none(), count == 0);
        let last = last.unwrap_or_default();
        match inline::makoto_6kasumi_7primary_admit(
            last.as_bytes(),
            id.as_bytes(),
            count as u64,
            slots as u64,
            cap as u64,
        ) {
            0 => Step::Unordered,
            1 => Step::Full,
            2 => Step::Grow,
            3 => Step::Append,
            tag => unreachable!("unexpected directory step {tag}"),
        }
    """)


def check_ledger():
    memory = read(QUERY + "src/workspace.rs")
    exactly(body(memory, "pub fn reserve(&mut self, additional_bytes: u64) -> Result<()>"), """
        let live = self.live.checked_add(additional_bytes).ok_or_else(overflow)?;
        if live > self.peak {
            self.workspace.ensure_peak(live)?;
        }
        self.live = live;
        self.peak = self.peak.max(live);
        Ok(())
    """)
    exactly(body(memory, "pub fn release(&mut self, bytes: u64) -> Result<()>"), """
        let live = self.live.checked_sub(bytes)
            .filter(|live| *live >= self.floor)
            .ok_or_else(inconsistent)?;
        self.live = live;
        Ok(())
    """)
    # An unallocated vector and an empty string cost nothing.
    cost = read(QUERY + "src/allocation.rs")
    exactly(body(cost, "fn allocation_bytes(requested: u64) -> Result<u64>"), """
        if requested == 0 {
            return Ok(0);
        }
        add(requested.checked_next_power_of_two().ok_or_else(overflow)?, 64,)
    """)
    exactly(body(cost, "pub fn vec_bytes<T>(len: usize) -> Result<u64>"), """
        let requested = len.checked_mul(size_of::<T>()).ok_or_else(overflow)?;
        allocation_bytes(u64::try_from(requested).map_err(|_| overflow())?)
    """)
    exactly(body(cost, "fn string_clone_bytes(value: &str) -> Result<u64>"),
            "allocation_bytes(u64::try_from(value.len()).map_err(|_| overflow())?)")


def check_list():
    lib = read(QUERY + "src/lib.rs")
    at(lib, "use structured::posting::primary;")
    at(lib, """
        memory.scope(|memory| {
            self.indexed_candidate_ids_in(source, request, limits, cancellation, memory)
        })
    """)
    host = body(lib, "fn indexed_candidate_ids_in<")
    exactly(body(host, "if matches!(filter, structured::Node::All)"), """
        let baseline = memory.live_bytes();
        let policy = primary::Policy::current();
        let cap = limits.max_query_candidates;
        let mut ids = Vec::<String>::new();
        let mut slots = 0usize;
        let mut append = |id: &str| {
            cancellation.check()?;
            #[cfg(all(test, feature = "makoto-counts"))]
            primary::observe(primary::LIST);
            match policy.append(&ids, id, slots, cap) {
                primary::Step::Unordered => return Err(primary::unordered()),
                primary::Step::Full => return Err(primary::full()),
                primary::Step::Grow => {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    primary::observe(primary::GROW);
                    let next = policy.grow(slots, cap);
                    memory.reserve(allocation::vec_bytes::<String>(next)?)?;
                    ids.reserve_exact(next - slots);
                    memory.release(allocation::vec_bytes::<String>(slots)?)?;
                    slots = next;
                }
                primary::Step::Append => {}
            }
            memory.reserve(allocation::string_clone_bytes(id)?)?;
            ids.push(id.to_owned());
            Ok(())
        };
        let visit = if let Some(logical) = &indexes.logical_ids {
            logical.visit_selected(source, cancellation, &mut append)?;
            primary::Visit::Complete
        } else {
            let available = source.visit_primary_ids(cancellation, append)?;
            #[cfg(all(test, feature = "makoto-counts"))]
            primary::observe(primary::FINISH);
            policy.finish(available, !ids.is_empty())
        };
        match visit {
            primary::Visit::Complete => return Ok((ids, memory.live_bytes() - baseline)),
            primary::Visit::Partial => return Err(primary::partial().into()),
            primary::Visit::Declined => {}
        }
    """)
    # Only a declined directory reaches the stored postings.
    at(host, """
        primary::Visit::Declined => {} } }
        let candidates = match indexes.structured.stored_posting(
    """)


def check_completion():
    logical = read(QUERY + "src/logical_ids.rs")
    at(logical, "use crate::{QueryIndexes, structured::posting::primary};")
    exactly(body(logical, """
        fn visit_selected<S: crate::DocumentSource + ?Sized>(
            &self,
            source: &S,
            cancellation: &crate::QueryCancellation,
            mut lend: impl FnMut(&str) -> Result<()>,
        ) -> crate::ReadResult<(), S::Failure>
    """), """
        let mut visited = false;
        let available = source.visit_primary_ids(cancellation, |id| {
            visited = true;
            lend(id)
        })?;
        #[cfg(all(test, feature = "makoto-counts"))]
        primary::observe(primary::FINISH);
        match primary::Policy::current().finish(available, visited) {
            primary::Visit::Complete => Ok(()),
            primary::Visit::Partial => Err(primary::partial().into()),
            primary::Visit::Declined => Ok(self.visit(lend)?),
        }
    """)
    # The query's identity wrapper propagates the callback error unchanged.
    source = read(QUERY + "src/document_source.rs")
    wrapper = body(source, "DocumentSource for BoundSource<'_, S>")
    exactly(body(wrapper, "fn visit_primary_ids("), """
        self.check()?;
        let available = self.source.visit_primary_ids(cancellation, |id| {
            self.check()?;
            lend(id)
        })?;
        self.check()?;
        Ok(available)
    """)


def check_set():
    host = read(QUERY + "src/structured.rs")
    at(host, "use posting::primary;")
    at(host, "pub(crate) type IdSet = OrdSet<Arc<str>>;")
    # The learned shortcut before this statement returns its own candidates.
    callee = body(host, "pub(crate) fn fallback_candidates<")
    exactly(callee[at(callee, "let mut selected = IdSet::new();"):], """
        let mut selected = IdSet::new();
        let policy = primary::Policy::current();
        #[cfg(all(test, feature = "makoto-counts"))]
        primary::observe(primary::UNIVERSE);
        let choice = policy.universe(restricted.is_some(), self.logical_ids.is_some());
        let universe = match (choice, restricted, &self.logical_ids) {
            (primary::Universe::Restricted, Some(ids), _) => ids,
            (primary::Universe::Resident, None, None) => &self.structured.ids,
            (primary::Universe::Directory, None, Some(logical)) => {
                if let Some(scan) = Scan::prepare(filter, &self.structured.fields)?
                    && !scan.has_leaf()
                    && !scan.evaluate(&Value::Null, cancellation)?
                {
                    return Ok(selected);
                }
                logical.visit_selected(source, cancellation, |id| {
                    cancellation.check()?;
                    #[cfg(all(test, feature = "makoto-counts"))]
                    primary::observe(primary::SET);
                    let last = selected.get_max().map(|id: &Arc<str>| id.as_ref());
                    match policy.insert(last, id, selected.len(), cap) {
                        primary::Step::Unordered => return Err(primary::unordered()),
                        primary::Step::Full => return Err(primary::full()),
                        primary::Step::Grow | primary::Step::Append => {}
                    }
                    reserve_posting_id(memory, id)?;
                    selected.insert(Arc::from(id));
                    Ok(())
                })?;
                &selected
            }
            _ => unreachable!("the candidate universe matches its available inputs"),
        };
        #[cfg(all(test, feature = "makoto-counts"))]
        primary::observe(primary::RESIDENT);
        self.structured.candidates(
            source,
            filter,
            universe,
            policy.resident(universe.ptr_eq(&self.structured.ids), universe.len()),
            allow_scan,
            allow_index_reads,
            cap,
            cancellation,
            memory,
        )
    """)
    exactly(body(host, "fn reserve_posting_id<"), """
        memory.reserve(crate::allocation::add(
            2048 + (2 * size_of::<usize>()) as u64,
            crate::allocation::string_clone_bytes(id)?,
        )?)
    """)


def generate():
    check_decisions()
    check_binding()
    check_ledger()
    check_list()
    check_completion()
    check_set()
    return """-- Checked against the primary directory step, its Rust policy, both ID
-- callbacks, the completion paths and the workspace ledger.
import Kasumi.GroupLeaf
import Kasumi.GroupRow

namespace Kasumi.GroupPrimary.Source
open GroupCutoff.Source (maxWord)
open GroupLeaf.Source (Bytes idTag)
open GroupStored.Source (Failure)

-- GroupLeaf, GroupRefill and GroupRange check the three imported operations.
def admit (last id : Bytes) (count slots cap : Nat) : UInt8 :=
  if count ≠ 0 ∧ GroupRefill.Source.resume (idTag last id).toNat = 0 then 0
  else if GroupRange.Source.admit count cap = 0 then 1
  else if count = slots then 2 else 3

def grow (slots cap : Nat) : Nat :=
  let base := if slots < 16 then 16 else slots
  if base > cap / 2 then cap else base * 2

-- The generated step repeats its imports as private helpers. Casting an
-- Ordering to i8 gives -1, 0 or 1.
def castOrder : Ordering → Int8
  | .lt => -1
  | .eq => 0
  | .gt => 1

def inlineId (a b : Bytes) : UInt8 := (castOrder (compare a b) + 1).toUInt8
def inlineResume (order : UInt8) : UInt8 := if order == 0 then 1 else 0
def inlineVisit (visited cap : UInt64) : UInt8 := if visited < cap then 1 else 0

def inlineAdmit (last id : Bytes) (count slots cap : UInt64) : UInt8 :=
  let reject := if count != 0 then inlineResume (inlineId last id) == 0 else false
  if reject then 0
  else if inlineVisit count cap == 0 then 1
  else if count == slots then 2 else 3

def inlineGrow (slots cap : UInt64) : UInt64 :=
  let base := if slots < 16 then 16 else slots
  let half := cap / 2
  if base > half then cap else base * 2

inductive Step where
  | unordered | full | grow | append
  deriving DecidableEq

inductive Visit where
  | declined | complete | incomplete
  deriving DecidableEq

inductive Domain where
  | resident | restricted | directory
  deriving DecidableEq

-- None stands for the unreachable arm of each Rust match.
def step (tag : UInt8) : Option Step :=
  if tag = 0 then some .unordered else if tag = 1 then some .full
  else if tag = 2 then some .grow else if tag = 3 then some .append else none

def outcome (tag : UInt8) : Option Visit :=
  if tag = 0 then some .declined else if tag = 1 then some .complete
  else if tag = 2 then some .incomplete else none

def source (tag : UInt8) : Option Domain :=
  if tag = 0 then some .resident else if tag = 1 then some .restricted
  else if tag = 2 then some .directory else none

-- A missing predecessor is passed as the empty string.
def wrapper (last : Option Bytes) (id : Bytes) (count slots cap : Nat) : Option Step :=
  step (admit (last.getD []) id count slots cap)

structure Policy where
  insert : Option Bytes → Bytes → Nat → Nat → Option Step
  append : List Bytes → Bytes → Nat → Nat → Option Step
  grow : Nat → Nat → Nat
  finish : Bool → Bool → Option Visit
  domain : Bool → Bool → Option Domain
  resident : Bool → Nat → Bool

def makoto : Policy where
  insert last id count cap := wrapper last id count maxWord cap
  append ids id slots cap := wrapper ids.getLast? id ids.length slots cap
  grow := grow
  finish available visited :=
    outcome (GroupRow.Source.route available.toUInt8 visited.toUInt8)
  domain restricted directory :=
    source (GroupRow.Source.route restricted.toUInt8 directory.toUInt8)
  resident shared n := shared && GroupProbe.Source.nonempty n == 1

def rust : Policy where
  insert last id count cap :=
    if last.any fun prior => decide (prior ≥ id) then some .unordered
    else if count ≥ cap then some .full
    else some .append
  append ids id slots cap :=
    if ids.getLast?.any fun prior => decide (prior ≥ id) then some .unordered
    else if ids.length ≥ cap then some .full
    else if ids.length = slots then some .grow
    else some .append
  grow slots cap := min (max (min (slots * 2) maxWord) 32) cap
  finish available visited :=
    some (if available then .complete else if visited then .incomplete else .declined)
  domain restricted directory :=
    some (if restricted then .restricted else if directory then .directory else .resident)
  resident shared n := shared && n != 0

def choose (mask : UInt8) : Policy where
  insert := if mask &&& 1 == 0 then makoto.insert else rust.insert
  append := if mask &&& 2 == 0 then makoto.append else rust.append
  grow := if mask &&& 4 == 0 then makoto.grow else rust.grow
  finish := if mask &&& 8 == 0 then makoto.finish else rust.finish
  domain := if mask &&& 16 == 0 then makoto.domain else rust.domain
  resident := if mask &&& 32 == 0 then makoto.resident else rust.resident

-- Costs are the results of vec_bytes::<String>, string_clone_bytes and the
-- argument of reserve_posting_id. The provider sees the visit and the
-- live total that it must cover. Floor belongs to the enclosing scope.
structure Host where
  poll : Nat → Bool
  ensure : Nat → Nat → Except Failure Unit
  buffer : Nat → Except Failure Nat
  text : Bytes → Except Failure Nat
  node : Bytes → Except Failure Nat
  floor : Nat
  overflow : Failure
  inconsistent : Failure
  panic : Failure

-- Capacity is the length last requested from the vector's allocator.
-- A candidate set lists its members in ascending order.
structure State where
  ids : List Bytes
  slots : Nat
  capacity : Nat
  live : Nat
  peak : Nat

inductive Action where
  | reserve (cost : Except Failure Nat)
  | extend (additional : Nat)
  | release (cost : Except Failure Nat)
  | resize (slots : Nat)
  | push (id : Bytes)
  | insert (id : Bytes)

def place (x : Bytes) : List Bytes → List Bytes
  | [] => [x]
  | y :: ys =>
    match compare x y with
    | .lt => x :: y :: ys
    | .eq => y :: ys
    | .gt => y :: place x ys

-- QueryMemory consults its provider only for a new peak.
def reserve (h : Host) (i : Nat) (s : State) (n : Nat) : Except Failure State :=
  if s.live + n > maxWord then .error h.overflow
  else if s.live + n > s.peak then
    match h.ensure i (s.live + n) with
    | .error e => .error e
    | .ok () => .ok { s with live := s.live + n, peak := s.live + n }
  else .ok { s with live := s.live + n }

def release (h : Host) (s : State) (n : Nat) : Except Failure State :=
  if n ≤ s.live ∧ h.floor ≤ s.live - n then .ok { s with live := s.live - n }
  else .error h.inconsistent

def act (h : Host) (i : Nat) (s : State) : Action → Except Failure State
  | .reserve (.error e) => .error e
  | .reserve (.ok n) => reserve h i s n
  | .extend n => .ok { s with capacity := max s.capacity (s.ids.length + n) }
  | .release (.error e) => .error e
  | .release (.ok n) => release h s n
  | .resize n => .ok { s with slots := n }
  | .push id => .ok { s with ids := s.ids ++ [id] }
  | .insert id => .ok { s with ids := place id s.ids }

def perform (h : Host) (i : Nat) (s : State) : List Action → Except Failure State
  | [] => .ok s
  | a :: as =>
    match act h i s a with
    | .error e => .error e
    | .ok t => perform h i t as

-- Statements of the two callbacks after their cancellation poll.
def growth (h : Host) (slots next : Nat) : List Action :=
  [.reserve (h.buffer next), .extend (next - slots), .release (h.buffer slots), .resize next]

def list (d : Policy) (h : Host) (cap : Nat) (s : State) (id : Bytes) :
    Except Failure (List Action) :=
  match d.append s.ids id s.slots cap with
  | some .unordered => .error .unordered
  | some .full => .error .budget
  | some .grow =>
    .ok (growth h s.slots (d.grow s.slots cap) ++ [.reserve (h.text id), .push id])
  | some .append => .ok [.reserve (h.text id), .push id]
  | none => .error h.panic

def collect (d : Policy) (h : Host) (cap : Nat) (s : State) (id : Bytes) :
    Except Failure (List Action) :=
  match d.insert s.ids.getLast? id s.ids.length cap with
  | some .unordered => .error .unordered
  | some .full => .error .budget
  | some .grow | some .append => .ok [.reserve (h.node id), .insert id]
  | none => .error h.panic

abbrev Callback := State → Bytes → Except Failure (List Action)

def lend (h : Host) (f : Callback) (i : Nat) (s : State) (id : Bytes) : Except Failure State :=
  if h.poll i then
    match f s id with
    | .error e => .error e
    | .ok actions => perform h i s actions
  else .error .cancelled

def walk (h : Host) (f : Callback) (i : Nat) (s : State) : List Bytes → Except Failure State
  | [] => .ok s
  | x :: xs =>
    match lend h f i s x with
    | .error e => .error e
    | .ok t => walk h f (i + 1) t xs

-- The IDs actually lent by a source and its final status. A source error
-- after a prefix is that prefix with an error status.
structure Rows (α : Type) where
  ids : List Bytes
  status : Except Failure α

-- LogicalIds::visit_selected. Declining the directory replays the same
-- callback over the logical row roots.
def selected (d : Policy) (h : Host) (f : Callback) (s : State) (primary : Rows Bool)
    (logical : Rows Unit) : Except Failure State :=
  match walk h f 0 s primary.ids with
  | .error e => .error e
  | .ok t =>
    match primary.status with
    | .error e => .error e
    | .ok available =>
      match d.finish available (!primary.ids.isEmpty) with
      | some .complete => .ok t
      | some .incomplete => .error .incomplete
      | some .declined =>
        match walk h f primary.ids.length t logical.ids with
        | .error e => .error e
        | .ok u =>
          match logical.status with
          | .error e => .error e
          | .ok () => .ok u
      | none => .error h.panic

def start (base peak : Nat) : State := ⟨[], 0, 0, base, peak⟩

-- The unfiltered branch of indexed_candidate_ids_in, with its additional
-- live bytes. None continues with the stored postings.
def all (d : Policy) (h : Host) (cap base peak : Nat) (primary : Rows Bool)
    (logical : Option (Rows Unit)) : Except Failure (Option (List Bytes × Nat)) :=
  let finish (t : State) : Option Visit → Except Failure (Option (List Bytes × Nat))
    | some .complete => .ok (some (t.ids, t.live - base))
    | some .incomplete => .error .incomplete
    | some .declined => .ok none
    | none => .error h.panic
  match logical with
  | some rows =>
    match selected d h (list d h cap) (start base peak) primary rows with
    | .error e => .error e
    | .ok t => finish t (some .complete)
  | none =>
    match walk h (list d h cap) 0 (start base peak) primary.ids with
    | .error e => .error e
    | .ok t =>
      match primary.status with
      | .error e => .error e
      | .ok available => finish t (d.finish available (!t.ids.isEmpty))

-- The universe match in fallback_candidates. Constant reports whether a
-- filter without leaves is false, which returns no candidates at once.
def fallback (d : Policy) (h : Host) (cap base peak : Nat) (restricted : Option (List Bytes))
    (own : List Bytes) (constant : Except Failure Bool) (primary : Rows Bool)
    (logical : Option (Rows Unit)) : Except Failure (Option (List Bytes)) :=
  match d.domain restricted.isSome logical.isSome, restricted, logical with
  | some .restricted, some ids, _ => .ok (some ids)
  | some .resident, none, none => .ok (some own)
  | some .directory, none, some rows =>
    match constant with
    | .error e => .error e
    | .ok true => .ok none
    | .ok false =>
      match selected d h (collect d h cap) (start base peak) primary rows with
      | .error e => .error e
      | .ok t => .ok (some t.ids)
  | _, _, _ => .error h.panic

end Kasumi.GroupPrimary.Source
"""


if __name__ == "__main__":
    write_or_check("GroupPrimarySource", generate())
