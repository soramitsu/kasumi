namespace Kasumi.QueryDecimalDigits

structure State where
  coefficient : Nat := 0
  digits : Nat := 0
  whole : Nat := 0
  scale : Nat := 0
  point : Bool := false
  deriving DecidableEq, Repr

def splitSign : List UInt8 → Bool × List UInt8
  | [] => (false, [])
  | b :: bs => if b = 45 then (true, bs) else (false, b :: bs)

def unsignedBytes (input : List UInt8) := (splitSign input).2

private def pushDigit (s : State) (b : UInt8) : State :=
  { s with
    coefficient := s.coefficient * 10 + (b.toNat - 48)
    digits := s.digits + 1
    scale := if s.point then s.scale + 1 else s.scale
    whole := if s.point then s.whole else s.whole + 1 }

/-- The byte loop in `short_parts`, before zero handling and normalization. -/
def scan (s : State) : List UInt8 → Option State
  | [] => some s
  | b :: bs =>
    if 48 ≤ b.toNat ∧ b.toNat ≤ 57 ∧ s.digits < 18 then scan (pushDigit s b) bs
    else if b = 46 ∧ s.point = false then scan { s with point := true } bs
    else none

def rawParts (input : List UInt8) : Option (Bool × Nat × Nat) := do
  let s ← scan {} (unsignedBytes input)
  if s.whole = 0 ∨ (s.point = true ∧ s.scale = 0) then none
  else some ((splitSign input).1, s.coefficient, s.scale)

/-- Base-ten positional value of the unsigned bytes with the point removed.
    The scan validates the ASCII digit range before this denotation is used. -/
def digitFold (acc : Nat) (bs : List UInt8) : Nat :=
  (bs.filter (· != 46)).foldl (fun n b => n * 10 + (b.toNat - 48)) acc

def digitValue := digitFold 0

/-- Count all nonpoint bytes following the decimal point; they are digits on
    every successful scan. `afterPoint` records a point in an earlier prefix. -/
def fractionalCount (afterPoint : Bool) : List UInt8 → Nat
  | [] => 0
  | b :: bs => if b = 46 then fractionalCount true bs
    else (if afterPoint then 1 else 0) + fractionalCount afterPoint bs

/-- Each successful iteration leaves the magnitude within the range its digit
    count permits. This also bounds the multiply and add in the Rust loop. -/
structure Bounded (s : State) : Prop where
  digitLimit : s.digits ≤ 18
  magnitude : s.coefficient < 10 ^ s.digits
  count : s.digits = s.whole + s.scale

private theorem push_bounded {s : State} {b : UInt8} (bound : Bounded s)
    (digit : 48 ≤ b.toNat ∧ b.toNat ≤ 57 ∧ s.digits < 18) : Bounded (pushDigit s b) := by
  obtain ⟨_, magnitude, count⟩ := bound
  obtain ⟨lo, hi, room⟩ := digit
  constructor
  · exact room
  · simp only [pushDigit, Nat.pow_succ]
    omega
  · cases point : s.point <;> simp [pushDigit, point, count, Nat.add_assoc, Nat.add_comm,
      Nat.add_left_comm]

theorem scan_bounded {s result : State} {bs : List UInt8} (initial : Bounded s)
    (ok : scan s bs = some result) : Bounded result := by
  induction bs generalizing s with
  | nil =>
    obtain rfl := Option.some.inj ok
    exact initial
  | cons b bs ih =>
    simp only [scan] at ok
    split at ok
    · exact ih (push_bounded initial ‹_›) ok
    · split at ok
      · exact ih (s := { s with point := true })
          ⟨initial.digitLimit, initial.magnitude, initial.count⟩ ok
      · contradiction

/-- The loop accumulates the positional value of every digit and records
    precisely the number of fractional digits. -/
