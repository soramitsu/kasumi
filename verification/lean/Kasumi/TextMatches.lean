import Kasumi.GetExtracted
import Kasumi.TextMatchesSource
import Kasumi.TextMatchesTerms

/-! The score collector starts after Tantivy builds its weight. It observes the
scorer's current document and score in segment and shard traversal order.
The result is a finite map represented by a list of distinct ID/score pairs.
Only membership and lookup describe the Rust BTreeMap, not list order. -/
namespace Kasumi.TextMatches

inductive Failure where
  | cancelled | storeRead | invalidId | invalidVersion | duplicateIdentity
  | candidateBudget | expansionBudget | duplicateDocument | callback (code : Get.Code)
  deriving DecidableEq

def Failure.code : Failure → Get.Code
  | .cancelled | .candidateBudget | .expansionBudget => .ResourceExhausted
  | .callback code => code
  | _ => .Unavailable

/-- The option on each value is the result of Tantivy's as_str/as_u64
conversion. Both vectors preserve all values for the designated field. -/
structure Stored where
  ids : List (Option String)
  versions : List (Option UInt64)

def decode (record : Stored) : Except Failure (String × UInt64) :=
  match record.ids with
  | some id :: moreIds =>
    if Get.validName id then
      match record.versions with
      | some version :: moreVersions =>
        if !moreIds.isEmpty || !moreVersions.isEmpty then .error .duplicateIdentity
        else .ok (id, version)
      | _ => .error .invalidVersion
    else .error .invalidId
  | _ => .error .invalidId

theorem decode_iff (record : Stored) (id : String) (version : UInt64) :
    decode record = .ok (id, version) ↔
      record.ids = [some id] ∧ Get.validName id = true ∧ record.versions = [some version] := by
  rcases record with ⟨ids, versions⟩
  cases ids with
  | nil => simp [decode]
  | cons field more =>
    cases field with
    | none => simp [decode]
    | some key =>
      cases valid : Get.validName key
      · simp [decode, valid]
        grind
      cases versions with
      | nil => simp [decode, valid]
      | cons v vs =>
        cases v with
        | none => simp [decode, valid]
        | some n =>
          cases more <;> cases vs <;> simp [decode, valid] <;> grind

abbrev Hit (Score : Type) := String × Score

structure Row (Score : Type) where
  cancelled : Bool
  deleted : Bool
  record : Option Stored
  score : Score

inductive Event (Score : Type) where
  | skip | admit (hit : Hit Score) | halt (failure : Failure)

abbrev Current := String → UInt64 → Except Get.Code Bool

def observe (current : Current) (row : Row Score) : Event Score :=
  if row.cancelled then .halt .cancelled
  else if row.deleted then .skip
  else match row.record with
  | none => .halt .storeRead
  | some record =>
    match decode record with
    | .error e => .halt e
    | .ok (id,version) =>
      match current id version with
      | .error code => .halt (.callback code)
      | .ok false => .skip
      | .ok true => .admit (id,row.score)

theorem observe_iff (current : Current) (row : Row Score) (id : String) (score : Score) :
    observe current row = .admit (id,score) ↔
      row.cancelled = false ∧ row.deleted = false ∧ score = row.score ∧
        ∃ record version, row.record = some record ∧ record.ids = [some id] ∧
          Get.validName id = true ∧ record.versions = [some version] ∧ current id version = .ok true := by
  cases stop : row.cancelled with
  | true => simp [observe,stop]
  | false =>
    cases dead : row.deleted with
    | true => simp [observe,stop,dead]
    | false =>
      cases stored : row.record with
      | none => simp [observe,stop,dead,stored]
      | some record =>
        cases read : decode record with
        | error e =>
          have invalid : ∀ n, ¬ (record.ids = [some id] ∧ Get.validName id = true ∧
              record.versions = [some n]) := by
            intro n h
            have good := (decode_iff record id n).2 h
            simp [read] at good
          simp [observe,stop,dead,stored,read]
          grind
        | ok pair =>
          rcases pair with ⟨key,n⟩
          obtain ⟨ids,valid,versions⟩ := (decode_iff record key n).1 read
          cases active : current key n with
          | error e => simp [observe,stop,dead,stored,read,active,ids,versions]; grind
          | ok b => cases b <;> simp [observe,stop,dead,stored,read,active,ids,versions] <;> grind

