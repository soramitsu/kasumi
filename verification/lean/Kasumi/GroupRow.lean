import Kasumi.GroupRowSource

namespace Kasumi.GroupRow
open Source
open GroupProbe.Source (Failure)
open GroupCutoff.Source (maxWord)

theorem inline_eq (i : UInt64) (ord : Ordering) :
    inlineBatch i = makoto.more i.toNat ∧ inlineEdge i = makoto.probe i.toNat ∧
    inlinePresent ord = makoto.above ord := by
  refine ⟨?_, ?_, ?_⟩
  · rw [Bool.eq_iff_iff]
    simp [inlineBatch, UInt64.lt_iff_toNat_lt, makoto, batch]
  · rw [Bool.eq_iff_iff]
    simp [inlineEdge, UInt64.lt_iff_toNat_lt, makoto, edge]
  · cases ord <;> decide

/-- Both generated wrapping subtractions are guarded, even for invalid partitions. -/
theorem inline_net (n z m : UInt64) :
    (inlineNet n z m).toNat = net n.toNat z.toNat m.toNat := by
  unfold inlineNet net
  by_cases hz : z ≤ n
  · simp only [UInt64.not_lt.mpr hz, Nat.not_lt_of_ge (UInt64.le_iff_toNat_le.mp hz), if_false]
    rw [← UInt64.toNat_sub_of_le _ _ hz]
    by_cases hm : m ≤ n-z
    · simp only [UInt64.not_lt.mpr hm, Nat.not_lt_of_ge (UInt64.le_iff_toNat_le.mp hm),
        if_false, UInt64.toNat_sub_of_le _ _ hm]
    · simp [UInt64.le_iff_toNat_le] at hm
      simp [UInt64.lt_iff_toNat_lt, hm]
  · simp [UInt64.le_iff_toNat_le] at hz
    simp [UInt64.lt_iff_toNat_lt, hz]

structure Exact (d : Policy) : Prop where
  more : ∀ i, d.more i = decide (i < 32)
  add : ∀ n k, n + k ≤ maxWord → d.add n k = n + k
  reject : ∀ n cap, d.reject n cap = decide (n > cap)
  direction : ∀ hi lo, d.direction hi lo = if hi then 1 else if lo then 2 else 0
  probe : ∀ i, d.probe i = decide (i < 8)
  above : ∀ ord, d.above ord = (ord == .gt)
  extend : ∀ n k, n + k ≤ maxWord → d.extend n k = n + k
  subtract : ∀ n z m, d.subtract n z m = n - z - m

theorem exact_makoto : Exact makoto where
  more i := by rw [Bool.eq_iff_iff]; simp [makoto, batch]
  add := GroupRange.exact_makoto.rows
  reject := GroupRange.exact_makoto.over
  direction hi lo := by cases hi <;> cases lo <;> decide
  probe i := by rw [Bool.eq_iff_iff]; simp [makoto, edge]
  above ord := by cases ord <;> decide
  extend := GroupRange.exact_makoto.rows
  subtract n z m := by
    simp only [makoto, net]
    split
    · omega
    · split <;> omega

theorem exact_rust : Exact rust where
  more _ := rfl
  add _ _ _ := rfl
  reject _ _ := rfl
  direction _ _ := rfl
  probe _ := rfl
  above _ := rfl
  extend _ _ _ := rfl
  subtract _ _ _ := rfl

def mass : List Key → Nat
  | [] => 0
  | k :: ks => if k.order = .gt then k.rows + mass ks else mass ks

def matching : List Key → Nat
  | [] => 0
  | k :: ks => if k.order = .gt ∧ k.hit then k.rows + matching ks else matching ks

def skipped : List Key → Nat
  | [] => 0
  | k :: ks => if k.order = .gt ∧ k.hit then 0 else skipped ks + 1

/-- At either eligible edge, after the first hit the remainder of the
    non-null domain belongs to the range. -/
def Ordered : List Key → Prop
  | [] => True
  | k :: ks => (k.order = .gt → k.hit → mass ks = matching ks) ∧ Ordered ks

