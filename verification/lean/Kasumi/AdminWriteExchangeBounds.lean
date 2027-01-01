import Kasumi.AdminWriteExchangeSource
import Kasumi.RequestWire

namespace Kasumi.AdminWriteExchange
open RequestWire (Bytes)

/-- The field's varint length occupies at most four bytes on the operator's
file-size domain. Four are necessary near the administrative limit. -/
private theorem varint_bound (n : Nat) (room : n < 128^4) :
    (RequestWire.varint n).length ≤ 4 := by
  have bySlots (k n : Nat) (positive : 0 < k) (bound : n < 128^k) :
      (RequestWire.varint n).length ≤ k := by
    induction k generalizing n with
    | zero => omega
    | succ j ih =>
      rw [RequestWire.varint]
      split
      · simp
      · have jp : 0 < j := by cases j <;> simp_all
        have next : n/128 < 128^j := (Nat.div_lt_iff_lt_mul (by decide)).2 (by simpa [Nat.pow_succ] using bound)
        simpa using ih (n/128) jp next
  exact bySlots 4 n (by decide) room

private theorem varint_four (n : Nat) (low : 128^3 ≤ n) (high : n < 128^4) :
    (RequestWire.varint n).length = 4 := by
  have l1 : ¬ n < 128 := by omega
  have l2 : ¬ n/128 < 128 := by omega
  have l3 : ¬ n/128/128 < 128 := by omega
  have h4 : n/128/128/128 < 128 := by omega
  rw [RequestWire.varint, dif_neg l1, List.length_cons, RequestWire.varint, dif_neg l2,
    List.length_cons,RequestWire.varint,dif_neg l3,List.length_cons,RequestWire.varint,dif_pos h4]
  rfl

/-- On the entire accepted file-size range the largest JSON payload the
server's protobuf message limit admits is 8,454,139 bytes. -/
theorem json_request_fits (payload : Bytes) (fileLimit : payload.length ≤ maxRequest) :
    (RequestWire.encode .bytes payload).length ≤ maxRequest ↔ payload.length ≤ 8454139 := by
  change payload.length ≤ 8454144 at fileLimit
  change (RequestWire.field 10 payload).length ≤ 8454144 ↔ _
  cases payload with
  | nil => decide
  | cons x xs =>
    simp only [RequestWire.field,List.isEmpty_cons,Bool.false_eq_true,↓reduceIte,List.length_cons,List.length_append]
    have high : xs.length + 1 < 128^4 := by simp_all; omega
    have upper := varint_bound _ high
    by_cases near : 128^3 ≤ xs.length+1
    · rw [varint_four _ near high]
      omega
    · omega

/-- Oversized framed messages are refused even when their length header is
otherwise well formed. This does not rely on a 32-bit fit assumption. -/
theorem too_large (body : Bytes) (over : maxRequest < body.length) :
    RequestWire.unframe maxRequest (RequestWire.frame body) = none := by
  cases h : RequestWire.unframe maxRequest (RequestWire.frame body) with
  | none => rfl
  | some out =>
    have equal := RequestWire.unframe_payload body out maxRequest h
    have lengthOK : ∀ frame out, RequestWire.unframe maxRequest frame = some out → out.length ≤ maxRequest := by
      intro frame out h
      cases frame with
      | nil => contradiction
      | cons a rest =>
        simp only [RequestWire.unframe] at h
        split at h
        · rename_i admitted
          have same := Option.some.inj h
          rw [← same]
          simp only [Bool.and_eq_true,beq_iff_eq,decide_eq_true_eq] at admitted
          exact admitted.1.2 ▸ admitted.2
        · contradiction
    have fits := lengthOK _ _ h
    rw [equal] at fits
    omega

end Kasumi.AdminWriteExchange
