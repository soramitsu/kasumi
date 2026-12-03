import Kasumi.QueryApi
import Kasumi.QueryDecimalDigits

namespace Kasumi.QueryDecimal
open QueryDecimalDigits

def signed (negative : Bool) (n : Nat) : Int := if negative then -(n : Int) else n

/-- Denotation of the coefficient and the signed scale passed to BigDecimal::new. -/
def value (coefficient : Int) : Int → Rat
  | .ofNat s => mkRat coefficient (10 ^ s)
  | .negSucc s => mkRat (coefficient * ((10 ^ (s+1) : Nat) : Int)) 1

/-- The trailing-zero loop in short_parts, including its canonical zero. -/
def normalize (negative : Bool) (c : Nat) (s : Int) : Int × Int :=
  if zero : c = 0 then (0, 0)
  else if c % 10 = 0 then normalize negative (c / 10) (s - 1)
  else (signed negative c, s)
termination_by c
decreasing_by exact Nat.div_lt_self (by omega) (by decide)

private theorem shift (q : Int) (s : Int) :
    value q (s - 1) = value (q * 10) s := by
  cases s with
  | ofNat n =>
    cases n with
    | zero => change mkRat (q * (10 : Int)) 1 = mkRat (q * 10) 1; rfl
    | succ n =>
      rw [show Int.ofNat (n+1) - 1 = Int.ofNat n by change ((n : Int) + 1) - 1 = n; omega]
      change mkRat q (10 ^ n) = mkRat (q * 10) (10 ^ (n+1))
      rw [Nat.pow_succ]
      exact (Rat.mkRat_mul_right (a := 10) (by decide)).symm
  | negSucc n =>
    change mkRat (q * ((10^(n+2) : Nat) : Int)) 1 = mkRat ((q*10) * ((10^(n+1) : Nat) : Int)) 1
    rw [Nat.pow_succ _ (n+1),Int.natCast_mul,Int.mul_comm _ (10 : Nat),Int.mul_assoc]
    rfl

/-- Dividing away a trailing zero while decreasing the signed scale preserves
the exact rational value across the decimal point, including negative scales. -/
theorem normalize_value (neg : Bool) (c : Nat) (s : Int) :
    value (normalize neg c s).1 (normalize neg c s).2 = value (signed neg c) s := by
  induction c using Nat.strongRecOn generalizing s with
  | ind c ih =>
    rw [normalize]
    split
    next z =>
      subst c
      cases neg <;> cases s <;> simp [signed,value]
    next nonzero =>
      split
      next divisible =>
        rw [ih _ (Nat.div_lt_self (by omega) (by decide)), shift]
        have factor : signed neg (c / 10) * 10 = signed neg c := by
          cases neg <;> simp [signed] <;> omega
        rw [factor]
      · rfl

def shortParts (input : List UInt8) : Option (Int × Int) :=
  (rawParts input).map fun (negative,c,s) => normalize negative c s

/-- The fallback is the result of Rust's parse_decimal, including its byte,
digit and exponent limits, BigDecimal::from_str and normalized(). The slow
parser and the dependency's equality/ordering implementation are external;
successful BigDecimal values are interpreted with their exact rational order. -/
def parse (fallback : List UInt8 → Option Rat) (input : List UInt8) : Option Rat :=
  match shortParts input with
  | some (n,s) => some (value n s)
  | none => fallback input

theorem short_parts_value (input : List UInt8) (negative : Bool) (c s : Nat)
    (parsed : rawParts input = some (negative,c,s)) (fallback : List UInt8 → Option Rat) :
    parse fallback input = some (mkRat (signed negative c) (10 ^ s)) := by
  simp only [parse,shortParts,parsed,Option.map_some]
  simpa [value] using congrArg some (normalize_value negative c s)

/-- Query scans compare JSON numbers using their exact rational denotations.
Undeclared JSON strings remain strings at this scan call site. -/
theorem numeric_predicates (x lo hi : Rat) (values : List Rat) :
    (QueryApi.Source.leaf (.scalar (.number x)) (.equal (.number lo)) = true ↔ x = lo) ∧
    (QueryApi.Source.leaf (.scalar (.number x)) (.among (values.map .number)) = true ↔ x ∈ values) ∧
    (QueryApi.Source.leaf (.scalar (.number x)) (.range (.inclusive (.number lo)) (.exclusive (.number hi))) = true ↔
      lo ≤ x ∧ x < hi) ∧
    (QueryApi.Source.leaf (.scalar (.number x)) (.range (.exclusive (.number lo)) (.inclusive (.number hi))) = true ↔
      lo < x ∧ x ≤ hi) := by
  have gt (a b : Rat) := compareOfLessAndEq_eq_gt Rat.le_antisymm (fun _ _ => Rat.le_total)
    Rat.not_le a b
  simp [QueryApi.Source.leaf,QueryApi.Source.inside,QueryApi.Source.compatible,
    QueryApi.Source.cmp,gt,Rat.not_lt]

