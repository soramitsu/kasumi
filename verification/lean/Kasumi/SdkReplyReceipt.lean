import Kasumi.SdkReplyExtracted
import Kasumi.ResponseWire

/-! Public SDK write and retained-receipt decoding, after successful RPC
transport. A BTreeMap is represented by its ascending iteration sequence.
The original batch is projected to the targets of its operations, in order,
and its fallible digest over the entire original request. -/
namespace Kasumi.SdkReply
open Kasumi.ResponseWire (WriteReceipt VersionEntry ReceiptResponse MutationReceiptScope)
open Kasumi.RequestWire (Bytes)

def escaped : List Char → List Char
  | [] => []
  | '~' :: cs => '~' :: '0' :: escaped cs
  | '/' :: cs => '~' :: '1' :: escaped cs
  | c :: cs => c :: escaped cs

def unescape : List Char → Option (List Char)
  | [] => some []
  | '~' :: '0' :: cs => (unescape cs).map ('~' :: ·)
  | '~' :: '1' :: cs => (unescape cs).map ('/' :: ·)
  | '~' :: _ => none
  | c :: cs => (unescape cs).map (c :: ·)

def splitFirst : List Char → Option (List Char × List Char)
  | [] => none
  | '/' :: cs => some ([],cs)
  | c :: cs => (splitFirst cs).map fun (a,b) => (c::a,b)

def targetPath (t : String × String) : String :=
  String.ofList ('/' :: (escaped t.1.toList ++ '/' :: escaped t.2.toList))

def decodeComponent (s : List Char) : Option String := do
  let x := String.ofList (← unescape s)
  guard (Kasumi.Get.validName x)
  return x

def canonical (s : String) : Bool := (do
  let '/' :: text := s.toList | none
  let (c,i) ← splitFirst text
  let coll ← decodeComponent c
  let id ← decodeComponent i
  pure (targetPath (coll,id) == s)).getD false

private theorem unescape_escaped (s : List Char) : unescape (escaped s) = some s := by
  induction s with
  | nil => rfl
  | cons a s ih =>
    by_cases h : a = '~'
    · simp [escaped,h,unescape,ih]
    · by_cases k : a = '/'
      · simp [escaped,k,unescape,ih]
      · simp [escaped,h,unescape,ih]

private theorem split_escaped (s tail : List Char) :
    splitFirst (escaped s ++ '/' :: tail) = some (escaped s,tail) := by
  induction s with
  | nil => rfl
  | cons a s ih =>
    by_cases h : a = '~'
    · simp [escaped,h,splitFirst,ih]
    · by_cases k : a = '/'
      · simp [escaped,k,splitFirst,ih]
      · simp [escaped,splitFirst,ih]

/-- Two distinct collection/ID pairs cannot collide after JSON-pointer escaping. -/
theorem targetPath_injective {a b : String × String} (h : targetPath a = targetPath b) : a = b := by
  let recover (s : String) := do
    let '/' :: text := s.toList | none
    let (c,i) ← splitFirst text
    let coll ← unescape c
    let id ← unescape i
    pure (String.ofList coll, String.ofList id)
  have inverse (t : String × String) : recover (targetPath t) = some t := by
    rcases t with ⟨c,i⟩
    simp [recover,targetPath,split_escaped,unescape_escaped]
  exact Option.some.inj ((inverse a).symm.trans ((congrArg recover h).trans (inverse b)))

theorem valid_target_is_canonical (c i : String)
    (hc : Kasumi.Get.validName c) (hi : Kasumi.Get.validName i) : canonical (targetPath (c,i)) := by
  simp [canonical,targetPath,split_escaped,decodeComponent,unescape_escaped,hc,hi,guard]

inductive Error where
  | invalid (reason : String)
  | json (unknownDatabaseCode : String)
  | wire
  deriving DecidableEq

structure Write where
  revision : UInt64
  versions : List (String × UInt64)
  deriving DecidableEq

