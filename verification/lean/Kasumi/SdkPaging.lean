import Kasumi.SdkPagingSource
import Kasumi.QueryApi
import Std

namespace Kasumi.SdkPaging

/-- Core denotes collection, filter, sort, select, grouping, aggregation definitions, search, paging,
    and allow_scan together. Cursor replacement copies these fields verbatim. -/
structure Request (Core : Type) where
  core : Core
  aggregates : Bool
  limit : Option Nat
  cursor : Option String
  deriving DecidableEq

structure Page (Core Row : Type) where
  original : Request Core
  revision : UInt64
  rows : List Row
  cursor : Option String
  deriving DecidableEq

inductive Failure where
  | aggregate | unavailable | unknown | cancelled | deadline | authorization | budget | malformed | changedRevision
  | wrongPool | missingCursor | initialCursor | database (status : String)
  deriving DecidableEq, Repr

/-- Input field parsing and allocation are effects. The SDK only tests the
    expected revision after validating the bounded first pass, and only
    releases rows after a second validated decode and deadline check. -/
structure Reply (Row : Type) where
  revision : Option UInt64
  rows : List Row
  cursor : Option String
  firstFailure : Option Failure := none
  secondFailure : Option Failure := none

structure Prepared (Core : Type) where
  request : Request Core
  expected : Option UInt64
  deriving DecidableEq

def decode (prepared : Prepared Core) (raw : Reply Row) : Except Failure (UInt64 × List Row × Option String) :=
  let revision := raw.revision.getD 0
  match raw.firstFailure with
  | some e => .error e
  | none => if Source.changed prepared.expected revision then .error .changedRevision
    else match raw.secondFailure with
      | some e => .error e
      | none => .ok (revision,raw.rows,raw.cursor)

theorem mismatch_rejected (q : Request Core) (r : UInt64) (raw : Reply Row)
    (first : raw.firstFailure = none) (changed : r ≠ raw.revision.getD 0) :
    decode ⟨q,some r⟩ raw = .error .changedRevision := by
  simp [decode, first, Source.changed, changed]

theorem decode_revision (task : Prepared Core) (raw : Reply Row) (r : UInt64) (rows : List Row)
    (c : Option String) (ok : decode task raw = .ok (r,rows,c)) :
    r = raw.revision.getD 0 ∧ rows = raw.rows ∧ c = raw.cursor ∧ ∀ expected ∈ task.expected, expected = r := by
  cases h1 : raw.firstFailure with
  | some e => simp [decode,h1] at ok
  | none =>
    cases changed : Source.changed task.expected (raw.revision.getD 0) with
    | true => simp [decode,h1,changed] at ok
    | false =>
      cases h2 : raw.secondFailure with
      | some e => simp [decode,h1,h2,changed] at ok
      | none =>
        simp [decode,h1,h2,changed] at ok
        obtain ⟨rfl,rfl,rfl⟩ := ok
        refine ⟨rfl,rfl,rfl,?_⟩
        intro e h
        rw [Option.mem_def] at h
        simpa [Source.changed,h] using changed

structure Call (Core Row : Type) where
  options : Option Failure := none
  admission : Option Failure := none
  encoding : Option Failure := none
  credential : Option Failure := none
  maxRows : Nat
  transport : Prepared Core → Except Failure (Reply Row)

def pageSize (r : Request Core) := r.limit.getD Source.defaultLimit
def resultLimit (r : Request Core) := if r.aggregates then r.limit else some (pageSize r)

def prepareNext (page : Page Core Row) (cursor : String) : Prepared Core :=
  ⟨{ page.original with cursor := some cursor }, some page.revision⟩

def finish (original : Request Core) (prepared : Prepared Core) (reply : Except Failure (Reply Row)) :
    Except Failure (Page Core Row) := do
  let raw ← reply
  let (r, rows, cursor) ← decode prepared raw
  return ⟨original,r,rows,cursor⟩

