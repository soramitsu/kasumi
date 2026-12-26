-- Checked against the selection and the heapsort in kasumi-query, their Makoto
-- package and the calls between them.
import Kasumi.OrderedQueryApiHeap

namespace Kasumi.TopK.Source

variable {α : Type}

/-! The heap of `BinaryHeap` and of the Makoto selection. -/

def put (h : Nat → α) (i : Nat) (x : α) : Nat → α := fun j => if j = i then x else h j

/-- `rise`, and `sift_up` of the standard library: add `x` at `i`. -/
def rise (le : α → α → Bool) (h : Nat → α) (i : Nat) (x : α) : Nat → α :=
  if i = 0 then put h i x
  else if le x (h ((i - 1) / 2)) then put h i x
  else rise le (put h i (h ((i - 1) / 2))) ((i - 1) / 2) x
termination_by i

/-- `greater`: the greater child of `i`, the later one of equal children. -/
def next (le : α → α → Bool) (h : Nat → α) (n i : Nat) : Nat :=
  if 2 * i + 2 < n ∧ le (h (2 * i + 1)) (h (2 * i + 2)) then 2 * i + 2 else 2 * i + 1

/-- `settle`: `x` takes the place of the row at `i` of a heap with `n` rows. -/
def settle (le : α → α → Bool) (h : Nat → α) (n i : Nat) (x : α) : Nat → α :=
  if 2 * i + 1 < n then
    if le (h (next le h n i)) x then put h i x
    else settle le (put h i (h (next le h n i))) n (next le h n i) x
  else put h i x
termination_by n - i
decreasing_by unfold next; split <;> omega

/-- `sift_down_range` of the standard library, which `PeekMut` runs from the root. -/
def siftDown (le : α → α → Bool) (h : Nat → α) (n i : Nat) (x : α) : Nat → α :=
  if 2 * i + 1 ≤ n - 2 then
    let child := if le (h (2 * i + 1)) (h (2 * i + 2)) then 2 * i + 2 else 2 * i + 1
    if le (h child) x then put h i x else siftDown le (put h i (h child)) n child x
  else if 2 * i + 1 = n - 1 ∧ !le (h (n - 1)) x then put (put h i (h (n - 1))) (n - 1) x
  else put h i x
termination_by n - i
decreasing_by split <;> omega

/-! What a caller of the scans can observe before the winners are inserted:
cancellation checks, changes of the reservation and the error. -/

inductive Event where
  | check
  | grow (slots : Nat)
  | corrupt
  deriving DecidableEq

/-! The Rust reference. An entry of its heap is the ranked count and the tie. -/

def top : Nat := 2 ^ 64 - 1

/-- `count_key`, which is its own inverse. -/
def rank (descending : Bool) (count : Nat) : Nat := if descending then top - count else count

def pairLe (a b : Nat × Nat) : Bool := a.1 < b.1 || (a.1 == b.1 && a.2 ≤ b.2)

structure Ref where
  heap : Nat → Nat × Nat
  len : Nat
  left : Nat
  slots : Nat

def Ref.cutoff (s : Ref) (descending : Bool) : Nat := rank descending (s.heap 0).1

inductive Frontier where
  | count | skip | stop
  deriving DecidableEq

def frontier (remaining posting cutoff : Nat) (descending : Bool) : Frontier :=
  if (descending && remaining ≤ cutoff) || (!descending && cutoff == 1) then .stop
  else if descending && posting ≤ cutoff then .skip
  else .count

def growth (slots limit : Nat) : Nat := min (max (slots * 2) 1) limit

