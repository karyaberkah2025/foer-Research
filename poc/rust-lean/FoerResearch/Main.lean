import Mathlib

/-!
# MIZAN — formal mathematics core

The inductive proof establishes the division-free identity first:
  2 * sum_{k=0}^n k = n * (n + 1).
The quotient form is then derived over natural-number division.
-/

theorem sum_of_naturals_twice (n : Nat) :
    2 * (Finset.range (n + 1)).sum id = n * (n + 1) := by
  induction n with
  | zero =>
      simp
  | succ n ih =>
      rw [Finset.sum_range_succ]
      calc
        2 * ((Finset.range (n + 1)).sum id + (n + 1))
            = 2 * (Finset.range (n + 1)).sum id + 2 * (n + 1) := by omega
        _ = n * (n + 1) + 2 * (n + 1) := by rw [ih]
        _ = (n + 1) * (n + 2) := by ring

theorem sum_of_naturals (n : Nat) :
    (Finset.range (n + 1)).sum id = n * (n + 1) / 2 := by
  have h := sum_of_naturals_twice n
  calc
    (Finset.range (n + 1)).sum id
        = (2 * (Finset.range (n + 1)).sum id) / 2 := by omega
    _ = n * (n + 1) / 2 := by rw [h]
