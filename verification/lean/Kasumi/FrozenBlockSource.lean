-- Checked against the block code in kasumi-frozen-run, its Makoto package and
-- the calls between them.
import Kasumi.DirectoryPageBytes

namespace Kasumi.FrozenBlock.Source

-- The bytes, numbers and comparisons of the directory page, and what is proved
-- about them there.
export DirectoryPage.Source (Bytes slice number byte half quad order rank peek)
export DirectoryPage (byte_lt slice_length slice_zero slice_succ byte_slice number_half number_quad slice_eq
  mark mark_inj mark_lt rank_eq byte_cons_zero byte_cons_succ slice_append peek_slice)

inductive Error where
  | truncated | limits | past | order | length | second | last
  deriving DecidableEq

/-- Both paths name the same message. The generated one does so by number. -/
def code : Error → Nat
  | .truncated => 1 | .limits => 2 | .past => 3 | .order => 4 | .length => 5
  | .second => 5 | .last => 6

abbrev Read := Except Error

/-! The Rust code. -/

/-- The `n` bytes of `to_le_bytes`. -/
def little : Nat → Nat → Bytes
  | 0, _ => []
  | n + 1, x => UInt8.ofNat x :: little n (x / 256)

/-- `zip`, `take_while` of equal bytes and `count`. -/
def alike : Bytes → Bytes → Nat
  | x :: xs, y :: ys => if x = y then alike xs ys + 1 else 0
  | _, _ => 0

/-- `trailing_zeros` of a number that is not zero. -/
def trailing (x : Nat) : Nat :=
  if h : x = 0 ∨ x % 2 = 1 then 0 else trailing (x / 2) + 1
termination_by x
decreasing_by omega

/-- The loop of `shared_prefix` from word `i`, and the bytes after the words. -/
def words (a b : Bytes) (len i : Nat) : Nat :=
  if h : 8 * i + 8 ≤ len then
    let diff := number (slice a (8 * i) 8) ^^^ number (slice b (8 * i) 8)
    if diff ≠ 0 then i * 8 + trailing diff / 8 else words a b len (i + 1)
  else 8 * i + alike (slice a (8 * i) (len - 8 * i)) (slice b (8 * i) (len - 8 * i))
termination_by len - 8 * i

def sharedPrefix (a b : Bytes) : Nat := words a b (min a.length b.length) 0

/-- The loop of `encode_into` with the bytes encoded so far. -/
def rustEncode (rows previous encoded : Bytes) : Read Bytes :=
  if rows = [] then .ok encoded
  else if _h : rows.length < 6 then .error .truncated
  else
    let key := number (slice rows 0 2)
    let value := number (slice rows 2 4)
    if key > 4096 ∨ value > 33554432 then .error .limits
    else if rows.length < 6 + (key + value) then .error .truncated
    else
      let row := slice rows 6 (key + value)
      let shared := sharedPrefix (row.take key) previous
      rustEncode (rows.drop (6 + (key + value))) (row.take key)
        (encoded ++ (little 2 shared ++ (little 2 (key - shared) ++ (little 4 value ++ row.drop shared))))
termination_by rows.length
decreasing_by simp only [List.length_drop]; omega

/-- The loop of `decode_into` with the rows and offsets so far. The previous key
is `rows[start..stop]`. -/
def rustDecode (first last : Bytes) (raw : Nat) (input rows : Bytes) (offsets : List UInt16)
    (start stop : Nat) : Read (Bytes × List UInt16) :=
  if input = [] then
    if rows.length ≠ raw then .error .length
    else if offsets = [] ∨ slice rows start (stop - start) ≠ last then .error .last
    else .ok (rows, offsets)
  else if _h : input.length < 8 then .error .truncated
  else
    let shared := number (slice input 0 2)
    let suffix := number (slice input 2 2)
    let value := number (slice input 4 4)
    if shared > stop - start ∨ shared + suffix > 4096 ∨ value > 33554432 then .error .limits
    else if input.length < 8 + (suffix + value) then .error .truncated
    else
      let tail := slice input 8 (suffix + value)
      if 6 + (shared + suffix) + value > raw - rows.length then .error .past
      else if ¬(if rows = [] then tail.take suffix = first
          else slice rows (start + shared) (stop - (start + shared)) < tail.take suffix) then
        .error .order
      else
        rustDecode first last raw (input.drop (8 + (suffix + value)))
          (rows ++ (little 2 (shared + suffix) ++ (little 4 value ++ (slice rows start shared ++ tail))))
          (offsets ++ [UInt16.ofNat rows.length]) (rows.length + 6) (rows.length + 6 + (shared + suffix))
