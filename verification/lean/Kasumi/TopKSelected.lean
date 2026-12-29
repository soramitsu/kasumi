import Kasumi.TopKSelect

/-! The port makes the checks, reservations and errors of the reference and
keeps the same page, however the walk splits into batches. -/

namespace Kasumi.TopK.Selected
open Source Heap Kernel State Select

/-! The calls for one batch, one offer at a time. -/

theorem settled_cons (offers notes : List Nat) (winners : Nat → Nat) {i slot : Nat}
    (h : slot < 65536) :
    settled offers ((i * 65536 + slot) :: notes) winners =
      settled offers notes (put winners slot (place offers i)) := by
  unfold settled
  rw [List.foldl_cons, show (i * 65536 + slot) % 65536 = slot by omega,
    show (i * 65536 + slot) / 65536 = i by omega]

theorem drop_facts {offers rest : List Nat} (h : offers.drop i = o :: rest) :
    offers.drop (i + 1) = rest ∧ place offers i = o % 4294967296 := by
  have a : offers.drop (i + 1) = rest := by
    rw [← List.drop_drop, h]; rfl
  refine ⟨a, ?_⟩
  have b : offers[i]? = some o := by
    have := congrArg (·[0]?) h
    simpa using this
  simp [place, List.getD_eq_getElem?_getD, b]

variable {m : Mode} {total fuel used : Nat} {offers rest : List Nat} {h : Host}

theorem serve_none (last : offers.drop used = []) (go : ¬ finished m.limit m.descending h.scan) :
    serve m.limit total m.descending m.counted offers (fuel + 1) used h = ([], h, false) := by
  simp [serve, last, offer_nil go, settled]

theorem serve_stop (stop : finished m.limit m.descending h.scan) :
    serve m.limit total m.descending m.counted offers (fuel + 1) used h =
      (checks (min (place offers (used - 1) + 1 + m.counted.toNat) total) h.checked, h, true) := by
  simp [serve, offer_finished _ _ stop, settled]

theorem serve_corrupt (next : offers.drop used = o :: rest)
    (go : ¬ finished m.limit m.descending h.scan) (more : h.scan.left < o / 4294967296) :
    serve m.limit total m.descending m.counted offers (fuel + 1) used h =
      (checks (o % 4294967296 + 1) h.checked ++ [.corrupt], h, true) := by
  simp [serve, next, offer_corrupt go more, settled, (drop_facts next).2]

theorem serve_grow (next : offers.drop used = o :: rest)
    (go : ¬ finished m.limit m.descending h.scan) (open_ : h.scan.len < m.limit)
    (enough : ¬ h.scan.left < o / 4294967296) (count : o / 4294967296 < 268435456)
    (tie : o % 4294967296 < 1048576) (room : h.slots ≤ h.scan.len) :
    serve m.limit total m.descending m.counted offers (fuel + 1) used h =
      let r := serve m.limit total m.descending m.counted offers fuel used
        { h with slots := growth h.slots m.limit, checked := o % 4294967296 + 1 }
      (checks (o % 4294967296 + 1) h.checked ++ .grow (growth h.slots m.limit) :: r.1, r.2) := by
  rw [serve, next, offer_grow go open_ enough count tie room]
  simp [settled, (drop_facts next).2]

