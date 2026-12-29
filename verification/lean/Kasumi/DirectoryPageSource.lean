-- Checked against the directory page code in kasumi-kv, its Makoto package and
-- the calls between them.
import Std

namespace Kasumi.DirectoryPage.Source

abbrev Bytes := List UInt8

inductive Error where
  | entry | header | bounds | keyHeader | key | text | value | order | table
  | location | version | reference | child | overflow | totals
  deriving DecidableEq

/-- Both validators name the same message. The generated one does so by number.
The binding never calls it with a page length that status 1 stands for. -/
def code : Error → Nat
  | .entry => 1 | .header => 2 | .bounds => 3 | .keyHeader => 4 | .key => 5
  | .text => 6 | .value => 7 | .order => 8 | .table => 9 | .location => 10
  | .version => 11 | .reference => 12 | .child => 13 | .overflow => 14 | .totals => 15

abbrev Read := Except Error

/-! The Rust code. -/

def slice (s : Bytes) (start n : Nat) : Bytes := (s.drop start).take n

/-- `from_le_bytes` at every width. -/
def number (bs : Bytes) : Nat := bs.foldr (fun x n => x.toNat + 256 * n) 0

/-- What `std::str::from_utf8` accepts: the encoding of some characters. -/
def Utf8 (bs : Bytes) : Prop := ∃ cs : List Char, bs = cs.flatMap String.utf8EncodeChar

structure Key where
  table : Bytes
  row : Option Bytes
  deriving DecidableEq

def compareRows : Option Bytes → Option Bytes → Ordering
  | none, none => .eq
  | none, some _ => .lt
  | some _, none => .gt
  | some x, some y => compareOfLessAndEq x y

def Key.compare (x y : Key) : Ordering :=
  (compareOfLessAndEq x.table y.table).then (compareRows x.row y.row)

open Classical in
/-- `decode_key`: the key and its length. -/
noncomputable def decodeKey (bs : Bytes) : Read (Key × Nat) :=
  if bs.length < 5 then .error .keyHeader
  else
    let table := number (slice bs 0 2)
    let row := number (slice bs 2 2)
    let kind := number (slice bs 4 1)
    let stop := 5 + table + row
    if table = 0 ∨ table > 1024 ∨ row > 4096 ∨ kind > 1 ∨ (kind = 0 ∧ row ≠ 0) ∨ stop > bs.length then
      .error .key
    else if Utf8 (slice bs 5 table) then
      .ok (⟨slice bs 5 table, if kind = 1 then some (slice bs (5 + table) row) else none⟩, stop)
    else .error .text

def valueBytes (level : Nat) : Nat := if level = 0 then 32 else 56

structure Entry where
  key : Key
  value : Bytes

/-- `page_entry`: the entry and the offset of the next one. -/
noncomputable def pageEntry (s : Bytes) (pos used : Nat) : Read (Entry × Nat) :=
  if pos > used then .error .entry
  else do
    let (key, len) ← decodeKey (slice s pos (used - pos))
    let stop := pos + len + valueBytes (number (slice s 44 1))
    if stop > used then .error .value
    else .ok (⟨key, slice s (pos + len) (stop - (pos + len))⟩, stop)

/-- `DirectoryValue::decode` with `ValueLocation::validate`. -/
def decodeValue (key : Key) (value : Bytes) (generation : Nat) : Read Unit :=
  let seq := number (slice value 0 8)
  let version : Read Unit := if seq = 0 ∨ seq > generation then .error .version else .ok ()
  if key.row = none then
    if (value.drop 8).any (· ≠ 0) then .error .table else version
  else
    let segment := number (slice value 8 8)
    let offset := number (slice value 16 8)
    let len := number (slice value 24 4)
    if segment = 0 ∨ len > 41943040 ∨ offset < 116 ∨ 2 ^ 64 ≤ offset + len ∨ offset + len > 67108864 then
      .error .location
    else version

/-- `DirectoryPageRef::decode` and the count after it. -/
def decodeChild (value : Bytes) : Read Nat :=
  let arena := number (slice value 0 8)
  if arena = 0 ∨ arena = 2 ^ 64 - 1 ∨ number (slice value 8 8) = 2 ^ 64 - 1 then .error .reference
  else if number (slice value 48 8) = 0 then .error .child
  else .ok (number (slice value 48 8))

