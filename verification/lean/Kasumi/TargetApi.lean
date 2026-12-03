import Kasumi.TargetApiSource

namespace Kasumi.TargetApi

theorem deletion_evidence (marked : Marked) (live : Option Bool) (signedOK : Bool) :
    evidence marked live signedOK ↔
      (marked = .pending ∧ live = some true) ∨
      (marked = .stopped ∧ live = none ∧ signedOK = true) := by
  cases marked <;> cases live with
  | none => simp [evidence]
  | some same => cases same <;> simp [evidence]

theorem deletion_progress_precedence (owner : Option Drain) :
    progress owner (some .deleting) = .Deleting ∧
    progress owner (some .unlinked) = .Unlinked ∧
    progress owner (some .parentSynced) = .ParentSynced ∧
    progress owner (some .deleted) = .Deleted ∧
    progress owner none = (owner.map drainProgress).getD .StopRecorded := by simp [progress]

theorem progress_needs_original_binding (p : Progress) :
    bindingRequired p ↔ p = .Deleting ∨ p = .Unlinked ∨ p = .ParentSynced := by
  cases p <;> decide

theorem deletion_exact (q : Query) (intent attempt : Id) (receipt : String)
    (binding : Option String) (physical : Option Cleanup) (owner : Option Drain)
    (m : Marked) (live : Option Bool) (sig : Bool) (vh : String → Bool) (out : Deletion) :
    deletion q intent attempt receipt binding physical owner m live sig vh = some out ↔
    validQuery q ∧ evidence m live sig ∧ (m = .pending ∨ progress owner physical = .Deleted) ∧
    intent ≠ 0#128 ∧ attempt ≠ 0#128 ∧ vh receipt ∧
    binding.elim (!bindingRequired (progress owner physical)) vh ∧
    out = ⟨q,intent,attempt,receipt,binding,progress owner physical⟩ := by
  simp only [deletion]
  split <;> simp_all [and_assoc] <;> grind

theorem committed_deletion_is_terminal (q : Query) (intent attempt : Id) (receipt : String)
    (binding : Option String) (physical : Option Cleanup) (owner : Option Drain)
    (live : Option Bool) (sig : Bool) (vh : String → Bool) (out : Deletion)
    (seen : deletion q intent attempt receipt binding physical owner .stopped live sig vh = some out) :
    physical = some .deleted ∧ out.progress = .Deleted ∧ live = none ∧ sig = true := by
  have h := (deletion_exact ..).mp seen
  have ev := (deletion_evidence ..).mp h.2.1
  cases physical with
  | none =>
    cases owner with
    | none => simp [progress] at h
    | some o => cases o <;> simp [progress, drainProgress] at h
  | some stage => cases stage <;> simp [progress] at h <;> grind

theorem valid_query_exact (q : Query) :
    validQuery q ↔ q.node ≠ 0 ∧ q.op ≠ 0#128 ∧ q.phase ≠ 0#128 ∧ q.target ≠ 0#128 := by
  simp [validQuery, and_assoc]

theorem envelope_exact (node : UInt64) (step : StepClass) (claim : Option Identity)
    (frozen : String) (vh : String → Bool) (inner : Bool) (bytes : Nat) :
    executeEnvelope node step claim frozen vh inner bytes ↔
    node ≠ 0 ∧ inner ∧ (claim.isSome = true ↔ step = .quorumStart ∨ step = .initialize) ∧
      (∀ i, claim = some i → validIdentity node i frozen vh = true) ∧ bytes ≤ 524288 := by
  cases step <;> cases claim <;> simp [executeEnvelope,firstMembership,Option.elim,and_assoc]

theorem identity_binds_exact_packet (node : UInt64) (i : Identity) (hash : String)
    (vh : String → Bool) : validIdentity node i hash vh ↔
    node ≠ 0 ∧ i.op ≠ 0#128 ∧ i.phase ≠ 0#128 ∧ i.attempt ≠ 0#128 ∧ vh i.digest ∧ i.digest = hash := by
  simp [validIdentity,and_assoc]

theorem lookup_packet_class (startOnly : Bool) (target : Id) (node : UInt64)
    (step : StepClass) (id : Identity) (hash : String) (vh : String → Bool) (bytes : Nat) :
    statusQuery startOnly target node step id hash vh bytes ↔
    target ≠ 0#128 ∧ (step = .quorumStart ∨ (startOnly = false ∧ step = .initialize)) ∧
      validIdentity node id hash vh ∧ bytes ≤ 524288 := by
  cases startOnly <;> cases step <;> simp [statusQuery,firstMembership,and_assoc]

theorem start_binds_original (target : Id) (node : UInt64) (id : Identity) (origin : String) :
    let result := start target node id origin
    result.contract = "kasumi.initial-start-status.v1" ∧ result.target = target ∧
      result.node = node ∧ result.identity = id ∧ result.origin = origin := by simp [start]

theorem history_exact (target : Id) (requested stored : Identity) (first applied committed : UInt64)
    (out : History) :
    history target requested stored first applied committed = some out ↔
      stored = requested ∧ first ≤ applied ∧ first ≤ committed ∧
      out = ⟨"kasumi.initial-membership-history.v1",target,stored,first,applied,committed⟩ := by
  unfold history
  split <;> simp_all [and_assoc] <;> grind

theorem history_recheck (old fresh : History) :
    historicalFence old fresh ↔ fresh.identity = old.identity ∧ fresh.first = old.first ∧
      old.applied ≤ fresh.applied ∧ old.committed ≤ fresh.committed := by
  simp [historicalFence,and_assoc]