/-- Insertion on duplicate mutates Rust's private map, then exits with an
error. The outer function exposes a map only on success. -/
def collect (cap : Nat) (seen : List (Hit Score)) : List (Event Score) → Except Failure (List (Hit Score))
  | [] => .ok seen
  | .skip :: rest => collect cap seen rest
  | .halt e :: _ => .error e
  | .admit hit :: rest =>
    if Source.full seen.length cap then .error .candidateBudget
    else if hit.1 ∈ seen.map Prod.fst then .error .duplicateDocument
    else collect cap (seen ++ [hit]) rest

def admitted : List (Event Score) → List (Hit Score)
  | [] => []
  | .admit hit :: rest => hit :: admitted rest
  | _ :: rest => admitted rest

def readable : List (Event Score) → Prop
  | [] => True
  | .halt _ :: _ => False
  | _ :: rest => readable rest

def well (cap : Nat) (rows : List (Hit Score)) : Prop :=
  rows.length ≤ cap ∧ (rows.map Prod.fst).Nodup

private theorem well_start (cap : Nat) (xs ys : List (Hit Score)) :
    well cap (xs ++ ys) → well cap xs := by
  rintro ⟨h,d⟩
  simp only [List.length_append] at h
  rw [List.map_append,List.nodup_append] at d
  exact ⟨by omega,d.1⟩

private theorem well_add (cap : Nat) (xs : List (Hit Score)) (h : well cap xs) (x : Hit Score) :
    well cap (xs ++ [x]) ↔ xs.length < cap ∧ x.1 ∉ xs.map Prod.fst := by
  simp [well,List.nodup_append,h.2]
  grind

/-- The collector succeeds exactly when all inspected rows are readable, all
admitted IDs are distinct across shards, and their total fits the cap. -/
theorem collect_exact (cap : Nat) (seen : List (Hit Score)) (events : List (Event Score))
    (out : List (Hit Score)) (start : well cap seen) :
    collect cap seen events = .ok out ↔
      readable events ∧ well cap (seen ++ admitted events) ∧ out = seen ++ admitted events := by
  induction events generalizing seen with
  | nil => simp [collect,admitted,readable,start,eq_comm]
  | cons e rest ih =>
    cases e with
    | skip => simpa only [collect,admitted,readable] using ih seen start
    | halt err => simp [collect,readable]
    | admit hit =>
      simp only [collect,admitted,readable]
      have group : (seen ++ [hit]) ++ admitted rest = seen ++ hit :: admitted rest := by simp
      rw [← group]
      by_cases fits : well cap (seen ++ [hit])
      · obtain ⟨space,fresh⟩ := (well_add cap seen start hit).1 fits
        simpa [Source.full, Nat.not_le_of_lt space,fresh] using ih (seen ++ [hit]) fits
      · have impossible : ¬ well cap ((seen ++ [hit]) ++ admitted rest) :=
          fun valid => fits (well_start cap (seen ++ [hit]) (admitted rest) valid)
        simp only [impossible, false_and, and_false, iff_false]
        by_cases atCap : cap ≤ seen.length
        · simp [Source.full,atCap]
        · have duplicate : hit.1 ∈ seen.map Prod.fst := by
            apply Classical.byContradiction
            intro unique
            exact fits ((well_add cap seen start hit).2 ⟨by omega, unique⟩)
          simp [Source.full,atCap,duplicate]

theorem map_exact (cap : Nat) (events : List (Event Score)) (out : List (Hit Score)) :
    collect cap [] events = .ok out ↔
      readable events ∧ (admitted events).length ≤ cap ∧
      ((admitted events).map Prod.fst).Nodup ∧ out = admitted events := by
  have result := collect_exact cap ([] : List (Hit _)) events out (by simp [well])
  simpa [well,and_assoc] using result

