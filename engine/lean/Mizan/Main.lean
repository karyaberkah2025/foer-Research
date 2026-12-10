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

/-!
Additional closed-form finite-sum identities used by MIZAN's constant and
arithmetic-progression formalizers. These are proved from finite-sum rules
and the already checked sum_of_naturals theorem.
-/

theorem sum_constant_sequence (a n : Nat) :
    (Finset.range (n + 1)).sum (fun _ => a) = (n + 1) * a := by
  induction n with
  | zero =>
      simp
  | succ n ih =>
      rw [Finset.sum_range_succ]
      rw [ih]
      ring

theorem sum_linear_sequence (a d n : Nat) :
    (Finset.range (n + 1)).sum (fun k => a + d * k)
      = (n + 1) * a + d * (n * (n + 1) / 2) := by
  calc
    (Finset.range (n + 1)).sum (fun k => a + d * k)
        = (Finset.range (n + 1)).sum (fun _ => a)
          + (Finset.range (n + 1)).sum (fun k => d * k) := by
            rw [Finset.sum_add_distrib]
    _ = (n + 1) * a + d * (Finset.range (n + 1)).sum id := by
          rw [sum_constant_sequence]
          congr 1
          exact Finset.mul_sum d (Finset.range (n + 1)) id
    _ = (n + 1) * a + d * (n * (n + 1) / 2) := by
          exact congrArg (fun value : Nat => (n + 1) * a + d * value) (sum_of_naturals n)