theorem scan_denotes {s result : State} {bs : List UInt8} (ok : scan s bs = some result) :
    result.coefficient = digitFold s.coefficient bs ∧
    result.scale = s.scale + fractionalCount s.point bs := by
  induction bs generalizing s with
  | nil =>
    obtain rfl := Option.some.inj ok
    simp [digitFold, fractionalCount]
  | cons b bs ih =>
    simp only [scan] at ok
    split at ok
    · rename_i digit
      have ne : b ≠ 46 := by
        rintro rfl
        have lo := digit.1
        contradiction
      obtain ⟨value, scale⟩ := ih ok
      refine ⟨?_, ?_⟩
      · simpa [digitFold, pushDigit, ne] using value
      · cases point : s.point <;> simpa [fractionalCount, pushDigit, ne, point,
          Nat.add_assoc] using scale
    · split at ok
      · rename_i dot
        obtain ⟨rfl, _⟩ := dot
        simpa [digitFold, fractionalCount] using ih ok
      · contradiction

private theorem raw_result {input : List UInt8} {negative : Bool} {magnitude scale : Nat}
    (ok : rawParts input = some (negative, magnitude, scale)) :
    ∃ s, scan {} (unsignedBytes input) = some s ∧ s.whole ≠ 0 ∧
      negative = (splitSign input).1 ∧ magnitude = s.coefficient ∧ scale = s.scale := by
  cases run : scan {} (unsignedBytes input) with
  | none => simp [rawParts, run] at ok
  | some s =>
    simp [rawParts, run] at ok
    obtain ⟨⟨whole, _⟩, sign, value, places⟩ := ok
    exact ⟨s, rfl, whole, sign.symm, value.symm, places.symm⟩

theorem rawParts_denotes {input : List UInt8} {negative : Bool} {magnitude scale : Nat}
    (ok : rawParts input = some (negative, magnitude, scale)) :
    magnitude = digitValue (unsignedBytes input) ∧
    scale = fractionalCount false (unsignedBytes input) ∧ negative = (splitSign input).1 := by
  obtain ⟨s, run, _, sign, rfl, rfl⟩ := raw_result ok
  obtain ⟨value, places⟩ := scan_denotes run
  exact ⟨value, by simpa using places, sign⟩

theorem rawParts_bounds {input : List UInt8} {negative : Bool} {magnitude scale : Nat}
    (ok : rawParts input = some (negative, magnitude, scale)) :
    magnitude < 10^18 ∧ scale ≤ 17 := by
  obtain ⟨s, run, whole, _, rfl, rfl⟩ := raw_result ok
  obtain ⟨limit, small, counts⟩ := scan_bounded (s := {}) (by constructor <;> decide) run
  exact ⟨Nat.lt_of_lt_of_le small (Nat.pow_le_pow_right (by decide) limit), by omega⟩

def AsciiDigits (bs : List UInt8) : Prop := ∀ b ∈ bs, 48 ≤ b.toNat ∧ b.toNat ≤ 57

private def fractionSuffix : List UInt8 → List UInt8
  | [] => []
  | b :: bs => 46 :: b :: bs

/-- A plain decimal spelling. An empty fraction denotes an integer spelling. -/
def spelling (negative : Bool) (whole fraction : List UInt8) : List UInt8 :=
  let body := whole ++ fractionSuffix fraction
  if negative then 45 :: body else body

