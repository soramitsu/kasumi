import Kasumi.HistoryApiSource
import Kasumi.ReceiptApi

namespace Kasumi.HistoryApi

structure Identity where
  tenant : String
  principal : String
  incarnation : String
  collections : List String -- exact ordered iteration of the collection set
  deriving DecidableEq

structure Cursor where
  scope : Identity
  afterSeq : Nat

inductive Start where | beginning | now | after (c : Cursor)
inductive Position where
  | expired | invalid | corruption
  | gap (first head afterSeq : Nat)
  | scan (first head afterSeq : Nat)
  deriving DecidableEq, Repr

def position (scope : Identity) (start : Start) (next count : Nat) : Position :=
  let head := next - 1
  let first := next - count
  let afterSeq := match start with
    | .beginning => 0
    | .now => head
    | .after c => c.afterSeq
  let wrongScope := match start with
    | .after c => c.scope != scope
    | _ => false
  if next = 0 then .corruption else if wrongScope then .expired
  else if afterSeq > head then .invalid else if count ≥ next then .corruption
  else if afterSeq + 1 < first then .gap first head afterSeq
  else .scan first head afterSeq

theorem after_position (scope : Identity) (c : Cursor) (next count : Nat) (nonzero : 0 < next) :
    position scope (.after c) next count =
      if c.scope ≠ scope then .expired else if c.afterSeq ≥ next then .invalid else
      if count ≥ next then .corruption else if c.afterSeq + 1 < next-count then
      .gap (next-count) (next-1) c.afterSeq else .scan (next-count) (next-1) c.afterSeq := by
  have over : (c.afterSeq > next - 1) ↔ c.afterSeq ≥ next := by omega
  simp [position, Nat.ne_of_gt nonzero, over]

theorem from_now (scope : Identity) (next count : Nat) (ok : count < next) :
    position scope .now next count = .scan (next-count) (next-1) (next-1) := by
  have nz : 0 < next := by omega
  have after : ¬next-1+1 < next-count := by omega
  simp [position, Nat.ne_of_gt nz, Nat.not_le_of_gt ok, after]

structure Event (D : Type) where
  seq : Nat
  revision : UInt64
  ordinal : Nat
  commitCount : Nat
  collection : String
  id : String
  document : Option D
  deriving DecidableEq, Repr

/-- Input events follow the pinned disk prefix and immutable in-memory tail.
'bytes' includes the measured event plus one byte for its separator. Event
count and record integrity have already been verified by the source. -/
def scan (allow : String → Bool) (bytes : Event D → Nat) (fuel slots budget last : Nat)
    (nonempty : Bool) : List (Event D) → Option (List (Event D) × Nat)
  | [] => some ([],last)
  | e :: es =>
    if fuel == 0 || slots == 0 then some ([],last)
    else if !allow e.collection then scan allow bytes (fuel-1) slots budget e.seq nonempty es
    else if budget < bytes e then if nonempty then some ([],last) else none
    else (scan allow bytes (fuel-1) (slots-1) (budget - bytes e) e.seq true es).map
      fun (tail,cursor) => (e :: tail, cursor)

theorem scan_in_scope (allow : String → Bool) (bytes : Event D → Nat) (src out : List (Event D))
    (fuel slots budget last pos : Nat) (prior : Bool)
    (h : scan allow bytes fuel slots budget last prior src = some (out,pos)) :
    out.Sublist src ∧ ∀ e ∈ out, allow e.collection = true := by
  induction src generalizing out fuel slots budget last pos prior with
  | nil => simp [scan] at h; obtain ⟨rfl,rfl⟩ := h; simp
  | cons e es ih =>
    simp only [scan] at h
    split at h
    · cases h; simp
    · split at h
      · obtain ⟨sub,yes⟩ := ih _ _ _ _ _ _ _ h
        exact ⟨sub.cons _, yes⟩
      · rename_i keep
        split at h
        · split at h <;> cases h; simp
        · rcases Option.map_eq_some_iff.mp h with ⟨⟨tail,p⟩, selected, eq⟩
          cases eq
          obtain ⟨sub,yes⟩ := ih _ _ _ _ _ _ _ selected
          exact ⟨sub.cons_cons _, List.forall_mem_cons.mpr ⟨by simpa using keep,yes⟩⟩

theorem stop_before_unfitting (allow : String → Bool) (bytes : Event D → Nat)
    (e : Event D) (rest : List (Event D)) (fuel slots budget last : Nat)
    (positive : fuel > 0 ∧ slots > 0) (ok : allow e.collection) (over : budget < bytes e) :
    scan allow bytes fuel slots budget last false (e::rest) = none ∧
    scan allow bytes fuel slots budget last true (e::rest) = some ([],last) := by
  simp [scan, ok, over, Nat.ne_of_gt positive.1, Nat.ne_of_gt positive.2]

