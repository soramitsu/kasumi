import Kasumi.SeekContinuationSource
import Kasumi.SdkPaging

namespace Kasumi.SeekContinuation

/-- Index and query digest inputs are represented by their serialized index
    definitions and normalized query. The current state revision, TTL and
    token are excluded from this tuple. -/
structure Binding where
  tenant : String
  incarnation : String
  dataEpoch : UInt64
  policyEpoch : UInt64
  schemaEpoch : UInt64
  indexes : List String
  queryDigest : String
  deriving DecidableEq

abbrev Digest := Binding → UInt64 → String

structure Cursor (Key : Type) where
  revision : UInt64
  source : String
  after : Key
  deriving DecidableEq

structure IndexPage (Body Key : Type) where
  rows : List (QueryApi.Source.Row Body)
  lastKey : Option Key
  deriving DecidableEq

structure Page (Body Key : Type) where
  revision : UInt64
  rows : List (QueryApi.Source.Row Body)
  cursor : Option (Cursor Key)
  deriving DecidableEq

inductive Error where | expired | notFound | invalid | external (code : String)
  deriving DecidableEq

abbrev Read (Body Key : Type) := Option Key → Except Error (IndexPage Body Key)

def issue (dig : Digest) (binding : Binding) (revision : UInt64) (key : Key) : Cursor Key :=
  ⟨revision,dig binding revision,key⟩

/-- Hash and optional token parsing have already succeeded at this point.
    Key seeking, physical reads and budget failures are modeled as the result
    of reading the indicated exclusive index key. Cursor encoding succeeds on
    the successful branch modeled here. -/
def copy (dig : Digest) (binding : Binding) (revision : UInt64)
    (after : Option Key) (read : Read Body Key) : Except Error (Page Body Key) :=
  match read after with
  | .error e => .error e
  | .ok page => if Source.ahead revision (page.rows.map (·.version)) then .error .expired
    else .ok ⟨revision,page.rows,page.lastKey.map (issue dig binding revision)⟩

def run (dig : Digest) (binding : Binding) (head : UInt64) (cursor : Option (Cursor Key))
    (read : Read Body Key) :=
  match cursor with
  | none => copy dig binding (Source.revision head none) none read
  | some c =>
    let r := Source.revision head (some c.revision)
    if Source.stale head c.revision (c.source == dig binding r) then Except.error .expired
    else copy dig binding r (some c.after) read

/-- Collection resolution precedes seek token decoding in the worker. A
    removed collection reaches NotFound, while a changed present collection
    reaches the digest comparison after the preceding gates succeed. -/
def openPage (dig : Digest) (binding : Option Binding) (head : UInt64)
    (decoded : Except Error (Option (Cursor Key))) (read : Read Body Key) : Except Error (Page Body Key) :=
  match binding with
  | none => Except.error .notFound
  | some b => match decoded with
    | .error e => .error e
    | .ok c => run dig b head c read

theorem missing_collection (dig : Digest) (head : UInt64) (c : Except Error (Option (Cursor Key))) (read : Read Body Key) :
    openPage dig none head c read = .error .notFound := rfl

theorem seek_expired (dig : Digest) (b : Binding) (head : UInt64) (c : Cursor Key) (read : Read Body Key)
    (bad : c.revision = 0 ∨ head < c.revision ∨ c.source ≠ dig b c.revision) :
    run dig b head (some c) read = .error .expired := by
  rcases bad with h | h | h <;> simp [run,Source.stale,Source.revision,h]

/-- The hash premise is local to the two concrete serializations. Distinct
    tuples cannot be assumed to have distinct finite digests in general. -/
theorem changed_binding_expires (dig : Digest) (old new : Binding) (head first : UInt64) (k : Key)
    (read : Read Body Key) (different : old ≠ new)
    (collisionFree : dig old first = dig new first → old = new) :
    run dig new head (some (issue dig old first k)) read = .error .expired :=
  seek_expired _ _ _ _ _ (Or.inr (Or.inr (fun same => different (collisionFree same))))

theorem collection_or_policy_change (dig : Digest) (old new : Binding) (head first : UInt64)
    (k : Key) (read : Read Body Key)
    (changed : old.dataEpoch ≠ new.dataEpoch ∨ old.policyEpoch ≠ new.policyEpoch ∨
      old.schemaEpoch ≠ new.schemaEpoch ∨ old.indexes ≠ new.indexes)
    (collisionFree : dig old first = dig new first → old = new) :
    run dig new head (some (issue dig old first k)) read = .error .expired := by
  apply changed_binding_expires _ _ _ _ _ _ _ _ collisionFree
  intro eq
  subst new
  simp at changed

