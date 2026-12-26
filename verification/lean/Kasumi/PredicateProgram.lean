/-! Filters as flat programs. The Rust code evaluates a tree and checks for
cancellation at every node. The program has one instruction for each test. Its
jumps carry the checks of the nodes that they pass. -/

namespace Kasumi.Predicate.Program

/-- Rust `Scan`. A test stands for a field and `PreparedTest`. -/
inductive Scan (T : Type) where
  | all
  | leaf (test : T)
  | not (child : Scan T)
  | and (children : List (Scan T))
  | or (children : List (Scan T))

/-- What a document gives for the tests: the result, the checks that
`PreparedTest::evaluate` makes, whether the program leaves the test to it, and
whether the value of the field has a word. -/
structure Row (T : Type) where
  pass : T → Bool
  cost : T → Nat
  direct : T → Bool
  known : T → Bool

/-- Only tests in Rust make other checks than one. -/
structure Row.Sound {T : Type} (r : Row T) : Prop where
  one : ∀ t, r.direct t = false → r.cost t = 1

variable {T : Type}

/-- `n` checks of a query that is cancelled after `k` more. -/
def checks (n k : Nat) : Option Nat := if n ≤ k then some (k - n) else none

theorem checks_add (m n k : Nat) : checks (m + n) k = (checks m k).bind (checks n) := by
  unfold checks
  by_cases h : m ≤ k <;> simp only [h, ↓reduceIte, Option.bind_some, Option.bind_none]
  · by_cases g : n ≤ k - m
    · rw [if_pos g, if_pos (by omega)]; congr 1; omega
    · rw [if_neg g, if_neg (by omega)]
  · rw [if_neg (by omega)]

mutual
/-- Rust `Scan::evaluate`: the result and the checks left, or a cancelled query. -/
def refer (r : Row T) : Scan T → Nat → Option (Bool × Nat)
  | .all, k => (checks 1 k).map (true, ·)
  | .leaf t, k => (checks 1 k).bind fun k => (checks (r.cost t) k).map (r.pass t, ·)
  | .not s, k => (checks 1 k).bind fun k => (refer r s k).map fun (b, k) => (!b, k)
  | .and cs, k => (checks 1 k).bind (referAll r cs)
  | .or cs, k => (checks 1 k).bind (referAny r cs)
def referAll (r : Row T) : List (Scan T) → Nat → Option (Bool × Nat)
  | [], k => some (true, k)
  | c :: cs, k => (refer r c k).bind fun (b, k) => if b then referAll r cs k else some (false, k)
def referAny (r : Row T) : List (Scan T) → Nat → Option (Bool × Nat)
  | [], k => some (false, k)
  | c :: cs, k => (refer r c k).bind fun (b, k) => if b then some (true, k) else referAny r cs k
end

/-- Makoto `Run`. -/
structure Jump where
  at_ : Nat
  owed : Nat

def Jump.due (j : Jump) : Jump := ⟨j.at_, j.owed + 1⟩

structure Instr (T : Type) where
  test : T
  hit : Jump
  miss : Jump

/-- The jump of an instruction for a document. -/
def follow (r : Row T) (i : Instr T) : Jump := if r.pass i.test then i.hit else i.miss

/-- Rust `count`. -/
def count : Scan T → Nat
  | .all => 0
  | .leaf _ => 1
  | .not s => count s
  | .and cs => counts cs
  | .or cs => counts cs
where counts : List (Scan T) → Nat
  | [] => 0
  | c :: cs => count c + counts cs

mutual
/-- Rust `Code::node`: the instructions before position `p`, and how to enter. -/
def emit (r : Row T) : Scan T → Nat → Jump → Jump → List (Instr T) × Jump
  | .all, _, hit, _ => ([], hit.due)
  | .leaf t, p, hit, miss => ([⟨t, hit, miss⟩], Jump.due ⟨p - 1, 0⟩)
  | .not s, p, hit, miss => ((emit r s p miss hit).1, (emit r s p miss hit).2.due)
  | .and cs, p, hit, miss => ((emitAll r cs p hit miss).1, (emitAll r cs p hit miss).2.due)
  | .or cs, p, hit, miss => ((emitAny r cs p hit miss).1, (emitAny r cs p hit miss).2.due)
