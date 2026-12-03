import Kasumi.ReceiptMirSource
import Kasumi.SdkReplyReceipt

namespace Kasumi.ReceiptMir

/-- The ranges in compiledPredicate come from enumerating all valid scalar
    values with the pinned Rust standard library's char::is_control. -/
theorem control_exact (c : Char) : compiledPredicate c = Kasumi.Get.controlChar c := by
  have bound : c.toNat ≤ 31 ↔ c.toNat < 32 := by omega
  simp [compiledPredicate,runtimeControl,Kasumi.Get.controlChar,bound]

theorem compiled_name_exact (s : String) :
    compiledName s = if Kasumi.Get.validName s then .accepted else .invalidArgument := by
  have pred : compiledPredicate = Kasumi.Get.controlChar := funext control_exact
  cases he : s.isEmpty <;> by_cases hsize : s.utf8ByteSize > 256 <;>
    cases hc : s.toList.any Kasumi.Get.controlChar <;>
    simp [compiledName,pred,Kasumi.Get.validName,he,hsize,hc] <;> omega

/-- The constructor data not used by the Rust target projection is arbitrary. -/
def declaredTarget : Mutation B C → String × String
  | .put c i _ _ | .patch c i _ _ | .delete c i _ => (c,i)

theorem compiled_target_exact (op : Mutation B C) : compiledTarget op = declaredTarget op := by
  cases op <;> rfl

/-- The SDK checks every operation's two names before inserting its encoded
    target. An earlier invalid name or duplicate stops collection immediately. -/
def collectCompiled (seen : List String) (ops : List (Mutation B C)) : Except Kasumi.SdkReply.Error (List String) :=
  match ops with
  | [] => .ok seen
  | op :: rest =>
    let (collection,id) := compiledTarget op
    if compiledName collection != .accepted || compiledName id != .accepted then
      .error (.invalid Kasumi.SdkReply.badTarget)
    else if seen.contains (Kasumi.SdkReply.targetPath (collection,id)) then
      .error (.invalid Kasumi.SdkReply.duplicateTarget)
    else collectCompiled (Kasumi.SdkReply.targetPath (collection,id)::seen) rest

theorem sdk_target_collection_exact (seen : List String) (ops : List (Mutation B C)) :
    collectCompiled seen ops = Kasumi.SdkReply.collect seen (ops.map declaredTarget) := by
  induction ops generalizing seen with
  | nil => rfl
  | cons op rest ih =>
    cases proj : declaredTarget op with
    | mk collection id =>
      simp only [collectCompiled,compiled_target_exact,proj,List.map_cons,Kasumi.SdkReply.collect,
        compiled_name_exact]
      cases Kasumi.Get.validName collection <;> cases Kasumi.Get.validName id <;> simp [ih]


private theorem collected_names (ops : List (Mutation B C)) (seen final_ : List String)
    (h : collectCompiled seen ops = .ok final_) :
    ∀ op ∈ ops, compiledName (compiledTarget op).1 = .accepted ∧
                compiledName (compiledTarget op).2 = .accepted := by
  induction ops generalizing seen with
  | nil => simp
  | cons x xs ih =>
    simp only [collectCompiled] at h
    split at h <;> try contradiction
    rename_i valid
    split at h <;> try contradiction
    intro op mem
    rcases List.mem_cons.mp mem with rfl | tail
    · simpa using valid
    · exact ih _ h op tail

/-- Accepted SDK receipts have exactly the encoded targets extracted from the
    compiled Rust operations; both names in each passed the compiled validator. -/
theorem accepted_receipt_targets (ops : List (Mutation B C)) (p : Kasumi.ResponseWire.WriteReceipt)
    (w : Kasumi.SdkReply.Write)
    (accepted : Kasumi.SdkReply.verifyCommitted (ops.map compiledTarget) p = .ok w) :
    (w.versions.map Prod.fst).Perm (ops.map (Kasumi.SdkReply.targetPath ∘ compiledTarget)) ∧
      ∀ op ∈ ops, compiledName (compiledTarget op).1 = .accepted ∧
                  compiledName (compiledTarget op).2 = .accepted := by
  constructor
  · simpa [List.map_map] using (Kasumi.SdkReply.original_targets_exact _ _ _ accepted).2
  · unfold Kasumi.SdkReply.verifyCommitted at accepted
    split at accepted <;> try contradiction
    split at accepted <;> try contradiction
    rename_i ts gathered
    apply collected_names ops [] ts
    rw [sdk_target_collection_exact]
    simpa only [compiled_target_exact] using gathered

end Kasumi.ReceiptMir