/-- The loop of `top_counts`, from the entry with number `tie` on. -/
def counted (limit : Nat) (descending : Bool) : List Nat → Nat → Ref → List Event × Ref
  | [], _, s => ([], s)
  | posting :: rest, tie, s =>
    if s.left = 0 then ([.check], s)
    else if s.len = limit ∧ frontier s.left posting (s.cutoff descending) descending = .stop then
      ([.check], s)
    else if s.len = limit ∧ frontier s.left posting (s.cutoff descending) descending = .skip then
      let r := counted limit descending rest (tie + 1) s
      (.check :: r.1, r.2)
    else if s.left < posting then ([.check, .corrupt], s)
    else
      let s := { s with left := s.left - posting }
      let entry := (rank descending posting, tie)
      if posting = 0 then
        let r := counted limit descending rest (tie + 1) s
        (.check :: r.1, r.2)
      else if s.len < limit then
        if s.len = s.slots then
          let slots := growth s.slots limit
          let r := counted limit descending rest (tie + 1)
            { s with heap := rise pairLe s.heap s.len entry, len := s.len + 1, slots }
          (.check :: .grow slots :: r.1, r.2)
        else
          let r := counted limit descending rest (tie + 1)
            { s with heap := rise pairLe s.heap s.len entry, len := s.len + 1 }
          (.check :: r.1, r.2)
      else if entry.1 < (s.heap 0).1 then
        let r := counted limit descending rest (tie + 1)
          { s with heap := siftDown pairLe s.heap s.len 0 entry }
        (.check :: r.1, r.2)
      else
        let r := counted limit descending rest (tie + 1) s
        (.check :: r.1, r.2)

/-- The two loops of `whole_lowest`. The first one takes `limit` entries. -/
def lowest (limit : Nat) : List Nat → Nat → Ref → List Event × Ref
  | [], _, s => ([], s)
  | posting :: rest, tie, s =>
    if s.len < limit then
      let r := lowest limit rest (tie + 1)
        { s with heap := rise pairLe s.heap s.len (posting, tie), len := s.len + 1 }
      (.check :: r.1, r.2)
    else if (s.heap 0).1 = 1 then ([], s)
    else if posting < (s.heap 0).1 then
      let r := lowest limit rest (tie + 1)
        { s with heap := siftDown pairLe s.heap s.len 0 (posting, tie) }
      (.check :: r.1, r.2)
    else
      let r := lowest limit rest (tie + 1) s
      (.check :: r.1, r.2)

/-- The winners in the array order of the heap, as they are inserted: tie and count. -/
def Ref.page (s : Ref) (descending : Bool) : List (Nat × Nat) :=
  (List.range s.len).map fun i => ((s.heap i).2, rank descending (s.heap i).1)

/-! The Makoto package. Its contracts exclude overflow, so numbers stand for words. -/

def wordLe (a b : Nat) : Bool := a ≤ b

def word (key place slot : Nat) : Nat := key * 68719476736 + place * 65536 + slot

def key (descending : Bool) (count : Nat) : Nat := if descending then 268435455 - count else count

structure Scan where
  heap : Nat → Nat
  len : Nat
  left : Nat

/-- A finished call: its code, the scan, the notes and the offers used. -/
structure Out where
  code : Nat
  scan : Scan
  notes : List Nat
  used : Nat

def Out.note (note : Nat) (out : Out) : Out := { out with notes := note :: out.notes }

/-- The loop of `fill`. The heap has room for `cap` words. -/
def filling (limit cap : Nat) (descending : Bool) : List Nat → Nat → Scan → Out
  | [], i, s => ⟨0, s, [], i⟩
  | offer :: rest, i, s =>
    if s.len < limit then
      let count := offer / 4294967296
      let place := offer % 4294967296
      if s.left = 0 then ⟨1, s, [], i⟩
      else if s.left < count then ⟨3, s, [], i⟩
      else if 268435456 ≤ count ∨ 1048576 ≤ place then ⟨5, s, [], i⟩
      else if cap ≤ s.len then ⟨2, s, [], i⟩
      else
        (filling limit cap descending rest (i + 1)
          { heap := rise wordLe s.heap s.len (word (key descending count) place s.len)
            len := s.len + 1
            left := s.left - count }).note (i * 65536 + s.len)
    else ⟨0, s, [], i⟩

