import Kasumi.AdminReadSdkTyped

namespace Kasumi.AdminReadSdk
open AdminRead

@[local simp] private theorem guard_bind (p : Prop) [Decidable p] (f : Unit → Option A) (a : A) :
    (guard p : Option Unit).bind f = some a ↔ p ∧ f () = some a := by
  by_cases h : p <;> simp [guard,h,Alternative.failure]

@[local simp] private theorem exists_guard (p : Prop) [Decidable p] :
    (∃ u, (guard p : Option Unit) = some u) ↔ p := by
  by_cases h : p <;> simp [guard,h,Alternative.failure]

/-- The permitted policy snapshot depends on the originating call, the
canonical nonnil incarnation, and the SDK's own grant bound. -/
def policyValid (tenant inc : String) (limit : Nat) (s : PolicyLimitsSnapshot (Policy G) L) : Prop :=
  s.tenant = tenant ∧ s.incarnation = inc ∧ canonicalIncarnation s.incarnation ∧ s.policy.grants.length ≤ limit

theorem policy_exact (tenant inc : String) (limit : Nat) (s : PolicyLimitsSnapshot (Policy G) L) :
    policy tenant inc limit (policyObj (M := M) s) = some s ↔ policyValid tenant inc limit s := by
  change ((do guard (s.tenant = tenant ∧ s.incarnation = inc ∧ canonicalIncarnation s.incarnation ∧
    s.policy.grants.length ≤ limit); pure s) : Option _) = some s ↔ _
  simp [policyValid]

theorem definition_exact (d : Definition M) : definition (definitionObj (G := G) (L := L) d) = some d := by
  rfl

def rowValid (sel : Selection) (rev epoch : UInt64) (k : String) (v : Option (SchemaCollection (Definition M))) : Prop :=
  selected sel k ∧ match v with
    | none => permitsAbsent sel = true
    | some v => epoch ≠ 0 ∧ v.data_epoch ≤ rev ∧ v.definition.name = k

theorem row_exact (sel : Selection) (rev epoch : UInt64) (k : String)
    (v : Option (SchemaCollection (Definition M))) :
    row sel rev epoch k (rowObj (G := G) (L := L) v) = some v ↔ rowValid sel rev epoch k v := by
  cases v with
  | none =>
    change ((do guard (selected sel k); guard (permitsAbsent sel); pure none) : Option (Option _)) = some none ↔ _
    simp [rowValid]
  | some v =>
    change ((do guard (selected sel k); guard (epoch ≠ 0 ∧ v.data_epoch ≤ rev);
                guard (v.definition.name = k); pure (some v)) : Option _) = some (some v) ↔ _
    simp [rowValid,and_assoc]

private theorem row_sound (sel : Selection) (r e : UInt64) (k : String)
    (v v' : Option (SchemaCollection (Definition M)))
    (h : row sel r e k (rowObj (G := G) (L := L) v) = some v') : v' = v := by
  cases v with
  | none =>
    change ((do guard (selected sel k); guard (permitsAbsent sel); pure none) : Option (Option _)) = some v' at h
    simp at h
    exact h.2.2.symm
  | some v =>
    change ((do guard (selected sel k); guard (e ≠ 0 ∧ v.data_epoch ≤ r);
                guard (v.definition.name = k); pure (some v)) : Option _) = some v' at h
    simp at h
    exact h.2.2.2.symm

private theorem rows_exact (sel : Selection) (r e : UInt64)
    (xs ys : List (String × Option (SchemaCollection (Definition M)))) :
    rowList sel r e (xs.map (fun (k,v) => (k,rowObj (G := G) (L := L) v))) = some ys ↔
      xs = ys ∧ ∀ kv ∈ xs, rowValid sel r e kv.1 kv.2 := by
  induction xs generalizing ys with
  | nil => simp [rowList]
  | cons x xs ih =>
    rcases x with ⟨k,v⟩
    simp only [List.map_cons,rowList,Option.bind_eq_bind,Option.bind_eq_some_iff]
    constructor
    · rintro ⟨v',first,rest,tail,eq⟩
      have hv := row_sound _ _ _ _ _ _ first
      subst v'
      have ht := (ih rest).mp tail
      obtain ⟨rfl,ht⟩ := ht
      simp at eq
      refine ⟨eq, ?_⟩
      intro kv member
      rcases List.mem_cons.mp member with rfl | later
      · exact (row_exact _ _ _ _ _).mp first
      · exact ht kv later
    · rintro ⟨rfl,all⟩
      have first := (row_exact (G := G) (L := L) sel r e k v).mpr (all (k,v) (by simp))
      exact ⟨v,first,xs,(ih xs).mpr ⟨rfl,fun kv mem => all kv (by simp [mem])⟩,rfl⟩

def schemaValid (sel : Selection) (limit : Nat) (s : SchemaSnapshot (Definition M)) : Prop :=
  (s.collections.map Prod.fst).Nodup ∧ canonicalIncarnation s.incarnation ∧
  s.collections.length ≤ limit ∧ s.collections.length ≤ 128 ∧ correctCount sel s.collections.length ∧
  s.schema_epoch ≤ s.policy_epoch ∧ ∀ kv ∈ s.collections, rowValid sel s.revision s.schema_epoch kv.1 kv.2

theorem schema_exact (sel : Selection) (limit : Nat) (s : SchemaSnapshot (Definition M)) :
    schema sel limit (schemaObj (G := G) (L := L) s) = some s ↔ schemaValid sel limit s := by
  let rs := s.collections.map fun (k,v) => (k,rowObj (G := G) (L := L) v)
  have keys : rs.map Prod.fst = s.collections.map Prod.fst := by simp [rs,List.map_map, Function.comp_def]
  have len : rs.length = s.collections.length := by simp [rs]
  change ((do
    let rows ← (if (rs.map Prod.fst).Nodup then some rs else none)
    guard (canonicalIncarnation s.incarnation ∧ rows.length ≤ limit ∧ rows.length ≤ 128 ∧
        correctCount sel rows.length ∧ s.schema_epoch ≤ s.policy_epoch)
    pure ⟨s.incarnation,s.revision,s.policy_epoch,s.schema_epoch,← rowList sel s.revision s.schema_epoch rows⟩) :
      Option (SchemaSnapshot (Definition M))) = some s ↔ _
  rw [keys]
  by_cases hk : (s.collections.map Prod.fst).Nodup
  · simp only [if_pos hk,Option.bind_some,len,Option.bind_eq_bind,Option.bind_eq_some_iff]
    simp [schemaValid,hk,rs,rows_exact,and_assoc]
  · simp [hk,schemaValid]

end Kasumi.AdminReadSdk
