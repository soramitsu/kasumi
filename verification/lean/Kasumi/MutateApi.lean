import Kasumi.MutateApiSource
import Kasumi.Atomic
import Kasumi.Batch
import Kasumi.Mutation
import Kasumi.Publication

namespace Kasumi.MutateApi

inductive Origin where
  | admission | frozen | authorization | replay | reservation | fresh | fault
  deriving DecidableEq, Repr

structure Command (Docs Receipt : Type) where
  previous : Docs
  revision : UInt64
  digest : String
  lookup : Option (Replay.Row Receipt String)
  denial : Option (Replay.Failure String)
  primary : Replay.Capacity
  fallback : Replay.Capacity
  changed : Atomic.Changes
  budgets : Atomic.Gates
  /-- Outcome of the complete private writer and validations. -/
  work : Atomic.Attempt Docs Receipt String

/-- The proposal future can outlive the caller. observed is solely a delivery
    input. All scheduled apply and publication steps still run in the model. -/
structure Handoff where
  installed : Bool
  ready : Bool
  confirmed : Bool
  post : Publication.Gate → Bool
  observed : Bool
  effectRelease : Bool
  adapterRelease : Bool

inductive OrderedState where | unavailable | frozen | active

inductive Prepared (Docs Receipt : Type) where
  | fault
  | frozen
  | candidate (origin : Origin) (docs : Docs) (receipt : Option Receipt)

def observation (c : Command Docs Receipt) (why : Origin) (error : Replay.Failure String) :
    Prepared Docs Receipt :=
  let o := Replay.Source.observe c.previous () () c.revision c.primary c.fallback
    (.error error : Replay.Outcome Receipt String)
  .candidate why o.documents o.outcome.toOption

def fresh (c : Command Docs Receipt) : Prepared Docs Receipt :=
  match Atomic.Source.fresh c.previous c.changed c.budgets c.work with
  | .fault _ => .fault
  | .observe _ reason =>
    let e := match reason with
      | .quotaExceeded => Replay.Failure.other "QuotaExceeded"
      | .auditUnavailable => .auditUnavailable
    observation c .reservation e
  | .candidate docs _ _ outcome => .candidate .fresh docs outcome.toOption

def prepare (c : Command Docs Receipt) : OrderedState → Prepared Docs Receipt
  | .unavailable => .fault
  | .frozen => .frozen
  | .active =>
    match Replay.Source.prepare c.previous () () c.revision c.primary c.fallback c.denial c.digest c.lookup with
    | .fresh => fresh c
    | .observation o =>
      .candidate (if c.denial.isSome then .authorization else .replay) o.documents o.outcome.toOption

structure Result (Docs Receipt : Type) where
  origin : Origin
  /-- The reader-visible documents after this ordered attempt. Physical disk
      outcome can be indeterminate following a failed publication callback. -/
  visible : Docs
  reply : Delivery Receipt

def publish (a : Adapter) (previous : Docs) (h : Handoff) :
    Prepared Docs Receipt → Result Docs Receipt
  | .fault => ⟨.fault, previous, .unconfirmed⟩
  | .frozen =>
    let route := if h.installed then Publication.Route.frozenInstalled else .frozenDirect
    let events := (Publication.Source.run route h.ready h.confirmed h.post).2
    let ok := events.contains (.confirmed .direct)
    ⟨.frozen, previous, if ok then Source.release a none h.observed h.effectRelease h.adapterRelease
                         else .unconfirmed⟩
  | .candidate why docs result =>
    let route := if h.installed then Publication.Route.singleInstalled else .singleDirect
    let events := (Publication.Source.run route h.ready h.confirmed h.post).2
    if .visible ∈ events then
      ⟨why, docs, Source.release a result h.observed h.effectRelease h.adapterRelease⟩
    else ⟨why, previous, .unconfirmed⟩