private theorem scan_digit_prefix {s : State} {bs : List UInt8} (ascii : AsciiDigits bs)
    (room : s.digits + bs.length ≤ 18) :
    ∃ t, (∀ tail, scan s (bs ++ tail) = scan t tail) ∧ t.digits = s.digits + bs.length ∧
      t.point = s.point ∧ t.whole = s.whole + (if s.point then 0 else bs.length) ∧
      t.scale = s.scale + (if s.point then bs.length else 0) := by
  induction bs generalizing s with
  | nil => exact ⟨s, fun _ => rfl, by simp, rfl, by simp, by simp⟩
  | cons b bs ih =>
    have d := ascii b (by simp)
    have guard : 48 ≤ b.toNat ∧ b.toNat ≤ 57 ∧ s.digits < 18 :=
      ⟨d.1, d.2, by simp at room; omega⟩
    have rest : AsciiDigits bs := fun c mem => ascii c (List.mem_cons_of_mem _ mem)
    have remRoom : (pushDigit s b).digits + bs.length ≤ 18 := by
      simp only [pushDigit, List.length_cons] at room ⊢
      omega
    obtain ⟨t, run, nd, point, whole, scale⟩ := ih rest remRoom
    refine ⟨t, fun tail => ?_, ?_, point, ?_, ?_⟩
    · simpa only [List.cons_append, scan, if_pos guard] using run tail
    · simp only [pushDigit, List.length_cons] at nd ⊢
      omega
    · cases p : s.point <;> simpa [pushDigit, p, Nat.add_comm, Nat.add_left_comm] using whole
    · cases p : s.point <;> simpa [pushDigit, p, Nat.add_comm, Nat.add_left_comm] using scale

private theorem scan_spelling {whole fraction : List UInt8} (w : AsciiDigits whole)
    (f : AsciiDigits fraction) (room : whole.length + fraction.length ≤ 18) :
    ∃ s, scan {} (whole ++ fractionSuffix fraction) = some s ∧
      s.whole = whole.length ∧ s.scale = fraction.length ∧ (s.point = true → fraction ≠ []) := by
  obtain ⟨t, run, nd, point, wh, sc⟩ :=
    scan_digit_prefix (s := {}) w (by change 0 + whole.length ≤ 18; omega)
  simp at nd point wh sc
  cases fraction with
  | nil => exact ⟨t, run [], wh, sc, by simp [point]⟩
  | cons b bs =>
    let pointed := { t with point := true }
    obtain ⟨u, endRun, _, _, wh', sc'⟩ := scan_digit_prefix (s := pointed) f (by simpa [pointed, nd] using room)
    refine ⟨u, ?_, by simpa [pointed, wh] using wh', by simpa [pointed, sc] using sc', by simp⟩
    rw [run]
    have dot : scan t (46 :: b :: bs) = scan pointed (b :: bs) := by
      simp [scan, pointed, point]
    exact dot.trans (by simpa using endRun [])

private theorem split_spelling {whole fraction : List UInt8} (negative : Bool)
    (nonempty : whole ≠ []) (ascii : AsciiDigits whole) :
    splitSign (spelling negative whole fraction) = (negative, whole ++ fractionSuffix fraction) := by
  cases whole with
  | nil => contradiction
  | cons b bs =>
    have ne : b ≠ 45 := by
      rintro rfl
      have lo := (ascii 45 (by simp)).1
      contradiction
    cases negative <;> simp [spelling, splitSign, ne]

/-- Every signed or unsigned spelling with at least one whole digit and at
    most eighteen total digits reaches the short path, with the exact number
    of fractional places before normalization. -/
theorem rawParts_admits (negative : Bool) {whole fraction : List UInt8}
    (nonempty : whole ≠ []) (w : AsciiDigits whole) (f : AsciiDigits fraction)
    (room : whole.length + fraction.length ≤ 18) :
    rawParts (spelling negative whole fraction) =
      some (negative, digitValue (whole ++ fraction), fraction.length) := by
  obtain ⟨s, run, wh, sc, afterPoint⟩ := scan_spelling w f room
  have nonzero : s.whole ≠ 0 := by simpa [wh] using nonempty
  have split := split_spelling (fraction := fraction) negative nonempty w
  have value := (scan_denotes run).1
  have erased : (fractionSuffix fraction).filter (· != 46) = fraction.filter (· != 46) := by
    cases fraction <;> simp [fractionSuffix]
  simpa [rawParts, unsignedBytes, split, run, nonzero, sc, value, digitValue, digitFold,
    List.filter_append, erased] using afterPoint

end Kasumi.QueryDecimalDigits
