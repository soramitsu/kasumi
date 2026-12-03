import Kasumi.SnapshotApiExtracted
import Std

/-! # Native snapshot lease acquisition, release and paging

The table is a key/value projection of LeaseManager.entries under its mutex.
List order is immaterial here. Roots own the pinned generation and memory
reservations. Numeric times are nanoseconds; TTL input is milliseconds.
`nowAt` supplies the individual clock samples used while pruning. Effects
outside the mutex (authorization, barriers, durable auditing, transport
release and cancellation) need not all succeed after a table update.
-/
namespace Kasumi.SnapshotApi

abbrev Table := List Lease

def lookup (t : Table) (id : String) := t.find? (fun l => l.header.id == id)
def remove (t : Table) (id : String) := t.filter (fun l => l.header.id != id)
def put (t : Table) (l : Lease) := l :: remove t l.header.id

def prune (t : Table) (s : Current) (nowAt : Lease → Nat) :=
  t.filter (fun l => live l (nowAt l) && l.term == s.term)

/-- `usize::saturating_add` is applied at each nonnegative addend. The
saturated result equals the minimum of the full sum and the machine maximum. -/
def retainedBytes (usizeMax bytes : Nat) (t : Table) : Nat :=
  t.foldl (fun acc l => min usizeMax (min usizeMax (acc + l.bytes) + handleBytes))
    (min usizeMax (bytes + handleBytes))

def capture (s : Current) (id principal : String) (ttl now metadata : Nat) : Lease :=
  ⟨⟨id, s.revision, s.incarnation, s.policy, s.schema, ttl⟩, principal,
   s.term, s.strict, s.generation, false, now, metadata⟩

structure OpenEffects where
  /-- Generation lookup and discovery authorization under the table lock. -/
  authorize : Except Code Unit
  metadata : Except Code Nat
  /-- Retained selection pin credits, root/handle reservations, final
  credential liveness and cancellation check, in Rust order. -/
  admit : Except Code Unit
  nowAt : Lease → Nat
  createdNs : Nat
  usizeMax : Nat

def openRoot (t : Table) (s : Current) (id principal : String) (ttl : Nat)
    (io : OpenEffects) : Table × Except Code Header :=
  match io.authorize with
  | .error e => (t,.error e)
  | .ok () =>
    if ttl == 0 || ttl > s.maxTtlMs then (t,.error .InvalidArgument) else
    let kept := prune t s io.nowAt
    match io.metadata with
    | .error e => (kept,.error e)
    | .ok bytes =>
      if retainedBytes io.usizeMax bytes kept > s.budget || kept.length ≥ s.maxLeases then
        (kept,.error .ResourceExhausted)
      else match io.admit with
        | .error e => (kept,.error e)
        | .ok () =>
          let l := capture s id principal ttl io.createdNs bytes
          (put kept l,.ok l.header)

def closeRoot (t : Table) (principal id : String) : Table × Except Code Unit :=
  if (lookup t id).any (fun l => l.principal != principal) then (t,.error .Forbidden)
  else (remove t id,.ok ())

def checked (t : Table) (s : Current) (id principal : String) (nowNs : Nat)
    (discovery : Except Code Unit) : Except Code Lease :=
  match discovery with
  | .error e => .error e
  | .ok () =>
    match lookup t id with
    | none => .error .CursorExpired
    | some l => if inScope l principal nowNs s then .ok l else .error .CursorExpired

theorem ttl_rejected_before_pruning (t : Table) (s : Current) (id p : String) (ttl : Nat)
    (io : OpenEffects) (ok : io.authorize = .ok ()) (invalid : ttl = 0 ∨ s.maxTtlMs < ttl) :
    openRoot t s id p ttl io = (t,.error .InvalidArgument) := by
  rcases invalid with h | h <;> simp [openRoot, ok, h]

theorem open_capacity_refusal (t : Table) (s : Current) (id p : String) (ttl bytes : Nat)
    (io : OpenEffects) (ok : io.authorize = .ok ()) (positive : ttl ≠ 0) (valid : ttl ≤ s.maxTtlMs)
    (metadataOK : io.metadata = .ok bytes)
    (full : retainedBytes io.usizeMax bytes (prune t s io.nowAt) > s.budget ∨
            (prune t s io.nowAt).length ≥ s.maxLeases) :
    openRoot t s id p ttl io = (prune t s io.nowAt,.error .ResourceExhausted) := by
  rcases full with h | h <;> simp [openRoot, ok, positive, Nat.not_lt_of_ge valid, metadataOK, h]