def invoke (a : Adapter) (e : Entry) (s : OrderedState) (c : Command Docs Receipt) (h : Handoff) :
    Result Docs Receipt :=
  if !Source.entersDatabase a e then ⟨.admission, c.previous, .rejection⟩
  else if !e.servicePreflight then
    ⟨.admission, c.previous, Source.release a none true true h.adapterRelease⟩
  else publish a c.previous h (prepare c s)

/-- The native prequote contributes to pre-dispatch rejection. MCP requires
    its own fence, then marks dispatch upon accepting a parsed mutation batch. -/
theorem before_dispatch (a : Adapter) (e : Entry) (s : OrderedState) (c : Command Docs Receipt)
    (h : Handoff) (refused : Source.entersDatabase a e = false) :
    invoke a e s c h = ⟨.admission, c.previous, .rejection⟩ := by simp [invoke, refused]

/-- Wait/decoder and network-release gates cannot change the documents selected
    by a completed attempt. This holds also when the client's wait expires. -/
theorem release_independent (a : Adapter) (e : Entry) (s : OrderedState) (c : Command Docs Receipt)
    (h : Handoff) (wait check wire : Bool) :
    (invoke a e s c {h with observed := wait, effectRelease := check, adapterRelease := wire}).visible =
      (invoke a e s c h).visible := by
  unfold invoke
  split
  · rfl
  · split
    · rfl
    · cases prepare c s with
      | fault | frozen => rfl
      | candidate origin docs value =>
        simp only [publish]
        split <;> split <;> rfl

def candidateRoute (h : Handoff) : Publication.Route :=
  if h.installed then .singleInstalled else .singleDirect

private theorem swapped (h : Handoff) (ready : h.ready = true) (accepted : h.confirmed = true)
    (after : Publication.Requirements h.post (candidateRoute h)) :
    .visible ∈ (Publication.Source.run (candidateRoute h) h.ready h.confirmed h.post).2 :=
  (Publication.visibility_iff ..).mpr ⟨ready, accepted, after⟩

/-- A published replay or authorization observation always keeps the previous
    documents; losing its response also keeps them. This includes replay of a
    successful receipt from an earlier request. -/
theorem observed_no_second_write (a : Adapter) (e : Entry) (c : Command Docs Receipt) (h : Handoff)
    (o : Replay.Prepared Receipt String Docs Unit Unit)
    (found : Replay.Source.prepare c.previous () () c.revision c.primary c.fallback
      c.denial c.digest c.lookup = .observation o) :
    (invoke a e .active c h).visible = c.previous := by
  have keep := (Replay.observation_effects _ _ _ _ _ _ _ _ _ _ found).1
  simp only [invoke]
  split
  · rfl
  · split
    · rfl
    · simp only [prepare, found, publish]; split <;> split <;> simp [keep]

/-- Complete, admitted fresh success with post-effect response loss. The
    prepared documents become visible and the caller receives UnknownOutcome. -/
theorem committed_but_unacknowledged (a : Adapter) (e : Entry) (c : Command Docs Receipt)
    (h : Handoff) (docs : Docs) (receipt : Receipt)
    (entered : Source.entersDatabase a e = true) (admit : e.servicePreflight = true)
    (authorized : c.denial = none) (absent : c.lookup = none)
    (prepared : Atomic.Source.fresh c.previous c.changed c.budgets c.work =
      .candidate docs c.changed .committed (.ok receipt))
    (ready : h.ready = true) (accepted : h.confirmed = true) (post : Publication.Requirements h.post (candidateRoute h))
    (lost : h.observed = false ∨ h.effectRelease = false ∨ h.adapterRelease = false) :
    c.work = .complete docs receipt ∧
    invoke a e .active c h = ⟨.fresh, docs, .unknown⟩ := by
  have all := Atomic.fresh_atomic c.previous c.changed c.budgets c.work
  rw [prepared] at all
  refine ⟨all.1, ?_⟩
  have visible := swapped h ready accepted post
  simp only [candidateRoute] at visible
  simp [invoke, entered, admit, prepare, Replay.Source.prepare, authorized, absent, fresh, prepared,
        publish, visible, Source.release, Except.toOption]
  rcases lost with lost | lost | lost <;> cases wait : h.observed <;> simp_all

