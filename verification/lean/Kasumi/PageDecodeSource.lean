-- Checked against the ordered page decoder in kasumi-store, its Makoto
-- package and the calls between them.
import Std

namespace Kasumi.PageDecode.Source

abbrev Bytes := List UInt8

inductive Error where
  | size | truncated | magic | tree | level | count | keyLength | keyOrder
  | inlineLength | overflowLength | tag | emptyChild | countOverflow
  | bytesOverflow | trailing | aggregates

-- Both decoders name the same message. The generated one does so by number.
def code : Error → Nat
  | .size => 200 | .truncated => 201 | .magic => 202 | .tree => 203
  | .level => 204 | .count => 205 | .keyLength => 206 | .keyOrder => 207
  | .inlineLength => 208 | .overflowLength => 209 | .tag => 210
  | .emptyChild => 211 | .countOverflow => 212 | .bytesOverflow => 213
  | .trailing => 214 | .aggregates => 215

abbrev Read := Except Error

/-! The Rust decoder. A cursor is the reader's offset. -/

def slice (s : Bytes) (start n : Nat) : Bytes := (s.drop start).take n

def take (s : Bytes) (cursor n : Nat) : Read (Bytes × Nat) :=
  if cursor + n ≤ s.length then .ok (slice s cursor n, cursor + n) else .error .truncated

/-- `from_be_bytes` at every width. -/
def number (bs : Bytes) : Nat := bs.foldl (fun n x => 256 * n + x.toNat) 0

def add (a b : Nat) (error : Error) : Read Nat :=
  if a + b < 2 ^ 64 then .ok (a + b) else .error error

/-- The value's logical length and the cursor after it. -/
def value (s : Bytes) (cursor : Nat) : Read (Nat × Nat) := do
  let (tag, cursor) ← take s cursor 1
  if number tag = 0 then
    let (len, cursor) ← take s cursor 4
    if number len ≤ 2048 then
      let (_, cursor) ← take s cursor (number len)
      .ok (number len, cursor)
    else .error .inlineLength
  else if number tag = 1 then
    let (_, cursor) ← take s cursor 16
    let (len, cursor) ← take s cursor 8
    let (_, cursor) ← take s cursor 32
    if number len > 2048 ∧ number len ≤ 33554432 then .ok (number len, cursor)
    else .error .overflowLength
  else .error .tag

/-- What follows a key of `size` bytes: the new cursor and totals. -/
def payload (s : Bytes) (leaf : Bool) (cursor size entries logical : Nat) :
    Read (Nat × Nat × Nat) :=
  if leaf then do
    let (len, cursor) ← value s cursor
    let entries ← add entries 1 .countOverflow
    let logical ← add logical (size + len) .bytesOverflow
    .ok (cursor, entries, logical)
  else do
    let (_, cursor) ← take s cursor 16
    let (_, cursor) ← take s cursor 32
    let (count, cursor) ← take s cursor 8
    let (bytes, cursor) ← take s cursor 8
    if number count > 0 then
      let entries ← add entries (number count) .countOverflow
      let logical ← add logical (number bytes) .bytesOverflow
      .ok (cursor, entries, logical)
    else .error .emptyChild

/-- The offsets, then the final cursor and totals. -/
def walk (s : Bytes) (leaf : Bool) :
    Nat → Nat → Option Bytes → Nat → Nat → Read (List Nat × Nat × Nat × Nat)
  | 0, cursor, _, entries, logical => .ok ([], cursor, entries, logical)
  | left + 1, start, previous, entries, logical => do
    let (len, cursor) ← take s start 2
    if number len ≤ 1024 then
      let (key, cursor) ← take s cursor (number len)
      if previous.all (· < key) then
        let (cursor, entries, logical) ← payload s leaf cursor (number len) entries logical
        let (offsets, last) ← walk s leaf left cursor (some key) entries logical
        .ok (start :: offsets, last)
      else .error .keyOrder
    else .error .keyLength

/-- The checks of `Page::decode` other than its hash, which both share. -/
def rust (s tree : Bytes) (level count bytes : Nat) : Read (List Nat) := do
  if s.length ≤ 32768 then
    let (magic, cursor) ← take s 0 4
    if magic = [75, 79, 80, 49] then
      let (id, cursor) ← take s cursor 16
      if id = tree then
        let (found, cursor) ← take s cursor 1
        if number found = level ∧ number found < 16 then
          let (n, cursor) ← take s cursor 2
          if 1 ≤ number n ∧ number n ≤ 128 then
            let (offsets, cursor, entries, logical) ←
              walk s (number found == 0) (number n) cursor none 0 0
            if cursor = s.length then
              if entries = count ∧ logical = bytes then .ok offsets
              else .error .aggregates
            else .error .trailing
          else .error .count
        else .error .level
      else .error .tree
    else .error .magic
  else .error .size

/-! The Makoto decoder. The checked source proves that every read below is in
bounds and that no sum wraps, so a read outside the page is never observed. -/