termination_by input.length
decreasing_by simp only [List.length_drop]; omega

/-- The loop of `index_plain` on the rows `input` that are left of `bytes`. -/
def rustIndex (bytes first last input : Bytes) (previous : Option Bytes) (offsets : List UInt16) :
    Read (List UInt16) :=
  if input = [] then if previous ≠ some last then .error .last else .ok offsets
  else if _h : input.length < 6 then .error .truncated
  else
    let key := number (slice input 0 2)
    let value := number (slice input 2 4)
    if key > 4096 ∨ value > 33554432 then .error .limits
    else if input.length < 6 + (key + value) then .error .truncated
    else
      let row := slice input 6 (key + value)
      if ¬(previous = none ∧ row.take key = first ∨ ∃ prior ∈ previous, prior < row.take key) then
        .error .order
      else if bytes.length > 32768 ∧ input.drop (6 + (key + value)) ≠ [] then .error .second
      else
        rustIndex bytes first last (input.drop (6 + (key + value))) (some (row.take key))
          (offsets ++ [UInt16.ofNat (bytes.length - input.length)])
termination_by input.length
decreasing_by simp only [List.length_drop]; omega

/-- `Decoded::key` of the row at `pos`. -/
def rustKey (bytes : Bytes) (pos : UInt16) : Bytes :=
  slice bytes (pos.toNat + 6) (number (slice bytes pos.toNat 2))

/-- `key_head`, with `from_be_bytes` as a sum. -/
def keyHead : Bytes → UInt32
  | a :: b :: c :: d :: _ =>
    UInt32.ofNat (16777216 * a.toNat + 65536 * b.toNat + 256 * c.toNat + d.toNat)
  | [a, b, c] => UInt32.ofNat (16777216 * a.toNat + 65536 * b.toNat + 256 * c.toNat)
  | [a, b] => UInt32.ofNat (16777216 * a.toNat + 65536 * b.toNat)
  | [a] => UInt32.ofNat (16777216 * a.toNat)
  | [] => 0

/-- `build_heads`: the shared bytes and the head of the last key of each
complete group of eight. -/
def rustHeads (bytes : Bytes) (offsets : List UInt16) : Nat × List UInt32 :=
  let shared := alike (rustKey bytes (offsets.getD 0 0)) (rustKey bytes (offsets.getD (offsets.length - 1) 0))
  (shared, (List.range (offsets.length / 8)).map fun group =>
    keyHead ((rustKey bytes (offsets.getD (8 * group + 7) 0)).drop shared))

/-- What the documentation of `partition_point` promises for `n` elements of
which the first ones satisfy the predicate and the others do not. -/
def Partition (before : Nat → Prop) (n k : Nat) : Prop :=
  k ≤ n ∧ (∀ i, i < k → before i) ∧ ∀ i, k ≤ i → i < n → ¬before i

/-- What the documentation of `binary_search_by` promises for the sorted
elements from `low` to `high`, after `ok`. -/
def Search (compare : Nat → Ordering) (low high : Nat) : Option Nat → Prop
  | some i => low ≤ i ∧ i < high ∧ compare i = .eq
  | none => ∀ i, low ≤ i → i < high → compare i ≠ .eq