/-- An ordered batch rejection leaves no visible writes regardless of publication
    or delivery failure. The native service can release the rejection directly;
    MCP can withhold its post-dispatch error envelope. -/
theorem rejected_retains_prior (a : Adapter) (e : Entry) (c : Command Docs Receipt) (h : Handoff)
    (docs : Docs) (ids : Atomic.Changes) (audit : Atomic.Audit) (err : Atomic.Rejection String)
    (authorized : c.denial = none) (absent : c.lookup = none)
    (prepared : Atomic.Source.fresh c.previous c.changed c.budgets c.work =
      .candidate docs ids audit (.error err)) :
    (invoke a e .active c h).visible = c.previous := by
  have all := Atomic.fresh_atomic c.previous c.changed c.budgets c.work
  rw [prepared] at all
  have keep : docs = c.previous := all.1
  simp only [invoke]
  split
  · rfl
  · split
    · rfl
    · simp only [prepare, Replay.Source.prepare, authorized, absent, fresh, prepared, publish]
      split <;> split <;> simp [keep]

/-- Projection of a successful single-target writer for connecting arbitrary
    document values with the publication and response theorems. Other admission,
    schema, uniqueness, merge and capacity checks must have succeeded. -/
def singleWrite (merge : Body → Body → Body) (archived : Bool) (mode : Mutation.Mode)
    (op : Mutation.Write Body) (expected : Mutation.Expected) (old : Option (Mutation.Document Body))
    (epoch revision : UInt64) : Atomic.Attempt (Option (Mutation.Document Body)) UInt64 String :=
  match Mutation.Source.execute merge archived mode op expected old epoch revision true with
  | .ok effects => .complete effects.slot revision
  | .error _ => .query old "document rejected"

theorem single_effect (merge : Body → Body → Body) (archived : Bool) (mode : Mutation.Mode)
    (op : Mutation.Write Body) (expected : Mutation.Expected) (old : Option (Mutation.Document Body))
    (epoch revision : UInt64) (effects : Mutation.Effect Body)
    (ok : archived = false ∧ Mutation.ModeAllows mode op expected ∧ Mutation.PreconditionHolds old expected ∧
      Mutation.Post merge op old epoch revision true effects) :
    singleWrite merge archived mode op expected old epoch revision = .complete effects.slot revision := by
  have step := (Mutation.execute_correct ..).mpr ok
  simp [singleWrite, step]

structure SingleInput (Body : Type) where
  validName : String → Bool
  snapshot : Batch.Snapshot
  time : UInt64
  reads : List Batch.Assertion
  merge : Body → Body → Body
  archived : Bool
  mode : Mutation.Mode
  op : Mutation.Write Body
  expected : Mutation.Expected
  epoch : UInt64

/-- Invoke the actual projected read gate before the per-target document
    writer. The surrounding input and output types project the one requested
    document and the receipt revision, respectively. -/
def evaluateOne (p : SingleInput Body) (old : Option (Mutation.Document Body)) (revision : UInt64) :
    Atomic.Attempt (Option (Mutation.Document Body)) UInt64 String :=
  if Batch.Source.validate p.validName p.snapshot p.time p.reads Batch.Source.ordinaryLimit then
    singleWrite p.merge p.archived p.mode p.op p.expected old p.epoch revision
  else .query old "read assertion rejected"

structure AdmittedFresh (g : Atomic.Gates) : Prop where
  granted : g.permit = .granted
  reserved : ∃ cap, g.reserve = some cap ∧ Replay.Source.fits cap = true
  began : g.beginAttempt = true
  accepted : ∃ cap, g.accepted = some cap ∧ Replay.Source.fits cap = true
  finished : g.finishAccepted = true