def emitAll (r : Row T) : List (Scan T) → Nat → Jump → Jump → List (Instr T) × Jump
  | [], _, hit, _ => ([], hit)
  | c :: cs, p, hit, miss =>
    let rest := emitAll r cs p hit miss
    let first := emit r c (p - rest.1.length) rest.2 miss
    (first.1 ++ rest.1, first.2)
def emitAny (r : Row T) : List (Scan T) → Nat → Jump → Jump → List (Instr T) × Jump
  | [], _, _, miss => ([], miss)
  | c :: cs, p, hit, miss =>
    let rest := emitAny r cs p hit miss
    let first := emit r c (p - rest.1.length) hit rest.2
    (first.1 ++ rest.1, first.2)
end

/-- One instruction after the other, from a jump on. Behind the program the
first position stands for a match. -/
def exec (r : Row T) (prog : List (Instr T)) (at_ k : Nat) : Option (Bool × Nat) :=
  if h : at_ < prog.length then
    (checks (r.cost prog[at_].test) k).bind fun k =>
      if at_ < (follow r prog[at_]).at_ then
        (checks (follow r prog[at_]).owed k).bind (exec r prog (follow r prog[at_]).at_)
      else none
  else some (at_ == prog.length, k)
termination_by prog.length - at_

def run (r : Row T) (prog : List (Instr T)) (j : Jump) (k : Nat) : Option (Bool × Nat) :=
  (checks j.owed k).bind (exec r prog j.at_)

/-- The instructions that a run executes. -/
def steps (r : Row T) (prog : List (Instr T)) (at_ : Nat) : Nat :=
  if h : at_ < prog.length then
    if at_ < (follow r prog[at_]).at_ then 1 + steps r prog (follow r prog[at_]).at_ else 1
  else 0
termination_by prog.length - at_

/-- Jumps lead forward, so no instruction runs twice. -/
theorem steps_le (r : Row T) (prog : List (Instr T)) (at_ : Nat) :
    steps r prog at_ ≤ prog.length - at_ := by
  fun_induction steps r prog at_ with
  | case1 at_ h forward ih => omega
  | case2 => omega
  | case3 => omega

theorem run_due (r : Row T) (prog : List (Instr T)) (j : Jump) (k : Nat) :
    run r prog j.due k = (checks 1 k).bind (run r prog j) := by
  unfold run Jump.due
  simp only [Nat.add_comm j.owed 1, checks_add, Option.bind_assoc]

mutual
theorem emit_length (r : Row T) : ∀ (s : Scan T) (p : Nat) (hit miss : Jump),
    (emit r s p hit miss).1.length = count s
  | .all, _, _, _ => by simp [emit, count]
  | .leaf _, _, _, _ => by simp [emit, count]
  | .not s, p, hit, miss => by simp only [emit, count]; exact emit_length r s p miss hit
  | .and cs, p, hit, miss => by simp only [emit, count]; exact emitAll_length r cs p hit miss
  | .or cs, p, hit, miss => by simp only [emit, count]; exact emitAny_length r cs p hit miss
theorem emitAll_length (r : Row T) : ∀ (cs : List (Scan T)) (p : Nat) (hit miss : Jump),
    (emitAll r cs p hit miss).1.length = count.counts cs
  | [], _, _, _ => by simp [emitAll, count.counts]
  | c :: cs, p, hit, miss => by
    simp only [emitAll, count.counts, List.length_append]
    rw [emit_length r c, emitAll_length r cs]
theorem emitAny_length (r : Row T) : ∀ (cs : List (Scan T)) (p : Nat) (hit miss : Jump),
    (emitAny r cs p hit miss).1.length = count.counts cs
  | [], _, _, _ => by simp [emitAny, count.counts]
  | c :: cs, p, hit, miss => by
    simp only [emitAny, count.counts, List.length_append]
    rw [emit_length r c, emitAny_length r cs]
