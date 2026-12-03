import Kasumi.QuorumReadSource
import Std

/-! ReadIndex confirmation and local application. Configurations are the voters
of OpenRaft's effective membership. A grant list comes from its BTreeSet.
Network peer identity, persistent Raft safety and state-machine application
remain dependencies. Node IDs and terms use their production widths. -/
namespace Kasumi.QuorumRead

def counted (voters grants : List Node) := grants.filter voters.contains

theorem count_exact (voters grants : List Node) (n : Nat) (prior : n ≤ voters.length) :
    countLoop voters n grants = true ↔ voters.length < n + 2*(counted voters grants).length := by
  induction grants generalizing n with
  | nil => simp [countLoop,counted,prior]
  | cons g rest ih =>
    cases hm : voters.contains g with
    | false => simpa only [countLoop, hm, Bool.false_eq_true, if_false, counted, List.filter_cons] using ih n prior
    | true =>
      simp only [countLoop, hm, if_true, counted, List.filter_cons, List.length_cons]
      by_cases wins : voters.length < n + 2
      · rw [if_pos wins]; simp; omega
      · rw [if_neg wins]
        have more := ih (n+2) (by omega)
        unfold counted at more
        rw [more]
        omega

private theorem count_flip (v a : List Node) (uv : v.Nodup) (ua : a.Nodup) :
    (counted v a).length = (counted a v).length := by
  apply List.Perm.length_eq
  apply List.perm_iff_count.mpr
  intro k
  have ha : (counted v a).Nodup := ua.filter _
  have hv : (counted a v).Nodup := uv.filter _
  rw [ha.count, hv.count]
  simp [counted,and_comm]

private theorem disjoint_sizes (v : List Node) (p q : Node → Bool)
    (h : ∀ i ∈ v, p i → q i = false) : (v.filter p).length + (v.filter q).length ≤ v.length := by
  induction v with
  | nil => simp
  | cons i v ih =>
    have tail := ih fun n hn => h n (by simp [hn])
    have here := h i (by simp)
    cases hp : p i <;> cases hq : q i <;> simp_all <;> omega

theorem joint_intersection (configs₁ configs₂ : List (List Node)) (shared grants₁ grants₂ : List Node)
    (first : quorum configs₁ grants₁) (second : quorum configs₂ grants₂)
    (shared₁ : shared ∈ configs₁) (shared₂ : shared ∈ configs₂)
    (v : shared.Nodup) (unique₁ : grants₁.Nodup) (unique₂ : grants₂.Nodup) :
    ∃ id ∈ shared, id ∈ grants₁ ∧ id ∈ grants₂ := by
  have one := (count_exact shared grants₁ 0 (by omega)).mp (List.all_eq_true.mp first shared shared₁)
  have two := (count_exact shared grants₂ 0 (by omega)).mp (List.all_eq_true.mp second shared shared₂)
  rw [count_flip _ _ v unique₁] at one
  rw [count_flip _ _ v unique₂] at two
  apply Classical.byContradiction
  intro none
  have disjoint : ∀ i ∈ shared, grants₁.contains i → grants₂.contains i = false := by
    intro i hi present
    by_cases absent : i ∈ grants₂
    · exact False.elim (none ⟨i,hi,by simpa using present,absent⟩)
    · simpa using absent
  have bound := disjoint_sizes shared _ _ disjoint
  unfold counted at one two
  omega

/-- Option ordering used on the Raft last_applied and read_log_id indices. -/
def reached : Option UInt64 → Option UInt64 → Bool
  | _, none => true
  | some localIndex, some wanted => wanted ≤ localIndex
  | none, some _ => false

structure Round where
  /-- Leader reads sample here inside barrier_until. Follower reads use the
  initial term of observation_barrier. A leader can be elected between outer
  observation routing and barrier_until taking its own sample. -/
  startTerm : UInt64
  answerTerm : UInt64
  localTerm : UInt64
  finalTerm : UInt64
  grants : List Node
  readIndex : Option UInt64
  applied : Option UInt64
  running : Bool
  accessOK : Bool
  noSealOrTimeout : Bool

def accept (clusters : List (List Node)) (r : Round) : Bool :=
  quorum clusters r.grants && r.startTerm == r.answerTerm && r.startTerm == r.localTerm &&
    r.startTerm == r.finalTerm && reached r.applied r.readIndex && r.running && r.accessOK && r.noSealOrTimeout

theorem applied_before_release (clusters : List (List Node)) (r : Round)
    (ok : accept clusters r) (idx : UInt64) (requested : r.readIndex = some idx) :
    quorum clusters r.grants ∧ r.answerTerm = r.startTerm ∧ r.localTerm = r.startTerm ∧
    r.finalTerm = r.startTerm ∧ ∃ applied, r.applied = some applied ∧ idx ≤ applied := by
  cases ha : r.applied <;> simp [accept,reached,ha,requested] at ok ⊢ <;> grind

/-- Two released read rounds that share a voting configuration have a real
common voting member. One node repeated in a transport transcript cannot stand
in for two acknowledgements because the collector stores grants in a set. -/
theorem released_rounds_share_voter (left right : List (List Node)) (a b : Round) (v : List Node)
    (ra : accept left a) (rb : accept right b) (l : v ∈ left) (r : v ∈ right)
    (uv : v.Nodup) (ua : a.grants.Nodup) (ub : b.grants.Nodup) :
    ∃ node ∈ v, node ∈ a.grants ∧ node ∈ b.grants := by
  simp only [accept, Bool.and_eq_true] at ra rb
  exact joint_intersection _ _ _ _ _ ra.1.1.1.1.1.1.1 rb.1.1.1.1.1.1.1 l r uv ua ub

end Kasumi.QuorumRead