theorem resume_unchanged (dig : Digest) (b : Binding) (head first : UInt64) (k : Key)
    (read : Read Body Key) (positive : first ≠ 0) (past : first ≤ head) :
    run dig b head (some (issue dig b first k)) read = copy dig b first (some k) read := by
  have within : ¬ head < first := UInt64.not_lt.mpr past
  simp [run,Source.revision,issue,Source.stale,positive,within]

theorem row_ahead_expires (dig : Digest) (b : Binding) (first : UInt64) (k : Option Key)
    (read : Read Body Key) (p : IndexPage Body Key) (got : read k = .ok p)
    (bad : ∃ row ∈ p.rows, first < row.version) : copy dig b first k read = .error .expired := by
  obtain ⟨r,mem,over⟩ := bad
  have ahead : Source.ahead first (p.rows.map (·.version)) := by
    simp [Source.ahead]
    exact ⟨r,mem,over⟩
  simp [copy,got,ahead]

private theorem copy_sound (dig : Digest) (b : Binding) (first : UInt64) (k : Option Key)
    (read : Read Body Key) (out : Page Body Key) (ok : copy dig b first k read = .ok out) :
    out.revision = first ∧ (∀ r ∈ out.rows, r.version ≤ first) ∧
      ∀ c ∈ out.cursor, c.revision = first ∧ c.source = dig b first := by
  cases h : read k with
  | error e => simp [copy,h] at ok
  | ok page =>
    by_cases over : Source.ahead first (page.rows.map (·.version)) = true
    · simp [copy,h,over] at ok
    · simp [copy,h,over] at ok
      subst out
      refine ⟨rfl,?_,?_⟩
      · intro row mem
        apply UInt64.not_lt.mp
        intro above
        apply over
        simp [Source.ahead]
        exact ⟨row,mem,above⟩
      · intro c hc
        cases hk : page.lastKey <;> simp [hk,issue] at hc
        subst c
        exact ⟨rfl,rfl⟩

theorem successful_page (dig : Digest) (b : Binding) (head : UInt64) (token : Option (Cursor Key))
    (read : Read Body Key) (out : Page Body Key) (ok : run dig b head token read = .ok out) :
    let first := Source.revision head (token.map (·.revision))
    out.revision = first ∧ (∀ r ∈ out.rows, r.version ≤ first) ∧
      ∀ c ∈ out.cursor, c.revision = first ∧ c.source = dig b first := by
  cases token with
  | none => exact copy_sound _ _ _ _ _ _ ok
  | some c =>
    unfold run at ok
    dsimp only at ok
    split at ok
    · contradiction
    · exact copy_sound _ _ _ _ _ _ ok

/-- Induction over arbitrarily many successful stateless continuations,
    allowing the head revision and physical index read to change every time. -/
inductive Reachable (dig : Digest) (first : UInt64) : Page Body Key → Prop where
  | start (b : Binding) (read : Read Body Key) (out : Page Body Key)
      (ok : run dig b first none read = .ok out) : Reachable dig first out
  | more (previous out : Page Body Key) (prior : Reachable dig first previous)
      (b : Binding) (head : UInt64) (t : Cursor Key) (held : t ∈ previous.cursor)
      (read : Read Body Key) (ok : run dig b head (some t) read = .ok out) : Reachable dig first out

theorem first_revision {dig : Digest} {first : UInt64} {p : Page Body Key} (walk : Reachable dig first p) :
    p.revision = first ∧ (∀ r ∈ p.rows, r.version ≤ first) ∧ ∀ c ∈ p.cursor, c.revision = first := by
  induction walk with
  | start b read out ok =>
    obtain ⟨rev,rows,issued⟩ := successful_page _ _ _ _ _ _ ok
    exact ⟨rev,rows,fun t ht => (issued t ht).1⟩
  | more prev out _ b head t held read ok ih =>
    obtain ⟨rev,rows,issued⟩ := successful_page _ _ _ _ _ _ ok
    have bound := ih.2.2 _ held
    change out.revision = t.revision at rev
    refine ⟨rev.trans bound,?_,?_⟩
    · exact fun r h => bound ▸ rows r h
    · exact fun c h => (issued c h).1.trans bound

/-- The SDK validator checks the received revision after its successful first
    parsing pass. A normal seek walk delivers exactly the revision it expects.
    Other decoder errors and transport failures remain independent effects. -/
theorem sdk_revision {dig : Digest} {first : UInt64} {p : Page Body Key} (walk : Reachable dig first p)
    (request : SdkPaging.Request Core) (encode : Cursor Key → String) :
    SdkPaging.decode ⟨request,some first⟩
      ⟨some p.revision,p.rows,p.cursor.map encode,none,none⟩ =
      .ok (first,p.rows,p.cursor.map encode) := by
  simp [SdkPaging.decode,SdkPaging.Source.changed,(first_revision walk).1]

end Kasumi.SeekContinuation