end

mutual
/-- A filter is entered at its first instruction or later. -/
theorem emit_entry (r : Row T) : ∀ (s : Scan T) {p : Nat} {hit miss : Jump},
    p ≤ hit.at_ → p ≤ miss.at_ → p - count s ≤ (emit r s p hit miss).2.at_
  | .all, p, _, _, h, _ => by simp only [emit, count, Jump.due]; omega
  | .leaf _, p, _, _, _, _ => by simp only [emit, count, Jump.due]; omega
  | .not s, p, _, _, h, m => by
    simp only [emit, count, Jump.due]; exact emit_entry r s m h
  | .and cs, p, _, _, h, m => by
    simp only [emit, count, Jump.due]; exact emitAll_entry r cs h m
  | .or cs, p, _, _, h, m => by
    simp only [emit, count, Jump.due]; exact emitAny_entry r cs h m
theorem emitAll_entry (r : Row T) : ∀ (cs : List (Scan T)) {p : Nat} {hit miss : Jump},
    p ≤ hit.at_ → p ≤ miss.at_ → p - count.counts cs ≤ (emitAll r cs p hit miss).2.at_
  | [], p, _, _, h, _ => by simp only [emitAll, count.counts]; omega
  | c :: cs, p, hit, miss, h, m => by
    have rest := emitAll_entry r cs h m
    have long := emitAll_length r cs p hit miss
    have first := emit_entry r c (p := p - (emitAll r cs p hit miss).1.length)
      (hit := (emitAll r cs p hit miss).2) (miss := miss) (by omega) (by omega)
    simp only [emitAll, count.counts]; omega
theorem emitAny_entry (r : Row T) : ∀ (cs : List (Scan T)) {p : Nat} {hit miss : Jump},
    p ≤ hit.at_ → p ≤ miss.at_ → p - count.counts cs ≤ (emitAny r cs p hit miss).2.at_
  | [], p, _, _, _, m => by simp only [emitAny, count.counts]; omega
  | c :: cs, p, hit, miss, h, m => by
    have rest := emitAny_entry r cs h m
    have long := emitAny_length r cs p hit miss
    have first := emit_entry r c (p := p - (emitAny r cs p hit miss).1.length)
      (hit := hit) (miss := (emitAny r cs p hit miss).2) (by omega) (by omega)
    simp only [emitAny, count.counts]; omega
end

mutual
/-- Entering the instructions of a filter evaluates it, with the same checks,
and continues at the jump for its result. -/
theorem emit_run (r : Row T) : ∀ (s : Scan T) (before after : List (Instr T))
    (hit miss : Jump) (k : Nat), before.length + count s ≤ hit.at_ →
    before.length + count s ≤ miss.at_ →
    run r (before ++ (emit r s (before.length + count s) hit miss).1 ++ after)
      (emit r s (before.length + count s) hit miss).2 k =
    (refer r s k).bind fun (b, k) =>
      run r (before ++ (emit r s (before.length + count s) hit miss).1 ++ after)
        (if b then hit else miss) k
  | .all, before, after, hit, miss, k, _, _ => by
    simp only [emit, refer, run_due]
    cases checks 1 k <;> simp
  | .leaf t, before, after, hit, miss, k, h, m => by
    simp only [emit, refer, run_due, count] at h m ⊢
    cases checks 1 k with
    | none => simp
    | some k =>
      simp only [Option.bind_some]
      conv => lhs; unfold run
      simp only [Nat.add_sub_cancel]
      have inside : before.length < (before ++ [Instr.mk t hit miss] ++ after).length := by simp
      have here : (before ++ [Instr.mk t hit miss] ++ after)[before.length] = ⟨t, hit, miss⟩ := by simp
      simp only [checks, Nat.zero_le, ↓reduceIte, Nat.sub_zero, Option.bind_some]
      rw [exec, dif_pos inside]
      simp only [here, follow, checks]
      by_cases c : r.cost t ≤ k
      · simp only [c, ↓reduceIte, Option.bind_some, Option.map_some]
        rw [if_pos (by split <;> omega)]
        rfl
      · simp [c]
  | .not s, before, after, hit, miss, k, h, m => by
    simp only [emit, refer, run_due, count] at h m ⊢
    cases checks 1 k with
    | none => simp
    | some k =>
      simp only [Option.bind_some]
      rw [emit_run r s before after miss hit k m h]
      cases refer r s k with
      | none => simp
      | some x => obtain ⟨b, k⟩ := x; cases b <;> simp
  | .and cs, before, after, hit, miss, k, h, m => by
    simp only [emit, refer, run_due, count] at h m ⊢
    cases checks 1 k with
    | none => simp
    | some k => simp only [Option.bind_some]; exact emitAll_run r cs before after hit miss k h m
  | .or cs, before, after, hit, miss, k, h, m => by
    simp only [emit, refer, run_due, count] at h m ⊢
    cases checks 1 k with
    | none => simp
    | some k => simp only [Option.bind_some]; exact emitAny_run r cs before after hit miss k h m