/-- Positional denotation of the input bytes, defined independently of the
parser's coefficient register and trailing-zero loop. -/
def textValue (input : List UInt8) : Rat :=
  let bs := unsignedBytes input
  mkRat (signed (splitSign input).1 (digitValue bs)) (10 ^ fractionalCount false bs)

theorem accepted_value (input : List UInt8) (n scale : Int)
    (ok : shortParts input = some (n, scale)) : value n scale = textValue input := by
  unfold shortParts at ok
  cases h : rawParts input with
  | none => simp [h] at ok
  | some raw =>
    obtain ⟨negative,c,s⟩ := raw
    simp only [h,Option.map_some,Option.some.injEq] at ok
    have result := normalize_value negative c s
    rw [ok] at result
    obtain ⟨hc,hs,hn⟩ := rawParts_denotes h
    simpa [textValue,value,hc,hs,hn] using result

theorem parse_fast (fallback : List UInt8 → Option Rat) (input : List UInt8)
    (accepted : (rawParts input).isSome = true) : parse fallback input = some (textValue input) := by
  cases h : rawParts input with
  | none => simp [h] at accepted
  | some raw =>
    obtain ⟨negative,c,s⟩ := raw
    obtain ⟨hc,hs,hn⟩ := rawParts_denotes h
    simpa [textValue,hc,hs,hn] using short_parts_value input negative c s h fallback

/-- Every accepted grammar spelling has its mathematical value, for every
possible outcome of the slow parser. The plain integer case has an empty
fraction; otherwise the spelling contains a dot and a nonempty fraction. -/
theorem plain_decimal (negative : Bool) (whole fraction : List UInt8)
    (nonempty : whole ≠ []) (w : AsciiDigits whole) (f : AsciiDigits fraction)
    (room : whole.length + fraction.length ≤ 18) (fallback : List UInt8 → Option Rat) :
    parse fallback (spelling negative whole fraction) =
      some (mkRat (signed negative (digitValue (whole ++ fraction))) (10 ^ fraction.length)) :=
  short_parts_value _ _ _ _ (rawParts_admits negative nonempty w f room) _

/-- The linked scan receives the JSON number's bytes at the selected pointer.
On pages of fast-path numeric rows, both boundary constants and the stored
numbers undergo the same decimal conversion, for arbitrary fractional scale. -/
def field (parser : List UInt8 → Option Rat) (bytes : List UInt8) : QueryApi.Field :=
  match parser bytes with | some n => .scalar (.number n) | none => .missing

theorem fractional_page (rows : List (QueryApi.Source.Row Body)) (numberAt : Body → List UInt8)
    (lo hi : List UInt8)
    (fallback : List UInt8 → Option Rat) (path : String)
    (loOk : (rawParts lo).isSome = true) (hiOk : (rawParts hi).isSome = true)
    (valid : ∀ r ∈ rows, (rawParts (numberAt r.body)).isSome = true)
    (bytes : QueryApi.Source.Row Body → Nat) (budget limit : Nat)
    (fits : QueryApi.charge bytes true ((rows.filter (fun r =>
      decide (textValue lo ≤ textValue (numberAt r.body) ∧ textValue (numberAt r.body) < textValue hi))).take limit) ≤ budget) :
    let selected := rows.filter (fun r => decide (textValue lo ≤ textValue (numberAt r.body) ∧ textValue (numberAt r.body) < textValue hi))
    let leaf := fun x y => QueryApi.Filter.leaf path
      (.range (.inclusive (.number x)) (.exclusive (.number y)))
    (do let lower ← parse fallback lo
        let upper ← parse fallback hi
        QueryApi.Source.query (fun body _ => field (parse fallback) (numberAt body)) (leaf lower upper)
          rows bytes budget limit) = some (selected.take limit, selected.drop limit) := by
  simp only [parse_fast _ _ loOk,parse_fast _ _ hiOk]
  let pred := QueryApi.Filter.leaf path (.range (.inclusive (.number (textValue lo))) (.exclusive (.number (textValue hi))))
  have filtered : rows.filter (fun r => QueryApi.Source.scan (fun _ => field (parse fallback) (numberAt r.body)) pred) =
      rows.filter (fun r => decide (textValue lo ≤ textValue (numberAt r.body) ∧ textValue (numberAt r.body) < textValue hi)) := by
    apply List.filter_congr
    intro r hr
    simp only [pred,QueryApi.Source.scan,field,parse_fast _ _ (valid r hr)]
    exact Bool.eq_iff_iff.mpr (by simpa using (numeric_predicates (textValue (numberAt r.body)) (textValue lo) (textValue hi) []).2.2.1)
  have admitted := QueryApi.exact_page (fun body _ => field (parse fallback) (numberAt body)) pred rows bytes budget limit
  rw [filtered] at admitted
  exact admitted fits

end Kasumi.QueryDecimal