theorem finish_preserves (original : Request Core) (prep : Prepared Core) (reply : Except Failure (Reply Row))
    (out : Page Core Row) (ok : finish original prep reply = .ok out) :
    out.original = original ∧ ∀ r ∈ prep.expected, r = out.revision := by
  cases reply with
  | error e => contradiction
  | ok raw =>
    cases d : decode prep raw with
    | error e => simp [finish, d, bind, Except.bind] at ok
    | ok data =>
      rcases data with ⟨r,rows,c⟩
      simp [finish,d,bind,Except.bind,pure,Except.pure] at ok
      subst out
      exact ⟨rfl,(decode_revision _ _ _ _ _ d).2.2.2⟩

def first (q : Request Core) (call : Call Core Row) : Except Failure (Page Core Row) :=
  match call.credential <|> call.options <|> call.admission <|> call.encoding with
  | some e => .error e
  | none => if Source.firstOver (resultLimit q) call.maxRows then .error .budget
    else finish q ⟨q,none⟩ (call.transport ⟨q,none⟩)

def nextPage (p : Page Core Row) (call : Call Core Row) : Except Failure (Option (Page Core Row)) :=
  match p.cursor with
  | none => .ok none
  | some cursor =>
    match call.options <|> call.admission <|> call.encoding with
    | some e => .error e
    | none => if Source.continuationOver (pageSize p.original) call.maxRows then .error .budget
      else match call.credential with
        | some e => .error e
        | none => let task := prepareNext p cursor
                  (finish p.original task (call.transport task)).map some

theorem next_done (p : Page Core Row) (call : Call Core Row) :
    nextPage p call = .ok none ↔ p.cursor = none := by
  cases h : p.cursor with
  | none => simp [nextPage,h]
  | some c =>
    simp only [nextPage,h,Option.some_ne_none,iff_false]
    split <;> try (intro h; cases h)
    split <;> try (intro h; cases h)
    split <;> try (intro h; cases h)
    cases finish p.original (prepareNext p c) (call.transport (prepareNext p c)) <;> simp [Except.map]

theorem next_identity (p next : Page Core Row) (call : Call Core Row)
    (ok : nextPage p call = .ok (some next)) :
    next.original = p.original ∧ next.revision = p.revision ∧
    ∃ c, p.cursor = some c ∧ (prepareNext p c).request = { p.original with cursor := some c } := by
  unfold nextPage at ok
  split at ok
  · cases ok
  · rename_i c hc
    split at ok
    · contradiction
    · split at ok
      · contradiction
      · split at ok
        · contradiction
        · cases finished : finish p.original (prepareNext p c) (call.transport (prepareNext p c)) with
          | error e => simp [finished,Except.map] at ok
          | ok page =>
            simp [finished,Except.map] at ok
            subst next
            have h := finish_preserves _ _ _ _ finished
            exact ⟨h.1,(h.2 p.revision rfl).symm,c,hc,rfl⟩

theorem continuation_revision_error (p : Page Core Row) (c : String) (call : Call Core Row)
    (raw : Reply Row) (cursor : p.cursor = some c)
    (opts : call.options = none) (admit : call.admission = none) (encoded : call.encoding = none)
    (size : Source.continuationOver (pageSize p.original) call.maxRows = false)
    (auth : call.credential = none) (t : call.transport (prepareNext p c) = .ok raw)
    (checked_ : raw.firstFailure = none) (changed : p.revision ≠ raw.revision.getD 0) :
    nextPage p call = .error .changedRevision := by
  have mismatch := mismatch_rejected (prepareNext p c).request p.revision raw checked_ changed
  change decode (prepareNext p c) raw = .error .changedRevision at mismatch
  simp [nextPage,cursor,opts,admit,encoded,size,auth,t,finish,bind,Except.bind,mismatch,Except.map]

/-- A finite observation budget describes any prefix of the actual loop.
    Waiting exposes no successful partial result to the caller. -/
inductive Progress (Core Row : Type) where
  | pending (page : Page Core Row) (accumulated : List Row)
  | failed (cause : Failure)
  | returned (rows : List Row)
  deriving DecidableEq