theorem matching_le (ks : List Key) : matching ks ≤ mass ks := by
  induction ks with
  | nil => simp [matching, mass]
  | cons k ks ih =>
    by_cases h : k.order = .gt
    · simp [matching, mass, h]; split <;> omega
    · simp [matching, mass, h, ih]

variable {d : Policy}

/-- The eighth probe may terminate, but eight skipped entries exhaust
    the probe even at the end of the dictionary. -/
theorem excluded_eq (e : Exact d) (ks : List Key) (i n : Nat) (ord : Ordered ks)
    (fits : n + mass ks ≤ maxWord) :
    excluded d i n ks =
      if i + skipped ks < 8 then some (n + (mass ks - matching ks)) else none := by
  induction ks generalizing i n with
  | nil => simp [excluded, e.probe, skipped, matching, mass]
  | cons k ks ih =>
    rw [Ordered] at ord
    rw [excluded, e.probe, e.above]
    by_cases slot : i < 8
    · have step : i + (skipped ks + 1) = i + 1 + skipped ks := by omega
      by_cases gt : k.order = .gt
      · simp only [mass, gt, if_true] at fits
        by_cases hit : k.hit
        · simp [slot, skipped, matching, mass, gt, hit, ord.1 gt hit]
        · have sum : n + k.rows ≤ maxWord := by omega
          have sub := matching_le ks
          have diff : n + (k.rows + mass ks - matching ks) =
              n + k.rows + (mass ks - matching ks) := by omega
          simp [slot, gt, hit, skipped, matching, mass, step, diff, e.extend _ _ sum,
            ih (i+1) (n+k.rows) ord.2 (by omega)]
      · simp only [mass, gt, if_false] at fits
        simp [slot, gt, skipped, matching, mass, step, ih (i+1) n ord.2 fits]
    · have stop : ¬ i + skipped (k :: ks) < 8 := by omega
      simp [stop, slot]

def edgeKeys (w : Window) := if w.upper then w.entries else w.entries.reverse

/-- Counts are for a single immutable dictionary. Missing rows are
    outside presence. The selected, disjoint postings supply exactly
    the matching rows. Order is needed only for an eligible probe. -/
structure Valid (w : Window) (ps : List Nat) : Prop where
  fits : w.size ≤ maxWord
  size : w.size = w.nulls + mass (edgeKeys w)
  selected : ps.sum = matching (edgeKeys w)
  ordered : w.upper ∨ w.lower → Ordered (edgeKeys w)

variable {w : Window} {ps : List Nat}

theorem selected_fits (v : Valid w ps) : ps.sum ≤ maxWord := by
  rw [v.selected]
  exact Nat.le_trans (matching_le (edgeKeys w)) (by have := v.size; have := v.fits; omega)

/-- A successful probe makes both subtractions in the Rust reference
    exact. Missing and null rows cannot inflate the excluded mass. -/
theorem complement_safe (e : Exact d) (v : Valid w ps) (eligible : w.upper ∨ w.lower)
    (m : Nat) (done : excluded d 0 0 (edgeKeys w) = some m) :
    w.nulls ≤ w.size ∧ m ≤ w.size - w.nulls ∧ w.size - w.nulls - m = ps.sum := by
  have sz := v.size
  have total := v.fits
  have le := matching_le (edgeKeys w)
  rw [excluded_eq e _ _ _ (v.ordered eligible) (by omega)] at done
  rw [v.selected]
  split at done
  · simp only [Option.some.injEq] at done
    omega
  · contradiction

