import Std
namespace Kasumi.OrderedQueryApi.Heap

/-- Rust indexes a bounded mutable slice. The checked wrappers agree on every
    in-bounds access and allow total executable functions without a default row. -/
def swap (s : Array A) (i j : Nat) : Array A :=
  if hi : i < s.size then if hj : j < s.size then s.swap i j hi hj else s else s

def smaller (lt : A → A → Bool) (s : Array A) (i j : Nat) : Bool :=
  match s[i]?, s[j]? with | some a, some b => lt a b | _, _ => false

/-- Follow the larger child, rewind to the first item greater than the root,
    then rotate by swapping each ancestor with the root. The fuel is the slice
    size: a downward step strictly increases its index and each upward step
    strictly decreases it. Cancellation failures discard the private slice. -/
def down (lt : A → A → Bool) (s : Array A) (stop : Nat) : Nat → Nat → Nat
  | 0, node => node
  | n+1, node =>
    let left := 2*node+1
    let right := left+1
    if left < stop then
      down lt s stop n (if right < stop && smaller lt s left right then right else left)
    else node

def up (lt : A → A → Bool) (s : Array A) (root : Nat) : Nat → Nat → Nat
  | 0, node => node
  | n+1, node => if node > root && !smaller lt s root node then up lt s root n ((node-1)/2) else node

def rotate (root : Nat) : Nat → Nat → Array A → Array A
  | 0, _, s => s
  | n+1, node, s =>
    if node > root then rotate root n ((node-1)/2) (swap s root node) else s

def sift (lt : A → A → Bool) (root stop : Nat) (s : Array A) :=
  rotate root stop (up lt s root stop (down lt s stop stop root)) s

def sort (lt : A → A → Bool) (rows : List A) : List A :=
  let n := rows.length
  let built := (List.range (n/2)).reverse.foldl (fun s r => sift lt r n s) rows.toArray
  ((List.range (n-1)).reverse.foldl (fun s i => sift lt 0 (i+1) (swap s 0 (i+1))) built).toList

theorem swap_perm (s : Array A) (i j : Nat) : (swap s i j).Perm s := by
  unfold swap
  split
  · split
    · exact Array.swap_perm _ _
    · exact .refl _
  · exact .refl _

theorem rotate_perm (root fuel node : Nat) (s : Array A) :
    (rotate root fuel node s).Perm s := by
  induction fuel generalizing node s with
  | zero => exact .refl _
  | succ n ih =>
    simp only [rotate]
    split
    · exact (ih _ _).trans (swap_perm ..)
    · exact .refl _

theorem fold_perm (step : Array A → Nat → Array A) (good : ∀ s i, (step s i).Perm s)
    (xs : List Nat) (s : Array A) : (xs.foldl step s).Perm s := by
  induction xs generalizing s with
  | nil => exact .refl _
  | cons x xs ih => exact (ih _).trans (good s x)

theorem permutation (lt : A → A → Bool) (rows : List A) : (sort lt rows).Perm rows := by
  let built := ((List.range (rows.length/2)).reverse.foldl (fun s r => sift lt r rows.length s) rows.toArray)
  have build : built.Perm rows.toArray := fold_perm _ (fun _ _ => rotate_perm ..) _ _
  have drain := fold_perm (fun s i => sift lt 0 (i+1) (swap s 0 (i+1)))
    (fun s i => (rotate_perm ..).trans (swap_perm s 0 (i+1))) (List.range (rows.length-1)).reverse built
  simpa [sort, built] using Array.perm_iff_toList_perm.mp (drain.trans build)

end Kasumi.OrderedQueryApi.Heap