/-- The search of `Decoded::find`. The result is the offset of a row. -/
def RustFind (bytes : Bytes) (offsets : List UInt16) (heads : List UInt32) (skip : Nat) (key : Bytes)
    (found : Option UInt16) : Prop :=
  ∃ low high index,
    (if heads = [] then low = 0 ∧ high = offsets.length
      else ∃ a b,
        Partition (fun g => heads.getD g 0 < keyHead (key.drop skip)) heads.length a ∧
        (if heads[a]? = some (keyHead (key.drop skip)) then
          ∃ d, Partition (fun g => heads.getD (a + g) 0 = keyHead (key.drop skip)) (heads.length - a) d ∧
            b = a + d
          else b = a) ∧
        low = a * 8 ∧ high = min ((b + 1) * 8) offsets.length) ∧
    Search (fun i => compareOfLessAndEq ((rustKey bytes (offsets.getD i 0)).drop skip) (key.drop skip))
      low high index ∧
    found = index.map fun i => offsets.getD i 0

/-! The specification of the Makoto package. -/

def common (s : Bytes) (a : Nat) (t : Bytes) (b : Nat) : Nat → Nat
  | 0 => 0
  | left + 1 => if byte s a ≠ byte t b then 0 else 1 + common s (a + 1) t (b + 1) left

def rowLen (s : Bytes) (pos : Nat) : Nat := 6 + half s pos + quad s (pos + 2)

def rowStatus (s : Bytes) (pos : Nat) : Nat :=
  if pos + 6 > s.length then 1
  else if half s pos > 4096 ∨ quad s (pos + 2) > 33554432 then 2
  else if pos + rowLen s pos > s.length then 1
  else 0