def fill (limit cap : Nat) (descending : Bool) (offers : List Nat) (i : Nat) (s : Scan) : Out :=
  let out := filling limit cap descending offers i s
  if out.scan.left = 0 ∧ out.scan.len < limit then { out with code := 1 } else out

def closed (root left : Nat) (descending : Bool) : Bool :=
  if descending then left ≤ 268435455 - root / 68719476736
  else left == 0 || root / 68719476736 == 1

/-- The loop of `replace`. -/
def replacing (descending : Bool) : List Nat → Nat → Scan → Out
  | [], i, s => ⟨0, s, [], i⟩
  | offer :: rest, i, s =>
    if closed (s.heap 0) s.left descending then ⟨0, s, [], i⟩
    else
      let count := offer / 4294967296
      let place := offer % 4294967296
      if s.left < count then ⟨3, s, [], i⟩
      else if 268435456 ≤ count ∨ 1048576 ≤ place then ⟨5, s, [], i⟩
      else if key descending count < s.heap 0 / 68719476736 then
        let slot := s.heap 0 % 65536
        (replacing descending rest (i + 1)
          { s with
            heap := settle wordLe s.heap s.len 0 (word (key descending count) place slot)
            left := s.left - count }).note (i * 65536 + slot)
      else
        replacing descending rest (i + 1)
          { s with left := if descending then s.left else s.left - count }

def replace (descending : Bool) (offers : List Nat) (i : Nat) (s : Scan) : Out :=
  let out := replacing descending offers i s
  if out.code = 0 ∧ closed (out.scan.heap 0) out.scan.left descending then { out with code := 1 }
  else out

/-- `offer` for a valid state, with the offers from `i` on. -/
def offer (limit cap : Nat) (descending : Bool) (offers : List Nat) (i : Nat) (s : Scan) : Out :=
  if s.len < limit then
    let a := fill limit cap descending offers i s
    if a.code ≠ 0 ∨ a.scan.len < limit then a
    else
      let b := replace descending (offers.drop (a.used - i)) a.used a.scan
      { b with notes := a.notes ++ b.notes }
  else replace descending offers i s

/-! The Rust host. A key is known by its place in tie order. -/

structure Host where
  scan : Scan
  slots : Nat
  winners : Nat → Nat
  checked : Nat

def place (offers : List Nat) (i : Nat) : Nat := offers.getD i 0 % 4294967296

def settled (offers notes : List Nat) (winners : Nat → Nat) : Nat → Nat :=
  notes.foldl (fun winners note => put winners (note % 65536) (place offers (note / 65536))) winners

def checks (seen checked : Nat) : List Event := List.replicate (seen - checked) .check

/-- The calls of the kernel for one batch. Returns whether the scan has ended. -/
def serve (limit total : Nat) (descending counted : Bool) (offers : List Nat) :
    Nat → Nat → Host → List Event × Host × Bool
  | 0, _, h => ([], h, true)
  | fuel + 1, used, h =>
    let out := offer limit h.slots descending (offers.drop used) used h.scan
    let h := { h with scan := out.scan, winners := settled offers out.notes h.winners }
    if out.code = 0 then ([], h, false)
    else if out.code = 1 then
      let seen := min (place offers (out.used - 1) + 1 + counted.toNat) total
      (checks seen h.checked, h, true)
    else if out.code = 2 then
      let seen := place offers out.used + 1
      let slots := growth h.slots limit
      let r := serve limit total descending counted offers fuel out.used
        { h with slots, checked := seen }
      (checks seen h.checked ++ .grow slots :: r.1, r.2)
    else
      let seen := place offers out.used + 1
      (checks seen h.checked ++ [.corrupt], h, true)

/-- `count.wrapping_sub(low) < span`. -/
def within (count low span : Nat) : Bool := (count + 2 ^ 64 - low) % 2 ^ 64 < span

structure Batch where
  offers : List Nat
  low : Nat
  span : Nat
  walked : Nat
  ones : Nat
  rest : List Nat