/-- Rust compares UTF-8 bytes lexicographically. -/
def before (x y : String) : Prop := x.toUTF8.data.toList < y.toUTF8.data.toList
instance (x y : String) : Decidable (before x y) := inferInstanceAs (Decidable (_ < _))

def entries : Option String → List String → UInt64 → List VersionEntry → Except Error Unit
  | _, _, _, [] => .ok ()
  | previous, seen, rev, e::rest =>
    if !canonical e.target_path || e.revision != rev || previous.any (fun p => !decide (before p e.target_path))
    then .error (.invalid badEntry)
    else if seen.contains e.target_path then .error (.invalid duplicateEntry)
    else entries (some e.target_path) (e.target_path::seen) rev rest

def result (p : WriteReceipt) : Write :=
  ⟨p.revision,p.versions.map (fun e => (e.target_path,e.revision))⟩

def decodeWrite (p : WriteReceipt) : Except Error Write :=
  if p.contract != contract then .error (.invalid badContract)
  else if p.revision == 0 then .error (.invalid zeroRevision)
  else match entries none [] p.revision p.versions with
    | .error e => .error e | .ok () => .ok (result p)

theorem accepted_write_exact (p : WriteReceipt) (out : Write) :
    decodeWrite p = .ok out ↔ p.contract = contract ∧ p.revision ≠ 0 ∧
      entries none [] p.revision p.versions = .ok () ∧ out = result p := by
  unfold decodeWrite
  split <;> simp_all
  split <;> simp_all
  cases h : entries none [] p.revision p.versions <;> simp_all <;> grind

theorem checked_entries (p : Option String) (seen : List String) (rev : UInt64) (xs : List VersionEntry)
    (ok : entries p seen rev xs = .ok ()) :
    (∀ e ∈ xs, canonical e.target_path ∧ e.revision = rev ∧ e.target_path ∉ seen ∧
      ∀ s ∈ p, before s e.target_path) ∧
    (xs.map VersionEntry.target_path).Nodup ∧
    (xs.map VersionEntry.target_path).Pairwise before := by
  induction xs generalizing p seen with
  | nil => simp
  | cons e rest ih =>
    simp only [entries] at ok
    split at ok <;> try contradiction
    rename_i valid
    split at ok <;> try contradiction
    rename_i fresh
    simp only [Bool.or_eq_true, not_or, Bool.not_eq_true,
      bne_iff_ne, Decidable.not_not] at valid
    have headValid : canonical e.target_path = true ∧ e.revision = rev :=
      by grind
    have prior : ∀ s ∈ p, before s e.target_path := by
      cases p <;> simp_all
    have distinct : e.target_path ∉ seen := by simpa using fresh
    obtain ⟨all,unique,sorted⟩ := ih _ _ ok
    simp only [List.map_cons,List.nodup_cons,List.pairwise_cons]
    refine ⟨?_,⟨?_,unique⟩,?_,sorted⟩
    · intro a mem
      rcases List.mem_cons.mp mem with h | h
      · subst a; exact ⟨headValid.1,headValid.2,distinct,prior⟩
      · obtain ⟨c,r,ns,f⟩ := all a h
        refine ⟨c,r,fun m => ns (List.mem_cons_of_mem _ m),?_⟩
        intro s hs
        exact List.lt_trans (prior s hs) (f e.target_path (by simp))
    · intro mem
      obtain ⟨a,ha,eq⟩ := List.mem_map.mp mem
      exact (all a ha).2.2.1 (by simp [eq])
    · intro v mem
      obtain ⟨a,ha,rfl⟩ := List.mem_map.mp mem
      exact (all a ha).2.2.2 e.target_path (by simp)

theorem valid_rows (p : WriteReceipt) (v : Write) (h : decodeWrite p = .ok v) :
    (p.versions.map VersionEntry.target_path).Nodup ∧
    (p.versions.map VersionEntry.target_path).Pairwise before ∧
    ∀ e ∈ p.versions, canonical e.target_path ∧ e.revision = v.revision := by
  obtain ⟨_,_,rows,rfl⟩ := (accepted_write_exact p v).1 h
  obtain ⟨a,b,c⟩ := checked_entries none [] p.revision p.versions rows
  exact ⟨b,c,fun e mem => ⟨(a e mem).1,(a e mem).2.1⟩⟩

