import Kasumi.PrivateAdminApiExtracted
import Kasumi.GetTypes

namespace Kasumi.PrivateAdminApi.Retirement
abbrev Code := Kasumi.Get.Code

inductive Scope where
  | tenant (name : String) | control | journal
  deriving DecidableEq

structure Fence where
  /-- Canonical numeric suffix of a syntactically validated retirement ID. -/
  ordinal : Nat
  scope : Scope
  digest : String
  identity : String
  floor : Nat
  revision : Nat
  membership : Nat
  deriving DecidableEq

inductive Status where
  | fenced (fence : Fence)
  | completed (fence : Fence) (revision : Nat) (coverage : String)
  | aborted (fence : Fence) (revision : Nat)
  deriving DecidableEq

def Status.fence : Status → Fence
  | .fenced f | .completed f .. | .aborted f .. => f

structure History where
  fence : Option Fence
  completed : List (Fence × Nat × String)
  aborted : List (Fence × Nat)
  deriving DecidableEq

def status (s : History) (id : Nat) : Option Status :=
  ((s.fence.filter (·.ordinal == id)).map Status.fenced).orElse fun _ =>
  ((s.completed.find? (·.1.ordinal == id)).map fun (f,r,h) => .completed f r h).orElse fun _ =>
  (s.aborted.reverse.find? (·.1.ordinal == id)).map fun (f,r) => .aborted f r

def ordinal (s : History) : Nat :=
  ((s.fence.toList ++ s.completed.map Prod.fst ++ s.aborted.map Prod.fst).map Fence.ordinal).foldl max 0

def statusResponse (normal journal : History) (requested : Scope) (id : Nat) : Nat × Option Status :=
  let s := if requested == .journal then journal else normal
  (ordinal s, (status s id).filter (·.fence.scope == requested))

theorem status_belongs_to_requested_scope (normal journal : History) (requested : Scope) (id : Nat)
    (out : Status) (h : (statusResponse normal journal requested id).2 = some out) :
    out.fence.scope = requested := by
  simp [statusResponse,Option.filter_eq_some_iff] at h
  exact h.2

inductive Step where | beginNew | decide | replay (s : Status)
  deriving DecidableEq

def retireStep (digest : String) : Option Status → Except Code Step
  | none => .ok .beginNew
  | some s@(.completed f ..) => if f.digest == digest then .ok (.replay s) else .error .Conflict
  | some (.fenced f) => if f.digest == digest then .ok .decide else .error .Conflict
  | some (.aborted ..) => .error .Conflict

theorem completed_retire_replays_until_superseded (f : Fence) (r : Nat) (coverage : String) :
    retireStep f.digest (some (.completed f r coverage)) = .ok (.replay (.completed f r coverage)) ∧
    retireStep f.digest (some (.fenced f)) = .ok .decide ∧
    retireStep f.digest (some (.aborted f r)) = .error .Conflict := by simp [retireStep]

/-- Guards reached with a matching fence and a post-fence inventory observation.
The caller retries on moved writer enrollment or submission conflict. -/
inductive Decision where | submitCompletion | retry
  deriving DecidableEq

def decision (f : Fence) (complete : Bool) (epoch : Nat)
    (confirm observed : Option String) (hasRetiredRef : Bool) : Except Code Decision :=
  if !complete then .error .Unavailable
  else if epoch != f.membership then .error .Conflict
  else if confirm != observed then .ok .retry
  else if hasRetiredRef then .error .Conflict else .ok .submitCompletion

theorem submission_requires_complete_stable_unreferenced (f : Fence) (complete : Bool) (epoch : Nat)
    (confirm observed : Option String) (liveRef : Bool) :
    decision f complete epoch confirm observed liveRef = .ok .submitCompletion ↔
      complete ∧ epoch = f.membership ∧ confirm = observed ∧ liveRef = false := by
  unfold decision
  split <;> simp_all
  split <;> simp_all
  split <;> simp_all

def afterDecisionFailure (journal : Bool) (original : Code) : Bool :=
  original != .UnknownOutcome && (!journal || original == .Conflict)

theorem ambiguous_submissions_keep_fence (journal : Bool) : afterDecisionFailure journal .UnknownOutcome = false := by
  simp [afterDecisionFailure]

