-- Checked against the Makoto field package, its Rust binding, the learned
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
