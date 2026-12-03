import Kasumi.SdkRoutes

/-! The bounded SDK's JSON response reader requires a single length-delimited
field with a minimal u64 length. This reader runs after the gRPC frame decoder
and before the application-specific JSON and authorization checks. -/
namespace Kasumi.SdkJsonEnvelope
open RequestWire (Bytes varint)

inductive Error where | dataLoss | resourceExhausted deriving DecidableEq, Repr

/-- Read successive seven-bit groups. The remaining digits are relative to
the current shift, so multiplication by 128 reconstructs the u64 length. -/
def readLength (shift : Nat) : Bytes → Option (Nat × Bytes)
  | [] => none
  | b :: tail =>
    if shift ≥ 64 || (shift == 63 && b > 1) then none
    else if b.toNat < 128 then
      if shift != 0 && b == 0 then none else some (b.toNat,tail)
    else (readLength (shift+7) tail).map (fun (n,rest) => (b.toNat-128 + 128*n,rest))

def read (maximum : Nat) : Bytes → Except Error Bytes
  | 10 :: bs =>
    match readLength 0 bs with
    | none => .error .dataLoss
    | some (n,body) =>
      if n > maximum || n != body.length then .error .resourceExhausted else .ok body
  | _ => .error .dataLoss

private theorem length_correct (slots shift n : Nat) (rest : Bytes)
    (positive : 0 < slots) (space : shift + 7*slots ≤ 63) (fits : n < 128^slots)
    (minimal : shift = 0 ∨ n ≠ 0) :
    readLength shift (varint n ++ rest) = some (n,rest) := by
  induction slots generalizing shift n with
  | zero => omega
  | succ slots ih =>
    have hi : ¬ shift ≥ 64 := by omega
    have last : shift ≠ 63 := by omega
    rw [varint]
    split
    next small =>
      have byte : (UInt8.ofNat n).toNat = n := UInt8.toNat_ofNat_of_lt' (by omega : n < 256)
      rcases minimal with rfl | nonzero
      · simp [readLength,byte,small]
      · have nz : UInt8.ofNat n ≠ 0 := fun eq => nonzero (by simpa [eq] using byte.symm)
        simp [readLength,byte,small,hi,last,nz]
    next large =>
      have more : 0 < slots := by cases slots <;> simp_all
      have next : n/128 < 128^slots := (Nat.div_lt_iff_lt_mul (by decide)).2 (by simpa [Nat.pow_succ] using fits)
      have full : 128+n%128 < 256 := by omega
      have stop : ¬ 128 + n%128 < 128 := by omega
      have suffix := ih (shift+7) (n/128) more (by omega) next (.inr (by omega))
      simp [readLength,hi,last,Nat.mod_eq_of_lt full,stop,suffix,Nat.mod_add_div]

theorem read_canonical (limit : Nat) (body : Bytes) (frameSize : body.length < 2^32) :
    read limit (10 :: (varint body.length ++ body)) =
      if body.length ≤ limit then .ok body else .error .resourceExhausted := by
  have len := length_correct 5 0 body.length body (by decide) (by decide) (by omega) (.inl rfl)
  by_cases fits : body.length ≤ limit <;> simp [read,len,fits] <;> omega

theorem nonminimal_length (limit : Nat) (rest : Bytes) :
    read limit (10 :: 128 :: 0 :: rest) = .error .dataLoss := by rfl

theorem extra_bytes (n : Nat) (body extra : Bytes) (small : body.length < 2^32) (trailing : extra ≠ []) :
    read n (10 :: (varint body.length ++ (body ++ extra))) = .error .resourceExhausted := by
  have len := length_correct 5 0 body.length (body ++ extra) (by decide) (by decide) (by omega) (.inl rfl)
  simp [read,len,trailing]

inductive Call where | feed | policy | schema | auditExport | openLease | snapshot | points | scan
  deriving DecidableEq, Repr

def site : Call → SdkRoutes.Site
  | .feed => .read_change_feed | .policy => .read_policy_limits | .schema => .read_schema
  | .auditExport => .export_security_audit | .openLease => .prepare_open | .snapshot => .prepare_read
  | .points => .prepare_points | .scan => .prepare_scan

def response : Call → ResponseWire.Response
  | .feed => .ReadChangeFeedResponse | .policy => .ReadPolicyLimitsResponse | .schema => .ReadSchemaResponse
  | .auditExport => .SecurityAuditJsonResponse | .openLease => .SnapshotLeaseResponse
  | .snapshot | .points => .ReadSnapshotResponse | .scan => .SnapshotScanPageResponse

theorem response_registered (c : Call) :
    ((ResponseWire.descriptors[(SdkRoutes.entry (site c)).index]?).map (fun r => (r.1,r.2.1))) =
      some ((SdkRoutes.entry (site c)).command,response c) := by cases c <;> rfl

def wrap : (c : Call) → Bytes → ResponseWire.Args (response c)
  | .feed | .policy | .schema | .auditExport | .openLease | .snapshot | .points | .scan => id

private theorem serialization (c : Call) (body : Bytes) :
    ((ResponseWire.codec (response c)).enc (wrap c body)) =
      if body = [] then [] else 10 :: (varint body.length ++ body) := by
  have eq : (ResponseWire.codec (response c)).enc (wrap c body) =
      (ResponseWire.message ResponseWire.singleBytes).enc body := by cases c <;> rfl
  rw [eq]
  by_cases empty : body = [] <;>
    simp [ResponseWire.message,ResponseWire.singleBytes,ResponseWire.group,ResponseWire.implicitDefault,
      ResponseWire.bytes,ResponseWire.pack,ResponseWire.encodeAtom,ResponseWire.key,empty]

theorem sdk_response (c : Call) (body : Bytes) (limit : Nat) (bounded : body.length < 2^32) :
    read limit ((ResponseWire.codec (response c)).enc (wrap c body)) =
      if body = [] then .error .dataLoss else
      if body.length ≤ limit then .ok body else .error .resourceExhausted := by
  rw [serialization]
  split
  · rfl
  · exact read_canonical limit body bounded

end Kasumi.SdkJsonEnvelope