/-- The digest is taken on the full authenticated checkpoint. The projection
retains only the two incarnation IDs, its revision and the two commitments. -/
def commitments (source : C → String) (rev : C → UInt64) (resident : C → String)
    (digest : C → Option String) : List (C × String) → Option (List Link)
  | [] => some []
  | (checkpoint,target) :: rows =>
    match digest checkpoint, commitments source rev resident digest rows with
    | some sha, some ls => some (⟨source checkpoint, target, rev checkpoint, resident checkpoint, sha⟩ :: ls)
    | _, _ => none

theorem commitment_rows (source : C → String) (rev : C → UInt64) (resident : C → String)
    (digest : C → Option String) (rows : List (C × String)) (ls : List Link)
    (h : commitments source rev resident digest rows = some ls) :
    ls.map (fun l => (l.source_incarnation, l.target_incarnation, l.source_revision,
      l.source_resident_sha256, some l.checkpoint_sha256)) =
    rows.map (fun (c,t) => (source c, t, rev c, resident c, digest c)) := by
  induction rows generalizing ls with
  | nil => cases h; rfl
  | cons row rows ih =>
    rcases row with ⟨c,t⟩
    cases hash : digest c <;> cases tail : commitments source rev resident digest rows <;>
      simp [commitments, hash, tail] at h
    subst ls
    simp [hash, ih _ tail]

def goodLink (l : Link) : Bool :=
  Kasumi.Get.validName l.source_incarnation && Kasumi.Get.validName l.target_incarnation &&
  Kasumi.ReceiptApi.isDigest l.source_resident_sha256 && Kasumi.ReceiptApi.isDigest l.checkpoint_sha256

def chain (current : String) (rev : UInt64) (prev : Option (String × UInt64)) (seen : List String) :
    List Link → Bool
  | [] => prev.all fun (dst,r) => dst == current && r < rev
  | l :: rest =>
    let reached := if prev.isNone then l.source_incarnation :: seen else seen
    goodLink l && prev.all (fun (dst,r) => dst == l.source_incarnation && r < l.source_revision) &&
      !reached.contains l.target_incarnation &&
      chain current rev (some (l.target_incarnation,l.source_revision)) (l.target_incarnation :: reached) rest

theorem acyclic_targets (current : String) (rev : UInt64) (prev : Option (String × UInt64)) (seen : List String)
    (links : List Link) (h : chain current rev prev seen links) :
    (links.map Link.target_incarnation).Nodup ∧ ∀ k ∈ seen, k ∉ links.map Link.target_incarnation := by
  induction links generalizing prev seen with
  | nil => simp
  | cons l ls ih =>
    let reached := if prev.isNone then l.source_incarnation :: seen else seen
    change (_ && _ && !reached.contains l.target_incarnation && chain _ _ _ (l.target_incarnation :: reached) ls) = true at h
    simp only [Bool.and_eq_true, Bool.not_eq_true', List.contains_eq_mem, decide_eq_false_iff_not] at h
    obtain ⟨nd,disj⟩ := ih _ _ h.2
    have sub : ∀ k ∈ seen, k ∈ reached := by
      intro k mem
      cases prev <;> simp_all [reached]
    have distinct := disj l.target_incarnation (by simp)
    simp only [List.map_cons, List.nodup_cons, List.mem_cons, not_or]
    exact ⟨⟨distinct,nd⟩, fun k hk =>
      ⟨fun e => h.1.2 (e ▸ sub k hk), disj _ (List.mem_cons_of_mem _ (sub k hk))⟩⟩

structure Sample where
  tenant : String
  incarnation : String
  revision : UInt64
  epoch : UInt64
  collection : String
  links : List Link -- projected retained checkpoints in stored order
  linkBytes : Nat

structure Release where
  scopedTenant : String
  incarnation : String
  collections : List String
  epoch : UInt64
  allowedRead : Bool

def release (s : Sample) (r : Release) : Bool :=
  r.scopedTenant == s.tenant && r.incarnation == s.incarnation &&
    r.collections.contains s.collection && r.epoch == s.epoch && r.allowedRead

def lineage (s : Sample) (requested : String) (initialOK : Bool) (a b : Release) (finalOK : Bool) : Option Sample :=
  if initialOK && requested == s.incarnation && Kasumi.Get.validName s.tenant &&
      Kasumi.Get.validName s.incarnation && Kasumi.Get.validName s.collection &&
      (s.links.length ≤ 1024 && s.linkBytes ≤ 1024*1024 && chain s.incarnation s.revision none [] s.links) &&
      (release s a && release s b && finalOK)
  then some s else none

theorem lineage_result (s result : Sample) (req : String) (init finalOK : Bool) (a b : Release)
    (h : lineage s req init a b finalOK = some result) :
    result = s ∧ req = s.incarnation ∧ (s.links.map Link.target_incarnation).Nodup ∧
      release s a ∧ release s b ∧ finalOK := by
  unfold lineage at h
  split at h
  · rename_i accepted
    simp only [Bool.and_eq_true, beq_iff_eq] at accepted
    exact ⟨(Option.some.inj h).symm, accepted.1.1.1.1.1.2,
      (acyclic_targets _ _ _ _ _ accepted.1.2.2).1,
      accepted.2.1.1, accepted.2.1.2, accepted.2.2⟩
  · contradiction

end Kasumi.HistoryApi