/-- Walk entries until `room` offers or `far` entries are reached, or a page of
single documents is full. -/
def gather (limit : Nat) (descending counted : Bool) :
    List Nat → Nat → Nat → Nat → Nat → Nat → Nat → Batch
  | [], walked, _, _, ones, low, span => ⟨[], low, span, walked, ones, []⟩
  | count :: rest, walked, room, far, ones, low, span =>
    if far = 0 ∨ room = 0 then ⟨[], low, span, walked, ones, count :: rest⟩
    else if within count low span then
      let range :=
        if limit = 1 ∧ descending then (count + 1, 268435456)
        else if limit = 1 ∧ !counted then (low, count) else (low, span)
      let ones := if !counted ∧ count = 1 then ones + 1 else ones
      let far := if !counted ∧ count = 1 ∧ ones = limit then 0 else far - 1
      let b := gather limit descending counted rest (walked + 1) (room - 1) far ones range.1 range.2
      { b with offers := (count * 4294967296 + walked) :: b.offers }
    else gather limit descending counted rest (walked + 1) room (far - 1) ones low span

/-- `documents`: the count that a word stands for. -/
def documents (descending : Bool) (w : Nat) : Nat :=
  if descending then 268435455 - w / 68719476736 else w / 68719476736

/-- The loop of `select` with batches of 32 offers. -/
def select (limit total : Nat) (descending counted : Bool) :
    Nat → List Nat → Nat → Nat → Nat → Nat → Nat → Host → List Event × Host
  | 0, _, _, _, _, _, _, h => ([], h)
  | fuel + 1, entries, walked, far, ones, low, span, h =>
    if entries = [] then ([], h)
    else
      let b := gather limit descending counted entries walked 32 far ones low span
      let r := if b.offers = [] then ([], h, false)
        else serve limit total descending counted b.offers (b.offers.length + 1) 0 h
      let h := r.2.1
      if r.2.2 then (r.1, h)
      else
        let worst := documents descending (h.scan.heap 0)
        let range :=
          if h.scan.len = limit then
            if descending then (worst + 1, 268435456) else if counted then (b.low, b.span) else (b.low, worst)
          else (b.low, b.span)
        let s := select limit total descending counted fuel b.rest b.walked 128 b.ones range.1 range.2
          { h with checked := b.walked }
        (r.1 ++ checks b.walked h.checked ++ s.1, s.2)

def Host.page (h : Host) (descending : Bool) : List (Nat × Nat) :=
  (List.range h.scan.len).map fun i =>
    (h.winners (h.scan.heap i % 65536), documents descending (h.scan.heap i))

/-- `select` from its start. -/
def port (limit matched slots : Nat) (descending counted : Bool) (entries : List Nat) :
    List Event × Host :=
  select limit entries.length descending counted (entries.length + 1) entries 0 32 0
    counted.toNat top
    { scan := ⟨fun _ => 0, 0, if counted then matched else top⟩
      slots, winners := fun _ => 0, checked := 0 }

/-- `observe` makes `n` checks, or one for all of them. The flag never clears. -/
def cancelled (flag : Nat → Bool) (times : List Nat) : Bool := times.any flag

/-! The order of counted groups. `OrderedQueryApi.Heap` models the sift of the
reference. Here its cancellation checks are counted as well. -/

namespace Order
open OrderedQueryApi.Heap

/-- The checks of the first loop of `sift`, one before each comparison. -/
def downChecks (lt : α → α → Bool) (s : Array α) (stop : Nat) : Nat → Nat → Nat
  | 0, _ => 0
  | fuel + 1, node =>
    let left := 2 * node + 1
    let right := left + 1
    if left < stop then
      (if right < stop then 1 else 0) +
        downChecks lt s stop fuel (if right < stop && smaller lt s left right then right else left)
    else 0

/-- The checks of the second loop. -/
def upChecks (lt : α → α → Bool) (s : Array α) (root : Nat) : Nat → Nat → Nat
  | 0, _ => 0
  | fuel + 1, node =>
    if node > root then
      1 + if smaller lt s root node then 0 else upChecks lt s root fuel ((node - 1) / 2)
    else 0