theorem after_prefix (cap : Nat) (pre rest : List (Event Score)) (seen out : List (Hit Score))
    (ok : collect cap seen pre = .ok out) :
    collect cap seen (pre ++ rest) = collect cap out rest := by
  induction pre generalizing seen with
  | nil => simp [collect] at ok; subst out; rfl
  | cons e pre ih =>
    cases e with
    | skip => exact ih seen ok
    | halt err => simp [collect] at ok
    | admit hit =>
      simp only [collect] at ok
      split at ok <;> try contradiction
      split at ok <;> try contradiction
      rename_i below fresh
      simpa [collect,below,fresh] using ih (seen ++ [hit]) ok

/-- The next eligible row at the cap returns RESOURCE_EXHAUSTED even when its
ID repeats. Below the cap, an existing ID returns UNAVAILABLE. -/
theorem first_failure (cap : Nat) (pre rest : List (Event Score)) (out : List (Hit Score))
    (ok : collect cap [] pre = .ok out) (hit : Hit Score) :
    (cap ≤ out.length →
      collect cap [] (pre ++ .admit hit :: rest) = .error .candidateBudget) ∧
    (out.length < cap → hit.1 ∈ out.map Prod.fst →
      collect cap [] (pre ++ .admit hit :: rest) = .error .duplicateDocument) ∧
    (∀ e, collect cap [] (pre ++ .halt e :: rest) = .error e) := by
  refine ⟨?_,?_,fun e => after_prefix cap pre _ [] out ok⟩
  · intro full
    rw [after_prefix cap pre _ [] out ok]
    simp [collect,Source.full,full]
  · intro space dup
    rw [after_prefix cap pre _ [] out ok]
    simp [collect,Source.full,Nat.not_le_of_lt space,dup]

/-- A boundary failure (opening a shard, weight, segment or scorer) is placed
at the point it happens in traversal order. It cannot mask an earlier cap or
duplicate-ID rejection. The score can be instantiated with raw f32 bits. -/
inductive Step (Score : Type) where
  | fault (why : Failure) | row (value : Row Score)

def emit (current : Current) : Step Score → Event Score
  | .fault why => .halt why
  | .row value => observe current value

def scores (cap : Nat) (current : Current) (trace : List (Step Score)) :=
  collect cap [] (trace.map (emit current))

private theorem mem_admitted (hit : Hit Score) (events : List (Event Score)) :
    hit ∈ admitted events ↔ .admit hit ∈ events := by
  induction events with
  | nil => simp [admitted]
  | cons e es ih => cases e <;> simp [admitted,ih]

private theorem lookup_iff_mem (out : List (Hit Score)) (id : String) (score : Score)
    (unique : (out.map Prod.fst).Nodup) :
    out.lookup id = some score ↔ (id,score) ∈ out := by
  induction out with
  | nil => simp
  | cons h tail ih =>
    rcases h with ⟨key,val⟩
    simp only [List.map_cons,List.nodup_cons] at unique
    by_cases same : id = key
    · subst key
      have absent : (id,score) ∉ tail := fun mem =>
        unique.1 (List.mem_map.mpr ⟨(id,score),mem,rfl⟩)
      simp [absent,eq_comm]
    · have unequal : (id == key) = false := beq_eq_false_iff_ne.mpr same
      simpa [List.lookup_cons,same,unequal] using ih unique.2

/-- Successful lookup returns exactly the score produced by a non-deleted
scorer document whose stored, well-formed version is admitted by the selected
generation. This also excludes IDs with no qualifying scorer document. -/
theorem lookup_exact (cap : Nat) (current : Current) (trace : List (Step Score))
    (out : List (Hit Score)) (ok : scores cap current trace = .ok out) (id : String) (score : Score) :
    out.lookup id = some score ↔ ∃ row, .row row ∈ trace ∧ row.cancelled = false ∧
      row.deleted = false ∧ score = row.score ∧ ∃ record version, row.record = some record ∧
        record.ids = [some id] ∧ Get.validName id = true ∧ record.versions = [some version] ∧
        current id version = .ok true := by
  obtain ⟨_,_,uniq,eq⟩ := (map_exact cap _ out).1 ok
  subst out
  rw [lookup_iff_mem _ _ _ uniq,mem_admitted,List.mem_map]
  constructor
  · rintro ⟨item,seen,hit⟩
    cases item with
    | fault why => simp [emit] at hit
    | row row => exact ⟨row,seen,(observe_iff ..).1 hit⟩
  · rintro ⟨row,seen,admit⟩
    exact ⟨.row row,seen,(observe_iff ..).2 admit⟩

