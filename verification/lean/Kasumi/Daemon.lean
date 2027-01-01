import Kasumi.DaemonRoutes

namespace Kasumi.Daemon

private def family (name : String) (actions : List (String × Nat)) : List Form :=
  actions.map fun (action, n) => ⟨name, some action, .exactly n, []⟩

private def single (name : String) (n : Nat) : Form := ⟨name, none, .exactly n, []⟩

/-- Reviewed operator grammar. Length includes the command word. The order
    follows delegation from kasumid::run to standalone_cli::command. -/
def operatorContract : List Form :=
  family "control-recovery" [
    ("target-deletion", 8), ("target-deletion-via-control", 8), ("source-key-digest", 3),
    ("configuration-digest", 4), ("start", 6), ("stop", 6), ("status", 5), ("resume", 6),
    ("issuer-stop", 6), ("phase", 6)] ++
  family "backup" [("create", 5), ("status", 5), ("verify", 5), ("abort", 6), ("cleanup", 6)] ++
  family "key-retention" [("read", 4), ("status", 4), ("retire", 4), ("abort", 4)] ++
  family "tenant-audit" [("status", 3), ("capacity", 3), ("verify", 4), ("export", 4)] ++
  family "audit" [("status", 3), ("capacity", 3), ("verify", 5), ("export", 5),
    ("archives", 5), ("prune", 6)] ++
  family "client-certificate" [("list", 3), ("enroll", 5), ("remove", 4), ("enable", 3)] ++
  [single "enroll-backup-destination" 4] ++ family "tenant" [("stage", 4), ("stage-status", 4)] ++
  [single "initialize-target-journal" 2, single "initialize-signer-verifier" 2] ++
  family "local-recovery" [("start", 4), ("status", 4), ("resume", 4), ("stop", 4)] ++
  [single "recover-existing-credentials" 3, single "recover-administrator" 3,
   single "verify-operator-keys" 2, single "backup-operator-keys" 3] ++
  family "maintenance" [("move-tenant-audit-cache", 4), ("export-service-audit", 5),
    ("prune-service-audit", 6), ("rotate-wrapping-keys", 3), ("rotate-signer", 3),
    ("upgrade-tls", 3), ("rotate-certificates", 3)] ++
  [⟨"init", none, .atLeast 1, []⟩] ++
  family "credential" [("observe", 3), ("inspect", 3), ("renew", 3), ("renew", 4),
    ("watch", 3), ("watch", 4), ("create", 5), ("create", 7), ("status", 4), ("revoke", 4)] ++
  [⟨"example-config", none, .exactly 5, [(1, "--directory-policy"), (3, "--file-allocation-policy")]⟩,
   single "check-config" 2, single "provision-node" 2]

theorem operator_grammar_correct : operatorForms = operatorContract := by rfl

private def topLevelForms : List Form :=
  ["serve", "help", "--help", "-h"].map fun name => ⟨name, none, .atLeast 1, []⟩

def allForms := operatorForms ++ topLevelForms

/-- At most one of the positive argument forms matches any argument list,
    even when paths and option values equal command names. -/
theorem dispatch_forms_exclusive (argv : List String) :
    allForms.Pairwise (fun a b => ¬ (a.accepts argv ∧ b.accepts argv)) := by
  have cert : allForms.Pairwise (fun a b => a.disjoint b = true) := by decide
  exact cert.imp fun h ⟨ha, hb⟩ => disjoint_sound h ha hb

/-- Entry policy projected from bin/kasumid.rs and process_drain.rs. See
    scripts/daemon_routes.py for the correspondence check. Effectful calls
    and the result of parsing serve options are inputs to this projection. -/
inductive Archive where
  | preserve | reference | embedded
  deriving DecidableEq

inductive ServeParse where
  | help | error | reference | embedded
  deriving DecidableEq

inductive Entered where
  | none | operator | serve
  deriving DecidableEq

structure Invocation where
  entered : Entered
  archive : Option Archive
  success : Bool
  deriving DecidableEq

def invoke (loggingOK coreLimitOK : Bool) (argv : List String)
    (options : ServeParse) (signalsOK handlerOK : Bool) : Invocation :=
  if !loggingOK then ⟨.none, none, false⟩
  else if !coreLimitOK then ⟨.none, none, false⟩
  else match argv with
    | [] => ⟨.none, some .preserve, false⟩
    | cmd :: _ =>
      if cmd ∈ ["help", "--help", "-h"] then ⟨.none, some .preserve, true⟩
      else if cmd = "serve" then
        match options with
        | .help => ⟨.none, some .preserve, true⟩
        | .error => ⟨.none, some .preserve, false⟩
        | .reference => ⟨.serve, some (if signalsOK then .reference else .preserve), signalsOK && handlerOK⟩
        | .embedded => ⟨.serve, some (if signalsOK then .embedded else .preserve), signalsOK && handlerOK⟩
      else ⟨.operator, some .preserve, handlerOK⟩

inductive Drain where
  | clean | failed | retained
  deriving DecidableEq

def exitSuccess (commandOK : Bool) : Drain → Bool
  | .clean => commandOK
  | .failed | .retained => false

theorem prerequisites_enforced {log core argv parse signals ok}
    (h : log = false ∨ core = false) :
    invoke log core argv parse signals ok = ⟨.none, none, false⟩ := by
  rcases h with rfl | rfl
  · rfl
  · cases log <;> rfl

theorem operator_preserves_archive {argv options signals ok}
    (h : (invoke true true argv options signals ok).entered = .operator) :
    (invoke true true argv options signals ok).archive = some .preserve ∧
    (invoke true true argv options signals ok).success = ok := by
  cases argv with
  | nil => contradiction
  | cons cmd rest =>
    simp only [invoke, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at *
    split at h <;> rename_i hh
    · contradiction
    · simp only [hh, ↓reduceIte]
      split at h <;> rename_i hs
      · cases options <;> contradiction
      · simp [hs]

theorem serve_uses_requested_archive (args : List String) (ok : Bool) :
    (invoke true true ("serve" :: args) .reference true ok).archive = some .reference ∧
    (invoke true true ("serve" :: args) .embedded true ok).archive = some .embedded := by exact ⟨rfl, rfl⟩

/-- Signal installation is the first fallible operation after entering serve.
    Until it succeeds the initial preserve setting still applies. -/
theorem signal_failure_preserves_archive (args : List String) (ok : Bool) :
    invoke true true ("serve" :: args) .reference false ok = ⟨.serve, some .preserve, false⟩ ∧
    invoke true true ("serve" :: args) .embedded false ok = ⟨.serve, some .preserve, false⟩ :=
  ⟨rfl, rfl⟩

theorem exit_success_iff {ok drain} :
    exitSuccess ok drain = true ↔ ok = true ∧ drain = .clean := by
  cases drain <;> cases ok <;> decide

end Kasumi.Daemon