def collect (p : Page Core Row) (acc : List Row) : List (Call Core Row) → Progress Core Row
  | [] => if p.cursor.isNone then .returned (acc ++ p.rows) else .pending p acc
  | call::rest => match nextPage p call with
    | .error e => .failed e
    | .ok none => .returned (acc ++ p.rows)
    | .ok (some next) => collect next (acc ++ p.rows) rest

def queryAll (q : Request Core) (firstCall : Call Core Row) (rest : List (Call Core Row)) : Progress Core Row :=
  if q.aggregates then .failed .aggregate else match first q firstCall with
  | .error e => .failed e
  | .ok p => collect p [] rest

/-- Independent description of a complete sequence of successful page
    observations. It ends exactly on a page with no continuation token. -/
inductive Complete : Page Core Row → List (Call Core Row) → List Row → Prop where
  | last (p : Page Core Row) (rest : List (Call Core Row)) (noCursor : p.cursor = none) :
      Complete p rest p.rows
  | more (p next : Page Core Row) (call : Call Core Row) (rest : List (Call Core Row)) (tail : List Row)
      (step : nextPage p call = .ok (some next)) (finished : Complete next rest tail) :
      Complete p (call :: rest) (p.rows ++ tail)

theorem completed_execution (p : Page Core Row) (acc : List Row) (calls : List (Call Core Row))
    (out : List Row) :
    collect p acc calls = .returned out ↔ ∃ rows, Complete p calls rows ∧ out = acc ++ rows := by
  constructor
  · induction calls generalizing p acc with
    | nil =>
      simp only [collect]
      split
      · intro result
        cases result
        exact ⟨p.rows,.last _ _ (by simpa using ‹p.cursor.isNone = true›),rfl⟩
      · intro result; cases result
    | cons call rest ih =>
      simp only [collect]
      cases h : nextPage p call with
      | error e => intro result; cases result
      | ok value =>
        cases value with
        | none =>
          intro result; cases result
          exact ⟨p.rows,.last _ _ ((next_done _ _).mp h),rfl⟩
        | some next =>
          intro result
          obtain ⟨xs,complete,same⟩ := ih _ _ result
          exact ⟨_,.more _ _ _ _ _ h complete, by simpa [List.append_assoc] using same⟩
  · rintro ⟨rows,complete,rfl⟩
    induction complete generalizing acc with
    | last p rest noCursor =>
      cases rest with
      | nil => simp [collect,noCursor]
      | cons call rest => simp [collect,(next_done p call).mpr noCursor]
    | more p next call rest tail step _ ih => simpa [collect,step,List.append_assoc] using ih (acc ++ p.rows)

theorem query_all_iff (q : Request Core) (initial : Call Core Row) (rest : List (Call Core Row))
    (out : List Row) : queryAll q initial rest = .returned out ↔
      q.aggregates = false ∧ ∃ p, first q initial = .ok p ∧ Complete p rest out := by
  cases ha : q.aggregates <;> cases hi : first q initial <;>
    simp [queryAll,ha,hi,completed_execution]

theorem aggregate_first (q : Request Core) (firstCall : Call Core Row) (rest : List (Call Core Row))
    (agg : q.aggregates = true) : queryAll q firstCall rest = .failed .aggregate := by simp [queryAll,agg]

theorem first_failure (q : Request Core) (firstCall : Call Core Row) (rest : List (Call Core Row))
    (rowMode : q.aggregates = false) (e : Failure) (failed : first q firstCall = .error e) :
    queryAll q firstCall rest = .failed e := by simp [queryAll,rowMode,failed]

theorem continuation_failure (p : Page Core Row) (call : Call Core Row) (rest : List (Call Core Row))
    (acc : List Row) (e : Failure) (failed : nextPage p call = .error e) :
    collect p acc (call::rest) = .failed e := by simp [collect,failed]

theorem still_waiting (p : Page Core Row) (acc : List Row) (c : String) (more : p.cursor = some c) :
    collect p acc [] = .pending p acc := by simp [collect,more]