theorem read_returns_first_snapshot (allows : T → T → Bool) (original a b : T)
    (live : Bool) (encode : T → Bytes) (out : Bytes) :
    readRelease allows original a b live encode = some out ↔
      allows original a ∧ allows original b ∧ live ∧ out = encode original := by
  unfold readRelease
  split <;> simp_all [and_assoc] <;> grind

/-- Both Start and Deletion retain the entire original status through both release checks. -/
theorem exact_read_fences [DecidableEq T] (original a b : T) (live : Bool)
    (encode : T → Bytes) (out : Bytes) :
    readRelease (· == ·) original a b live encode = some out ↔
      original = a ∧ original = b ∧ live ∧ out = encode original := by
  rw [read_returns_first_snapshot]
  simp

theorem read_rpc_exact (allows : T → T → Bool) (first second original : Option T)
    (audit live : Bool) (encode : T → Option Bytes) (out : Bytes) :
    readRpc allows original first second audit live encode = some out ↔
      ∃ row a b, original = some row ∧ first = some a ∧ second = some b ∧
        audit ∧ encode row = some out ∧ allows row a ∧ allows row b ∧ live := by
  cases original with
  | none => simp [readRpc]
  | some row =>
    cases audit <;> cases h : encode row <;> cases first <;> cases second <;>
      simp [readRpc,guard,failure,Alternative.failure,h,readRelease] <;> grind

theorem history_rpc (target : Id) (req stored : Identity) (i a c : UInt64)
    (one two : Option History) (audit live : Bool) (encode : History → Option Bytes) (out : Bytes) :
    readRpc historicalFence (history target req stored i a c) one two audit live encode = some out ↔
      ∃ row x y, stored = req ∧ i ≤ a ∧ i ≤ c ∧
        row = ⟨"kasumi.initial-membership-history.v1",target,stored,i,a,c⟩ ∧
        one = some x ∧ two = some y ∧ audit ∧ encode row = some out ∧
        (x.identity = stored ∧ x.first = i ∧ a ≤ x.applied ∧ c ≤ x.committed) ∧
        (y.identity = stored ∧ y.first = i ∧ a ≤ y.applied ∧ c ≤ y.committed) ∧ live := by
  rw [read_rpc_exact]
  simp only [history_exact, history_recheck]
  grind

theorem start_rpc (target : Id) (node : UInt64) (id : Identity) (origin : String)
    (one two : Option Start) (audit live : Bool) (encode : Start → Option Bytes) (out : Bytes) :
    let row := start target node id origin
    readRpc (· == ·) (some row) one two audit live encode = some out ↔
      one = some row ∧ two = some row ∧ audit ∧ encode row = some out ∧ live := by
  simp only [read_rpc_exact, Option.some.injEq, beq_iff_eq]
  grind

theorem deletion_rpc (q : Query) (intent attempt : Id) (receipt : String)
    (binding : Option String) (physical : Option Cleanup) (owner : Option Drain)
    (m : Marked) (li : Option Bool) (sig : Bool) (vh : String → Bool)
    (one two : Option Deletion) (audit live : Bool) (encode : Deletion → Option Bytes) (out : Bytes) :
    let row := Deletion.mk q intent attempt receipt binding (progress owner physical)
    readRpc (· == ·) (deletion q intent attempt receipt binding physical owner m li sig vh)
      one two audit live encode = some out ↔
    (validQuery q ∧ evidence m li sig ∧ (m = .pending ∨ progress owner physical = .Deleted) ∧
      intent ≠ 0#128 ∧ attempt ≠ 0#128 ∧ vh receipt ∧
      binding.elim (!bindingRequired (progress owner physical)) vh) ∧
      one = some row ∧ two = some row ∧ audit ∧ encode row = some out ∧ live := by
  simp only [read_rpc_exact, deletion_exact, beq_iff_eq]
  grind

theorem refresh_receipt_exact (bytes : Nat) (root verifier : Bool) (requested observed hash : String)
    (catalog : Id) (other : Bool) (out : WriterReceipt) :
    refresh bytes root verifier requested observed hash catalog other = some out ↔
      bytes ≤ 4096 ∧ root ∧ verifier ∧ requested = observed ∧ other ∧
      out = ⟨hash,catalog,observed⟩ := by
  unfold refresh
  split <;> simp_all [and_assoc] <;> grind

theorem writer_lost_liveness_after_persistence (row : WriterReceipt) :
    afterWriterPersistence false row = .unknown ∧ afterWriterPersistence true row = .receipt row := by
  simp [afterWriterPersistence]

theorem runtime_failure_retains_audited_marker (marker : E) (audit : Bool) (enc : T → Option Bytes)
    (a b live : Bool) : execute (.error marker) audit enc a b live = .failure marker := rfl

theorem execute_ack_exact (row : T) (audit : Bool) (enc : T → Option Bytes) (a b live : Bool)
    (out : Bytes) : execute (Error := E) (.ok row) audit enc a b live = .reply out ↔
    audit ∧ enc row = some out ∧ a ∧ b ∧ live := by
  cases audit <;> cases h : enc row <;> cases a <;> cases b <;> cases live <;> simp [execute,h]

theorem execute_late_failure_is_unknown (row : T) (audit : Bool) (enc : T → Option Bytes)
    (a b live : Bool) : execute (Error := E) (.ok row) audit enc a b live = .unknown ↔
    audit = false ∨ enc row = none ∨ a = false ∨ b = false ∨ live = false := by
  cases audit <;> cases h : enc row <;> cases a <;> cases b <;> cases live <;> simp [execute,h]

end Kasumi.TargetApi
