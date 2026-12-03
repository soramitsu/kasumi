import Kasumi.QueryEqualitySource
import Kasumi.GrpcError

/-! Explicit equality on an unindexed field in an otherwise admitted Query.
The guide describes structural equality. The Rust engine's operand check and
the MCP input schema have a smaller domain. These witnesses use only integer
literals and have a single matching document, so neither numeric rounding nor
object member order is involved. -/
namespace Kasumi.QueryEquality
open Lean

abbrev Failure := Get.Code × String
abbrev ParseNumber := JsonNumber → Except Failure Unit

def evaluate (number : ParseNumber) (operand : Json)
    (scan : Unit → Except Failure (List String)) : Except Failure (List String) :=
  (Source.validate number operand).bind scan

def objectOperand := Json.mkObj [("n", 1)]
def arrayOperand := Json.arr #[1, 2]
def document := Json.mkObj [("o", objectOperand), ("a", arrayOperand), ("n", .num ⟨125, 2⟩)]

/-- For the one-row fixture, ordinary equality promises that an exact hit
appears in the result if the query succeeds under its other limits. -/
def Expected (key : String) (operand : Json) (reply : Except Failure (List String)) : Prop :=
  document.getObjVal? key = .ok operand → reply = .ok ["row"]

theorem object_operand (number : ParseNumber) (entries : Std.TreeMap.Raw String Json)
    (scan : Unit → Except Failure (List String)) :
    evaluate number (.obj entries) scan = .error Source.mismatch := rfl

theorem array_operand (number : ParseNumber) (entries : Array Json)
    (scan : Unit → Except Failure (List String)) :
    evaluate number (.arr entries) scan = .error Source.mismatch := rfl

theorem published_schema :
    "object" ∉ Source.schemaTypes ∧ "array" ∉ Source.schemaTypes := by decide

/-- The three operands and the document agree with the executable Rust
reproduction. The scalar control reaches the downstream scan. The other
two queries violate the guide even if that scan would return the right row. -/
theorem guide_counterexamples (number : ParseNumber)
    (parsed : number ⟨125, 2⟩ = .ok ()) (scan : Unit → Except Failure (List String)) :
    (evaluate number (.num ⟨125, 2⟩) scan = scan ()) ∧
    ¬ Expected "o" objectOperand (evaluate number objectOperand scan) ∧
    ¬ Expected "a" arrayOperand (evaluate number arrayOperand scan) := by
  refine ⟨by simp [evaluate, Source.validate, parsed, Except.bind], ?_, ?_⟩
  · intro agrees
    have impossible := agrees (by rfl)
    contradiction
  · intro agrees
    have impossible := agrees (by rfl)
    contradiction

/-- How a delivered native error is classified by the SDK. -/
theorem delivered_error (details : Bool) :
    GrpcError.observe (GrpcError.encode Source.mismatch.1 Source.mismatch.2 details) =
      ⟨.InvalidArgument, if details then some .InvalidArgument else none, false⟩ := by
  cases details
  · rfl
  · exact (GrpcError.exact_database_status _ _).1

end Kasumi.QueryEquality