/-- After decoding and validation, scope routing, access, authorization, and
ordered commit. `validate` checks the cloned next history before publication.
An error never publishes this candidate. -/
def abort (s : History) (id : Nat) (digest : String) (revision : Nat)
    (validate : History → Except Code Unit) : Except Code History :=
  match status s id with
  | none => .error .NotFound
  | some (.completed ..) => .error .Conflict
  | some (.aborted f _) => if f.digest == digest then .ok s else .error .Conflict
  | some (.fenced f) =>
    if f.digest != digest then .error .Conflict
    else if revision ≤ f.revision then .error .InvalidArgument
    else
      let old := if s.aborted.length = maxAborts then s.aborted.tail else s.aborted
      let next := {s with fence := none, aborted := old ++ [(f,revision)]}
      match validate next with
      | .error err => .error err
      | .ok () => .ok next

theorem abort_replays_retained_decision (s : History) (f : Fence) (old r : Nat)
    (check : History → Except Code Unit) (h : status s f.ordinal = some (.aborted f old)) :
    abort s f.ordinal f.digest r check = .ok s := by simp [abort,h]

theorem abort_commits_exactly_one_newest_record (s : History) (f : Fence) (r : Nat)
    (check : History → Except Code Unit) (out : History)
    (live : status s f.ordinal = some (.fenced f)) (ok : abort s f.ordinal f.digest r check = .ok out) :
    f.revision < r ∧ out.fence = none ∧ out.completed = s.completed ∧
    out.aborted = (if s.aborted.length = maxAborts then s.aborted.tail else s.aborted) ++ [(f,r)] ∧
    check out = .ok () := by
  simp [abort,live] at ok
  split at ok <;> simp_all
  split at ok <;> simp_all

  subst out
  simp

theorem abort_ring_remains_bounded (s : History) (f : Fence) (r : Nat)
    (check : History → Except Code Unit) (out : History)
    (live : status s f.ordinal = some (.fenced f)) (ok : abort s f.ordinal f.digest r check = .ok out)
    (bound : s.aborted.length ≤ maxAborts) : out.aborted.length ≤ maxAborts := by
  obtain ⟨_,_,_,h,_⟩ := abort_commits_exactly_one_newest_record s f r check out live ok
  rw [h]
  split <;> simp [List.length_tail] <;> unfold maxAborts at * <;> omega

def abortReply : Option Status → Except Code Status
  | none => .error .UnknownOutcome
  | some observed => .ok observed

theorem committed_abort_and_ordinary_status_distinguish_absence (normal journal : History)
    (q : Scope) (id : Nat) (missing : (statusResponse normal journal q id).2 = none) :
    abortReply (statusResponse normal journal q id).2 = .error .UnknownOutcome ∧
    (statusResponse normal journal q id).2 = none := by simp [missing,abortReply]

/-- Ordered begin, after validating the command and hashing its request. The
preflight checks the encoded fence and trials both terminal operations at
u64::MAX on copies. The passed fence contains the proposed revision. -/
def beginFresh (s : History) (f : Fence) (preflight : History → Except Code Unit) :
    Except Code History :=
  let floor := ((s.completed.find? (·.1.identity == f.identity)).map (·.1.floor)).getD 0
  if ordinal s = 2^64 - 1 || ordinal s + 1 != f.ordinal then .error .Conflict
  else if s.fence.isSome || f.floor ≤ floor then .error .Conflict
  else if floor = 0 ∧ s.completed.length ≥ maxIdentities then .error .QuotaExceeded
  else if f.revision = 0 then .error .InvalidArgument
  else
    let next := {s with fence := some f}
    match preflight next with | .error e => .error e | .ok () => .ok next

theorem fresh_admitted_fence_excludes_other_fences (s : History) (f : Fence)
    (preflight : History → Except Code Unit) (out : History)
    (ok : beginFresh s f preflight = .ok out) :
    s.fence = none ∧ f.ordinal = ordinal s + 1 ∧ 0 < f.revision ∧
    out = {s with fence := some f} ∧ preflight out = .ok () := by
  unfold beginFresh at ok
  dsimp only at ok
  repeat first | split at ok <;> simp_all
  grind

theorem newly_aborted_status_is_immediately_visible (s : History) (f : Fence) (r : Nat)
    (check : History → Except Code Unit) (out : History)
    (live : status s f.ordinal = some (.fenced f))
    (uniqueId : s.completed.find? (·.1.ordinal == f.ordinal) = none)
    (ok : abort s f.ordinal f.digest r check = .ok out) :
    status out f.ordinal = some (.aborted f r) ∧ abort out f.ordinal f.digest r check = .ok out := by
  obtain ⟨_,cleared,completed,aborted,_⟩ := abort_commits_exactly_one_newest_record s f r check out live ok
  have h : status out f.ordinal = some (.aborted f r) := by
    simp [status,cleared,completed,uniqueId,aborted]
  exact ⟨h,abort_replays_retained_decision out f r r check h⟩

end Kasumi.PrivateAdminApi.Retirement
