import Kasumi.ClientExtracted
import Std

/-! # kasumictl command selection and database failure reporting

The Rust extractor checks the entry-point guards and reads the vocabulary
from the command matches. `none` models an OS argument with invalid UTF-8.
Argument values that do not participate in command selection are arbitrary.
The administrative path also handles offline operations and invalid commands.
-/
namespace Kasumi.Client

open Rust

/-- The public spellings, kept separately from the Rust dispatch tables. -/
def offlineCommands := ["help", "-h", "--help", "schema-reference", "example-config"]
def adminCommands := ["health", "ready", "metrics", "recovery-observation", "compact",
  "read-schema", "schema-status", "read-policy-limits", "activate-schema",
  "create-collection", "replace-collection", "manage", "suspend", "resume",
  "set-policy", "set-limits"]
def dataCommands := ["get", "query", "collections", "put", "patch", "delete", "mutate",
  "resolve-mutation", "read-snapshot", "session"]
def authorityCommands := ["authority-maintenance"]

theorem offline_inventory : Rust.offlineNames.Perm offlineCommands := by decide
theorem admin_inventory : Rust.adminNames.Perm adminCommands := by decide
theorem data_inventory : Rust.dataNames.Perm dataCommands := by decide
theorem authority_inventory : Rust.configOnlyNames = authorityCommands := by decide

theorem command_names_unique :
    (offlineCommands ++ adminCommands ++ authorityCommands ++ dataCommands).Nodup := by decide

theorem profile_allowlist_complete : Rust.profileAdmin.Perm Rust.adminNames := by decide

def profileAdministration : List (Option String) → Bool
  | some "--profile" :: _ :: some verb :: _ => Rust.profileAdmin.contains verb
  | _ => false

/-- True means `async_main` transfers control to `data_cli::run`. -/
def entersData (argv : List (Option String)) : Bool :=
  !profileAdministration argv && argv.head?.join.any Rust.dataOptions.contains

/-- For any path, command, and trailing arguments, a profile-prefixed command
enters the administrative path exactly when its verb is in the public spec. -/
theorem profile_route_iff (path : Option String) (verb : String) (tail : List (Option String)) :
    entersData (some "--profile" :: path :: some verb :: tail) = false ↔ verb ∈ adminCommands := by
  simp [entersData, profileAdministration, Rust.dataOptions,
    (profile_allowlist_complete.trans admin_inventory).mem_iff]

theorem profile_data_routes (verb : String) (path : Option String) (tail : List (Option String))
    (h : verb ∈ dataCommands) :
    entersData (some "--profile" :: path :: some verb :: tail) = true := by
  have disjoint : ∀ v ∈ dataCommands, v ∉ adminCommands := by decide
  cases route : entersData (some "--profile" :: path :: some verb :: tail) with
  | true => rfl
  | false => exact False.elim (disjoint verb h ((profile_route_iff ..).mp route))

theorem profile_authority_excluded (path : Option String) (tail : List (Option String)) :
    entersData (some "--profile" :: path :: some "authority-maintenance" :: tail) = true := by
  simp [entersData, profileAdministration, Rust.dataOptions, Rust.profileAdmin]

theorem offline_routes (verb : String) (h : verb ∈ offlineCommands) (tail : List (Option String)) :
    entersData (some verb :: tail) = false := by
  have disjoint : ∀ v ∈ offlineCommands, v ∉ Rust.dataOptions := by decide
  simp [entersData, disjoint verb h]

theorem config_never_data (tail : List (Option String)) :
    entersData (some "--config" :: tail) = false := by
  simp [entersData, Rust.dataOptions]

theorem invalid_utf8_profile_verb (path : Option String) (tail : List (Option String)) :
    entersData (some "--profile" :: path :: none :: tail) = true := by
  simp [entersData, profileAdministration, Rust.dataOptions]

/-- Every serialized failure class has a nonzero and distinct process status. -/
theorem exit_code_nonzero (c : ErrorClass) : exitCode c ≠ 0 := by cases c <;> decide

theorem exit_code_injective (c d : ErrorClass) : exitCode c = exitCode d → c = d := by
  cases c <;> cases d <;> decide

/-- Only the four database codes with ambiguous write outcomes can produce
`Uncertain` in the database-code classifier, and only on write attempts. -/
theorem uncertain_iff (code : DatabaseCode) (write : Bool) :
    databaseClass code write = .Uncertain ↔
      write = true ∧ (code = .UnknownOutcome ∨ code = .Unavailable ∨
                      code = .AuditUnavailable ∨ code = .Corruption) := by
  cases code <;> cases write <;> decide

/-- A database response code alone never certifies a retained precondition failure. -/
theorem database_code_cannot_certify_precondition_failure (code : DatabaseCode) (write : Bool) :
    databaseClass code write ≠ .PreconditionFailed := by cases code <;> cases write <;> decide

end Kasumi.Client