theorem emitAll_run (r : Row T) : ∀ (cs : List (Scan T))
    (before after : List (Instr T)) (hit miss : Jump) (k : Nat),
    before.length + count.counts cs ≤ hit.at_ → before.length + count.counts cs ≤ miss.at_ →
    run r (before ++ (emitAll r cs (before.length + count.counts cs) hit miss).1 ++ after)
      (emitAll r cs (before.length + count.counts cs) hit miss).2 k =
    (referAll r cs k).bind fun (b, k) =>
      run r (before ++ (emitAll r cs (before.length + count.counts cs) hit miss).1 ++ after)
        (if b then hit else miss) k
  | [], before, after, hit, miss, k, _, _ => by simp [emitAll, referAll]
  | c :: cs, before, after, hit, miss, k, h, m => by
    simp only [count.counts] at h m
    have long := emitAll_length r cs (before.length + (count c + count.counts cs)) hit miss
    have entry := emitAll_entry r cs h m
    simp only [emitAll, referAll, count.counts]
    rw [show before.length + (count c + count.counts cs) -
      (emitAll r cs (before.length + (count c + count.counts cs)) hit miss).1.length =
        before.length + count c by omega]
    have first := emit_run r c before
      ((emitAll r cs (before.length + (count c + count.counts cs)) hit miss).1 ++ after)
      (emitAll r cs (before.length + (count c + count.counts cs)) hit miss).2 miss k
      (by omega) (by omega)
    have rest := fun code (l : code.length = count c) k => emitAll_run r cs (before ++ code)
      after hit miss k (by simp only [List.length_append]; omega)
      (by simp only [List.length_append]; omega)
    simp only [List.append_assoc] at first rest ⊢
    rw [first]
    cases refer r c k with
    | none => simp
    | some x =>
      obtain ⟨b, k⟩ := x
      cases b with
      | false => simp
      | true =>
        simp only [Option.bind_some, ↓reduceIte]
        have := rest _ (emit_length r c (before.length + count c)
          (emitAll r cs (before.length + (count c + count.counts cs)) hit miss).2 miss) k
        simp only [List.length_append, emit_length r c, Nat.add_assoc] at this
        exact this
