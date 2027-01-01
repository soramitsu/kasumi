import Kasumi.DirectoryPageAccepted

namespace Kasumi.DirectoryPage
open Source

/-! Searches of an accepted page. -/

theorem Accepted.fit {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) {i : Nat} (h : i < count s) :
    Source.fits s (used s) (isLeaf s) (start s i) :=
  ⟨(page.key i h).header, page.fits i h⟩

/-- Whether an entry counts as before the bound of a search. -/
def Before (x k : Key) (exclusive : Bool) : Prop :=
  x.compare k = .lt ∨ (x.compare k = .eq ∧ exclusive = false)

/-- The limit that `floor` passes for the bound. -/
def limit (exclusive : Bool) : Nat := if exclusive then 1 else 2

theorem before_iff (x k : Key) (exclusive : Bool) :
    mark (x.compare k) < limit exclusive ↔ Before x k exclusive := by
  cases exclusive <;> cases h : x.compare k <;> simp [mark, limit, Before, h]

/-- How the generated code ranks entry `i` against the key. -/
theorem sought_eq {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) {i : Nat} (h : i < count s)
    (t r : Bytes) (kind : Nat) (kk : kind ≤ 1) (empty : kind = 0 → r = []) :
    sought s (start s i) t r kind = mark ((keyNo s i).compare (keyOf t r kind)) := by
  have ok := page.key i h
  have inside := ok.inside
  have := page.size
  have eq := keyRank_eq s (start s i) t 0 t.length r 0 r.length kind (by omega) ok.kind (by omega) (by omega)
    kk ok.marker (fun h => by simp [empty h])
  have whole (x : Bytes) : slice x 0 x.length = x := by simp [slice]
  rw [whole, whole] at eq
  exact eq

/-- A property that holds for every entry before one that has it ends at one point. -/
theorem cut_exists (P : Nat → Prop) (n : Nat) (down : ∀ i j, i < j → j < n → P j → P i) :
    ∃ m ≤ n, ∀ i < n, (P i ↔ i < m) := by
  induction n with
  | zero => exact ⟨0, by omega, fun i h => by omega⟩
  | succ n ih =>
    obtain ⟨m, hm, cut⟩ := ih fun i j h h' => down i j h (by omega)
    by_cases last : P n
    · refine ⟨n + 1, by omega, fun i h => ⟨fun _ => h, fun _ => ?_⟩⟩
      by_cases same : i = n
      · exact same ▸ last
      · exact down i n (by omega) (by omega) last
    · refine ⟨m, by omega, fun i h => ?_⟩
      by_cases same : i = n
      · subst same; exact ⟨fun h => absurd h last, fun h => by omega⟩
      · exact cut i (by omega)

