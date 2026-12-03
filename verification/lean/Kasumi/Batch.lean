import Kasumi.BatchSource

namespace Kasumi.Batch

/-- Assertions share an identity when they fence the same resource or time
    bound, even if they request different epochs, versions or timestamps. -/
inductive Address where
  | upperBound | lowerBound | snapshot
  | doc (collection id : String)
  | collection (name : String)
  deriving DecidableEq

def address : Assertion → Address
  | .before _ => .upperBound
  | .notBefore _ => .lowerBound
  | .snapshot .. => .snapshot
  | .document collection id _ => .doc collection id
  | .collection name _ => .collection name

/-- The pre-write state contains the requested live version, or the archived
    version when the live slot is absent. Absent excludes both. -/
def VersionHolds (live archived : Option UInt64) : Expected → Prop
  | .absent => live = none ∧ archived = none
  | .version v => live = some v ∨ live = none ∧ archived = some v

def Holds (validName : String → Bool) (s : Snapshot) (time : UInt64) : Assertion → Prop
  | .before upper => time ≤ upper
  | .notBefore lower => lower ≤ time
  | .snapshot incarnation policy schema =>
    validName incarnation ∧ (incarnation, policy, schema) = (s.incarnation, s.policy, s.schema)
  | .document collection id expected =>
    validName collection ∧ validName id ∧ ∃ c, s.collection collection = some c ∧
      VersionHolds (c.live id) (c.archived id) expected
  | .collection collection epoch =>
    validName collection ∧ ∃ c, s.collection collection = some c ∧ c.epoch = epoch

private theorem check_one (validName : String → Bool) (s : Snapshot) (time : UInt64) (r : Assertion) :
    Source.checkOne validName s time r = true ↔ Holds validName s time r := by
  cases r with
  | before | notBefore | snapshot => simp [Source.checkOne, Holds, and_assoc]
  | collection col epoch =>
    cases h : s.collection col <;> simp [Source.checkOne, Holds, h]
  | document col id expected =>
    cases h : s.collection col with
    | none => simp [Source.checkOne, Holds, h]
    | some c =>
      cases hl : c.live id <;> cases ha : c.archived id <;> cases expected <;>
        simp [Source.checkOne, Holds, h, hl, ha, VersionHolds, and_assoc]

private theorem key_correct (a b : Assertion) : Source.key a = Source.key b ↔ address a = address b := by
  cases a <;> cases b <;> simp [Source.key, address]

private theorem key_seen (a : Assertion) (seen : List Assertion) :
    Source.key a ∈ seen.map Source.key ↔ address a ∈ seen.map address := by
  simp [List.mem_map, key_correct]

private theorem loop_correct (validName : String → Bool) (s : Snapshot) (time : UInt64)
    (rs seen : List Assertion) :
    Source.loop validName s time (seen.map Source.key) rs = true ↔
    (rs.map address).Nodup ∧
    (∀ r ∈ rs, address r ∉ seen.map address) ∧
    (∀ r ∈ rs, Holds validName s time r) := by
  induction rs generalizing seen with
  | nil => simp [Source.loop]
  | cons a rest ih =>
    simp only [Source.loop, Bool.and_eq_true, Bool.not_eq_true', List.contains_eq_mem, decide_eq_false_iff_not,
      check_one, key_seen, List.map_cons, List.nodup_cons, List.forall_mem_cons]
    rw [show Source.key a :: List.map Source.key seen = (a :: seen).map Source.key from rfl,
        ih]
    simp only [List.map_cons, List.mem_cons, not_or]
    constructor
    · rintro ⟨⟨ha, fresh⟩, distinct, unseen, checked⟩
      refine ⟨⟨?_, distinct⟩, ⟨fresh, ?_⟩, ha, checked⟩
      · intro member
        obtain ⟨other, member, eq⟩ := List.mem_map.mp member
        exact (unseen other member).1 eq
      · exact fun other h => (unseen other h).2
    · rintro ⟨⟨unique, distinct⟩, ⟨fresh, unseen⟩, ha, checked⟩
      refine ⟨⟨ha, fresh⟩, distinct, ?_, checked⟩
      intro other member
      exact ⟨fun eq => unique (List.mem_map.mpr ⟨other, member, eq⟩), unseen other member⟩

/-- All assertions refer to one pre-write snapshot. Admission is equivalent to
    satisfying the bound, unique assertion addresses and each read dependency. -/
theorem validate_correct (validName : String → Bool) (s : Snapshot) (time : UInt64)
    (rs : List Assertion) (limit : Nat) :
    Source.validate validName s time rs limit = true ↔ rs.length ≤ limit ∧
    (rs.map address).Nodup ∧ ∀ r ∈ rs, Holds validName s time r := by
  have loop := loop_correct validName s time rs []
  simp at loop
  by_cases h : rs.length ≤ limit
  · simpa [Source.validate, Nat.not_lt.mpr h, h] using loop
  · simp [Source.validate, Nat.lt_of_not_ge h, h]

/-- The ordinary writer passes its complete read set to this gate with a
    512-assertion limit before it calls the document writer. -/
theorem ordinary_read_gate (validName : String → Bool) (s : Snapshot) (time : UInt64)
    (rs : List Assertion) :
    Source.validate validName s time rs Source.ordinaryLimit = true ↔ rs.length ≤ 512 ∧
    (rs.map address).Nodup ∧ ∀ r ∈ rs, Holds validName s time r :=
  validate_correct validName s time rs _

end Kasumi.Batch