/-- A complete fresh writer installs its entire candidate after the ordered
    publication gates. Loss of the acknowledgement does not change the result
    visible to readers. This lemma applies to any projected receipt type. -/
theorem complete_api_result (a : Adapter) (e : Entry) (c : Command Docs Receipt) (h : Handoff)
    (docs : Docs) (receipt : Receipt)
    (entered : Source.entersDatabase a e = true) (admit : e.servicePreflight = true)
    (authorized : c.denial = none) (absent : c.lookup = none)
    (work : c.work = .complete docs receipt) (allowed : AdmittedFresh c.budgets)
    (ready : h.ready = true) (confirmed : h.confirmed = true)
    (post : Publication.Requirements h.post (candidateRoute h)) :
    invoke a e .active c h =
      ⟨.fresh, docs, if h.observed && h.effectRelease && h.adapterRelease then .receipt receipt else .unknown⟩ := by
  obtain ⟨reserved, reserveGate, reserveFits⟩ := allowed.reserved
  obtain ⟨accepted, acceptGate, acceptFits⟩ := allowed.accepted
  have picked := Atomic.complete_selection (Error := String) c.previous docs c.changed receipt
    c.budgets accepted acceptGate acceptFits allowed.finished
  have visible := swapped h ready confirmed post
  simp only [candidateRoute] at visible
  simp [invoke, entered, admit, prepare, Replay.Source.prepare, authorized, absent, fresh,
        Atomic.Source.fresh, allowed.granted, reserveGate, reserveFits, allowed.began, work, picked,
        publish, visible, Source.release, Except.toOption]
  cases h.observed <;> cases h.effectRelease <;> cases h.adapterRelease <;> simp

/-- Full one-target projection through either API. The output is computed from
    the original document, not from a supplied successful preparation. The
    snapshot and old slot denote projections of the same pre-write generation.
    JSON merge (when called), validation, lookup and proposal ownership remain
    abstract, as do the implementation of the device publisher and transport. -/
theorem single_api_result (a : Adapter) (e : Entry) (p : SingleInput Body)
    (c : Command (Option (Mutation.Document Body)) UInt64) (h : Handoff) (effects : Mutation.Effect Body)
    (entered : Source.entersDatabase a e = true) (admit : e.servicePreflight = true)
    (authorized : c.denial = none) (absent : c.lookup = none)
    (reads : p.reads.length ≤ 512 ∧ (p.reads.map Batch.address).Nodup ∧
      ∀ r ∈ p.reads, Batch.Holds p.validName p.snapshot p.time r)
    (write : p.archived = false ∧ Mutation.ModeAllows p.mode p.op p.expected ∧
      Mutation.PreconditionHolds c.previous p.expected ∧
      Mutation.Post p.merge p.op c.previous p.epoch c.revision true effects)
    (allowed : AdmittedFresh c.budgets)
    (ready : h.ready = true) (confirmed : h.confirmed = true)
    (post : Publication.Requirements h.post (candidateRoute h)) :
    invoke a e .active {c with work := evaluateOne p c.previous c.revision} h =
      ⟨.fresh, effects.slot,
        if h.observed && h.effectRelease && h.adapterRelease then .receipt c.revision else .unknown⟩ := by
  have readGate := (Batch.ordinary_read_gate ..).mpr reads
  have applyOne := single_effect _ _ _ _ _ _ _ _ _ write
  have work : evaluateOne p c.previous c.revision = .complete effects.slot c.revision := by
    simp [evaluateOne, readGate, applyOne]
  exact complete_api_result a e {c with work := evaluateOne p c.previous c.revision} h
    effects.slot c.revision entered admit authorized absent work allowed ready confirmed post


end Kasumi.MutateApi
