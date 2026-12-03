import Kasumi.TextExpansionPlan
import Kasumi.TextExpansionSet

/-! Expansion-budget phase of run_search. Input entries carry a planned
expansion slot and one successfully decoded term from its dictionary stream.
An entry is charged once per slot. Cancellation, shard and segment access,
Tantivy's automaton enumeration, and UTF-8 decoding must succeed. A later
postings, scoring or response budget can still prevent query success. -/
namespace Kasumi.TextExpansion
open TextExpansionSet

def bucket (seen : List Entry) (slot : Nat) : Nat :=
  (seen.filter (fun e => e.1 == slot)).length

def within (seen : List Entry) : Prop :=
  seen.length ≤ Source.globalBudget ∧ ∀ slot, bucket seen slot ≤ Source.perBudget

/-- The list represents the set of slot/term pairs by membership, without
requiring any particular iteration order. The separate counter models the
shared mutable expanded_count. The first failing insertion aborts this phase. -/
def run (seen : List Entry) (total : Nat) : List Entry → Option (List Entry × Nat)
  | [] => some (seen,total)
  | e :: es =>
    if e ∈ seen then run seen total es
    else
      let next := e :: seen
      let count := total + 1
      if Source.over (bucket next e.1) count then none else run next count es

private theorem grows (seen es : List Entry) :
    seen.length ≤ (accumulate seen es).length ∧
      ∀ k, bucket seen k ≤ bucket (accumulate seen es) k := by
  induction es generalizing seen with
  | nil => simp [accumulate]
  | cons e es ih =>
    obtain ⟨total,perSlot⟩ := ih (insert e seen)
    exact ⟨Nat.le_trans (insert_length_mono e seen) total,
      fun k => Nat.le_trans (insert_bucket_mono e seen k) (perSlot k)⟩

private theorem parent_fits (seen es : List Entry) (h : within (accumulate seen es)) : within seen :=
  ⟨Nat.le_trans (grows seen es).1 h.1,fun k => Nat.le_trans ((grows seen es).2 k) (h.2 k)⟩

private theorem next_fits (seen : List Entry) (e : Entry) (h : within seen) :
    within (e::seen) ↔ Source.over (bucket (e::seen) e.1) (seen.length+1) = false := by
  have over (a b : Nat) : Source.over a b = false ↔ a ≤ Source.perBudget ∧ b ≤ Source.globalBudget := by
    simp [Source.over]
  rw [over]
  constructor
  · exact fun valid => ⟨valid.2 e.1,valid.1⟩
  · rintro ⟨localCap,overall⟩
    refine ⟨overall,fun k => ?_⟩
    by_cases eq : e.1 = k
    · exact eq ▸ localCap
    · simpa [bucket,eq] using h.2 k

/-- Exact successful result from every admissible intermediate prefix. -/
theorem run_exact (seen es : List Entry) (prior : within seen) (out : List Entry) (count : Nat) :
    run seen seen.length es = some (out,count) ↔
      within (accumulate seen es) ∧ out = accumulate seen es ∧ count = out.length := by
  induction es generalizing seen with
  | nil =>
    simp [run,accumulate,prior,eq_comm]
    grind
  | cons e es ih =>
    by_cases repeated : e ∈ seen
    · simpa [run,accumulate,TextExpansionSet.insert,repeated] using ih seen prior
    · simp only [run,if_neg repeated]
      change (if Source.over (bucket (e::seen) e.1) (seen.length+1) then none
              else run (e::seen) (seen.length+1) es) = some (out,count) ↔ _
      have fold : accumulate seen (e::es) = accumulate (e::seen) es := by
        simp [accumulate,TextExpansionSet.insert,repeated]
      rw [fold]
      cases over : Source.over (bucket (e::seen) e.1) (seen.length+1) with
      | false => simpa only [Bool.false_eq_true, if_false] using ih (e::seen) ((next_fits seen e prior).2 over)
      | true =>
        have impossible : ¬ within (accumulate (e::seen) es) := by
          intro final_
          have valid := (next_fits seen e prior).1 (parent_fits _ _ final_)
          simp [over] at valid
        simp [impossible]

