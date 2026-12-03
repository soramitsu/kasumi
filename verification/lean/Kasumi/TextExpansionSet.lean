namespace Kasumi.TextExpansionSet

/-- The bucket identifies the query term, and the string is one expansion. -/
abbrev Entry := Nat × String

def insert (e : Entry) (seen : List Entry) : List Entry :=
  if e ∈ seen then seen else e :: seen

def accumulate (seen es : List Entry) : List Entry :=
  es.foldl (fun s e => insert e s) seen

theorem mem_insert (x e : Entry) (seen : List Entry) :
    x ∈ insert e seen ↔ x ∈ seen ∨ x = e := by
  by_cases known : e ∈ seen <;> simp [insert, known] <;> grind

theorem insert_nodup (e : Entry) {seen : List Entry} (h : seen.Nodup) : (insert e seen).Nodup := by
  by_cases known : e ∈ seen <;> simp [insert, known, h]

theorem accumulate_nodup {seen : List Entry} (es : List Entry) (unique : seen.Nodup) :
    (accumulate seen es).Nodup := by
  induction es generalizing seen with
  | nil => exact unique
  | cons e es ih => exact ih (insert_nodup e unique)

theorem mem_accumulate (x : Entry) (seen es : List Entry) :
    x ∈ accumulate seen es ↔ x ∈ seen ∨ x ∈ es := by
  induction es generalizing seen with
  | nil => simp [accumulate]
  | cons e es ih =>
    change x ∈ accumulate (insert e seen) es ↔ _
    simp [ih, mem_insert, or_assoc]

theorem insert_length_mono (e : Entry) (seen : List Entry) : seen.length ≤ (insert e seen).length := by
  by_cases known : e ∈ seen <;> simp [insert, known]

theorem insert_bucket_mono (e : Entry) (seen : List Entry) (k : Nat) :
    (seen.filter (fun x => x.1 == k)).length ≤ ((insert e seen).filter (fun x => x.1 == k)).length := by
  by_cases known : e ∈ seen <;> by_cases here : e.1 = k <;> simp [insert, known, here]

private theorem eraseDups_nodup [BEq α] [LawfulBEq α] (xs : List α) : xs.eraseDups.Nodup := by
  match xs with
  | [] => simp
  | x :: xs =>
    rw [List.eraseDups_cons, List.nodup_cons]
    exact ⟨by simp [List.mem_eraseDups], eraseDups_nodup _⟩
termination_by xs.length
decreasing_by exact Nat.lt_succ_of_le (List.length_filter_le _ xs)

private theorem card_of_same_members [BEq α] [LawfulBEq α] {xs ys : List α}
    (x : xs.Nodup) (y : ys.Nodup) (same : ∀ k, k ∈ xs ↔ k ∈ ys) : xs.length = ys.length := by
  apply List.Perm.length_eq
  apply List.perm_iff_count.mpr
  intro k
  simp only [x.count, y.count, same]

theorem global_cardinality (es : List Entry) : (accumulate [] es).length = es.eraseDups.length := by
  apply card_of_same_members (accumulate_nodup es .nil) (eraseDups_nodup es)
  simp [mem_accumulate, List.mem_eraseDups]

private theorem bucket_mem (s : String) (es : List Entry) (k : Nat) :
    s ∈ (es.filter (fun e => e.1 == k)).map Prod.snd ↔ (k, s) ∈ es := by
  constructor
  · intro mem
    obtain ⟨⟨tag, term⟩, member, rfl⟩ := List.mem_map.mp mem
    obtain ⟨here, eq⟩ := List.mem_filter.mp member
    simp at eq
    exact eq ▸ here
  · intro member
    exact List.mem_map.mpr ⟨(k, s), by simp [member], rfl⟩

private theorem bucket_nodup (es : List Entry) (k : Nat) (unique : es.Nodup) :
    ((es.filter (fun e => e.1 == k)).map Prod.snd).Nodup := by
  induction es with
  | nil => simp
  | cons e es ih =>
    obtain ⟨fresh, rest⟩ := List.nodup_cons.mp unique
    obtain ⟨tag, term⟩ := e
    by_cases here : tag = k
    · subst tag
      simpa [bucket_mem, fresh] using ih rest
    · simpa [here] using ih rest

/-- In one query term's bucket, only distinct expansion strings contribute. -/
theorem bucket_cardinality (es : List Entry) (k : Nat) :
    ((accumulate [] es).filter (fun e => e.1 == k)).length =
      ((es.filter (fun e => e.1 == k)).map Prod.snd).eraseDups.length := by
  have same := card_of_same_members (bucket_nodup (accumulate [] es) k (accumulate_nodup es .nil))
    (eraseDups_nodup ((es.filter (fun e => e.1 == k)).map Prod.snd))
    (by intro term; simp [List.mem_eraseDups, bucket_mem, mem_accumulate])
  simpa using same

end Kasumi.TextExpansionSet
