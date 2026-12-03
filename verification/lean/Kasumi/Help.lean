import Kasumi.HelpSource
import Kasumi.Authority
import Kasumi.Client

namespace Kasumi.Help

inductive Binary where | client | daemon | authority deriving DecidableEq
inductive Alias where | help | long | short deriving DecidableEq

def Alias.word : Alias → String
  | .help => "help" | .long => "--help" | .short => "-h"

def usage : Binary → ByteArray
  | .client => Rust.clientUsage.toUTF8
  | .daemon => Rust.daemonUsage.toUTF8
  | .authority => Rust.authorityUsage.toUTF8

inductive Drain where | clean | failed | retained deriving DecidableEq
inductive Exit where
  | normal (code : Nat)
  | forced (code : Nat)
  | panic
  deriving DecidableEq

structure CoreError where
  display : String
  rawCode : Option Int

structure Host where
  logging : Bool
  coreError : Option CoreError
  drain : Drain

/-- Bytes written directly by the command. Logging in the runtime, registry
    drain, and panic hook can separately write to stderr. A panic outcome
    leaves its reporting and numeric status to the Rust runtime. Runtime and
    allocator setup, stdout/stderr writes, and the selected host calls are
    assumed to complete. Unix SUCCESS and FAILURE correspond to 0 and 1. -/
structure Observation where
  stdout : ByteArray
  diagnostic : ByteArray
  exit : Exit
  drainEntered : Bool
  deriving DecidableEq

def done (b : Binary) (drain : Drain) (code : Nat) (out err : ByteArray) : Observation :=
  match b with
  | .client => ⟨out, err, .normal code, false⟩
  | .daemon | .authority =>
    ⟨out, err, match drain with
               | .clean => .normal code
               | .failed => .normal 1
               | .retained => .forced 1, true⟩

def empty : ByteArray := ByteArray.empty

def loggingFailure := "{\"level\":\"ERROR\",\"event\":\"logging_initialization_failed\"}\n".toUTF8
def coreFailure (b : Binary) (e : CoreError) : ByteArray :=
  match b with
  | .client => ("Error: core files could not be disabled: " ++ e.display ++ "\n").toUTF8
  | _ => ("{\"level\":\"ERROR\",\"event\":\"core_file_limit_failed\",\"os_error\":" ++
           toString (e.rawCode.getD 0) ++ "}\n").toUTF8

def invalidArgument := "Error: arguments must be UTF-8\n".toUTF8

/-- Input starts with one of the top-level help aliases. The remaining OS
    arguments are either their exact UTF-8 text or an invalid UTF-8 word. -/
def run (b : Binary) (a : Alias) (tail : List (Option String)) (h : Host) : Observation :=
  if b != .client && !h.logging then done b h.drain 1 empty loggingFailure
  else match h.coreError with
  | some e => done b h.drain 1 empty (coreFailure b e)
  | none =>
    match tail.mapM id with
    | none => match b with
      | .client => done b h.drain 1 empty invalidArgument
      | _ => ⟨empty, empty, .panic, false⟩
    | some words =>
      if b == .authority && Kasumi.Authority.parse (a.word :: words) != some .help then
        done b h.drain 1 empty (usage .authority)
      else done b h.drain 0 (usage b) empty

/-- This entry-point proof obligation justifies using the offline UTF-8
    conversion and formatter in the client case of run. -/
theorem help_bypasses_data (a : Alias) (tail : List (Option String)) :
    Kasumi.Client.entersData (some a.word :: tail) = false :=
  Kasumi.Client.offline_routes _ (by cases a <;> decide) _

theorem help_aliases_print (b : Binary) (a : Alias) (drain : Drain) :
    run b a [] ⟨true, none, drain⟩ = done b drain 0 (usage b) empty := by
  cases b <;> cases a <;> rfl

private theorem decode_valid (words : List String) :
    (words.map some).mapM id = some words := by
  induction words with
  | nil => rfl
  | cons s ss ih => simp [List.mapM_cons, ih]

theorem suffix_behavior (a : Alias) (s : String) (rest : List String) (d : Drain) :
    let argv := ((s :: rest).map some)
    run .client a argv ⟨true, none, d⟩ = done .client d 0 (usage .client) empty ∧
    run .daemon a argv ⟨true, none, d⟩ = done .daemon d 0 (usage .daemon) empty ∧
    run .authority a argv ⟨true, none, d⟩ = done .authority d 1 empty (usage .authority) := by
  cases a <;> simp only [run, decode_valid] <;> cases rest <;> exact ⟨rfl, rfl, rfl⟩

private theorem decode_invalid (tail : List (Option String)) (bad : none ∈ tail) :
    tail.mapM id = none := by
  induction tail with
  | nil => contradiction
  | cons x xs ih =>
    cases x with
    | none => rfl
    | some x =>
      have : none ∈ xs := by simpa using bad
      simp [List.mapM_cons, ih this]

theorem invalid_utf8 (a : Alias) (tail : List (Option String)) (d : Drain) (bad : none ∈ tail) :
    run .client a tail ⟨true, none, d⟩ = ⟨empty, invalidArgument, .normal 1, false⟩ ∧
    run .daemon a tail ⟨true, none, d⟩ = ⟨empty, empty, .panic, false⟩ ∧
    run .authority a tail ⟨true, none, d⟩ = ⟨empty, empty, .panic, false⟩ := by
  simp [run, decode_invalid tail bad, done]

theorem startup_failure (b : Binary) (a : Alias) (tail : List (Option String))
    (e : CoreError) (d : Drain) :
    run b a tail ⟨true, some e, d⟩ = done b d 1 empty (coreFailure b e) ∧
    (b ≠ .client → ∀ core, run b a tail ⟨false, core, d⟩ = done b d 1 empty loggingFailure) := by
  cases b <;> simp [run]

theorem drain_status (b : Binary) (d : Drain) (code : Nat) (out err : ByteArray) :
    (done b d code out err).exit = .normal 0 ↔
      code = 0 ∧ (b = .client ∨ d = .clean) := by
  cases b <;> cases d <;> simp [done]

end Kasumi.Help
