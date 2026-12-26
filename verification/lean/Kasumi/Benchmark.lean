import Kasumi.BenchmarkExtracted
import Std

namespace Kasumi.Benchmark

/-- The nonempty loopback dimensions satisfy the embedded runner's dimension checks.
The converse holds within loopback's one-million-document ceiling. -/
theorem shared_dimensions (d o : Nat) (ts : List Nat) :
    loopbackBounds d o ts ∧ ts ≠ [] ↔ embeddedBounds d o ts ∧ d ≤ 1000000 := by
  unfold loopbackBounds embeddedBounds
  constructor
  · rintro ⟨⟨hd, hb, ho, hob, ht⟩, ne⟩
    exact ⟨⟨hd, by omega, ho, hob, ne, fun t h => ⟨(ht t h).1, (ht t h).2.2, (ht t h).2.1⟩⟩, hb⟩
  · rintro ⟨⟨hd, _, ho, hob, ne, ht⟩, hb⟩
    exact ⟨⟨hd, hb, ho, hob, fun t h => ⟨(ht t h).1, (ht t h).2.2, (ht t h).2.1⟩⟩, ne⟩

/-- All three compare entry paths, including the fallback to a measured workload. -/
theorem compare_dispatch (word handler : String) :
    compareHandler word = some handler ↔
      (word = "load" ∧ handler = "load") ∨ (word = "probe" ∧ handler = "probe") ∨
      (word ∈ ["point-read", "point-write", "mixed", "batch-read", "batch-write", "range-scan", "sequence"] ∧
        handler = "measured") := by
  unfold compareHandler
  split <;> simp_all [eq_comm]

/-- The only accepted load forms explicitly allow writes. The recovery form also
requires the previous evidence directory in its third argument. -/
theorem capacity_load_iff (flags : List String) :
    capacityArgs "load" flags = true ↔ flags = ["--allow-writes"] ∨
      ∃ path, flags = ["--allow-writes", "--after-committed", path] := by
  simp [capacityArgs]
  rcases flags with _ | ⟨a, rest⟩
  · simp
  rcases rest with _ | ⟨b, rest⟩
  · simp
  rcases rest with _ | ⟨c, rest⟩
  · simp
  cases rest <;> simp [List.take_succ_cons]

theorem capacity_read_modes (flags : List String) :
    (capacityArgs "verify" flags = true ↔ flags = []) ∧
    (capacityArgs "measure" flags = true ↔ flags = []) ∧
    (capacityArgs "resolve" flags = true ↔ ∃ path, flags = [path]) := by
  cases flags with
  | nil => simp [capacityArgs]
  | cons a rest => cases rest <;> simp [capacityArgs]

/-- In the measured network loop, mutation requires both explicit caller consent
and a body for every target, independently of workload percentage or position. -/
theorem network_write_guard (c b : Bool) (pct i : Nat)
    (h : networkMutates c b pct i = true) : c = true ∧ b = true := by
  cases pct with
  | zero => simp [networkMutates] at h
  | succ pct => cases c <;> cases b <;> simp_all [networkMutates]

def scheduledWrites (pct : Nat) : Nat → Nat
  | 0 => 0
  | n+1 => scheduledWrites pct n + if networkMutates true true pct n then 1 else 0

/-- For a permitted network workload, every prefix of n operations schedules
exactly floor(n*pct/100) mutations when all write prerequisites hold. A failed
operation can end the actual run early. -/
theorem network_mix_exact (p n : Nat) (h : p ∈ networkPercents) :
    scheduledWrites p n = n * p / 100 := by
  induction n with
  | zero => simp [scheduledWrites]
  | succ n ih =>
    simp only [scheduledWrites, ih]
    simp [networkPercents] at h
    rcases h with rfl | rfl | rfl | rfl <;>
      simp [networkMutates, Nat.succ_mul] <;> split <;> omega

/-- The counter products in the Rust selector fit even a 32-bit usize throughout
a validated network run. -/
theorem network_counter_fits (p n : Nat) (h : p ∈ networkPercents) (hn : n < maxNetworkOps) :
    (n+1)*p < 2^32 := by
  simp [networkPercents] at h
  simp [maxNetworkOps] at hn
  rcases h with rfl | rfl | rfl | rfl <;> omega

end Kasumi.Benchmark
