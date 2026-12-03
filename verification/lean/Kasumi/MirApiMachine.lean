namespace Kasumi.MirApi

/-- The target's fixed-width usize; map size zero/nonzero is the observation used
    by BTreeMap::is_empty. Field data outside these two projections is arbitrary. -/
structure QueryInput where
  aggregateCount : UInt64
  limit : Option UInt64
  deriving DecidableEq, Repr

inductive Value where
  | query (q : QueryInput)
  | aggregateRef (len : UInt64)
  | optional (n : Option UInt64)
  | word (n : UInt64)
  | boolean (b : Bool)
  deriving DecidableEq, Repr

inductive Operand where | copied (slot : Nat) | moved (slot : Nat) deriving Repr
inductive Function where | resultLimit | pageSize | isAggregate deriving DecidableEq, Repr
inductive Expr where
  | loadLimit (query : Nat) | borrowAggregate (query : Nat)
  | isEmpty (arg : Operand) | unwrapOr (arg : Operand) (fallback : UInt64)
  | negate (arg : Operand) | someWord (arg : Operand)
  deriving Repr
inductive Tail where
  | ret | jump (block : Nat)
  | branch (arg : Operand) (whenZero otherwise : Nat)
  | call (dst : Nat) (fn : Function) (arg : Operand) (success : Nat)
  deriving Repr
structure Block where
  assignments : List (Nat × Expr)
  tail : Tail
  deriving Repr
abbrev Program := Function → List Block
abbrev Registers := Nat → Option Value

def set (r : Registers) (i : Nat) (v : Option Value) : Registers :=
  fun k => if k = i then v else r k

def readOp (r : Registers) : Operand → Option (Value × Registers)
  | .copied i => (r i).map fun v => (v,r)
  | .moved i => (r i).map fun v => (v,set r i none)

def eval (r : Registers) : Expr → Option (Value × Registers)
  | .loadLimit i => do
    let .query q ← r i | none
    pure (.optional q.limit,r)
  | .borrowAggregate i => do
    let .query q ← r i | none
    pure (.aggregateRef q.aggregateCount,r)
  | .isEmpty arg => do
    let (.aggregateRef n,next) ← readOp r arg | none
    pure (.boolean (n == 0),next)
  | .unwrapOr arg fallback => do
    let (.optional n,next) ← readOp r arg | none
    pure (.word (n.getD fallback),next)
  | .negate arg => do
    let (.boolean b,next) ← readOp r arg | none
    pure (.boolean (!b),next)
  | .someWord arg => do
    let (.word n,next) ← readOp r arg | none
    pure (.optional (some n),next)

def assign (r : Registers) (a : Nat × Expr) : Option Registers := do
  let (v,next) ← eval r a.2
  pure (set next a.1 (some v))

/-- Calls receive an isolated argument register. Returning stores _0 in their
    destination. Nonexistent blocks, illegal operand sorts and moved-out reads
    fail. Fuel bounds recursion over normal edges and direct calls. -/
def run (program : Program) : Nat → Function → Nat → Registers → Option Value
  | 0, _, _, _ => none
  | fuel+1, fn, pc, r => do
    let b ← (program fn)[pc]?
    let s ← b.assignments.foldlM assign r
    match b.tail with
    | .ret => s 0
    | .jump next => run program fuel fn next s
    | .branch arg whenZero other =>
      let (.boolean b,next) ← readOp s arg | none
      if b then run program fuel fn other next else run program fuel fn whenZero next
    | .call dst callee arg next =>
      let (v,rest) ← readOp s arg
      let out ← run program fuel callee 0 (set (fun _ => none) 1 (some v))
      run program fuel fn next (set rest dst (some out))

def start (program : Program) (q : QueryInput) (fn : Function) :=
  run program 12 fn 0 (set (fun _ => none) 1 (some (.query q)))

end Kasumi.MirApi