/-- The SDK has no visited-cursor set. A peer that repeatedly returns the same
    admitted page keeps query_all unfinished for every finite observation
    horizon, even while the private accumulator grows. -/
theorem repeating_page_pending (p : Page Core Row) (call : Call Core Row)
    (again : nextPage p call = .ok (some p)) (n : Nat) (acc : List Row) :
    collect p acc (List.replicate n call) =
      .pending p (acc ++ (List.replicate n p.rows).flatten) := by
  induction n generalizing acc with
  | zero =>
    cases h : p.cursor with
    | none => have stop := (next_done p call).mpr h; rw [again] at stop; cases stop
    | some c => simp [collect,h]
  | succ n ih => simp [List.replicate_succ,collect,again,ih,List.append_assoc]

/-- Finite observations of copy_page on the remainder pinned in the selected
    generation. Physical hydration, release, cursor lookup and transport are
    outside the model. Each modeled copy runs the count/byte-bounded packer. -/
inductive PinnedCopies : Page Core (QueryApi.Source.Row Body) →
    List (Call Core (QueryApi.Source.Row Body)) → List (QueryApi.Source.Row Body) → Prop where
  | last (p : Page Core (QueryApi.Source.Row Body)) (rest : List (Call Core (QueryApi.Source.Row Body)))
      (end_ : p.cursor = none) : PinnedCopies p rest []
  | more (p q : Page Core (QueryApi.Source.Row Body)) (call : Call Core (QueryApi.Source.Row Body))
      (rest : List (Call Core (QueryApi.Source.Row Body))) (remaining tail : List (QueryApi.Source.Row Body))
      (bytes : QueryApi.Source.Row Body → Nat) (budget limit : Nat)
      (received : nextPage p call = .ok (some q))
      (packed : QueryApi.Source.query (fun _ _ => .missing) .all remaining bytes budget limit = some (q.rows,tail))
      (later : PinnedCopies q rest tail) : PinnedCopies p (call::rest) remaining

theorem pinned_complete {p : Page Core (QueryApi.Source.Row Body)} {rest remainder}
    (history : PinnedCopies p rest remainder) : Complete p rest (p.rows ++ remainder) := by
  induction history with
  | last p rest end_ => simpa using Complete.last p rest end_
  | more p q call rest remaining tail bytes budget limit received packed later ih =>
    have split_ := (QueryApi.query_result _ _ _ _ _ _ _ _ packed).1
    simp [QueryApi.Source.scan] at split_
    have allRows : remaining.filter (fun _ => true) = remaining := List.filter_eq_self.mpr (by simp)
    rw [allRows] at split_
    rw [← split_]
    exact .more _ _ _ _ _ received ih

/-- A first normal snapshot scan plus byte-bounded continuation copies through
    the final cursor delivers precisely the matching original rows, in order.
    The separate query_all_iff also covers arbitrarily long unfinished runs. -/
theorem query_all_matches_scan (q : Request Core) (initial : Call Core (QueryApi.Source.Row Body))
    (p : Page Core (QueryApi.Source.Row Body)) (rest : List (Call Core (QueryApi.Source.Row Body)))
    (pointer : Body → String → QueryApi.Field) (filter : QueryApi.Filter) (input remaining : List (QueryApi.Source.Row Body))
    (bytes : QueryApi.Source.Row Body → Nat) (budget limit : Nat) (ordinary : q.aggregates = false)
    (firstOk : first q initial = .ok p)
    (server : QueryApi.Source.query pointer filter input bytes budget limit = some (p.rows,remaining))
    (next : PinnedCopies p rest remaining) :
    queryAll q initial rest = .returned (input.filter fun r => QueryApi.Source.scan (pointer r.body) filter) := by
  apply (query_all_iff ..).mpr
  have exactRows := (QueryApi.query_result _ _ _ _ _ _ _ _ server).1
  exact ⟨ordinary,p,firstOk,exactRows ▸ pinned_complete next⟩

end Kasumi.SdkPaging