abbrev Target := String × String

def collect : List String → List Target → Except Error (List String)
  | seen, [] => .ok seen
  | seen, (c,i)::rest =>
    if !Kasumi.Get.validName c || !Kasumi.Get.validName i then .error (.invalid badTarget)
    else if seen.contains (targetPath (c,i)) then .error (.invalid duplicateTarget)
    else collect (targetPath (c,i)::seen) rest

def verifyCommitted (ops : List Target) (p : WriteReceipt) : Except Error Write :=
  if ops.isEmpty then .error (.invalid noTargets) else
  match collect [] ops with
  | .error e => .error e
  | .ok targets => match decodeWrite p with
    | .error e => .error e
    | .ok w =>
      if w.versions.length != targets.length || w.versions.any (fun (path,_) => !targets.contains path)
      then .error (.invalid differentTargets) else .ok w

theorem collected (seen : List String) (ops : List Target) (targets : List String)
    (h : collect seen ops = .ok targets) :
    targets = (ops.map targetPath).reverse ++ seen := by
  induction ops generalizing seen with
  | nil => simpa [collect,eq_comm] using h
  | cons op ops ih =>
    rcases op with ⟨c,i⟩
    simp only [collect] at h
    split at h <;> try contradiction
    split at h <;> try contradiction
    simpa using ih _ h

private theorem perm_of_size_subset (xs ys : List String) (unique : xs.Nodup)
    (size : xs.length = ys.length) (subset : xs ⊆ ys) : xs.Perm ys := by
  induction xs generalizing ys with
  | nil => simpa using size.symm
  | cons a xs ih =>
    have mem : a ∈ ys := subset List.mem_cons_self
    apply List.cons_perm_iff_perm_erase.mpr
    refine ⟨mem,ih (ys.erase a) (List.nodup_cons.mp unique).2 ?_ ?_⟩
    · rw [List.length_erase_of_mem mem]
      simp_all <;> omega
    · intro b hb
      have diff : b ≠ a := by intro eq; subst b; exact (List.nodup_cons.mp unique).1 hb
      exact (List.mem_erase_of_ne diff).mpr (subset (List.mem_cons_of_mem a hb))

theorem original_targets_exact (ops : List Target) (p : WriteReceipt) (w : Write)
    (h : verifyCommitted ops p = .ok w) :
    decodeWrite p = .ok w ∧ (w.versions.map Prod.fst).Perm (ops.map targetPath) := by
  unfold verifyCommitted at h
  split at h <;> try contradiction
  split at h <;> try contradiction
  rename_i targets ht
  split at h <;> try contradiction
  rename_i v hv
  split at h <;> try contradiction
  rename_i checks
  cases h
  obtain ⟨_,_,_,rfl⟩ := (accepted_write_exact p _).1 hv
  obtain ⟨uni,_,_⟩ := valid_rows p _ hv
  have listEq : (result p).versions.map Prod.fst = p.versions.map VersionEntry.target_path := by
    simp [result,List.map_map,Function.comp_def]
  have t := collected [] ops targets ht
  simp only [List.append_nil] at t
  simp at checks
  have size : (result p).versions.length = targets.length := checks.1
  have sub : (result p).versions.map Prod.fst ⊆ targets := by
    intro key mem
    obtain ⟨x,hx,rfl⟩ := List.mem_map.mp mem
    have actual : ∀ e ∈ (result p).versions, e.1 ∈ targets := by simpa using checks.2
    exact actual x hx
  have perm := perm_of_size_subset _ targets (listEq ▸ uni) (by simpa using size) sub
  rw [t] at perm
  exact ⟨hv,perm.trans (List.reverse_perm _)⟩