theorem shortcut_eq (e : Exact d) (v : Valid w ps) :
    shortcut d w =
      if (w.upper ∨ w.lower) ∧ skipped (edgeKeys w) < 8 then some ps.sum else none := by
  by_cases eligible : w.upper ∨ w.lower
  · have bound : 0 + mass (edgeKeys w) ≤ maxWord := by have := v.size; have := v.fits; omega
    have dir : shortcut d w =
        (excluded d 0 0 (edgeKeys w)).map (d.subtract w.size w.nulls) := by
      cases h : w.upper
      · have lo := eligible.resolve_left (by simp [h])
        simp [shortcut, e.direction, edgeKeys, h, lo]
      · simp [shortcut, e.direction, edgeKeys, h]
    rw [dir, excluded_eq e _ _ _ (v.ordered eligible) bound]
    have le := matching_le (edgeKeys w)
    simp only [Nat.zero_add, eligible, true_and]
    split
    · simp only [Option.map_some, e.subtract, Option.some.injEq, v.selected]
      have := v.size
      omega
    · rfl
  · simp [shortcut, e.direction, show w.upper = false by simp_all,
      show w.lower = false by simp_all]

theorem chunks_eq (e : Exact d) (i n : Nat) (fit : n + ps.sum ≤ maxWord) :
    chunks d i n ps = chunks rust i n ps := by
  induction ps generalizing i n with
  | nil => simp [chunks, e.more, exact_rust.more]
  | cons p ps ih =>
    rw [List.sum_cons] at fit
    have bound : n + p + ps.sum ≤ maxWord := by omega
    simp only [chunks, e.more, exact_rust.more]
    rw [e.add n p (by omega), exact_rust.add n p (by omega),
      ih _ _ bound, ih _ _ bound]

theorem short (e : Exact d) (i n : Nat) (fit : n + ps.sum ≤ maxWord)
    (small : i + ps.length < 32) : chunks d i n ps = [n + ps.sum] := by
  induction ps generalizing i n with
  | nil => simp [chunks, e.more, show i < 32 by simpa using small]
  | cons p ps ih =>
    rw [List.sum_cons] at fit ⊢
    rw [List.length_cons] at small
    rw [chunks, e.more, if_pos (decide_eq_true (by omega)), e.add _ _ (by omega),
        ih _ _ (by omega) (by omega), Nat.add_assoc]

/-- A failed probe resumes with exactly the suffix following the
    consumed batch. An empty suffix triggers the final poll too. -/
theorem split_batch (e : Exact d) (i n : Nat) (first rest : List Nat)
    (fit : n + first.sum + rest.sum ≤ maxWord) (full : i + first.length = 32) :
    chunks d i n (first ++ rest) =
      (n+first.sum) :: chunks d 0 (n+first.sum) rest := by
  induction first generalizing i n with
  | nil =>
    have h : i = 32 := by simpa using full
    cases rest <;> simp [chunks, e.more, h]
  | cons p first ih =>
    rw [List.sum_cons] at fit ⊢
    rw [List.length_cons] at full
    rw [List.cons_append, chunks, e.more, if_pos (decide_eq_true (by omega)),
        e.add _ _ (by omega), ih _ _ (by omega) (by omega), Nat.add_assoc n]

theorem checkpoints (e : Exact d) (i n : Nat) (fit : n + ps.sum ≤ maxWord) :
    ∃ xs, chunks d i n ps = xs ++ [n+ps.sum] ∧ ∀ x ∈ xs, x ≤ n + ps.sum := by
  induction ps generalizing i n with
  | nil =>
    by_cases h : d.more i
    · exact ⟨[], by simp [chunks, h]⟩
    · exact ⟨[n], by simp [chunks, h]⟩
  | cons p ps ih =>
    rw [List.sum_cons] at fit ⊢
    rw [chunks, e.add _ _ (by omega), ← Nat.add_assoc]
    split
    · exact ih _ _ (by omega)
    · obtain ⟨xs, hx, le⟩ := ih 1 (n+p) (by omega)
      exact ⟨n :: xs, by rw [hx, List.cons_append], by simp only [List.forall_mem_cons]; exact ⟨by omega, le⟩⟩

/-- Short scans never attempt a probe, even on eligible bounds. -/
theorem charges_short (e : Exact d) (v : Valid w ps) (small : ps.length < 32) :
    charges d w ps = [ps.sum] := by
  unfold charges
  rw [short e _ _ (by simpa using selected_fits v) (by simpa using small), Nat.zero_add]

/-- Poll the full prefix, then poll the complement total or continue
    scanning the strict suffix without a second attempt. -/