theorem open_exact (t : Table) (s : Current) (id p : String) (ttl bytes : Nat)
    (io : OpenEffects) (ok : io.authorize = .ok ()) (positive : ttl ≠ 0) (valid : ttl ≤ s.maxTtlMs)
    (metadataOK : io.metadata = .ok bytes) (fits : retainedBytes io.usizeMax bytes (prune t s io.nowAt) ≤ s.budget)
    (room : (prune t s io.nowAt).length < s.maxLeases) (admit : io.admit = .ok ()) :
    openRoot t s id p ttl io =
      (put (prune t s io.nowAt) (capture s id p ttl io.createdNs bytes),
       .ok ⟨id,s.revision,s.incarnation,s.policy,s.schema,ttl⟩) := by
  simp [openRoot, ok, positive, Nat.not_lt_of_ge valid, metadataOK, Nat.not_lt_of_ge fits, Nat.not_le_of_gt room, admit, capture]

theorem captured_lookup (t : Table) (s : Current) (id p : String) (ttl bytes now : Nat) :
    lookup (put t (capture s id p ttl now bytes)) id = some (capture s id p ttl now bytes) := by
  simp [lookup, put, capture]

theorem close_foreign (t : Table) (id p : String) (l : Lease) (found : lookup t id = some l)
    (foreign : l.principal ≠ p) : closeRoot t p id = (t,.error .Forbidden) := by
  simp [closeRoot, found, foreign]

theorem close_own (t : Table) (id p : String) (l : Lease) (found : lookup t id = some l)
    (own : l.principal = p) : closeRoot t p id = (remove t id,.ok ()) := by
  simp [closeRoot, found, own]

theorem removed_missing (t : Table) (id : String) : lookup (remove t id) id = none := by
  simp [lookup, remove, List.find?_eq_none]

theorem close_idempotent (t : Table) (id p : String) :
    closeRoot (remove t id) p id = (remove t id,.ok ()) := by
  unfold closeRoot
  rw [removed_missing]
  simp [remove, List.filter_filter]

theorem stale_or_foreign_lease (t : Table) (s : Current) (id p : String) (now : Nat) (l : Lease)
    (found : lookup t id = some l) :
    checked t s id p now (.ok ()) = .ok l ↔
    l.expired = false ∧ now - l.createdNs < l.header.ttlMs * 1000000 ∧ l.principal = p ∧
      l.term = s.term ∧ l.header.incarnation = s.incarnation ∧ l.header.policy = s.policy ∧
      l.header.schema = s.schema := by
  simp [checked, found, inScope, live, and_assoc]

theorem expired_error (t : Table) (s : Current) (id p : String) (now : Nat) :
    checked t s id p now (.ok ()) = .error .CursorExpired ↔
    ∀ l, lookup t id = some l → inScope l p now s = false := by
  cases h : lookup t id <;> simp [checked, h]

/-- An API-level fence can withhold an already completed state effect. -/
def released (step : Table × Except Code α) (fence : α → Except Code Unit) : Table × Except Code α :=
  (step.1, step.2.bind (fun out => (fence out).map (fun _ => out)))

theorem failed_ack_keeps_effect (t : Table) (v : α) (f : α → Except Code Unit) (code : Code)
    (h : f v = .error code) : released (t,.ok v) f = (t,.error code) := by
  simp [released, Except.bind, h, Except.map]

/-- Best-effort discard after an open-worker or discovery-release failure.
`workerRan` says the cleanup worker reached LeaseManager.close on this
table. A timed-out work item can still execute after the caller returns. -/
def discard (t : Table) (workerRan : Bool) (p id : String) :=
  if workerRan then (closeRoot t p id).1 else t