theorem emitAny_run (r : Row T) : ∀ (cs : List (Scan T))
    (before after : List (Instr T)) (hit miss : Jump) (k : Nat),
    before.length + count.counts cs ≤ hit.at_ → before.length + count.counts cs ≤ miss.at_ →
    run r (before ++ (emitAny r cs (before.length + count.counts cs) hit miss).1 ++ after)
      (emitAny r cs (before.length + count.counts cs) hit miss).2 k =
    (referAny r cs k).bind fun (b, k) =>
      run r (before ++ (emitAny r cs (before.length + count.counts cs) hit miss).1 ++ after)
        (if b then hit else miss) k
  | [], before, after, hit, miss, k, _, _ => by simp [emitAny, referAny]
  | c :: cs, before, after, hit, miss, k, h, m => by
    simp only [count.counts] at h m
    have long := emitAny_length r cs (before.length + (count c + count.counts cs)) hit miss
    have entry := emitAny_entry r cs h m
    simp only [emitAny, referAny, count.counts]
    rw [show before.length + (count c + count.counts cs) -
      (emitAny r cs (before.length + (count c + count.counts cs)) hit miss).1.length =
        before.length + count c by omega]
    have first := emit_run r c before
      ((emitAny r cs (before.length + (count c + count.counts cs)) hit miss).1 ++ after)
      hit (emitAny r cs (before.length + (count c + count.counts cs)) hit miss).2 k
      (by omega) (by omega)
    have rest := fun code (l : code.length = count c) k => emitAny_run r cs (before ++ code)
      after hit miss k (by simp only [List.length_append]; omega)
      (by simp only [List.length_append]; omega)
    simp only [List.append_assoc] at first rest ⊢
    rw [first]
    cases refer r c k with
    | none => simp
    | some x =>
      obtain ⟨b, k⟩ := x
      cases b with
      | true => simp
      | false =>
        simp only [Option.bind_some, Bool.false_eq_true, ↓reduceIte]
        have := rest _ (emit_length r c (before.length + count c) hit
          (emitAny r cs (before.length + (count c + count.counts cs)) hit miss).2) k
        simp only [List.length_append, emit_length r c, Nat.add_assoc] at this
        exact this
end

/-- Rust `Filter::new`. -/
def compile (r : Row T) (s : Scan T) : List (Instr T) × Jump :=
  emit r s (count s) ⟨count s, 0⟩ ⟨count s + 1, 0⟩

/-- The program gives the result of the tree with the same checks. -/
theorem compile_run (r : Row T) (s : Scan T) (k : Nat) :
    run r (compile r s).1 (compile r s).2 k = refer r s k := by
  have h := emit_run r s [] [] ⟨count s, 0⟩ ⟨count s + 1, 0⟩ k (by simp) (by simp)
  simp only [List.length_nil, Nat.zero_add, List.nil_append, List.append_nil] at h
  unfold compile
  rw [h]
  have long := emit_length r s (count s) ⟨count s, 0⟩ ⟨count s + 1, 0⟩
  cases refer r s k with
  | none => simp
  | some x =>
    obtain ⟨b, k⟩ := x
    cases b <;> simp only [Option.bind_some, run, checks, Nat.zero_le, ↓reduceIte, Nat.sub_zero,
      Bool.false_eq_true] <;> rw [exec, dif_neg (by omega)] <;> simp [long]

/-! Makoto runs one instruction for each call. -/

/-- Every jump leads forward. `start` is the position of the first instruction. -/
def Forward (start : Nat) : List (Instr T) → Prop
  | [] => True
  | i :: rest => (start < i.hit.at_ ∧ start < i.miss.at_) ∧ Forward (start + 1) rest

theorem Forward.append {a b : List (Instr T)} {start : Nat} (h : Forward start a)
    (g : Forward (start + a.length) b) : Forward start (a ++ b) := by
  induction a generalizing start with
  | nil => simpa using g
  | cons i a ih =>
    refine ⟨h.1, ih h.2 ?_⟩
    simpa [Nat.add_assoc, Nat.add_comm 1] using g

theorem Forward.get {a : List (Instr T)} {start : Nat} (h : Forward start a) {i : Nat}
    (g : i < a.length) : start + i < a[i].hit.at_ ∧ start + i < a[i].miss.at_ := by
  induction a generalizing start i with
  | nil => simp at g
  | cons x a ih =>
    cases i with
    | zero => simpa using h.1
    | succ i =>
      have := ih h.2 (i := i) (by simpa using g)
      simpa [Nat.add_assoc, Nat.add_comm 1] using this