private theorem entries_pass (prev : Option String) (seen : List String) (rev : UInt64) (xs : List VersionEntry)
    (all : ∀ e ∈ xs, canonical e.target_path ∧ e.revision = rev ∧ e.target_path ∉ seen ∧
      ∀ p ∈ prev, before p e.target_path)
    (unique : (xs.map VersionEntry.target_path).Nodup)
    (sorted : (xs.map VersionEntry.target_path).Pairwise before) : entries prev seen rev xs = .ok () := by
  induction xs generalizing prev seen with
  | nil => rfl
  | cons x xs ih =>
    have ⟨can,r,fresh,prior⟩ := all x List.mem_cons_self
    have hprior : prev.any (fun p => !decide (before p x.target_path)) = false := by
      cases prev <;> simp_all
    simp only [List.map_cons,List.nodup_cons,List.pairwise_cons] at unique sorted
    simp [entries,can,r,hprior,fresh]
    apply ih _ _ _ unique.2 sorted.2
    intro e he
    have t := all e (List.mem_cons_of_mem x he)
    have mem := List.mem_map_of_mem (f := VersionEntry.target_path) he
    have diff : e.target_path ≠ x.target_path := by intro z; rw [z] at mem; exact unique.1 mem
    exact ⟨t.1,t.2.1,by simp [diff,t.2.2.1],fun p hp => by
      have : x.target_path = p := by simpa using hp
      subst p
      exact sorted.1 _ mem⟩

private theorem collect_pass (seen : List String) (ops : List Target)
    (valid : ∀ t ∈ ops, Kasumi.Get.validName t.1 ∧ Kasumi.Get.validName t.2 ∧ targetPath t ∉ seen)
    (unique : (ops.map targetPath).Nodup) : collect seen ops = .ok ((ops.map targetPath).reverse ++ seen) := by
  induction ops generalizing seen with
  | nil => simp [collect]
  | cons op rest ih =>
    obtain ⟨c,i⟩ := op
    have head := valid (c,i) List.mem_cons_self
    simp only [List.map_cons,List.nodup_cons] at unique
    have tail := ih (targetPath (c,i)::seen) (fun t h => by
      have allowed := valid t (List.mem_cons_of_mem _ h)
      have different : targetPath t ≠ targetPath (c,i) := by
        intro eq
        exact unique.1 (eq ▸ List.mem_map_of_mem (f:=targetPath) h)
      exact ⟨allowed.1,allowed.2.1,by simp [different,allowed.2.2]⟩) unique.2
    simp [collect,head,tail]

/-- Sufficient conditions for a valid commit, independent of the SDK decoder. -/
theorem verified_from_fields (ops : List Target) (p : WriteReceipt) (nonempty : ops ≠ [])
    (names : ∀ t ∈ ops, Kasumi.Get.validName t.1 ∧ Kasumi.Get.validName t.2)
    (c : p.contract = contract) (r : p.revision ≠ 0)
    (rows : ∀ e ∈ p.versions, canonical e.target_path ∧ e.revision = p.revision)
    (unique : (ops.map targetPath).Nodup) (sorted : (p.versions.map VersionEntry.target_path).Pairwise before)
    (same : (p.versions.map VersionEntry.target_path).Perm (ops.map targetPath)) :
    verifyCommitted ops p = .ok (result p) := by
  have ep := entries_pass none [] p.revision p.versions (fun e m => by simp [rows e m]) (same.symm.nodup unique) sorted
  have collected := collect_pass [] ops (fun t m => by simp [names t m]) unique
  have dec : decodeWrite p = .ok (result p) := (accepted_write_exact _ _).2 ⟨c,r,ep,rfl⟩
  have len := same.length_eq
  simp only [List.length_map] at len
  have present : ∀ e ∈ p.versions, e.target_path ∈ ops.map targetPath := fun _ h =>
    same.mem_iff.mp (List.mem_map_of_mem h)
  simp [verifyCommitted,nonempty,collected,dec,result,len]
  simpa using present

end Kasumi.SdkReply