def byte (s : Bytes) (i : Nat) : Nat := (s.getD i 0).toNat
def half (s : Bytes) (i : Nat) : Nat := 256 * byte s i + byte s (i + 1)
def four (s : Bytes) (i : Nat) : Nat :=
  16777216 * byte s i + 65536 * byte s (i + 1) + 256 * byte s (i + 2) + byte s (i + 3)
def word (s : Bytes) (i : Nat) : Nat := 4294967296 * four s i + four s (i + 4)

-- The loop of `order`, from byte `i` of both keys.
def orderFrom (s : Bytes) (a b n : Nat) (tie : Bool) (i : Nat) : Bool :=
  if i < n then
    if byte s (a + i) ≠ byte s (b + i) then byte s (a + i) < byte s (b + i)
    else orderFrom s a b n tie (i + 1)
  else tie
termination_by n - i

def order (s : Bytes) (a an b bn : Nat) : Bool :=
  let tie := decide (an < bn)
  let n := if an < bn then an else bn
  if a + n > s.length ∨ b + n > s.length then false else orderFrom s a b n tie 0

def key (s : Bytes) (pos prior width : Nat) : Nat :=
  if pos + 2 > s.length then 201
  else if half s pos > 1024 then 206
  else if pos + 2 + half s pos > s.length then 201
  else if prior ≠ 0 ∧ !order s prior width (pos + 2) (half s pos) then 207
  else 0

def child (s : Bytes) (rest below logical : Nat) : Nat :=
  if rest + 64 > s.length then 201
  else if word s (rest + 48) = 0 then 211
  else if word s (rest + 48) > 2 ^ 64 - 1 - below then 212
  else if word s (rest + 56) > 2 ^ 64 - 1 - logical then 213
  else 0

abbrev Status := Except Nat (List Nat)

-- Each accepted entry stores its position before the next one is read.
def Status.mark (pos : Nat) : Status → Status
  | .ok offsets => .ok (pos :: offsets)
  | .error status => .error status

def leaf (s : Bytes) (entries count bytes : Nat) :
    Nat → Nat → Nat → Nat → Nat → Status
  | 0, pos, _, _, logical =>
    if pos ≠ s.length then .error 214
    else if entries ≠ count ∨ logical ≠ bytes then .error 215
    else .ok []
  | left + 1, pos, prior, width, logical =>
    let named := key s pos prior width
    if named ≠ 0 then .error named
    else
      let n := half s pos
      let rest := pos + 2 + n
      if rest + 1 > s.length then .error 201
      else if byte s rest = 0 then
        if rest + 5 > s.length then .error 201
        else
          let length := four s (rest + 1)
          if length > 2048 then .error 208
          else if rest + 5 + length > s.length then .error 201
          else .mark pos (leaf s entries count bytes left (rest + 5 + length) (pos + 2) n
            (logical + n + length))
      else if byte s rest ≠ 1 then .error 210
      else if rest + 57 > s.length then .error 201
      else
        let length := word s (rest + 17)
        if length ≤ 2048 ∨ length > 33554432 then .error 209
        else .mark pos (leaf s entries count bytes left (rest + 57) (pos + 2) n
          (logical + n + length))

def branch (s : Bytes) (count bytes : Nat) :
    Nat → Nat → Nat → Nat → Nat → Nat → Status
  | 0, pos, _, _, below, logical =>
    if pos ≠ s.length then .error 214
    else if below ≠ count ∨ logical ≠ bytes then .error 215
    else .ok []
  | left + 1, pos, prior, width, below, logical =>
    let named := key s pos prior width
    if named ≠ 0 then .error named
    else
      let n := half s pos
      let rest := pos + 2 + n
      let held := child s rest below logical
      if held ≠ 0 then .error held
      else .mark pos (branch s count bytes left (rest + 64) (pos + 2) n
        (below + word s (rest + 48)) (logical + word s (rest + 56)))

def named (s tree : Bytes) : Bool :=
  (List.range 16).all fun i => byte s (4 + i) == byte tree i

def header (s tree : Bytes) (level : Nat) : Nat :=
  if s.length > 32768 then 200
  else if s.length < 4 then 201
  else if byte s 0 ≠ 75 ∨ byte s 1 ≠ 79 ∨ byte s 2 ≠ 80 ∨ byte s 3 ≠ 49 then 202
  else if s.length < 20 then 201
  else if !named s tree then 203
  else if s.length < 21 then 201
  else if byte s 20 ≠ level ∨ level ≥ 16 then 204
  else if s.length < 23 then 201
  else if half s 21 = 0 ∨ half s 21 > 128 then 205
  else half s 21

def entries (s : Bytes) (level count bytes n : Nat) : Status :=
  if level = 0 then leaf s n count bytes n 23 0 0 0
  else branch s count bytes n 23 0 0 0 0

/-- The two calls of the store's binding. -/
def makoto (s tree : Bytes) (level count bytes : Nat) : Status :=
  let n := header s tree level
  if 1 ≤ n ∧ n ≤ 128 then entries s level count bytes n else .error n

end Kasumi.PageDecode.Source