mutual
theorem emit_forward (r : Row T) : ∀ (s : Scan T) {p : Nat} {hit miss : Jump}, count s ≤ p →
    p ≤ hit.at_ → p ≤ miss.at_ → Forward (p - count s) (emit r s p hit miss).1
  | .all, _, _, _, _, _, _ => by simp [emit, Forward]
  | .leaf _, p, _, _, c, h, m => by
    simp only [count] at c; simp only [emit, count, Forward, and_true]; omega
  | .not s, _, _, _, c, h, m => by
    simp only [emit, count] at c ⊢; exact emit_forward r s c m h
  | .and cs, _, _, _, c, h, m => by
    simp only [emit, count] at c ⊢; exact emitAll_forward r cs c h m
  | .or cs, _, _, _, c, h, m => by
    simp only [emit, count] at c ⊢; exact emitAny_forward r cs c h m
theorem emitAll_forward (r : Row T) : ∀ (cs : List (Scan T)) {p : Nat} {hit miss : Jump},
    count.counts cs ≤ p → p ≤ hit.at_ → p ≤ miss.at_ →
    Forward (p - count.counts cs) (emitAll r cs p hit miss).1
  | [], _, _, _, _, _, _ => by simp [emitAll, Forward]
  | c :: cs, p, hit, miss, l, h, m => by
    simp only [count.counts] at l
    have long := emitAll_length r cs p hit miss
    have entry := emitAll_entry r cs h m
    simp only [emitAll, count.counts]
    have first := emit_forward r c (p := p - (emitAll r cs p hit miss).1.length)
      (hit := (emitAll r cs p hit miss).2) (miss := miss) (by omega) (by omega) (by omega)
    have rest := emitAll_forward r cs (by omega) h m
    refine Forward.append ?_ ?_
    · rw [show p - (count c + count.counts cs) =
        p - (emitAll r cs p hit miss).1.length - count c by omega]
      exact first
    · rw [emit_length r c, show p - (count c + count.counts cs) + count c =
        p - count.counts cs by omega]
      exact rest
theorem emitAny_forward (r : Row T) : ∀ (cs : List (Scan T)) {p : Nat} {hit miss : Jump},
    count.counts cs ≤ p → p ≤ hit.at_ → p ≤ miss.at_ →
    Forward (p - count.counts cs) (emitAny r cs p hit miss).1
  | [], _, _, _, _, _, _ => by simp [emitAny, Forward]
  | c :: cs, p, hit, miss, l, h, m => by
    simp only [count.counts] at l
    have long := emitAny_length r cs p hit miss
    have entry := emitAny_entry r cs h m
    simp only [emitAny, count.counts]
    have first := emit_forward r c (p := p - (emitAny r cs p hit miss).1.length)
      (hit := hit) (miss := (emitAny r cs p hit miss).2) (by omega) (by omega) (by omega)
    have rest := emitAny_forward r cs (by omega) h m
    refine Forward.append ?_ ?_
    · rw [show p - (count c + count.counts cs) =
        p - (emitAny r cs p hit miss).1.length - count c by omega]
      exact first
    · rw [emit_length r c, show p - (count c + count.counts cs) + count c =
        p - count.counts cs by omega]
      exact rest
end

theorem compile_forward (r : Row T) (s : Scan T) : Forward 0 (compile r s).1 := by
  have := emit_forward r s (p := count s) (hit := ⟨count s, 0⟩) (miss := ⟨count s + 1, 0⟩)
    (Nat.le_refl _) (Nat.le_refl _) (Nat.le_succ _)
  simpa [compile] using this

theorem follow_forward {r : Row T} {prog : List (Instr T)} (f : Forward 0 prog) {i : Nat}
    (h : i < prog.length) : i < (follow r prog[i]).at_ := by
  have := f.get h
  unfold follow; split <;> omega

/-- Makoto `decide`: the jump for a result, unless it leads back. -/
def decide (r : Row T) (prog : List (Instr T)) (at_ : Nat) : Option Jump :=
  if h : at_ < prog.length then
    if at_ < (follow r prog[at_]).at_ then some (follow r prog[at_]) else none
  else none