theorem serve_step {count tie : Nat} (next : offers.drop used = offerOf count tie :: rest)
    (go : ¬ finished m.limit m.descending h.scan) (enough : ¬ h.scan.left < count)
    (hc : count < 268435456) (ht : tie < 1048576) (room : h.scan.len < m.limit → h.scan.len < h.slots) :
    serve m.limit total m.descending m.counted offers (fuel + 1) used h =
      serve m.limit total m.descending m.counted offers (fuel + 1) (used + 1)
        (stepped m count tie h) := by
  obtain ⟨count_, place_⟩ := offer_parts (count := count) ht
  obtain ⟨tail, here⟩ := drop_facts next
  rw [← count_] at enough hc
  rw [place_] at here
  have ht' : offerOf count tie % 4294967296 < 1048576 := by rw [place_]; exact ht
  have small := m.small
  have same (slot : Nat) (k : slot < 65536) (s : Scan)
      (e : offer m.limit h.slots m.descending (offerOf count tie :: rest) used h.scan =
        (offer m.limit h.slots m.descending rest (used + 1) s).note (used * 65536 + slot)) :
      serve m.limit total m.descending m.counted offers (fuel + 1) used h =
        serve m.limit total m.descending m.counted offers (fuel + 1) (used + 1)
          { h with scan := s, winners := put h.winners slot tie } := by
    rw [serve, serve, next, tail, e]
    simp only [Out.note, settled_cons _ _ _ k, here]
  unfold stepped
  by_cases open_ : h.scan.len < m.limit
  · rw [if_pos open_]
    exact same _ (by omega) _ (offer_push go open_ enough hc ht' (by have := room open_; omega))
  · rw [if_neg open_]
    by_cases better : key m.descending count < h.scan.heap 0 / 68719476736
    · rw [if_pos better]
      exact same _ (Nat.mod_lt _ (by omega)) _
        (offer_replace go open_ enough hc ht' (by rw [count_]; exact better))
    · rw [if_neg better, serve, serve, next, tail,
        offer_pass go open_ enough hc ht' (by rw [count_]; exact better)]

/-! The filter of the walk. -/

/-- Counts outside the range cannot enter the page. -/
structure Range (m : Mode) (low span : Nat) (s : Ref) : Prop where
  covers : ∀ n < 268435456, within n low span = false → Rejected m s n
  start : m.counted = false → low = 0
  positive : m.counted = true → within 0 low span = false

theorem within_above {n low : Nat} (h : n < 268435456) (l : low ≤ 268435456) :
    within n low 268435456 = decide (low ≤ n) := by
  unfold within
  rw [Bool.eq_iff_iff, decide_eq_true_eq, decide_eq_true_eq]
  omega

theorem within_below {n span : Nat} (h : n < 268435456) : within n 0 span = decide (n < span) := by
  unfold within
  rw [Bool.eq_iff_iff, decide_eq_true_eq, decide_eq_true_eq]
  omega

theorem Range.mono {low span : Nat} {s t : Ref} (range : Range m low span s)
    (keep : ∀ n, Rejected m s n → Rejected m t n) : Range m low span t :=
  { range with covers := fun n hn out => keep n (range.covers n hn out) }

/-- The range that the walk uses after it gathered an offer. -/
theorem Range.gathered {low span count : Nat} {t : Ref} (hc : count < 268435456)
    (range : Range m low span t)
    (single : m.limit = 1 → m.counted = false ∨ m.descending = true →
      ∀ n, (if m.descending then n ≤ count else count ≤ n) → Rejected m t n) :
    let next :=
      if m.limit = 1 ∧ m.descending then (count + 1, 268435456)
      else if m.limit = 1 ∧ !m.counted then (low, count) else (low, span)
    Range m next.1 next.2 t := by
  dsimp only
  split
  next h =>
    refine ⟨fun n hn out => single h.1 (.inr h.2) n ?_, fun c => ?_, fun _ => ?_⟩
    · rw [if_pos h.2]
      rw [within_above hn (by omega)] at out
      have := of_decide_eq_false out; omega
    · have := m.counts h.2; simp [c] at this
    · rw [within_above (by omega) (by omega)]; simp
  · split
    next h =>
      have c : m.counted = false := by simpa using h.2
      have zero := range.start c
      refine ⟨fun n hn out => single h.1 (.inl c) n ?_, range.start, fun d => by simp [c] at d⟩
      rw [ascending c, if_neg (by simp)]
      rw [zero, within_below hn] at out
      have := of_decide_eq_false out; omega
    · exact range

/-- The range that the walk uses after a batch. -/
theorem Range.batch {low span : Nat} {s : Ref} {h : Host} (range : Range m low span s)
    (same : Same m tie s h) :
    let worst := documents m.descending (h.scan.heap 0)
    let next :=
      if h.scan.len = m.limit then
        if m.descending then (worst + 1, 268435456) else if m.counted then (low, span) else (low, worst)
      else (low, span)
    Range m next.1 next.2 s := by
  dsimp only
  split
  next full =>
    rw [same.len] at full
    have cut := cutoff_eq same full
    have small := root_small same full
    have bound : documents m.descending (h.scan.heap 0) < 268435456 := by
      unfold documents; split <;> omega
    rw [← cut] at bound ⊢
    cases d : m.descending with
    | true =>
      rw [d] at bound
      simp only [↓reduceIte]
      refine ⟨fun n hn out => .inr ⟨full, ?_⟩, fun c => ?_, fun _ => ?_⟩
      · rw [within_above hn (by omega)] at out
        have := of_decide_eq_false out
        rw [d, if_pos rfl]; omega
      · have := m.counts d; simp [c] at this
      · rw [within_above (by omega) (by omega)]; simp
    | false =>
      cases c : m.counted with
      | true => simpa using range
      | false =>
        have zero := range.start c
        simp only [Bool.false_eq_true, ↓reduceIte]
        refine ⟨fun n hn out => .inr ⟨full, ?_⟩, fun _ => zero, fun e => by simp [c] at e⟩
        rw [zero, within_below hn] at out
        have := of_decide_eq_false out
        rw [d, if_neg (by simp)]
        exact ⟨c, by omega⟩
  · exact range

/-! The events of a batch. -/

theorem checks_more {seen checked : Nat} (h : checked ≤ seen) :
    checks (seen + 1) checked = checks seen checked ++ [.check] := by
  unfold checks
  rw [show seen + 1 - checked = (seen - checked) + 1 by omega, List.replicate_succ']

theorem checks_done (seen : Nat) : checks seen seen = [] := by simp [checks]

theorem page_eq {s : Ref} (same : Same m tie s h) : s.page m.descending = h.page m.descending := by
  unfold Ref.page Host.page
  rw [same.len]
  apply List.map_congr_left
  intro i hi
  have hi := List.mem_range.mp hi
  have small := same.rows.small i hi
  rw [same.heap i hi, same.rows.won i hi]
  unfold pairOf rank documents top
  cases m.descending <;> simp; omega

/-- The outcome of a batch against the reference from the same entry on. -/
def Outcome (m : Mode) (tie checked total : Nat) (R : List Event × Ref) (b : Batch)
    (r : List Event × Host × Bool) : Prop :=
  if r.2.2 then
    checks tie checked ++ R.1 = r.1 ∧ R.2.page m.descending = r.2.1.page m.descending
  else ∃ s, Same m b.walked s r.2.1 ∧ ¬ decided m s ∧ Range m b.low b.span s ∧
    r.2.1.checked ≤ b.walked ∧ b.walked + b.rest.length = total ∧ (∀ c ∈ b.rest, c < 268435456) ∧
    checks tie checked ++ R.1 =
      r.1 ++ checks b.walked r.2.1.checked ++ (refer m b.rest b.walked s).1 ∧
    R.2 = (refer m b.rest b.walked s).2

theorem refer_nil (s : Ref) : refer m [] tie s = ([], s) := by
  unfold refer; split <;> rfl

theorem Outcome.before {tie checked total : Nat} {R : List Event × Ref} {b : Batch}
    {r : List Event × Host × Bool} (pre : List Event) (events : List Event) (q : Nat)
    (first : checks tie checked ++ events = pre ++ checks (tie + 1) q)
    (rest : Outcome m (tie + 1) q total R b r) :
    Outcome m tie checked total (events ++ R.1, R.2) b (pre ++ r.1, r.2) := by
  unfold Outcome at *
  dsimp only at *
  split
  next stop =>
    rw [if_pos stop] at rest
    refine ⟨?_, rest.2⟩
    rw [← rest.1, ← List.append_assoc, first, List.append_assoc]
  next go =>
    rw [if_neg go] at rest
    obtain ⟨s, same, live, range, c, len, small, e, f⟩ := rest
    refine ⟨s, same, live, range, c, len, small, ?_, f⟩
    rw [← List.append_assoc, first, List.append_assoc, e]
    simp only [List.append_assoc]

theorem serve_refer (offers : List Nat) (es : List Nat) :
    ∀ (tie room far ones low span fuel used : Nat) (s : Ref) (h : Host),
      let b := gather m.limit m.descending m.counted es tie room far ones low span
      offers.drop used = b.offers → Same m tie s h → ¬ decided m s →
      (∀ c ∈ es, c < 268435456) → tie + es.length ≤ 1048576 → h.checked ≤ tie →
      b.offers.length ≤ fuel → Range m low span s →
      Outcome m tie h.checked (tie + es.length) (refer m es tie s) b
        (serve m.limit (tie + es.length) m.descending m.counted offers (fuel + 1) used h) := by
  induction es with
  | nil =>
    intro tie room far ones low span fuel used s h b next same live small total checked _ range
    have go := fun e => live ((finished_iff same (by simp only [List.length_nil] at total; omega)).mp e)
    have e : b = ⟨[], low, span, tie, ones, []⟩ := rfl
    rw [e] at next ⊢
    rw [serve_none next go]
    exact ⟨s, same, live, range, checked, rfl, by simp, by simp, rfl⟩
  | cons count es ih =>
    intro tie room far ones low span fuel used s h b next same live small total checked enough range
    simp only [List.length_cons] at total ⊢
    have ht : tie < 1048576 := by omega
    have hc : count < 268435456 := small count (by simp)
    have small' : ∀ c ∈ es, c < 268435456 := fun c hc => small c (by simp [hc])
    have go := fun e => live ((finished_iff same (by omega)).mp e)
    have sum : tie + (es.length + 1) = tie + 1 + es.length := by omega
    have one : checks tie h.checked ++ [.check] = checks (tie + 1) h.checked :=
      (checks_more checked).symm
    by_cases end_ : far = 0 ∨ room = 0
    · have e : b = ⟨[], low, span, tie, ones, count :: es⟩ := by simp only [b, gather, if_pos end_]
      rw [e] at next ⊢
      rw [serve_none next go]
      exact ⟨s, same, live, range, checked, rfl, small, by simp, rfl⟩
    · by_cases inside : within count low span
      case neg =>
        have e : b = gather m.limit m.descending m.counted es (tie + 1) room (far - 1) ones low span := by
          simp only [b, gather, if_neg end_, if_neg inside]
        have no := range.covers count hc (by simpa using inside)
        rw [refer_rejected live no, sum]
        have rest := ih (tie + 1) room (far - 1) ones low span fuel used s h (e ▸ next)
          (same_later same) live small' (by omega) (by omega) (e ▸ enough) range
        rw [← e] at rest
        exact rest.before [] [.check] h.checked (by simpa using one)
      case pos =>
        let far' := if !m.counted ∧ count = 1 ∧
          (if !m.counted ∧ count = 1 then ones + 1 else ones) = m.limit then 0 else far - 1
        let range' :=
          if m.limit = 1 ∧ m.descending then (count + 1, 268435456)
          else if m.limit = 1 ∧ !m.counted then (low, count) else (low, span)
        let b' := gather m.limit m.descending m.counted es (tie + 1) (room - 1) far'
          (if !m.counted ∧ count = 1 then ones + 1 else ones) range'.1 range'.2
        have e : b = { b' with offers := offerOf count tie :: b'.offers } := by
          simp only [b, gather, if_neg end_, if_pos inside]; rfl
        have next' : offers.drop used = offerOf count tie :: b'.offers := by rw [next, e]
        have less : b'.offers.length < fuel := by
          rw [e] at enough; simp only [List.length_cons] at enough; omega
        have some_ : m.counted = true → 0 < count := by
          intro c
          have := range.positive c
          rcases Nat.eq_zero_or_pos count with zero | pos
          · subst zero; simp [this] at inside
          · exact pos
        obtain ⟨tail, here⟩ := drop_facts next'
        obtain ⟨count_, place_⟩ := offer_parts (count := count) ht
        rw [place_] at here
        -- Everything after the accepted offer.
        have onward (s' : Ref) (h' : Host) (fuel' : Nat) (same' : Same m (tie + 1) s' h')
            (early : h'.checked ≤ tie + 1) (fine : b'.offers.length ≤ fuel')
            (range'' : Range m range'.1 range'.2 s') :
            Outcome m (tie + 1) h'.checked (tie + 1 + es.length) (refer m es (tie + 1) s') b
              (serve m.limit (tie + 1 + es.length) m.descending m.counted offers (fuel' + 1) (used + 1) h') := by
          by_cases stop : decided m s'
          · rw [serve_stop ((finished_iff same' (by omega)).mpr stop), Nat.add_sub_cancel, here]
            unfold Outcome
            rw [if_pos rfl]
            cases es with
            | nil =>
              rw [refer_nil]
              refine ⟨?_, page_eq same'⟩
              rw [show min (tie + 1 + m.counted.toNat) (tie + 1 + [].length) = tie + 1 by
                simp only [List.length_nil]; omega]
              simp
            | cons x xs =>
              rw [refer_decided stop]
              refine ⟨?_, page_eq same'⟩
              cases c : m.counted with
              | true =>
                rw [show min (tie + 1 + true.toNat) (tie + 1 + (x :: xs).length) = tie + 1 + 1 by
                  simp only [List.length_cons, Bool.toNat_true]; omega]
                simpa using (checks_more early).symm
              | false =>
                rw [show min (tie + 1 + false.toNat) (tie + 1 + (x :: xs).length) = tie + 1 by
                  simp only [List.length_cons, Bool.toNat_false]; omega]
                simp
          · have rest := ih (tie + 1) (room - 1) far' _ range'.1 range'.2 fuel' (used + 1) s' h' tail
              same' stop small' (by omega) early fine range''
            unfold Outcome at rest ⊢
            rw [e]
            exact rest
        by_cases no : Rejected m s count
        · obtain ⟨full, _, same'⟩ := same_rejected same hc ht no some_
          have lots : ¬ h.scan.left < count := by
            cases c : m.counted with
            | true =>
              rw [same.left c]
              intro less'
              have worse := (no.resolve_left fun g => by have := some_ c; omega).2
              have worse' : m.descending = true ∧ count ≤ s.cutoff true := by
                cases d : m.descending with
                | true => rw [d] at worse; exact ⟨rfl, by simpa using worse⟩
                | false => rw [d] at worse; simp [c] at worse
              refine live (.inr ⟨full, ?_⟩)
              rw [if_pos worse'.1]; omega
            | false => have := same.ample c; unfold top at this; omega
          rw [serve_step next' go lots hc ht (by rw [same.len]; omega), refer_rejected live no, sum]
          have kept : (stepped m count tie h).checked = h.checked := by
            unfold stepped; split <;> (try split) <;> rfl
          have single : m.limit = 1 → m.counted = false ∨ m.descending = true →
              ∀ n, (if m.descending then n ≤ count else count ≤ n) → Rejected m s n := by
            intro _ _ n worse
            rcases no with zero | ⟨full, w⟩
            · have := some_ zero.1; omega
            · refine .inr ⟨full, ?_⟩
              cases d : m.descending with
              | true => rw [d] at worse w; simp only [↓reduceIte] at worse w ⊢; omega
              | false =>
                rw [d] at worse w; simp only [Bool.false_eq_true, ↓reduceIte] at worse w ⊢
                exact ⟨w.1, by omega⟩
          have rest := onward s _ fuel same' (by rw [kept]; omega) (by omega)
            (range.gathered hc single)
          rw [kept] at rest
          exact rest.before [] [.check] h.checked (by simpa using one)
        · by_cases more : m.counted = true ∧ s.left < count
          · have less' : h.scan.left < offerOf count tie / 4294967296 := by
              rw [count_, same.left more.1]; exact more.2
            rw [serve_corrupt next' go less', refer_corrupt live no more.1 more.2, place_]
            unfold Outcome
            rw [if_pos rfl, checks_more checked]
            exact ⟨by simp, page_eq same⟩
          · have fair : m.counted = true → ¬ s.left < count := fun c g => more ⟨c, g⟩
            have lots : ¬ h.scan.left < count := by
              cases c : m.counted with
              | true => rw [same.left c]; exact fair c
              | false => have := same.ample c; unfold top at this; omega
            rw [refer_taken live no fair same.bound, sum]
            by_cases grow : m.counted = true ∧ s.len < m.limit ∧ s.len = s.slots
            · obtain ⟨c, open_, tight⟩ := grow
              rw [if_pos ⟨c, open_, tight⟩]
              have same2 := same_grown same c open_ tight (tie + 1)
              have g : grown m s = { s with slots := growth s.slots m.limit } := by
                simp only [grown, if_pos (⟨c, open_, tight⟩ : _ ∧ _ ∧ _)]
              have live2 : ¬ decided m (grown m s) := by rw [g]; exact live
              have no2 : ¬ Rejected m (grown m s) count := by rw [g]; exact no
              have room2 : (grown m s).len < m.limit → (grown m s).len < (grown m s).slots := by
                rw [g]; intro _; simp only [growth]; omega
              obtain ⟨same3, keep, single⟩ := same_taken same2 hc ht no2 room2
              obtain ⟨f, rfl⟩ : ∃ f, fuel = f + 1 := ⟨fuel - 1, by omega⟩
              rw [serve_grow next' go (by rw [same.len]; exact open_) (by rw [count_]; exact lots)
                (by rw [count_]; exact hc) (by rw [place_]; exact ht)
                (by rw [same.slots, same.len]; omega), place_]
              have go2 := fun e => live2 ((finished_iff same2 (by omega)).mp e)
              rw [serve_step (h := { h with slots := growth h.slots m.limit, checked := tie + 1 })
                next' go2 lots hc ht (fun k => by
                  have := room2 (by rw [← same2.len]; exact k)
                  rw [← same2.len, ← same2.slots] at this; exact this)]
              have kept : (stepped m count tie
                  { h with slots := growth h.slots m.limit, checked := tie + 1 }).checked = tie + 1 := by
                unfold stepped; split <;> (try split) <;> rfl
              have rest := onward _ _ f same3 (by rw [kept]; omega) (by omega)
                (Range.gathered hc ((range.mono (fun n r => by rw [g]; exact r)).mono keep) single)
              rw [kept] at rest
              have := rest.before (checked := h.checked) (checks (tie + 1) h.checked ++ [.grow (growth h.slots m.limit)])
                [.check, .grow (growth s.slots m.limit)] (tie + 1)
                (by rw [checks_done, ← one, same.slots]; simp only [List.append_assoc, List.append_nil, List.cons_append, List.nil_append])
              simpa [List.append_assoc] using this
            · rw [if_neg grow]
              have g : grown m s = s := by simp only [grown, if_neg grow]
              rw [g]
              have room2 : s.len < m.limit → s.len < s.slots := by
                intro open_
                have := same.room
                cases c : m.counted with
                | true =>
                  rcases Nat.lt_or_ge s.len s.slots with k | k
                  · exact k
                  · exact absurd ⟨c, open_, by omega⟩ grow
                | false => rw [same.reserved c]; exact open_
              obtain ⟨same3, keep, single⟩ := same_taken same hc ht no room2
              rw [serve_step next' go lots hc ht (fun k => by
                have := room2 (by rw [← same.len]; exact k)
                rw [← same.len, ← same.slots] at this; exact this)]
              have kept : (stepped m count tie h).checked = h.checked := by
                unfold stepped; split <;> (try split) <;> rfl
              have rest := onward _ _ fuel same3 (by rw [kept]; omega) (by omega)
                (Range.gathered hc (range.mono keep) single)
              rw [kept] at rest
              exact rest.before [] [.check] h.checked (by simpa using one)

/-! The walk over all batches. -/

theorem gather_rest (es : List Nat) : ∀ (tie room far ones low span : Nat),
    (gather m.limit m.descending m.counted es tie room far ones low span).rest.length ≤ es.length := by
  induction es with
  | nil => intros; simp [gather]
  | cons count es ih =>
    intro tie room far ones low span
    simp only [gather]
    repeat' split
    all_goals first
      | exact Nat.le_refl _
      | exact Nat.le_succ_of_le (ih _ _ _ _ _ _)

theorem gather_less (count : Nat) (es : List Nat) (tie room far ones low span : Nat)
    (hf : far ≠ 0) (hr : room ≠ 0) :
    (gather m.limit m.descending m.counted (count :: es) tie room far ones low span).rest.length <
      (count :: es).length := by
  simp only [gather, if_neg (show ¬ (far = 0 ∨ room = 0) by omega), List.length_cons]
  split <;> exact Nat.lt_succ_of_le (gather_rest _ _ _ _ _ _ _)

theorem select_refer (fuel : Nat) : ∀ (es : List Nat) (tie far ones low span : Nat) (s : Ref) (h : Host),
    es.length < fuel → far ≠ 0 → Same m tie s h → ¬ decided m s → (∀ c ∈ es, c < 268435456) →
    tie + es.length ≤ 1048576 → h.checked = tie → Range m low span s →
    let r := select m.limit (tie + es.length) m.descending m.counted fuel es tie far ones low span h
    r.1 = (refer m es tie s).1 ∧ r.2.page m.descending = (refer m es tie s).2.page m.descending := by
  induction fuel with
  | zero => intro es _ _ _ _ _ _ _ h; omega
  | succ fuel ih =>
    intro es tie far ones low span s h long hf same live small total checked range
    cases es with
    | nil => simp only [select, ↓reduceIte, refer_nil]; exact ⟨trivial, (page_eq same).symm⟩
    | cons count rest =>
      simp only [select, if_neg (List.cons_ne_nil count rest)]
      have shorter := gather_less (m := m) count rest tie 32 far ones low span hf (by omega)
      generalize e : gather m.limit m.descending m.counted (count :: rest) tie 32 far ones low span = b
      rw [e] at shorter
      have batch : Outcome m tie h.checked (tie + (count :: rest).length)
          (refer m (count :: rest) tie s) b
          (if b.offers = [] then ([], h, false)
            else serve m.limit (tie + (count :: rest).length) m.descending m.counted b.offers
              (b.offers.length + 1) 0 h) := by
        have := serve_refer b.offers (count :: rest) tie 32 far ones low span b.offers.length 0 s h
          (by rw [e]; rfl) same live small total (by omega) (by rw [e]; exact Nat.le_refl _) range
        rw [e] at this
        split
        next none =>
          have go := fun e => live ((finished_iff same (by omega)).mp e)
          rwa [serve_none (by simp [none]) go] at this
        next => exact this
      generalize (if b.offers = [] then ([], h, false) else _ : List Event × Host × Bool) = r at batch
      unfold Outcome at batch
      split
      next stop =>
        rw [if_pos stop, checked, checks_done, List.nil_append] at batch
        exact ⟨batch.1.symm, batch.2.symm⟩
      next go =>
        rw [if_neg go, checked, checks_done, List.nil_append] at batch
        obtain ⟨s', same', live', range', _, len, small', events, final⟩ := batch
        have same'' : Same m b.walked s' { r.2.1 with checked := b.walked } :=
          ⟨same'.len, same'.slots, same'.bound, same'.room, same'.reserved, same'.left, same'.ample,
            same'.heap, same'.rows, same'.heaped⟩
        have next := range'.batch same''
        have result := ih b.rest b.walked 128 b.ones _ _ s' _ (by simp only [List.length_cons] at *; omega)
          (by omega) same'' live' small' (by omega) rfl next
        rw [len] at result
        dsimp only at result ⊢
        rw [events, final]
        exact ⟨by rw [result.1], result.2⟩

/-- The start of a scan. A counted page starts without slots and takes them as
winners arrive. The other one reserves them all. -/
def initial (m : Mode) (matched : Nat) : Ref :=
  ⟨fun _ => (0, 0), 0, matched, if m.counted then 0 else m.limit⟩

/-- The port makes the same checks, in the same places between changes of the
reservation and errors, and inserts the same winners in the same order. -/
theorem port_refer (m : Mode) (matched : Nat) (entries : List Nat) (some_ : 0 < matched)
    (small : ∀ c ∈ entries, c < 268435456) (total : entries.length ≤ 1048576) :
    let r := port m.limit matched (if m.counted then 0 else m.limit) m.descending m.counted entries
    r.1 = (refer m entries 0 (initial m matched)).1 ∧
      r.2.page m.descending = (refer m entries 0 (initial m matched)).2.page m.descending := by
  have pos := m.positive
  have same : Same m 0 (initial m matched)
      { scan := ⟨fun _ => 0, 0, if m.counted then matched else top⟩
        slots := if m.counted then 0 else m.limit, winners := fun _ => 0, checked := 0 } := {
    len := rfl
    slots := rfl
    bound := Nat.zero_le _
    room := Nat.zero_le _
    reserved := fun c => by simp [initial, c]
    left := fun c => by simp [initial, c]
    ample := fun c => by simp [c]
    heap := fun i hi => absurd hi (Nat.not_lt_zero i)
    rows := by constructor <;> intro i hi <;> exact absurd hi (Nat.not_lt_zero i)
    heaped := fun j _ hj => absurd hj (Nat.not_lt_zero j) }
  have live : ¬ decided m (initial m matched) := by
    rintro (⟨_, zero⟩ | ⟨full, _⟩)
    · simp only [initial] at zero; omega
    · simp only [initial] at full; omega
  have range : Range m m.counted.toNat top (initial m matched) := by
    refine ⟨fun n hn out => ?_, fun c => by simp [c], fun c => by simp [c, within, top]⟩
    cases c : m.counted with
    | true =>
      rw [c] at out
      have := of_decide_eq_false out
      unfold top at this
      exact .inl ⟨c, by simp only [Bool.toNat_true] at this; omega⟩
    | false =>
      rw [c] at out
      have := of_decide_eq_false out
      unfold top at this
      simp only [Bool.toNat_false] at this; omega
  have := select_refer (entries.length + 1) entries 0 32 0 m.counted.toNat top (initial m matched) _
    (by omega) (by omega) same live small (by omega) rfl range
  rw [Nat.zero_add] at this
  exact this

/-- `top_counts` in both directions, for the postings that count by their length. -/
theorem counted_eq (limit matched : Nat) (descending : Bool) (entries : List Nat)
    (positive : 0 < limit) (slots : limit ≤ 65536) (some_ : 0 < matched)
    (small : ∀ c ∈ entries, c < 268435456) (total : entries.length ≤ 1048576) :
    let rust := counted limit descending entries 0 ⟨fun _ => (0, 0), 0, matched, 0⟩
    let makoto := port limit matched 0 descending true entries
    makoto.1 = rust.1 ∧ makoto.2.page descending = rust.2.page descending :=
  port_refer ⟨limit, descending, true, positive, slots, fun _ => rfl⟩ matched entries some_ small total

/-- `whole_lowest`. The matches left play no part. -/
theorem lowest_eq (limit : Nat) (entries : List Nat) (positive : 0 < limit) (slots : limit ≤ 65536)
    (small : ∀ c ∈ entries, c < 268435456) (total : entries.length ≤ 1048576) :
    let rust := lowest limit entries 0 ⟨fun _ => (0, 0), 0, 1, limit⟩
    let makoto := port limit 1 limit false false entries
    makoto.1 = rust.1 ∧ makoto.2.page false = rust.2.page false :=
  port_refer ⟨limit, false, false, positive, slots, by simp⟩ 1 entries (by omega) small total

/-! One check for many. -/

/-- A flag that never clears is seen by the last of several checks exactly if
any of them would see it, so one check can stand for all of them. -/
theorem last_check (flag : Nat → Bool) (sticky : ∀ s t, s ≤ t → flag s → flag t) (times : List Nat)
    (last : Nat) (order : ∀ t ∈ times, t ≤ last) :
    cancelled flag (times ++ [last]) = cancelled flag [last] := by
  unfold cancelled
  rw [Bool.eq_iff_iff]
  simp only [List.any_append, List.any_cons, List.any_nil, Bool.or_false, Bool.or_eq_true,
    List.any_eq_true, or_iff_right_iff_imp]
  rintro ⟨t, ht, seen⟩
  exact sticky t last (order t ht) seen

end Kasumi.TopK.Selected