theorem after_batch (e : Exact d) (first rest : List Nat) (v : Valid w (first ++ rest))
    (full : first.length = 32) :
    charges d w (first ++ rest) =
      first.sum :: (if (w.upper ∨ w.lower) ∧ skipped (edgeKeys w) < 8
        then [(first ++ rest).sum] else chunks d 0 first.sum rest) := by
  have fits := selected_fits v
  rw [List.sum_append] at fits
  obtain ⟨xs, hx, _⟩ := checkpoints (ps := rest) e 0 first.sum fits
  unfold charges
  rw [split_batch e _ _ first rest (by simpa using fits) (by simpa using full),
      Nat.zero_add, hx, shortcut_eq e v]
  by_cases tail : (w.upper ∨ w.lower) ∧ skipped (edgeKeys w) < 8
  · rw [if_pos tail, if_pos tail]; cases xs <;> rfl
  · rw [if_neg tail, if_neg tail]; cases xs <;> rfl

theorem charges_eq (e : Exact d) (v : Valid w ps) : charges d w ps = charges rust w ps := by
  unfold charges
  rw [chunks_eq e _ _ (by simpa using selected_fits v), shortcut_eq e v, shortcut_eq exact_rust v]

theorem charges_end (e : Exact d) (v : Valid w ps) :
    ∃ xs, charges d w ps = xs ++ [ps.sum] ∧ ∀ x ∈ xs, x ≤ ps.sum := by
  obtain ⟨xs, hx, le⟩ := checkpoints (ps := ps) e 0 0 (by simpa using selected_fits v)
  rw [Nat.zero_add] at hx le
  unfold charges
  rw [hx, shortcut_eq e v]
  by_cases tail : (w.upper ∨ w.lower) ∧ skipped (edgeKeys w) < 8
  · rw [if_pos tail]
    cases xs with
    | nil => exact ⟨[], by simp⟩
    | cons n xs =>
      have first := le n (by simp)
      cases xs <;> exact ⟨[n], by simp [first]⟩
  · rw [if_neg tail]
    refine ⟨xs, ?_, le⟩
    cases xs with
    | nil => rfl
    | cons n xs => cases xs <;> rfl

theorem increment_fits (e : Exact d) (i : Nat) (live : d.more i ∨ d.probe i) :
    i + 1 ≤ maxWord := by
  rw [e.more, e.probe, decide_eq_true_eq, decide_eq_true_eq] at live
  unfold maxWord
  omega

theorem run_eq (e : Exact d) (cap : Nat) (poll : Nat → Bool) (j : Nat) (ns : List Nat) :
    run d cap poll j ns = run rust cap poll j ns := by
  induction ns generalizing j with
  | nil => rfl
  | cons n ns ih => simp only [run, e.reject, exact_rust.reject, ih]

theorem row_count_eq (v : Valid w ps) (cap : Nat) (poll : Nat → Bool) :
    rowCount makoto cap poll (some w) ps = rowCount rust cap poll (some w) ps := by
  simp only [rowCount, charges_eq exact_makoto v, run_eq exact_makoto]

theorem no_bounds (cap : Nat) (poll : Nat → Bool) :
    rowCount d cap poll none ps = if poll 0 then .ok 0 else .error .cancelled := rfl

theorem run_ok (e : Exact d) (cap n m j : Nat) (poll : Nat → Bool) (xs : List Nat)
    (le : ∀ x ∈ xs, x ≤ n) :
    run d cap poll j (xs ++ [n]) = .ok m ↔
      m = n ∧ n ≤ cap ∧ ∀ k, j ≤ k → k ≤ j + xs.length → poll k := by
  induction xs generalizing j with
  | nil => simp [run, e.reject]; grind
  | cons x xs ih =>
    rw [List.forall_mem_cons] at le
    have live : (xs ++ [n]).isEmpty = false := by cases xs <;> rfl
    rw [List.cons_append, run, e.reject, List.length_cons]
    simp only [live, Bool.false_eq_true, if_false]
    specialize ih (j+1) le.2
    split
    · split
      · simp only [reduceCtorEq, false_iff]
        rename_i bad
        rw [decide_eq_true_eq] at bad
        intro h
        omega
      · rw [ih]
        constructor
        · rintro ⟨rfl, hc, hp⟩
          refine ⟨rfl, hc, fun k lo hi => ?_⟩
          by_cases eq : k = j
          · subst k; assumption
          · exact hp k (by omega) (by omega)
        · rintro ⟨eq, hc, hp⟩
          exact ⟨eq, hc, fun k lo hi => hp k (by omega) (by omega)⟩
    · simp only [reduceCtorEq, false_iff]
      intro h
      exact ‹¬poll j = true› (h.2.2 j (by omega) (by omega))