def completeOpen (step : Table × Except Code Header) (principal allocatedId : String)
    (cleanupRan : Bool) (releaseDiscovery checkLease nativeFence : Header → Except Code Unit) :
    Table × Except Code Header :=
  match step.2 with
  | .error err => (discard step.1 cleanupRan principal allocatedId,.error err)
  | .ok header =>
    match releaseDiscovery header with
    | .error err => (discard step.1 cleanupRan principal header.id,.error err)
    | .ok () => released (step.1,.ok header) (fun h => (checkLease h).bind (fun _ => nativeFence h))

theorem failed_discovery_discards_captured (t : Table) (s : Current) (p id : String)
    (ttl bytes time : Nat) (release check fence : Header → Except Code Unit) (err : Code)
    (h : release (capture s id p ttl time bytes).header = .error err) :
    let l := capture s id p ttl time bytes
    let done_ := completeOpen (put t l,.ok l.header) p id true release check fence
    lookup done_.1 id = none ∧ done_.2 = .error err := by
  simp only [capture] at h
  simp [completeOpen, discard, closeRoot, capture, h, put, lookup, remove, List.find?_eq_none]

theorem close_ack_fenced (t : Table) (id p : String) (l : Lease) (err : Code)
    (found : lookup t id = some l) (own : l.principal = p) :
    released (closeRoot t p id) (fun _ => .error err) = (remove t id,.error err) := by
  rw [close_own t id p l found own]
  rfl

/-- The scan evaluator sets its continuation to the last emitted ID after an
additional result or a page-size truncation. A first document that cannot
fit is rejected earlier; memory/encoding checks can also reject the page. -/
def scanCursor (docs : List String) (selectedMore truncated : Bool) : Option String :=
  if selectedMore || truncated then docs.getLast? else none

theorem cursor_is_last (docs : List String) (selectedMore truncated : Bool) (id : String) :
    scanCursor docs selectedMore truncated = some id ↔
      (selectedMore = true ∨ truncated = true) ∧ docs.getLast? = some id := by
  cases selectedMore <;> cases truncated <;> simp [scanCursor]

/-- A read or scan first binds the native response fence to the lease. Only
after a successful bind and argument decode can page-specific checks run. -/
def pointArgs (keys : List (String × String)) : Bool :=
  !keys.isEmpty && keys.length ≤ maxPoints &&
    keys.all (fun (collection,id) => Kasumi.Get.validName collection && Kasumi.Get.validName id) &&
    decide keys.Nodup

def scanArgs (selectedId suppliedId collection : String) (afterId : Option String)
    (count maxPage : Nat) : Bool :=
  selectedId == suppliedId && Kasumi.Get.validName collection && afterId.all Kasumi.Get.validName &&
    0 < count && count ≤ min maxPage maxScan

def page (t : Table) (s : Current) (id p : String) (nowNs : Nat)
    (discovery : Except Code Unit) (args : Bool) (work : Nat → Except Code α) : Except Code α :=
  match checked t s id p nowNs discovery with
  | .error e => .error e
  | .ok l => if args then work l.generation else .error .InvalidArgument

theorem page_expired_before_validation (t : Table) (s : Current) (id p : String) (now : Nat)
    (args : Bool) (work : Nat → Except Code α) (missing : lookup t id = none) :
    page t s id p now (.ok ()) args work = .error .CursorExpired := by simp [page, checked, missing]

/-- Each valid page uses the captured generation even if later document writes
advance the current revision without changing scope or epochs. -/
theorem page_from_pinned_generation (t : Table) (s : Current) (id p : String) (now : Nat)
    (l : Lease) (work : Nat → Except Code α) (found : lookup t id = some l)
    (scope : inScope l p now s = true) :
    page t s id p now (.ok ()) true work = work l.generation := by simp [page, checked, found, scope]

theorem duplicate_points_rejected (keys : List (String × String)) (dup : ¬keys.Nodup) :
    pointArgs keys = false := by simp [pointArgs, dup]

theorem scan_bound (id supplied col : String) (afterId : Option String) (count maxPage : Nat) :
    scanArgs id supplied col afterId count maxPage = true →
    id = supplied ∧ 0 < count ∧ count ≤ maxPage ∧ count ≤ 1000 := by
  simp [scanArgs, maxScan, Nat.le_min, and_assoc]
  grind

end Kasumi.SnapshotApi