theorem before_down {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (k : Key) (exclusive : Bool)
    {i j : Nat} (h : i < j) (last : j < count s) (before : Before (keyNo s j) k exclusive) :
    (keyNo s i).compare k = .lt := by
  have step := page.increasing h last
  rcases before with lt | ⟨eq, _⟩
  · exact Key.trans step lt
  · exact Key.compare_eq.mp eq ▸ step

/-- The result for the last of the first `m` entries. -/
def hit (s : Bytes) (k : Key) (m : Nat) : Nat :=
  if m = 0 then 0
  else place (start s (m - 1)) (m - 1) + if keyNo s (m - 1) = k then 4294967296 else 0

theorem scan_eq {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (t r : Bytes) (kind : Nat)
    (kk : kind ≤ 1) (empty : kind = 0 → r = []) (exclusive : Bool) (m : Nat)
    (cut : ∀ i < count s, (Before (keyNo s i) (keyOf t r kind) exclusive ↔ i < m))
    (left i stop best : Nat) (size : left = stop - i) (inside : stop ≤ count s) :
    scan s (used s) (isLeaf s) (start s i) i stop t r kind (limit exclusive) best =
      if m ≤ i ∨ stop ≤ i then best else hit s (keyOf t r kind) (min m stop) := by
  induction left generalizing i best with
  | zero => rw [scan, if_pos (by omega), if_pos (by omega)]
  | succ left ih =>
    have here : i < count s := by omega
    have rank := sought_eq page here t r kind kk empty
    have before := before_iff (keyNo s i) (keyOf t r kind) exclusive
    rw [scan, if_neg (by omega), if_neg (Decidable.not_not.mpr (page.fit here)), rank]
    by_cases past : m ≤ i
    · rw [if_pos (by have := mt (cut i here).mp (by omega); have := mt before.mp this; omega),
        if_pos (.inl past)]
    have yes := before.mpr ((cut i here).mpr (by omega))
    have goal : (if m ≤ i ∨ stop ≤ i then best else hit s (keyOf t r kind) (min m stop)) =
      hit s (keyOf t r kind) (min m stop) := if_neg (by omega)
    rw [goal, if_neg (Nat.not_le.mpr yes)]
    by_cases equal : keyNo s i = keyOf t r kind
    · have eq := Key.compare_eq.mpr equal
      rw [eq, if_pos (by rfl)]
      have last : min m stop = i + 1 := by
        refine Nat.le_antisymm (Nat.le_of_not_lt fun more => ?_) (by omega)
        have := before_down page _ exclusive (Nat.lt_succ_self i) (by omega) ((cut (i + 1) (by omega)).mpr (by omega))
        rw [eq] at this; cases this
      rw [last, hit, if_neg (by omega), Nat.add_sub_cancel, if_pos equal]
    · have differ : mark ((keyNo s i).compare (keyOf t r kind)) ≠ 1 := fun one =>
        equal (Key.compare_eq.mp (mark_inj.mp (show _ = mark .eq from one)))
      rw [if_neg differ]
      have := ih (i + 1) (place (start s i) i) (by omega)
      simp only [start, entryAt] at this ⊢
      rw [this]
      split
      · rw [show min m stop = i + 1 by omega, hit, if_neg (by omega), Nat.add_sub_cancel, if_neg equal]
        rfl
      · rfl

/-! The samples that validation stores. -/

theorem start_small {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) {i : Nat} (h : i < count s) :
    64 ≤ start s i ∧ start s i < 65536 := by
  have := (page.key i h).header; have := page.size; have := start_low s i
  omega

theorem sample_eq {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) :
    sample (samples s (isLeaf s) (count s)) 0 = start s (count s - 1) ∧
      sample (samples s (isLeaf s) (count s)) 1 = start s (count s / 4) ∧
      sample (samples s (isLeaf s) (count s)) 2 = start s (count s / 2) ∧
      sample (samples s (isLeaf s) (count s)) 3 = start s (3 * count s / 4) := by
  have := page.some
  have a := start_small page (i := count s - 1) (by omega)
  have b := start_small page (i := count s / 4) (by omega)
  have c := start_small page (i := count s / 2) (by omega)
  have d := start_small page (i := 3 * count s / 4) (by omega)
  simp only [start] at a b c d ⊢
  generalize whole : samples s (isLeaf s) (count s) = x
  rw [show sample x 0 = x % 65536 from rfl, show sample x 1 = x / 65536 % 65536 from rfl,
    show sample x 2 = x / 4294967296 % 65536 from rfl, show sample x 3 = x / 281474976710656 % 65536 from rfl]
  simp only [samples] at whole
  omega

theorem seek_eq {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (t r : Bytes) (kind : Nat)
    (kk : kind ≤ 1) (empty : kind = 0 → r = []) (exclusive : Bool) (m : Nat) (hm : m ≤ count s)
    (cut : ∀ i < count s, (Before (keyNo s i) (keyOf t r kind) exclusive ↔ i < m)) :
    seek s (samples s (isLeaf s) (count s)) t r kind (limit exclusive) (used s) (isLeaf s) (count s) =
      hit s (keyOf t r kind) m := by
  have some := page.some
  have all (i stop : Nat) (low : i ≤ m) (h : stop ≤ count s) :=
    scan_eq page t r kind kk empty exclusive m cut (stop - i) i stop 0 rfl h
  have half (i : Nat) (h : i < count s) : (sought s (start s i) t r kind < limit exclusive) ↔ i < m := by
    rw [sought_eq page h t r kind kk empty, before_iff, cut i h]
  obtain ⟨-, s1, s2, s3⟩ := sample_eq page
  simp only [seek]
  split
  · have := all 0 (count s) (by omega) (Nat.le_refl _)
    simp only [start, entryAt] at this
    rw [this]
    split
    · rw [show m = 0 by omega, hit, if_pos rfl]
    · rw [Nat.min_eq_left hm]
  rename_i large
  rw [if_neg (by rw [s2]; exact Decidable.not_not.mpr (page.fit (by omega))), s1, s2, s3]
  by_cases upper : count s / 2 < m
  · rw [if_pos ((half _ (by omega)).mpr upper), narrow,
      if_neg (Decidable.not_not.mpr (page.fit (by omega)))]
    by_cases last : 3 * count s / 4 < m
    · rw [if_pos ((half _ (by omega)).mpr last), all _ _ (by omega) (Nat.le_refl _), if_neg (by omega),
        Nat.min_eq_left hm]
    · rw [if_neg (mt (half _ (by omega)).mp last), all _ _ (by omega) (by omega), if_neg (by omega),
        Nat.min_eq_left (by omega)]
  · rw [if_neg (mt (half _ (by omega)).mp upper), narrow,
      if_neg (Decidable.not_not.mpr (page.fit (by omega)))]
    by_cases last : count s / 4 < m
    · rw [if_pos ((half _ (by omega)).mpr last), all _ _ (by omega) (by omega), if_neg (by omega),
        Nat.min_eq_left (by omega)]
    · have := all 0 (count s / 4) (by omega) (by omega)
      simp only [start, entryAt] at this
      rw [if_neg (mt (half _ (by omega)).mp last), this]
      split
      · rw [show m = 0 by omega, hit, if_pos rfl]
      · rw [Nat.min_eq_left (by omega)]

theorem cut_of {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (k : Key) (exclusive : Bool) :
    ∃ m ≤ count s, ∀ i < count s, (Before (keyNo s i) k exclusive ↔ i < m) :=
  cut_exists _ _ fun _ _ h last before => .inl (before_down page k exclusive h last before)

/-- The windowed search of an accepted page returns the last entry before the
bound, with a mark if it has the key, or zero if there is none. -/
theorem floor_finds {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (t r : Bytes) (kind : Nat)
    (kk : kind ≤ 1) (empty : kind = 0 → r = []) (exclusive : Bool) :
    (floor s (samples s (isLeaf s) (count s)) t r kind exclusive = 0 ∧
      ∀ i < count s, ¬Before (keyNo s i) (keyOf t r kind) exclusive) ∨
    ∃ i < count s, Before (keyNo s i) (keyOf t r kind) exclusive ∧
      (∀ j, i < j → j < count s → ¬Before (keyNo s j) (keyOf t r kind) exclusive) ∧
      floor s (samples s (isLeaf s) (count s)) t r kind exclusive =
        place (start s i) i + if keyNo s i = keyOf t r kind then 4294967296 else 0 := by
  obtain ⟨m, hm, cut⟩ := cut_of page (keyOf t r kind) exclusive
  have eq := seek_eq page t r kind kk empty exclusive m hm cut
  change floor s (samples s (isLeaf s) (count s)) t r kind exclusive = _ at eq
  by_cases none' : m = 0
  · refine .inl ⟨by rw [eq, none', hit, if_pos rfl], fun i h before => ?_⟩
    have := (cut i h).mp before; omega
  · refine .inr ⟨m - 1, by omega, (cut _ (by omega)).mpr (by omega), fun j h last before => ?_, ?_⟩
    · have := (cut j last).mp before; omega
    · rw [eq, hit, if_neg none']

/-- The windowed search returns what a scan of all entries returns. -/
theorem floor_linear {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (t r : Bytes) (kind : Nat)
    (kk : kind ≤ 1) (empty : kind = 0 → r = []) (exclusive : Bool) :
    floor s (samples s (isLeaf s) (count s)) t r kind exclusive =
      scan s (used s) (isLeaf s) 64 0 (count s) t r kind (limit exclusive) 0 := by
  obtain ⟨m, hm, cut⟩ := cut_of page (keyOf t r kind) exclusive
  have eq := seek_eq page t r kind kk empty exclusive m hm cut
  change floor s (samples s (isLeaf s) (count s)) t r kind exclusive = _ at eq
  have all := scan_eq page t r kind kk empty exclusive m cut (count s) 0 (count s) 0 rfl (Nat.le_refl _)
  simp only [start, entryAt] at all
  rw [eq, all]
  split
  · have := page.some; rw [show m = 0 by omega, hit, if_pos rfl]
  · rw [Nat.min_eq_left hm]

/-! Entries by number. -/

theorem hop_eq {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (i left : Nat)
    (h : i + left ≤ count s) :
    hop s (used s) (isLeaf s) (start s i) left = start s (i + left) := by
  induction left generalizing i with
  | zero => rfl
  | succ left ih =>
    rw [hop, if_neg (Decidable.not_not.mpr (page.fit (i := i) (by omega)))]
    have := ih (i + 1) (by omega)
    rw [show i + 1 + left = i + (left + 1) by omega] at this
    exact this

/-- `nth` returns where entry `index` starts, or zero past the last entry. -/
theorem nth_finds {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (index : Nat) :
    nth s (samples s (isLeaf s) (count s)) index = if index < count s then start s index else 0 := by
  obtain ⟨s0, s1, s2, s3⟩ := sample_eq page
  change nthAt s _ index (used s) (isLeaf s) (count s) = _
  rw [nthAt]
  by_cases past : index ≥ count s
  · rw [if_pos past, if_neg (by omega)]
  rw [if_neg past, if_pos (show index < count s by omega)]
  split; · rename_i zero; subst zero; rfl
  split; · rename_i last; rw [s0, ← last]
  split; · rw [s3, hop_eq page _ _ (by omega)]; congr 1; omega
  split; · rw [s2, hop_eq page _ _ (by omega)]; congr 1; omega
  split; · rw [s1, hop_eq page _ _ (by omega)]; congr 1; omega
  have := hop_eq page 0 index (by omega)
  rw [Nat.zero_add] at this
  exact this

end Kasumi.DirectoryPage