/-- The resident index encodes deletes in the Tantivy live-doc bitmap. -/
def resident : Current := fun id version => .ok (Source.residentCurrent id version)

/-- For successfully read selected headers/slots and archive presence. -/
def directory (archived : String → Bool) (liveVersion : String → Option UInt64) : Current :=
  fun id stored => .ok (Source.directoryCurrent (archived id) (liveVersion id) stored)

theorem directory_current (archive : String → Bool) (version : String → Option UInt64)
    (id : String) (stored : UInt64) :
    directory archive version id stored = .ok true ↔ archive id = false ∧ version id = some stored := by
  simp [directory,Source.directoryCurrent]

theorem resident_current (id : String) (stored : UInt64) : resident id stored = .ok true := rfl

/-- The external postings/weight/scorer trace, with all other query inputs
fixed, consumes the per-slot term sets. Its rows and scores are inputs.
This interface imposes no correctness condition on Tantivy's scoring. -/
abbrev Scorer (Score : Type) := (Nat → String → Prop) → List (Step Score)

def prefixScores (alternatives : List (List String)) (fields : Nat) (segments : List Nat)
    (dictionary : TextMatchesTerms.Dictionary) (scorer : Scorer Score) (cap : Nat)
    (current : Current) : Except Failure (List (Hit Score)) :=
  match TextMatchesTerms.search alternatives fields segments dictionary with
  | none => .error .expansionBudget
  | some (terms,_) => scores cap current (scorer (fun slot word => (slot,word) ∈ terms))

/-- Replace the complete expansion reducer passed into the external scorer
with the reference dictionary-prefix specification at every slot. -/
theorem prefix_scores_exact (alternatives : List (List String)) (fields : Nat) (segments : List Nat)
    (dictionary : TextMatchesTerms.Dictionary) (scorer : Scorer Score) (cap : Nat) (current : Current) :
    let es := TextMatchesTerms.dictionaryEntries alternatives fields segments dictionary
    let matching := fun slot word => ∃ alt term field tokens needle,
      (TextMatchesTerms.plan alternatives fields)[slot]? = some (alt,term,field) ∧
      alternatives[alt]? = some tokens ∧ tokens[term]? = some needle ∧
      tokens.length = term + 1 ∧ field < fields ∧
      TextMatchesTerms.bytes needle <+: TextMatchesTerms.bytes word ∧
      ∃ shard count segment, segments[shard]? = some count ∧ segment < count ∧
        word ∈ dictionary shard field segment
    let fits := es.eraseDups.length ≤ 256 ∧ ∀ slot,
      ((es.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length ≤ 64
    (fits → prefixScores alternatives fields segments dictionary scorer cap current =
      scores cap current (scorer matching)) ∧
    (¬ fits → prefixScores alternatives fields segments dictionary scorer cap current = .error .expansionBudget) := by
  intro es matching fits
  cases ok : TextMatchesTerms.search alternatives fields segments dictionary with
  | none =>
    have fail : ¬ fits := by
      intro h
      have success := (TextMatchesTerms.success_iff alternatives fields segments dictionary).2 h
      simp [ok] at success
    simp [prefixScores,ok,fail]
  | some pair =>
    obtain ⟨terms,n⟩ := pair
    have eq : (fun slot word => (slot,word) ∈ terms) = matching :=
      funext fun slot => funext fun word => propext (TextMatchesTerms.member_iff _ _ _ _ _ _ slot word ok)
    have success : fits := (TextMatchesTerms.success_iff alternatives fields segments dictionary).1 (by simp [ok])
    simp [prefixScores,ok,success,eq]

end Kasumi.TextMatches
