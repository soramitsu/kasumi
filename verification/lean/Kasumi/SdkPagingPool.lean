import Kasumi.SdkPaging

namespace Kasumi.SdkPaging.Pool

structure Handle (Core Row : Type) where
  installation : Nat
  member : UInt64
  page : Page Core Row
  deriving DecidableEq

structure Pool where
  installation : Nat
  members : List UInt64

/-- The credential and monotonic deadline identify a single pool invocation.
    These values appear in every dispatched attempt for that invocation. -/
structure Stamp (Core : Type) where
  member : UInt64
  token : Nat
  deadline : Nat
  prepared : Prepared Core
  deriving DecidableEq

inductive Result (T : Type) where
  | pending | error (e : Failure) | delivered (value : T)
  deriving DecidableEq

/-- Sent records SDK dispatch invocations. Wire transmission and peer receipt
    after a per-attempt timeout are external observations. -/
structure Trace (Core Row : Type) where
  sent : List (Stamp Core)
  outcome : Result (Handle Core Row)
  deriving DecidableEq

/-- External observations of one read attempt. A connection miss dispatches
    nothing. An attempt timeout may follow a dispatch. The deadline sample on
    a decoded success determines whether the pool can hand the reply back. -/
inductive Attempt (Core Row : Type) where
  | deadline | connecting | dispatchTimeout
  | dispatch (send : Stamp Core → Except Failure (Reply Row)) (inTime : Bool)

/-- Failure constructors classify the normalized status. Transport and decoder
    status codes in the four retry classes have explicit constructors. Other
    database errors carry their original application status. -/
def retry (e : Failure) : Bool := match e with
  | .unavailable | .deadline | .unknown | .cancelled => true
  | _ => false

private def sent (s : Stamp Core) (t : Trace Core Row) : Trace Core Row :=
  { t with sent := s :: t.sent }

def observe (installation : Nat) (s : Stamp Core) : List (Attempt Core Row) → Trace Core Row
  | [] => ⟨[],.pending⟩
  | .deadline::_ => ⟨[],.error .deadline⟩
  | .connecting::rest => observe installation s rest
  | .dispatchTimeout::rest => sent s (observe installation s rest)
  | .dispatch send inTime::rest =>
    sent s (match finish s.prepared.request s.prepared (send s) with
    | .error e => if retry e then observe installation s rest else ⟨[],.error e⟩
    | .ok page => if inTime then ⟨[],.delivered ⟨installation,s.member,page⟩⟩ else ⟨[],.error .deadline⟩)

theorem every_attempt_pinned (i : Nat) (s : Stamp Core) (obs : List (Attempt Core Row)) :
    ∀ v ∈ (observe i s obs).sent, v = s := by
  induction obs with
  | nil => simp [observe]
  | cons x rest ih =>
    cases x with
    | deadline => simp [observe]
    | connecting => exact ih
    | dispatchTimeout => simpa [observe,sent] using ih
    | dispatch send timely =>
      simp only [observe, sent]
      cases finish s.prepared.request s.prepared (send s) with
      | error e =>
        cases h : retry e <;> simp [h]
        exact ih
      | ok p => cases timely <;> simp

theorem delivered_owner (i : Nat) (s : Stamp Core) (obs : List (Attempt Core Row)) (p : Handle Core Row)
    (delivered : (observe i s obs).outcome = .delivered p) :
    p.installation = i ∧ p.member = s.member ∧ p.page.original = s.prepared.request ∧
      ∀ r ∈ s.prepared.expected, r = p.page.revision := by
  induction obs with
  | nil => cases delivered
  | cons x rest ih =>
    cases x with
    | deadline => cases delivered
    | connecting | dispatchTimeout => exact ih delivered
    | dispatch send timely =>
      simp only [observe,sent] at delivered
      cases h : finish s.prepared.request s.prepared (send s) with
      | error e =>
        cases h' : retry e <;> simp [h,h'] at delivered
        exact ih delivered
      | ok page =>
        cases timely <;> simp [h] at delivered
        subst p
        exact ⟨rfl,rfl,finish_preserves _ _ _ _ h⟩

structure Conditions where
  admitted : Option Failure
  encoded : Option Failure
  maxRows : Nat
  startedInTime : Bool
  credential : Except Failure Nat
  deadline : Nat

