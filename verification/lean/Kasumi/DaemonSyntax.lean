namespace Kasumi.Daemon

/-- The dispatcher sends a variable tail to the serve/init option parsers.
    An exact arity counts every word, including command and subcommand. -/
inductive Arity where
  | exactly (length : Nat)
  | atLeast (length : Nat)
  deriving DecidableEq, Repr

def Arity.accepts : Arity → Nat → Bool
  | .exactly n, m => n == m
  | .atLeast n, m => n ≤ m

structure Form where
  command : String
  action : Option String
  arity : Arity
  flags : List (Nat × String) := []
  deriving DecidableEq, Repr

/-- Successful *selection* of a dispatch arm, before path, UUID, numeric,
    option or request validation or any I/O required by the selected command. -/
def Form.accepts (f : Form) (argv : List String) : Prop :=
  argv[0]? = some f.command ∧
  (∀ a, f.action = some a → argv[1]? = some a) ∧
  f.arity.accepts argv.length = true ∧
  (∀ i value, (i, value) ∈ f.flags → argv[i]? = some value)

/-- A structural certificate of disjointness of two argument patterns. -/
def Form.disjoint (a b : Form) : Bool :=
  a.command != b.command ||
    (match a.action, b.action with
     | some s, some t => s != t
     | _, _ => false) ||
    (match a.arity, b.arity with
     | .exactly n, .exactly m => n != m
     | .exactly n, .atLeast m => n < m
     | .atLeast n, .exactly m => m < n
     | _, _ => false)

theorem disjoint_sound {a b : Form} {argv : List String}
    (h : a.disjoint b = true) (ha : a.accepts argv) (hb : b.accepts argv) : False := by
  obtain ⟨ca, sa, na, _⟩ := ha
  obtain ⟨cb, sb, nb, _⟩ := hb
  have ceq : a.command = b.command := Option.some.inj (ca.symm.trans cb)
  simp [Form.disjoint, ceq] at h
  rcases h with acts | lens
  · cases h₁ : a.action <;> cases h₂ : b.action <;> simp [h₁, h₂] at acts
    exact acts (Option.some.inj ((sa _ h₁).symm.trans (sb _ h₂)))
  · cases e : a.arity <;> cases f : b.arity <;>
      simp [e, f, Arity.accepts] at lens na nb <;> omega

end Kasumi.Daemon