/-- Budget expressed directly over the input occurrences, independent of
their order and of separation into segments and shards. Duplicate spellings
in different slots count separately toward the request total. -/
def Fits (es : List Entry) : Prop :=
  es.eraseDups.length ≤ Source.globalBudget ∧
    ∀ slot, ((es.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length ≤ Source.perBudget

private theorem fits_input (es : List Entry) : within (accumulate [] es) ↔ Fits es := by
  simp only [within,Fits,bucket,global_cardinality,bucket_cardinality]

private theorem empty_fits : within [] := by simp [within,bucket]

theorem success_iff (es : List Entry) :
    (run [] 0 es).isSome = true ↔ Fits es := by
  constructor
  · intro ok
    obtain ⟨⟨out,n⟩,h⟩ := Option.isSome_iff_exists.mp ok
    exact (fits_input es).mp ((run_exact [] es empty_fits out n).mp h).1
  · intro h
    exact Option.isSome_iff_exists.mpr ⟨_,(run_exact [] es empty_fits _ _).mpr ⟨(fits_input es).mpr h,rfl,rfl⟩⟩

theorem exhausted_iff (es : List Entry) :
    run [] 0 es = none ↔ es.eraseDups.length > 256 ∨
      ∃ slot, ((es.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length > 64 := by
  rw [← Option.not_isSome_iff_eq_none,success_iff]
  simp only [Fits,Source.globalBudget,Source.perBudget]
  constructor
  · intro invalid
    by_cases global : es.eraseDups.length > 256
    · exact Or.inl global
    · apply Or.inr
      apply Classical.byContradiction
      intro noSlot
      apply invalid
      exact ⟨by omega, fun k => Nat.le_of_not_gt (fun large => noSlot ⟨k,large⟩)⟩
  · rintro (global | ⟨slot,large⟩) ⟨allowed,perSlot⟩
    · omega
    · exact Nat.not_lt_of_ge (perSlot slot) large

/-- Exact final membership, uniqueness, total and per-slot count for success. -/
theorem result (es out : List Entry) (n : Nat) (h : run [] 0 es = some (out,n)) :
    out.Nodup ∧ n = es.eraseDups.length ∧ (∀ e, e ∈ out ↔ e ∈ es) ∧
      ∀ k, bucket out k = ((es.filter (fun e => e.1 == k)).map Prod.snd).eraseDups.length := by
  obtain ⟨_,rfl,rfl⟩ := (run_exact [] es empty_fits out n).mp h
  exact ⟨accumulate_nodup _ (by simp),global_cardinality es,
    fun e => by simp [mem_accumulate],bucket_cardinality es⟩

abbrev Visit := Nat × Nat × Nat

/-- One stream per shard, expansion and segment read. The same slot is
retained across the entire shard traversal. -/
def entries (visits : List Visit) (terms : Visit → List String) : List Entry :=
  visits.flatMap fun p => (terms p).map fun t => (p.2.1,t)

theorem mem_entries (visits : List Visit) (terms : Visit → List String) (slot : Nat) (t : String) :
    (slot,t) ∈ entries visits terms ↔ ∃ p ∈ visits, p.2.1 = slot ∧ t ∈ terms p := by
  simp [entries]
  grind

/-- Source.visits enumerates precisely the admitted shard, slot, and segment
triples, including zero-segment shards. -/
theorem mem_visits (slotCount : Nat) (segments : List Nat) (shard slot segment : Nat) :
    (shard,slot,segment) ∈ Source.visits slotCount segments ↔
      slot < slotCount ∧ ∃ count, segments[shard]? = some count ∧ segment < count := by
  simp only [Source.visits,List.mem_flatMap,List.mem_map,List.mem_range,Prod.exists,
    List.mk_mem_zipIdx_iff_getElem?]
  grind

/-- Row/field plans on resident and directory-backed indexes have the same
reducer. For every permitted set of UTF-8 dictionary streams, admitted terms
are exactly the union of that slot's matching terms over shards and segments.
The result counts distinct slot/term pairs, including across alternative
tokenizations. -/
def search (mode : Source.Mode) (tokenCounts : List Nat) (fields : Nat)
    (segmentCounts : List Nat) (terms : Visit → List String) :=
  let planned := Source.slots mode tokenCounts fields
  let streams := Source.visits planned.length segmentCounts
  run [] 0 (entries streams terms)

theorem search_exact (mode : Source.Mode) (tokenCounts : List Nat) (fields : Nat)
    (segmentCounts : List Nat) (terms : Visit → List String) :
    let visits := Source.visits (Source.slots mode tokenCounts fields).length segmentCounts
    let input := entries visits terms
    ((search mode tokenCounts fields segmentCounts terms).isSome = true ↔ Fits input) ∧
    (∀ out n, search mode tokenCounts fields segmentCounts terms = some (out,n) →
      out.Nodup ∧ n = input.eraseDups.length ∧
        ∀ slot term, (slot,term) ∈ out ↔ ∃ p ∈ visits, p.2.1 = slot ∧ term ∈ terms p) := by
  intro visits input
  refine ⟨success_iff input, ?_⟩
  intro out n success
  obtain ⟨nodup,total,members,_⟩ := result input out n success
  exact ⟨nodup,total,fun slot term => (members _).trans (mem_entries visits terms slot term)⟩

/-- Each returned term belongs to the indicated slot of the plan and some
actual segment of an existing shard. Every enumerated term survives when
the expansion phase succeeds. -/
theorem member_iff_stream (mode : Source.Mode) (tokenCounts : List Nat) (fields : Nat)
    (segments : List Nat) (terms : Visit → List String) (out : List Entry) (n slot : Nat)
    (term : String) (ok : search mode tokenCounts fields segments terms = some (out,n)) :
    (slot,term) ∈ out ↔ slot < (Source.slots mode tokenCounts fields).length ∧
      ∃ shard count segment, segments[shard]? = some count ∧ segment < count ∧
        term ∈ terms (shard,slot,segment) := by
  have members := ((search_exact mode tokenCounts fields segments terms).2 out n ok).2.2 slot term
  rw [members]
  constructor
  · rintro ⟨⟨shard,s,segment⟩,vis,rfl,hit⟩
    obtain ⟨bound,count,atShard,pos⟩ := (mem_visits ..).mp vis
    exact ⟨bound,shard,count,segment,atShard,pos,hit⟩
  · rintro ⟨bound,shard,count,segment,atShard,pos,hit⟩
    exact ⟨(shard,slot,segment),(mem_visits ..).mpr ⟨bound,count,atShard,pos⟩,rfl,hit⟩

end Kasumi.TextExpansion