def siftChecks (lt : α → α → Bool) (root stop : Nat) (s : Array α) : Nat :=
  downChecks lt s stop stop root + upChecks lt s root stop (down lt s stop stop root)

/-- `for root in (0..n / 2).rev()`, with the checks so far. -/
def build (lt : α → α → Bool) (stop : Nat) : Nat → Array α × Nat → Array α × Nat
  | 0, r => r
  | root + 1, r => build lt stop root (sift lt root stop r.1, r.2 + siftChecks lt root stop r.1)

/-- `for end in (rest..n).rev()`. -/
def extract (lt : α → α → Bool) (rest : Nat) : Nat → Array α × Nat → Array α × Nat
  | 0, r => r
  | last + 1, r =>
    if rest ≤ last then
      let s := swap r.1 0 last
      extract lt rest last (sift lt 0 last s, r.2 + 1 + siftChecks lt 0 last s)
    else r

/-- `smallest`, which calls `sort` for a complete order, and the truncation
after it. The checks are the one before, those in the loops and the one after. -/
def smallest (lt : α → α → Bool) (count : Nat) (rows : List α) : List α × Nat :=
  let n := rows.length
  if count ≥ n then
    let r := extract lt 1 n (build lt n (n / 2) (rows.toArray, 1))
    (r.1.toList, r.2 + 1)
  else
    let r := extract (fun a b => lt b a) (n - count) n (build (fun a b => lt b a) n (n / 2) (rows.toArray, 1))
    ((r.1.toList.drop (n - count)).reverse, r.2 + 1)

/-! The Makoto package. -/

abbrev Words := Array Nat

def less (a b : Nat) : Bool := a < b

/-- The first loop of `sift` and the last lone child: the leaf and the steps. -/
def descend (w : Words) (stop : Nat) : Nat → Nat → Nat → Nat × Nat
  | 0, node, steps => (node, steps)
  | fuel + 1, node, steps =>
    let child := 2 * node + 1
    if child + 1 < stop then
      descend w stop fuel (if smaller less w child (child + 1) then child + 1 else child) (steps + 1)
    else (if child < stop then child else node, steps)

/-- The second loop: where the word at `root` belongs. -/
def climb (w : Words) (root : Nat) : Nat → Nat → Nat → Nat × Nat
  | 0, node, steps => (node, steps)
  | fuel + 1, node, steps =>
    if node > root then
      if smaller less w root node then (node, steps + 1)
      else climb w root fuel ((node - 1) / 2) (steps + 1)
    else (node, steps)

/-- The third loop: each word on the path moves up. -/
def hold (root : Nat) : Nat → Nat → Nat → Words → Words
  | 0, _, held, w => w.setIfInBounds root held
  | fuel + 1, node, held, w =>
    if node > root then hold root fuel ((node - 1) / 2) (w.getD node 0) (w.setIfInBounds node held)
    else w.setIfInBounds root held

def siftWords (root stop : Nat) (w : Words) : Words × Nat :=
  let leaf := descend w stop stop root 0
  let place := climb w root stop leaf.1 leaf.2
  (hold root stop place.1 (w.getD root 0) w, place.2)

structure Drain where
  build : Nat
  stop : Nat
  rest : Nat

/-- The loop of `gather`. -/
def gathering (budget stop : Nat) : Nat → Nat → Words → Words × Nat × Nat
  | 0, steps, w => (w, 0, steps)
  | build + 1, steps, w =>
    if steps < budget then
      let r := siftWords build stop w
      gathering budget stop build (steps + r.2) r.1
    else (w, build + 1, steps)

/-- The loop of `empty`. -/
def emptying (budget rest : Nat) : Nat → Nat → Words → Words × Nat × Nat
  | 0, steps, w => (w, 0, steps)
  | stop + 1, steps, w =>
    if stop + 1 > rest ∧ stop + 1 > 1 ∧ steps < budget then
      let r := siftWords 0 stop (swap w 0 stop)
      emptying budget rest stop (steps + 1 + r.2) r.1
    else (w, stop + 1, steps)