def resume (pool : Pool) (h : Handle Core Row) (f : Conditions) (obs : List (Attempt Core Row)) :
    Trace Core Row :=
  match f.admitted with
  | some e => ⟨[],.error e⟩
  | none => if pool.installation != h.installation then ⟨[],.error .wrongPool⟩
    else match h.page.cursor with
      | none => ⟨[],.error .missingCursor⟩
      | some cursor => match f.encoded with
        | some e => ⟨[],.error e⟩
        | none => if Source.continuationOver (pageSize h.page.original) f.maxRows then ⟨[],.error .budget⟩
          else if !f.startedInTime then ⟨[],.error .deadline⟩
          else match f.credential with
            | .error e => ⟨[],.error e⟩
            | .ok token => if h.member ∈ pool.members then
                observe pool.installation ⟨h.member,token,f.deadline,prepareNext h.page cursor⟩ obs
              else ⟨[],.error .authorization⟩

theorem foreign_pool (pool : Pool) (h : Handle Core Row) (f : Conditions) (obs : List (Attempt Core Row))
    (admitted : f.admitted = none) (different : pool.installation ≠ h.installation) :
    resume pool h f obs = ⟨[],.error .wrongPool⟩ := by simp [resume,admitted,different]

theorem no_pool_cursor (pool : Pool) (h : Handle Core Row) (f : Conditions) (obs : List (Attempt Core Row))
    (admitted : f.admitted = none) (bound : pool.installation = h.installation) (empty : h.page.cursor = none) :
    resume pool h f obs = ⟨[],.error .missingCursor⟩ := by simp [resume,admitted,bound,empty]

theorem resume_affinity (pool : Pool) (h : Handle Core Row) (f : Conditions) (obs : List (Attempt Core Row))
    (v : Stamp Core) (dispatched : v ∈ (resume pool h f obs).sent) :
    h.installation = pool.installation ∧ h.member ∈ pool.members ∧ v.member = h.member ∧ v.deadline = f.deadline ∧
    ∃ c, h.page.cursor = some c ∧ v.prepared = prepareNext h.page c ∧ f.credential = .ok v.token := by
  unfold resume at dispatched
  repeat' first | split at dispatched | contradiction
  all_goals first | simp at dispatched | skip
  have vEq := every_attempt_pinned _ _ _ _ dispatched
  subst v
  refine ⟨?_,by assumption,rfl,rfl,_,by assumption,rfl,by assumption⟩
  have eq : ¬ (pool.installation != h.installation) = true := by assumption
  exact (show pool.installation = h.installation by simpa using eq).symm

/-- A row returned from a continuation has the prepared cursor bound to the
    original query and the currently pinned page revision. -/
theorem resumed_page (pool : Pool) (h out : Handle Core Row) (f : Conditions) (obs : List (Attempt Core Row))
    (ok : (resume pool h f obs).outcome = .delivered out) :
    out.installation = h.installation ∧ out.member = h.member ∧ out.page.revision = h.page.revision ∧
      ∃ c, h.page.cursor = some c ∧ out.page.original = { h.page.original with cursor := some c } := by
  unfold resume at ok
  repeat' first | split at ok | contradiction
  have delivered := delivered_owner _ _ _ _ ok
  have bound : ¬ (pool.installation != h.installation) = true := by assumption
  exact ⟨delivered.1.trans (by simpa using bound), delivered.2.1, (delivered.2.2.2 _ rfl).symm,
    _, by assumption, delivered.2.2.1⟩

theorem late_reply (i : Nat) (s : Stamp Core) (send : Stamp Core → Except Failure (Reply Row))
    (p : Page Core Row) (more : List (Attempt Core Row)) (ok : finish s.prepared.request s.prepared (send s) = .ok p) :
    observe i s (.dispatch send false :: more) = ⟨[s],.error .deadline⟩ := by simp [observe, sent, ok]

/-- Fresh routed queries reject a separately supplied cursor after admission
    and before preparation or endpoint selection. The router can choose any
    installed member for this first call. -/
def begin (q : Request Core) (admit : Option Failure) (start : Request Core → Result (Handle Core Row)) :=
  match admit with
  | some e => Result.error e
  | none => if q.cursor.isSome then .error .initialCursor else start q

theorem begin_with_cursor (q : Request Core) (c : String) (r : Request Core → Result (Handle Core Row))
    (submitted : q.cursor = some c) : begin q none r = .error .initialCursor := by simp [begin,submitted]

end Kasumi.SdkPaging.Pool
