import Kasumi.RecoveryHttpSource
import Kasumi.RecoveryApi

namespace Kasumi.RecoveryHttp
open Kasumi.RecoveryApi

def digit (c : Char) : Option Nat :=
  if '0' ≤ c && c ≤ '9' then some (c.toNat - '0'.toNat)
  else if 'A' ≤ c && c ≤ 'F' then some (10 + c.toNat - 'A'.toNat)
  else if 'a' ≤ c && c ≤ 'f' then some (10 + c.toNat - 'a'.toNat)
  else none

/-- The 36-byte UUID spelling accepted by the HTTP handler. The path extractor
uses the URI path before its query component and accepts uppercase hex digits. -/
def parseId (path : String) : Option Id := do
  guard (path.startsWith "/recovery/")
  let token := (path.drop 10).toString
  let groups := token.splitOn "-"
  guard (token.utf8ByteSize == 36 && groups.map String.length == [8,4,4,4,12])
  let hex ← (groups.flatMap String.toList).mapM digit
  let id := BitVec.ofNat 128 (hex.foldl (fun acc d => 16*acc+d) 0)
  pure id

def operation (path : String) : Option Id := (parseId path).filter (· != 0)

structure Effects where
  authorized : Except Kasumi.Get.Code Unit
  responseFence : Except Kasumi.Get.Code Unit -- audited Control fence acquisition
  ready : Bool -- workspace and serving status before lookup
  encodedSize : Observation → Option Nat
  proofRelease : Except Kasumi.Get.Code Unit -- audited release of the original proof
  currentAdmin : Except Kasumi.Get.Code Unit -- audited current Control authorization
  serving : Bool
  auditLive : Bool
  controlRelease : Except Kasumi.Get.Code Unit -- audited final Control fence check

inductive Reply where
  | failure (status : Nat)
  | ok (data : Observation)
  deriving DecidableEq

private def after (check : Except Kasumi.Get.Code Unit) (next : Reply) : Reply :=
  match check with | .error err => .failure (code err) | .ok _ => next

@[simp] private theorem after_ok (check : Except Kasumi.Get.Code Unit) (next : Reply) (out : Observation) :
    after check next = .ok out ↔ check = .ok () ∧ next = .ok out := by
  cases check <;> simp [after]

/-- 'read' is the fallible point read under the Control quorum. The observation
is the JSON response body before serialization, returned with status 200,
content type application/json and cache control no-store. -/
def serve (path : String) (e : Effects) (read : Id → Except Kasumi.Get.Code (Record A)) : Reply :=
  after e.authorized <| match operation path with
  | none => .failure 400
  | some id => after e.responseFence <|
    if !e.ready then .failure 503 else
    match read id with
    | .error err => .failure (code err)
    | .ok row =>
      let obs := project id row
      if (e.encodedSize obs).any (· ≤ 2^20) then
        after e.proofRelease <| after e.currentAdmin <|
        if e.serving && e.auditLive then after e.controlRelease (.ok obs) else .failure 503
      else .failure 503

theorem auth_before_path (path : String) (e : Effects) (err : Kasumi.Get.Code)
    (read : Id → Except Kasumi.Get.Code (Record A)) (failed : e.authorized = .error err) :
    serve path e read = .failure (code err) := by simp [serve,failed,after]

theorem observed_record (path : String) (e : Effects) (read : Id → Except Kasumi.Get.Code (Record A))
    (obs : Observation) (h : serve path e read = .ok obs) :
    ∃ id row, operation path = some id ∧ read id = .ok row ∧ obs = project id row ∧
    obs.operation_id = id ∧ obs.updated_revision = row.revision ∧
    (obs.terminal = true ↔ row.phase = .Finished ∨ row.phase = .Stopped) ∧
    e.proofRelease = .ok () ∧ e.currentAdmin = .ok () ∧ e.serving ∧ e.auditLive ∧
    e.controlRelease = .ok () := by
  simp only [serve, after_ok] at h
  obtain ⟨_,h⟩ := h
  cases idEq : operation path <;> simp [idEq] at h
  rename_i id
  cases pre : e.ready <;> simp [pre] at h
  cases hr : read id <;> simp [hr] at h
  rename_i row
  split at h
  · simp only [after_ok] at h
    obtain ⟨_,proof,admin,h⟩ := h
    split at h
    · rename_i live
      have both : e.serving ∧ e.auditLive := by simpa using live
      obtain ⟨check,eq⟩ := (after_ok _ _ _).mp h
      cases eq
      exact ⟨id,row,rfl,hr,rfl,rfl,rfl,terminal_resume _,proof,admin,both.1,both.2,check⟩
    · contradiction
  · simp at h

theorem parsed_id_nonzero (path : String) (id : Id) (h : operation path = some id) :
    id ≠ 0 := by
  simp [operation,Option.filter_eq_some_iff] at h
  exact h.2


end Kasumi.RecoveryHttp