/-- `last` and `quartiles` of `PageInfo`. -/
structure Samples where
  last : Nat
  quarter : Nat
  half : Nat
  three : Nat
  deriving DecidableEq

/-- The entry loop of `validate_entries` with `left` entries to go. -/
noncomputable def loop (s : Bytes) (level count used total generation : Nat) :
    Nat → Nat → Nat → Option Key → Nat → Samples → Read Samples
  | 0, _, pos, _, entries, info =>
    if pos ≠ used ∨ entries ≠ total then .error .totals else .ok info
  | left + 1, index, pos, previous, entries, info => do
    let (entry, stop) ← pageEntry s pos used
    if previous.any (fun previous => previous.compare entry.key ≠ .lt) then .error .order
    else
      let count' ← if level = 0 then (decodeValue entry.key entry.value generation).map fun _ => 1
        else decodeChild entry.value
      if entries + count' < 2 ^ 64 then
        loop s level count used total generation left (index + 1) stop (some entry.key)
          (entries + count')
          { last := pos
            quarter := if index = count / 4 then pos else info.quarter
            half := if index = count / 2 then pos else info.half
            three := if index = 3 * count / 4 then pos else info.three }
      else .error .overflow

def magic : Bytes := [75, 65, 83, 85, 77, 73, 45, 75, 86, 68, 73, 82, 48, 48, 48, 50]

/-- `validate_entries`, which follows the reference, length and digest checks
that both paths share. -/
noncomputable def rust (s group : Bytes) (ceiling : Nat) : Read Samples :=
  if slice s 0 16 ≠ magic ∨ number (slice s 16 4) ≠ 2 ∨ slice s 20 16 ≠ group ∨
      number (slice s 45 1) ≠ 0 ∨ (slice s 60 4).any (· ≠ 0) then .error .header
  else
    let generation := number (slice s 36 8)
    let level := number (slice s 44 1)
    let count := number (slice s 46 2)
    let used := number (slice s 48 4)
    if generation = 0 ∨ generation > ceiling ∨ level ≥ 48 ∨ count = 0 ∨ used < 64 ∨ used > 16384 ∨
        (s.drop used).any (· ≠ 0) then .error .bounds
    else loop s level count used (number (slice s 52 8)) generation count 0 64 none 0 ⟨0, 0, 0, 0⟩

/-- `before_bound` of `floor_window`. -/
noncomputable def beforeBound (s : Bytes) (used : Nat) (key : Key) (exclusive : Bool) (pos : Nat) :
    Read Bool := do
  let (entry, _) ← pageEntry s pos used
  .ok (match entry.key.compare key with
    | .lt => true
    | .eq => !exclusive
    | .gt => false)

/-- `floor_window`: the entries to read and where the first one starts. -/
noncomputable def window (s : Bytes) (count used : Nat) (info : Samples) (key : Key) (exclusive : Bool) :
    Read (Nat × Nat × Nat) :=
  if key.row = none ∨ count < 16 then .ok (0, count, 64)
  else do
    let (low, split, high, lowAt, splitAt) :=
      if ← beforeBound s used key exclusive info.half then
        (count / 2, 3 * count / 4, count, info.half, info.three)
      else (0, count / 4, count / 2, 64, info.quarter)
    if ← beforeBound s used key exclusive splitAt then .ok (split, high, splitAt)
    else .ok (low, split, lowAt)

/-- The loop after `floor_window`. The result is the index and the start of the
last entry before the bound, and whether it has the key. -/
noncomputable def search (s : Bytes) (used : Nat) (key : Key) (exclusive : Bool) :
    Nat → Nat → Nat → Option (Nat × Nat × Bool) → Read (Option (Nat × Nat × Bool))
  | 0, _, _, found => .ok found
  | left + 1, index, pos, found => do
    let (entry, stop) ← pageEntry s pos used
    match entry.key.compare key with
    | .gt => .ok found
    | .eq => .ok (if exclusive then found else some (index, pos, true))
    | .lt => search s used key exclusive left (index + 1) stop (some (index, pos, false))

noncomputable def rustFloor (s : Bytes) (info : Samples) (key : Key) (exclusive : Bool) :
    Read (Option (Nat × Nat × Bool)) := do
  let count := number (slice s 46 2)
  let used := number (slice s 48 4)
  let (low, high, pos) ← window s count used info key exclusive
  search s used key exclusive (high - low) low pos none

/-- The loop of `at_ordinal` on a branch: the child, its start and the rest. -/
noncomputable def rustPick (s : Bytes) (used : Nat) : Nat → Nat → Nat → Nat → Read (Option (Nat × Nat × Nat))
  | 0, _, _, _ => .ok none
  | left + 1, index, pos, ordinal => do
    let (entry, stop) ← pageEntry s pos used
    let count := number (slice entry.value 48 8)
    if ordinal < count then .ok (some (index, pos, ordinal))
    else rustPick s used left (index + 1) stop (ordinal - count)

/-- The two key comparisons of `Bounds::check`. An empty key does not restrict. -/
inductive Range where
  | inside | minimum | exceeds
  deriving DecidableEq

noncomputable def firstIs (s : Bytes) (used : Nat) (lower : Bytes) : Read Bool :=
  if lower = [] then .ok true
  else do
    let (entry, _) ← pageEntry s 64 used
    let (key, _) ← decodeKey lower
    .ok (decide (entry.key = key))

noncomputable def lastBelow (s : Bytes) (used last : Nat) (upper : Bytes) : Read Bool :=
  if upper = [] then .ok true
  else do
    let (entry, _) ← pageEntry s last used
    let (key, _) ← decodeKey upper
    .ok (decide (entry.key.compare key = .lt))

noncomputable def rustRange (s : Bytes) (used : Nat) (info : Samples) (lower upper : Bytes) : Read Range := do
  if ← firstIs s used lower then
    .ok (if ← lastBelow s used info.last upper then .inside else .exceeds)
  else .ok .minimum

/-! The definitions of `directory.spec.mkt`. Every contract of an export names
its result in these terms. All offsets are natural numbers. -/

def byte (s : Bytes) (i : Nat) : Nat := (s.getD i 0).toNat
def half (s : Bytes) (i : Nat) : Nat := byte s i + 256 * byte s (i + 1)
def quad (s : Bytes) (i : Nat) : Nat := half s i + 65536 * half s (i + 2)
def word (s : Bytes) (i : Nat) : Nat := quad s i + 4294967296 * quad s (i + 4)

def order (s : Bytes) (a : Nat) (t : Bytes) (b : Nat) : Nat → Nat → Nat
  | 0, tie => tie
  | left + 1, tie =>
    if byte s a < byte t b then 0
    else if byte s a > byte t b then 2
    else order s (a + 1) t (b + 1) left tie

def rank (s : Bytes) (a an : Nat) (t : Bytes) (b bn : Nat) : Nat :=
  if an < bn then order s a t b an 0
  else if an = bn then order s a t b an 1
  else order s a t b bn 2

def same (s : Bytes) (a : Nat) (t : Bytes) (b n : Nat) : Prop := order s a t b n 1 = 1

instance (s : Bytes) (a : Nat) (t : Bytes) (b n : Nat) : Decidable (same s a t b n) :=
  inferInstanceAs (Decidable (_ = _))

def peek (s : Bytes) (i stop : Nat) : Nat := if i < stop then byte s i else 0

def cont (b : Nat) : Prop := 128 ≤ b ∧ b ≤ 191

instance (b : Nat) : Decidable (cont b) := inferInstanceAs (Decidable (_ ∧ _))

def shape (a b c d : Nat) : Nat :=
  if a < 128 then 1
  else if a < 194 ∨ a > 244 ∨ ¬cont b then 0
  else if a < 224 then 2
  else if ¬cont c then 0
  else if a < 240 then
    if a = 224 ∧ b < 160 ∨ a = 237 ∧ b ≥ 160 then 0 else 3
  else if ¬cont d then 0
  else if a = 240 ∧ b < 144 ∨ a = 244 ∧ b ≥ 144 then 0 else 4

def scalar (s : Bytes) (i stop : Nat) : Nat :=
  shape (peek s i stop) (peek s (i + 1) stop) (peek s (i + 2) stop) (peek s (i + 3) stop)

def utf8 (s : Bytes) (pos stop : Nat) : Prop :=
  if pos ≥ stop then True
  else if scalar s pos stop = 0 then False
  else utf8 s (pos + scalar s pos stop) stop
termination_by stop - pos

def keyEnd (s : Bytes) (pos : Nat) : Nat := pos + 5 + half s pos + half s (pos + 2)

def keyRank (s : Bytes) (x : Nat) (t : Bytes) (y yn : Nat) (r : Bytes) (z zn kind : Nat) : Nat :=
  if rank s (x + 5) (half s x) t y yn ≠ 1 then rank s (x + 5) (half s x) t y yn
  else if byte s (x + 4) < kind then 0
  else if byte s (x + 4) > kind then 2
  else rank s (x + 5 + half s x) (half s (x + 2)) r z zn

def rises (s : Bytes) (x y : Nat) : Prop :=
  keyRank s x s (y + 5) (half s y) s (y + 5 + half s y) (half s (y + 2)) (byte s (y + 4)) = 0

instance (s : Bytes) (x y : Nat) : Decidable (rises s x y) := inferInstanceAs (Decidable (_ = _))

open Classical in
noncomputable def keyStatus (s : Bytes) (used pos : Nat) : Nat :=
  if pos + 5 > used then 4
  else if keyEnd s pos > used then 5
  else if half s pos < 1 ∨ half s pos > 1024 ∨ half s (pos + 2) > 4096 then 5
  else if byte s (pos + 4) > 1 then 5
  else if byte s (pos + 4) = 0 ∧ half s (pos + 2) ≠ 0 then 5
  else if ¬utf8 s (pos + 5) (pos + 5 + half s pos) then 6
  else 0

def valueStatus (s : Bytes) (v kind generation : Nat) : Nat :=
  if kind = 0 ∧ (word s (v + 8) ≠ 0 ∨ word s (v + 16) ≠ 0 ∨ word s (v + 24) ≠ 0) then 9
  else if kind ≠ 0 ∧ (word s (v + 8) = 0 ∨ quad s (v + 24) > 41943040 ∨ word s (v + 16) < 116 ∨
      word s (v + 16) + quad s (v + 24) > 67108864) then 10
  else if word s v = 0 ∨ word s v > generation then 11
  else 0

def childStatus (s : Bytes) (v total : Nat) : Nat :=
  if word s v = 0 ∨ word s v = 18446744073709551615 ∨ word s (v + 8) = 18446744073709551615 then 12
  else if word s (v + 48) = 0 then 13
  else if total + word s (v + 48) > 18446744073709551615 then 14
  else 0

def width (leaf : Bool) : Nat := if leaf then 32 else 56

def next (s : Bytes) (leaf : Bool) (pos : Nat) : Nat := keyEnd s pos + width leaf

def bodyStatus (s : Bytes) (used : Nat) (leaf : Bool) (generation pos prior total : Nat) : Nat :=
  if next s leaf pos > used then 7
  else if prior ≠ 0 ∧ ¬rises s prior pos then 8
  else if leaf then valueStatus s (keyEnd s pos) (byte s (pos + 4)) generation
  else childStatus s (keyEnd s pos) total

def counted (s : Bytes) (leaf : Bool) (pos : Nat) : Nat :=
  if leaf then 1 else word s (keyEnd s pos + 48)

noncomputable def walk (s : Bytes) (used : Nat) (leaf : Bool) (generation entries : Nat) :
    Nat → Nat → Nat → Nat → Nat
  | pos, 0, _, total => if pos ≠ used ∨ total ≠ entries then 15 else 0
  | pos, left + 1, prior, total =>
    if keyStatus s used pos ≠ 0 then keyStatus s used pos
    else if bodyStatus s used leaf generation pos prior total ≠ 0 then
      bodyStatus s used leaf generation pos prior total
    else walk s used leaf generation entries (next s leaf pos) left pos (total + counted s leaf pos)

def headed (s group : Bytes) : Prop :=
  word s 0 = 5417066523289403723 ∧ word s 8 = 3616443484875605078 ∧ quad s 16 = 2 ∧
    same s 20 group 0 16 ∧ byte s 45 = 0 ∧ quad s 60 = 0

instance (s group : Bytes) : Decidable (headed s group) :=
  inferInstanceAs (Decidable (_ ∧ _ ∧ _ ∧ _ ∧ _ ∧ _))

def clear (s : Bytes) (start : Nat) : Prop := ∀ j, start ≤ j → j < s.length → byte s j = 0

def bounded (s : Bytes) (ceiling : Nat) : Prop :=
  0 < word s 36 ∧ word s 36 ≤ ceiling ∧ byte s 44 < 48 ∧ half s 46 ≠ 0 ∧ 64 ≤ quad s 48 ∧
    quad s 48 ≤ s.length ∧ clear s (quad s 48)

noncomputable def entriesStatus (s : Bytes) : Nat :=
  walk s (quad s 48) (byte s 44 = 0) (word s 36) (word s 52) 64 (half s 46) 0 0

open Classical in
noncomputable def pageStatus (s group : Bytes) (ceiling : Nat) : Nat :=
  if ¬headed s group then 2 else if ¬bounded s ceiling then 3 else entriesStatus s

def entryAt (s : Bytes) (leaf : Bool) : Nat → Nat
  | 0 => 64
  | index + 1 => next s leaf (entryAt s leaf index)

def samples (s : Bytes) (leaf : Bool) (count : Nat) : Nat :=
  entryAt s leaf (count - 1) + 65536 * entryAt s leaf (count / 4) +
    4294967296 * entryAt s leaf (count / 2) + 281474976710656 * entryAt s leaf (3 * count / 4)

/-- The contract of `validate` for a page of 64 to 16,384 bytes. -/
noncomputable def validate (s group : Bytes) (ceiling : Nat) : Nat :=
  if pageStatus s group ceiling ≠ 0 then pageStatus s group ceiling
  else samples s (byte s 44 = 0) (half s 46)

def fits (s : Bytes) (used : Nat) (leaf : Bool) (pos : Nat) : Prop :=
  pos + 5 ≤ used ∧ next s leaf pos ≤ used

instance (s : Bytes) (used : Nat) (leaf : Bool) (pos : Nat) : Decidable (fits s used leaf pos) :=
  inferInstanceAs (Decidable (_ ∧ _))

def sought (s : Bytes) (pos : Nat) (t r : Bytes) (kind : Nat) : Nat :=
  keyRank s pos t 0 t.length r 0 r.length kind

def place (pos index : Nat) : Nat := pos + 65536 * index

def scan (s : Bytes) (used : Nat) (leaf : Bool) (pos index stop : Nat) (t r : Bytes)
    (kind limit best : Nat) : Nat :=
  if index ≥ stop then best
  else if ¬fits s used leaf pos then 1
  else if sought s pos t r kind ≥ limit then best
  else if sought s pos t r kind = 1 then place pos index + 4294967296
  else scan s used leaf (next s leaf pos) (index + 1) stop t r kind limit (place pos index)
termination_by stop - index

def narrow (s : Bytes) (used : Nat) (leaf : Bool) (low lowAt split splitAt high : Nat) (t r : Bytes)
    (kind limit : Nat) : Nat :=
  if ¬fits s used leaf splitAt then 1
  else if sought s splitAt t r kind < limit then
    scan s used leaf splitAt split high t r kind limit 0
  else scan s used leaf lowAt low split t r kind limit 0

def sample (sampled k : Nat) : Nat :=
  if k = 0 then sampled % 65536
  else if k = 1 then sampled / 65536 % 65536
  else if k = 2 then sampled / 4294967296 % 65536
  else sampled / 281474976710656 % 65536

def seek (s : Bytes) (sampled : Nat) (t r : Bytes) (kind limit used : Nat) (leaf : Bool) (count : Nat) :
    Nat :=
  if kind = 0 ∨ count < 16 then scan s used leaf 64 0 count t r kind limit 0
  else if ¬fits s used leaf (sample sampled 2) then 1
  else if sought s (sample sampled 2) t r kind < limit then
    narrow s used leaf (count / 2) (sample sampled 2) (3 * count / 4) (sample sampled 3) count t r kind
      limit
  else narrow s used leaf 0 64 (count / 4) (sample sampled 1) (count / 2) t r kind limit

/-- The contract of `floor` for a readable page and key. -/
def floor (s : Bytes) (sampled : Nat) (t r : Bytes) (kind : Nat) (exclusive : Bool) : Nat :=
  seek s sampled t r kind (if exclusive then 1 else 2) (quad s 48) (byte s 44 = 0) (half s 46)

def hop (s : Bytes) (used : Nat) (leaf : Bool) (pos : Nat) : Nat → Nat
  | 0 => pos
  | left + 1 => if ¬fits s used leaf pos then 1 else hop s used leaf (next s leaf pos) left

def nthAt (s : Bytes) (sampled index used : Nat) (leaf : Bool) (count : Nat) : Nat :=
  if index ≥ count then 0
  else if index = 0 then 64
  else if index = count - 1 then sample sampled 0
  else if index ≥ 3 * count / 4 then hop s used leaf (sample sampled 3) (index - 3 * count / 4)
  else if index ≥ count / 2 then hop s used leaf (sample sampled 2) (index - count / 2)
  else if index ≥ count / 4 then hop s used leaf (sample sampled 1) (index - count / 4)
  else hop s used leaf 64 index

/-- The contract of `nth` for a framed page. -/
def nth (s : Bytes) (sampled index : Nat) : Nat :=
  nthAt s sampled index (quad s 48) (byte s 44 = 0) (half s 46)

def choose (s : Bytes) (used pos index stop ordinal : Nat) : Nat :=
  if index ≥ stop then 0
  else if ¬fits s used false pos then 1
  else if ordinal < counted s false pos then place pos index
  else choose s used (next s false pos) (index + 1) stop (ordinal - counted s false pos)
termination_by stop - index

def inner (s : Bytes) (used pos index stop ordinal : Nat) : Nat :=
  if index ≥ stop then ordinal
  else if ¬fits s used false pos then ordinal
  else if ordinal < counted s false pos then ordinal
  else inner s used (next s false pos) (index + 1) stop (ordinal - counted s false pos)
termination_by stop - index

/-- The contract of `pick` for a framed page: the result and the new ordinal. -/
def pick (s : Bytes) (ordinal : Nat) : Nat × Nat :=
  (choose s (quad s 48) 64 0 (half s 46) ordinal, inner s (quad s 48) 64 0 (half s 46) ordinal)

def tally (s : Bytes) (used : Nat) : Nat → Nat → Nat → Nat
  | _, 0, total => total
  | pos, left + 1, total =>
    if ¬fits s used false pos then 18446744073709551615
    else if total + counted s false pos ≥ 18446744073709551615 then 18446744073709551615
    else tally s used (next s false pos) left (total + counted s false pos)

/-- The contract of `preceding` for a framed page and an index up to its count. -/
def preceding (s : Bytes) (index : Nat) : Nat := tally s (quad s 48) 64 index 0

def whole (k : Bytes) : Prop := k.length ≥ 5 ∧ keyEnd k 0 = k.length

instance (k : Bytes) : Decidable (whole k) := inferInstanceAs (Decidable (_ ∧ _))

def equals (s : Bytes) (pos : Nat) (k : Bytes) : Prop :=
  pos + k.length ≤ s.length ∧ same s pos k 0 k.length

instance (s : Bytes) (pos : Nat) (k : Bytes) : Decidable (equals s pos k) :=
  inferInstanceAs (Decidable (_ ∧ _))

def below (s : Bytes) (pos : Nat) (k : Bytes) : Prop :=
  keyRank s pos k 5 (half k 0) k (5 + half k 0) (half k 2) (byte k 4) = 0

instance (s : Bytes) (pos : Nat) (k : Bytes) : Decidable (below s pos k) :=
  inferInstanceAs (Decidable (_ = _))

def rangeStatus (s : Bytes) (last : Nat) (lower upper : Bytes) (used : Nat) (leaf : Bool) : Nat :=
  if lower.length ≠ 0 ∧ ¬whole lower then 1
  else if lower.length ≠ 0 ∧ ¬equals s 64 lower then 16
  else if upper.length ≠ 0 ∧ (¬whole upper ∨ ¬fits s used leaf last) then 1
  else if upper.length ≠ 0 ∧ ¬below s last upper then 17
  else 0

/-- The contract of `within` for a readable page and keys. -/
def within (s : Bytes) (sampled : Nat) (lower upper : Bytes) : Nat :=
  rangeStatus s (sample sampled 0) lower upper (quad s 48) (byte s 44 = 0)

end Kasumi.DirectoryPage.Source
