import Kasumi.ClientExtracted
namespace Kasumi.Get

abbrev Code := Kasumi.Client.Rust.DatabaseCode
structure Doc (α : Type) where
  id : String
  version : UInt64
  body : α
  deriving Repr, DecidableEq
structure Archive where
  version : UInt64
  reference : String
  deriving Repr, DecidableEq
structure Records (α : Type) where
  live : Option (Doc α)
  archive : Option Archive
inductive Point (α : Type) where
  | live (document : Doc α)
  | archived (reference : Archive)
  | missing
  deriving Repr, DecidableEq
/-- Unicode General_Category Cc, the category used by Rust char::is_control. -/
def controlChar (c : Char) : Bool :=
  c.toNat < 32 || (127 ≤ c.toNat && c.toNat ≤ 159)
end Kasumi.Get