/-- `drain` for a valid state and budget: words, state and steps. -/
def drain (budget : Nat) (w : Words) (s : Drain) : Words × Drain × Nat :=
  if s.build > 0 then
    let r := gathering budget s.stop s.build 0 w
    (r.1, { s with build := r.2.1 }, r.2.2)
  else if s.stop ≤ s.rest ∨ s.stop ≤ 1 then (w, s, 0)
  else
    let r := emptying budget s.rest s.stop 0 w
    (r.1, { s with stop := r.2.1 }, r.2.2)

/-! The Rust host. -/

/-- The calls of `drain` until one has nothing to do. Budgets may differ. -/
def drained (budgets : Nat → Nat) : Nat → Words → Drain → Nat → Words × Nat
  | 0, w, _, checks => (w, checks)
  | fuel + 1, w, s, checks =>
    let r := drain (budgets fuel) w s
    if r.2.2 = 0 then (r.1, checks) else drained budgets fuel r.1 r.2.1 (checks + r.2.2)

inductive Key where
  | value (index : Nat)
  | group (position : Nat)
  deriving DecidableEq

/-- The loop of `by_count` over the keys after the first one. -/
def tied (index : Nat) (single : Bool) : List (Key × Bool) → Option Bool
  | [] => some false
  | (.value other, _) :: rest => if other = index then tied index single rest else none
  | (.group _, reverse) :: _ => if single then some reverse else none

/-- `by_count`: the count, its direction and the direction of its ties. -/
def byCount (isCount : Nat → Bool) (single : Bool) : List (Key × Bool) → Option (Nat × Bool × Bool)
  | (.value index, descending) :: ties =>
    if isCount index then (tied index single ties).map fun reverse => (index, descending, reverse)
    else none
  | _ => none

/-- The comparison in `rank_groups`. `group` compares two entries by a field. -/
def compareGroups (values : Nat → Nat → Nat) (group : Nat → Nat → Nat → Ordering) :
    List (Key × Bool) → Nat → Nat → Ordering
  | [], left, right => Ord.compare left right
  | (key, descending) :: rest, left, right =>
    let ordering := match key with
      | .value index => Ord.compare (values index left) (values index right)
      | .group position => group position left right
    let ordering := if descending then ordering.swap else ordering
    if ordering = .eq then compareGroups values group rest left right else ordering

/-- The word of a group: `partial` flips every bit. -/
def pack (last : Nat) (descending reverse partial_ : Bool) (count place : Nat) : Nat :=
  let key := if descending then 4294967295 - count else count
  let place := if reverse then last - place else place
  let word := key * 4294967296 + place
  if partial_ then 18446744073709551615 - word else word

def unpack (last : Nat) (reverse partial_ : Bool) (word : Nat) : Nat :=
  let place := (if partial_ then 18446744073709551615 - word else word) % 4294967296
  if reverse then last - place else place

/-- `rank` for an order that `by_count` accepts, with its checks. -/
def rank (counts : Nat → Nat) (descending reverse : Bool) (n returned : Nat) (budgets : Nat → Nat) :
    List Nat × Nat :=
  let part := decide (returned < n)
  let words := ((List.range n).map fun i => pack (n - 1) descending reverse part (counts i) i).toArray
  let r := drained budgets (2 * n + 1) words ⟨n / 2, n, if part then n - returned else 1⟩ (n + 1)
  let page := if part then (r.1.toList.drop (n - returned)).reverse else r.1.toList
  (page.map (unpack (n - 1) reverse part), r.2 + 1)

/-- The same groups in `rank_groups` without the port, with its checks. -/
def reference (order : Nat → Nat → Ordering) (n returned : Nat) : List Nat × Nat :=
  let r := smallest (fun a b => order a b == .lt) returned (List.range n)
  (r.1, n + r.2)

end Order

end Kasumi.TopK.Source