theorem row_count_iff (e : Exact d) (v : Valid w ps) (cap m : Nat) (poll : Nat → Bool) :
    rowCount d cap poll (some w) ps = .ok m ↔
      m = ps.sum ∧ ps.sum ≤ cap ∧ ∀ k, k ≤ (charges d w ps).length → poll k := by
  obtain ⟨xs, hx, le⟩ := charges_end e v
  rw [rowCount, hx, List.length_append, List.length_singleton]
  split
  · rw [run_ok e _ _ _ _ _ _ le]
    constructor
    · rintro ⟨rfl, hc, hp⟩
      refine ⟨rfl, hc, fun k hi => ?_⟩
      by_cases eq : k = 0
      · subst k; assumption
      · exact hp k (by omega) (by omega)
    · rintro ⟨eq, hc, hp⟩
      exact ⟨eq, hc, fun k _ hi => hp k (by omega)⟩
  · simp only [reduceCtorEq, false_iff]
    intro h
    exact ‹¬poll 0 = true› (h.2.2 0 (by omega))

theorem first_stop (e : Exact d) (cap j n : Nat) (poll : Nat → Bool)
    (xs ys : List Nat) (ok : ∀ k, j ≤ k → k < j + xs.length → poll k)
    (fit : ∀ x ∈ xs, x ≤ cap)
    (stop : poll (j + xs.length) = false ∨ n > cap) :
    run d cap poll j (xs ++ n :: ys) =
      .error (if poll (j + xs.length) then .budget else .cancelled) := by
  induction xs generalizing j with
  | nil =>
    simp only [List.nil_append, List.length_nil, Nat.add_zero, run, e.reject] at stop ⊢
    cases p : poll j <;> simp_all
  | cons x xs ih =>
    simp only [List.length_cons] at ok stop
    rw [List.forall_mem_cons] at fit
    have live : (xs ++ n :: ys).isEmpty = false := by cases xs <;> rfl
    rw [List.cons_append, run, if_pos (ok j (by omega) (by omega)), e.reject,
      if_neg (by simp [fit.1]), live, if_neg (by decide), List.length_cons,
      show j + (xs.length + 1) = j + 1 + xs.length by omega]
    apply ih _ (fun k lo hi => ok k (by omega) (by omega)) fit.2
    rwa [show j + 1 + xs.length = j + (xs.length + 1) by omega]

theorem cancelled_entry (d : Policy) (cap : Nat) (poll : Nat → Bool)
    (bounds : Option Window) (stop : poll 0 = false) :
    rowCount d cap poll bounds ps = .error .cancelled := by
  simp [rowCount, stop]

theorem row_count_stop (e : Exact d) (cap n : Nat) (poll : Nat → Bool)
    (xs ys : List Nat) (trace : charges d w ps = xs ++ n :: ys)
    (ok : ∀ k, k ≤ xs.length → poll k) (fit : ∀ x ∈ xs, x ≤ cap)
    (stop : poll (1 + xs.length) = false ∨ n > cap) :
    rowCount d cap poll (some w) ps =
      .error (if poll (1 + xs.length) then .budget else .cancelled) := by
  simp only [rowCount, ok 0 (by omega), if_true, trace]
  exact first_stop e cap 1 n poll xs ys (fun k _ hi => ok k (by omega)) fit stop

end Kasumi.GroupRow