def rowAt (s : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 => rowAt s j + rowLen s (rowAt s j)

def rowsFrom (s : Bytes) (pos stop : Nat) : Nat :=
  if pos ≥ stop then 0 else 1 + rowsFrom s (pos + rowLen s pos) stop
termination_by stop - pos
decreasing_by simp only [rowLen]; omega

def rowCount (s : Bytes) : Nat := rowsFrom s 0 s.length

def encodeStatus (s : Bytes) (pos stop : Nat) : Nat :=
  if pos ≥ stop then 0
  else if rowStatus s pos ≠ 0 then rowStatus s pos
  else encodeStatus s (pos + rowLen s pos) stop
termination_by stop - pos
decreasing_by simp only [rowLen]; omega

def kept (s : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 =>
    common s (rowAt s (j + 1) + 6) s (rowAt s j + 6) (min (half s (rowAt s (j + 1))) (half s (rowAt s j)))

def codeAt (s : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 => codeAt s j + 8 + half s (rowAt s j) - kept s j + quad s (rowAt s j + 2)

def codeByte (s : Bytes) (j i : Nat) : Nat :=
  if i = 0 then kept s j % 256
  else if i = 1 then kept s j / 256
  else if i = 2 then (half s (rowAt s j) - kept s j) % 256
  else if i = 3 then (half s (rowAt s j) - kept s j) / 256
  else if i < 8 then byte s (rowAt s j + i - 2)
  else byte s (rowAt s j + kept s j + i - 2)

/-- `code` in the package. -/
def codeOf (s : Bytes) : Nat → Nat → Nat
  | 0, _ => 0
  | j + 1, p => if p ≥ codeAt s j then codeByte s j (p - codeAt s j) else codeOf s j p

def item (o : List UInt16) (k : Nat) : Nat := (o.getD k 0).toNat

def encodable (size room : Nat) : Prop := size ≤ 65535 ∧ size + 2 * (size / 6) ≤ room ∧ room ≤ 67108864

def widthAt (c : Bytes) (pos : Nat) : Nat := half c pos + half c (pos + 2)

def codeLen (c : Bytes) (pos : Nat) : Nat := 8 + half c (pos + 2) + quad c (pos + 4)

def start (c : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 => start c j + codeLen c (start c j)

def codesFrom (c : Bytes) (pos stop : Nat) : Nat :=
  if pos ≥ stop then 0 else 1 + codesFrom c (pos + codeLen c pos) stop
termination_by stop - pos
decreasing_by simp only [codeLen]; omega

def codeCount (c : Bytes) : Nat := codesFrom c 0 c.length

def plainLen (c : Bytes) (pos : Nat) : Nat := 6 + widthAt c pos + quad c (pos + 4)

def place (c : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 => place c j + plainLen c (start c j)

/-- `letter` in the package. Row `j` is number `j - 1` there, and row 0 has no
bytes. -/
def letter (c : Bytes) : Nat → Nat → Nat
  | 0, _ => 0
  | j + 1, i =>
    if i ≥ half c (start c j) then byte c (start c j + 8 + i - half c (start c j)) else letter c j i

def plainByte (c : Bytes) (j i : Nat) : Nat :=
  if i = 0 then widthAt c (start c j) % 256
  else if i = 1 then widthAt c (start c j) / 256
  else if i < 6 then byte c (start c j + 2 + i)
  else letter c (j + 1) (i - 6)

def plain (c : Bytes) : Nat → Nat → Nat
  | 0, _ => 0
  | j + 1, p => if p ≥ place c j then plainByte c j (p - place c j) else plain c j p

/-- `order_key` in the package, with the row numbers of `letter`. -/
def orderKey (s : Bytes) (a : Nat) (c : Bytes) (j b : Nat) : Nat → Nat → Nat
  | 0, tie => tie
  | left + 1, tie =>
    if byte s a < letter c j b then 0
    else if byte s a > letter c j b then 2
    else orderKey s (a + 1) c j (b + 1) left tie

def rankKey (s : Bytes) (a an : Nat) (c : Bytes) (j b bn : Nat) : Nat :=
  if an < bn then orderKey s a c j b an 0
  else if an = bn then orderKey s a c j b an 1
  else orderKey s a c j b bn 2

def codeStatus (c : Bytes) (pos width : Nat) : Nat :=
  if pos + 8 > c.length then 1
  else if half c pos > width ∨ widthAt c pos > 4096 ∨ quad c (pos + 4) > 33554432 then 2
  else if pos + codeLen c pos > c.length then 1
  else 0

def rises (c first : Bytes) (j pos width : Nat) : Prop :=
  if j = 0 then rank c (pos + 8) (half c (pos + 2)) first 0 first.length = 1
  else rankKey c (pos + 8) (half c (pos + 2)) c j (half c pos) (width - half c pos) = 2

instance (c first : Bytes) (j pos width : Nat) : Decidable (rises c first j pos width) := by
  unfold rises; infer_instance

def decodeStatus (c first last : Bytes) (raw j pos done width stop : Nat) : Nat :=
  if pos ≥ stop then
    if done ≠ raw then 5
    else if j = 0 ∨ rankKey last 0 last.length c j 0 width ≠ 1 then 6
    else 0
  else if codeStatus c pos width ≠ 0 then codeStatus c pos width
  else if done + plainLen c pos > raw then 3
  else if ¬rises c first j pos width then 4
  else decodeStatus c first last raw (j + 1) (pos + codeLen c pos) (done + plainLen c pos) (widthAt c pos) stop
termination_by stop - pos
decreasing_by simp only [codeLen]; omega

def decoded (c first last : Bytes) (raw : Nat) : Nat :=
  decodeStatus c first last raw 0 0 0 0 c.length

def decodable (size first last raw room : Nat) : Prop :=
  size ≤ 67108864 ∧ first ≤ 65535 ∧ last ≤ 65535 ∧ raw ≤ 65535 ∧ raw / 6 ≤ room

def continues (s first : Bytes) (pos prior width : Nat) : Prop :=
  if pos = 0 then rank s (pos + 6) (half s pos) first 0 first.length = 1
  else rank s (pos + 6) (half s pos) s prior width = 2

instance (s first : Bytes) (pos prior width : Nat) : Decidable (continues s first pos prior width) := by
  unfold continues; infer_instance

def indexStatus (s first last : Bytes) (pos prior width stop : Nat) : Nat :=
  if pos ≥ stop then if pos = 0 ∨ rank s prior width last 0 last.length ≠ 1 then 6 else 0
  else if rowStatus s pos ≠ 0 then rowStatus s pos
  else if ¬continues s first pos prior width then 4
  else if s.length > 32768 ∧ pos + rowLen s pos < s.length then 5
  else indexStatus s first last (pos + rowLen s pos) (pos + 6) (half s pos) stop
termination_by stop - pos
decreasing_by simp only [rowLen]; omega

def indexed (s first last : Bytes) : Nat := indexStatus s first last 0 0 0 s.length

def indexable (size first last room : Nat) : Prop :=
  size ≤ 67108864 ∧ first ≤ 65535 ∧ last ≤ 65535 ∧ if size > 32768 then 1 ≤ room else size / 6 ≤ room

def fits (s : Bytes) (pos : Nat) : Prop := pos + 6 ≤ s.length ∧ pos + 6 + half s pos ≤ s.length

instance (s : Bytes) (pos : Nat) : Decidable (fits s pos) := inferInstanceAs (Decidable (_ ∧ _))

def outer (s : Bytes) (o : List UInt16) : Nat :=
  common s (item o 0 + 6) s (item o (o.length - 1) + 6)
    (min (half s (item o 0)) (half s (item o (o.length - 1))))

def headAt (s : Bytes) (pos stop : Nat) : Nat :=
  16777216 * peek s pos stop + 65536 * peek s (pos + 1) stop + 256 * peek s (pos + 2) stop +
    peek s (pos + 3) stop

/-- `key_head` in the package. -/
def headOf (s : Bytes) (pos shared : Nat) : Nat := headAt s (pos + 6 + shared) (pos + 6 + half s pos)

def sampled (s : Bytes) (o : List UInt16) (shared group groups : Nat) : Prop :=
  if group ≥ groups then True
  else if ¬fits s (item o (8 * group + 7)) ∨ half s (item o (8 * group + 7)) < shared then False
  else sampled s o shared (group + 1) groups
termination_by groups - group

def headable (s : Bytes) (o : List UInt16) (groups : Nat) : Prop :=
  s.length ≤ 65535 ∧ 1 ≤ o.length ∧ o.length ≤ 65535 ∧ groups = o.length / 8 ∧ fits s (item o 0) ∧
    fits s (item o (o.length - 1)) ∧ sampled s o (outer s o) 0 groups

def entry (h : List UInt32) (k : Nat) : Nat := (h.getD k 0).toNat

def cut (h : List UInt32) (head a b : Nat) : Nat :=
  if a ≥ b then a
  else if entry h (a + (b - a) / 2) < head then cut h head (a + (b - a) / 2 + 1) b
  else cut h head a (b - (b - a - (b - a) / 2))
termination_by b - a

def run (h : List UInt32) (head a groups : Nat) : Nat :=
  if a ≥ groups ∨ entry h a ≠ head then a
  else if a + 1 ≥ groups ∨ entry h (a + 1) ≠ head then a + 1
  else cut h (head + 1) (a + 2) groups

def sought (s : Bytes) (pos : Nat) (key : Bytes) (skip : Nat) : Nat :=
  rank s (pos + 6 + skip) (half s pos - skip) key skip (key.length - skip)

def probe (s : Bytes) (o : List UInt16) (key : Bytes) (skip low high : Nat) : Nat :=
  if low ≥ high then 65536
  else if ¬fits s (item o (low + (high - low) / 2)) ∨ half s (item o (low + (high - low) / 2)) < skip then 65537
  else if sought s (item o (low + (high - low) / 2)) key skip = 1 then item o (low + (high - low) / 2)
  else if sought s (item o (low + (high - low) / 2)) key skip = 0 then
    probe s o key skip (low + (high - low) / 2 + 1) high
  else probe s o key skip low (high - (high - low - (high - low) / 2))
termination_by high - low

def narrow (s : Bytes) (o : List UInt16) (h : List UInt32) (key : Bytes) (skip head a : Nat) : Nat :=
  if 8 * a > o.length then 65537
  else probe s o key skip (8 * a) (min (8 * (run h head a h.length + 1)) o.length)

def seek (s : Bytes) (o : List UInt16) (h : List UInt32) (key : Bytes) (skip : Nat) : Nat :=
  if h.length = 0 then probe s o key skip 0 o.length
  else narrow s o h key skip (headAt key skip key.length) (cut h (headAt key skip key.length) 0 h.length)

def searchable (size rows groups shared key : Nat) : Prop :=
  size ≤ 65535 ∧ rows ≤ 65535 ∧ groups ≤ 8191 ∧ key ≤ 65535 ∧ shared ≤ key

/-! The contracts. An output stands for its contents after the call. -/

def Index (bytes first last : Bytes) (offsets : List UInt16) (result : Nat) : Prop :=
  (¬indexable bytes.length first.length last.length offsets.length → result = 7) ∧
  (indexable bytes.length first.length last.length offsets.length ∧ indexed bytes first last ≠ 0 →
    result = indexed bytes first last) ∧
  (indexable bytes.length first.length last.length offsets.length ∧ indexed bytes first last = 0 →
    result = 8 + rowCount bytes ∧ result ≤ 8 + offsets.length) ∧
  (indexable bytes.length first.length last.length offsets.length ∧ indexed bytes first last = 0 →
    ∀ k, k < rowCount bytes → item offsets k = rowAt bytes k)

def Encode (rows out : Bytes) (result : Nat) : Prop :=
  (¬encodable rows.length out.length → result = 7) ∧
  (encodable rows.length out.length ∧ encodeStatus rows 0 rows.length ≠ 0 →
    result = encodeStatus rows 0 rows.length) ∧
  (encodable rows.length out.length ∧ encodeStatus rows 0 rows.length = 0 →
    result = 8 + codeAt rows (rowCount rows) ∧ result ≤ 8 + out.length) ∧
  (encodable rows.length out.length ∧ encodeStatus rows 0 rows.length = 0 →
    ∀ p, p < codeAt rows (rowCount rows) → byte out p = codeOf rows (rowCount rows) p)

def Decode (input first last rows : Bytes) (offsets : List UInt16) (result : Nat) : Prop :=
  (¬decodable input.length first.length last.length rows.length offsets.length → result = 7) ∧
  (decodable input.length first.length last.length rows.length offsets.length ∧
    decoded input first last rows.length ≠ 0 → result = decoded input first last rows.length) ∧
  (decodable input.length first.length last.length rows.length offsets.length ∧
    decoded input first last rows.length = 0 →
    result = 8 + codeCount input ∧ result ≤ 8 + offsets.length) ∧
  (decodable input.length first.length last.length rows.length offsets.length ∧
    decoded input first last rows.length = 0 →
    ∀ p, p < rows.length → byte rows p = plain input (codeCount input) p) ∧
  (decodable input.length first.length last.length rows.length offsets.length ∧
    decoded input first last rows.length = 0 → ∀ k, k < codeCount input → item offsets k = place input k)

def Heads (bytes : Bytes) (offsets : List UInt16) (out : List UInt32) (result : Nat) : Prop :=
  (¬headable bytes offsets out.length → result = 65536) ∧
  (headable bytes offsets out.length → result = outer bytes offsets ∧ result ≤ 65535) ∧
  (headable bytes offsets out.length →
    ∀ g, g < out.length → entry out g = headOf bytes (item offsets (8 * g + 7)) (outer bytes offsets))

def Find (bytes : Bytes) (offsets : List UInt16) (heads : List UInt32) (shared : Nat) (key : Bytes)
    (result : Nat) : Prop :=
  (¬searchable bytes.length offsets.length heads.length shared key.length → result = 65537) ∧
  (searchable bytes.length offsets.length heads.length shared key.length →
    result = seek bytes offsets heads key shared)

end Kasumi.FrozenBlock.Source