/-- Makoto `step`: nothing for a number without a word. -/
def step (r : Row T) (prog : List (Instr T)) (at_ : Nat) : Option Jump :=
  if h : at_ < prog.length then if r.known prog[at_].test then decide r prog at_ else none
  else none

/-- Makoto returns a later instruction or a result. -/
theorem decide_later {r : Row T} {prog : List (Instr T)} {at_ : Nat} {j : Jump}
    (h : decide r prog at_ = some j) : at_ < prog.length ∧ at_ < j.at_ := by
  unfold decide at h
  split at h
  · split at h <;> simp at h
    subst h; exact ⟨by assumption, by assumption⟩
  · simp at h

theorem step_decide {r : Row T} {prog : List (Instr T)} {at_ : Nat} {j : Jump}
    (h : step r prog at_ = some j) : decide r prog at_ = some j := by
  unfold step at h
  split at h
  · split at h
    · exact h
    · simp at h
  · simp at h

/-- Rust `Code::run`. It makes the checks of the jump, and evaluates a direct
test with its own checks. It makes the one check of another test, asks `step`,
and evaluates a test whose value has no word without a further check. -/
def serve (r : Row T) (prog : List (Instr T)) (j : Jump) (k : Nat) : Option (Bool × Nat) :=
  (checks j.owed k).bind fun k =>
    if h : j.at_ < prog.length then
      (checks (if r.direct prog[j.at_].test then r.cost prog[j.at_].test else 1) k).bind fun k =>
        match e : (if r.direct prog[j.at_].test then none else step r prog j.at_).or
            (decide r prog j.at_) with
        | some next => serve r prog next k
        | none => none
    else some (j.at_ == prog.length, k)
termination_by prog.length - j.at_
decreasing_by
  have : decide r prog j.at_ = some next := by
    split at e
    · simpa using e
    · cases g : step r prog j.at_ with
      | none => simpa [g] using e
      | some x => rw [g, Option.some_or] at e; rw [← e]; exact step_decide g
  have := decide_later this
  omega

theorem served {r : Row T} {prog : List (Instr T)} {at_ : Nat} (c : Bool) :
    (if c then none else step r prog at_).or (decide r prog at_) = decide r prog at_ := by
  cases c
  · cases g : step r prog at_ with
    | none => simp
    | some x => simp [step_decide g]
  · simp

/-- The host and the kernel run the program. -/
theorem serve_run {r : Row T} (sound : r.Sound) {prog : List (Instr T)} (f : Forward 0 prog)
    (j : Jump) (k : Nat) : serve r prog j k = run r prog j k := by
  induction left : prog.length - j.at_ using Nat.strongRecOn generalizing j k with
  | ind left ih =>
    subst left
    rw [serve, run]
    congr 1; funext k
    by_cases h : j.at_ < prog.length
    · have next := follow_forward (r := r) f h
      have jump : decide r prog j.at_ = some (follow r prog[j.at_]) := by
        rw [decide, dif_pos h, if_pos next]
      have cost : (if r.direct prog[j.at_].test then r.cost prog[j.at_].test else 1) =
          r.cost prog[j.at_].test := by
        cases d : r.direct prog[j.at_].test
        · simp [sound.one _ d]
        · simp
      rw [dif_pos h, exec, dif_pos h, cost]
      congr 1; funext k
      rw [if_pos next]
      split
      · rename_i x e
        rw [served, jump, Option.some.injEq] at e
        subst e
        exact ih _ (by omega) _ _ rfl
      · rename_i e
        rw [served, jump] at e; simp at e
    · rw [dif_neg h, exec, dif_neg h]

/-- What the port computes for a filter is what the Rust code computes, for
every number of checks before the query is cancelled. -/
theorem port_refer (r : Row T) (sound : r.Sound) (s : Scan T) (k : Nat) :
    serve r (compile r s).1 (compile r s).2 k = refer r s k := by
  rw [serve_run sound (compile_forward r s), compile_run r]

end Kasumi.Predicate.Program
