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


/-!
General Newton-basis finite-sum identity. This allows MIZAN to formalize any
registered finite Newton polynomial with natural coefficients, not only one
hard-coded triangular sequence.
-/

theorem sum_choose_fixed (n r : Nat) :
    (Finset.range (n + 1)).sum (fun k => Nat.choose k r) = Nat.choose (n + 1) (r + 1) := by
  calc
    (Finset.range (n + 1)).sum (fun k => Nat.choose k r)
        = (Finset.Icc r n).sum (fun k => Nat.choose k r) := by
          symm
          apply Finset.sum_subset
          · intro k hk
            simp only [Finset.mem_Icc, Finset.mem_range] at hk ⊢
            omega
          · intro k hk hnot
            have hlt : k < r := by
              simp only [Finset.mem_range] at hk
              simp only [Finset.mem_Icc] at hnot
              omega
            exact Nat.choose_eq_zero_of_lt hlt
    _ = Nat.choose (n + 1) (r + 1) := Nat.sum_Icc_choose n r

theorem sum_newton_polynomial (coeff : Nat → Nat) (degree n : Nat) :
    (Finset.range (n + 1)).sum
      (fun k => (Finset.range (degree + 1)).sum (fun r => coeff r * Nat.choose k r))
      = (Finset.range (degree + 1)).sum
        (fun r => coeff r * Nat.choose (n + 1) (r + 1)) := by
  rw [Finset.sum_comm]
  apply Finset.sum_congr rfl
  intro r hr
  rw [← Finset.mul_sum]
  congr 1
  exact sum_choose_fixed n r

/-- The same Newton-basis finite-sum identity over signed integer coefficients. -/
theorem sum_scaled_choose_int (c : Int) (n r : Nat) :
    (Finset.range (n + 1)).sum (fun k => c * (Nat.choose k r : Int))
      = c * (Nat.choose (n + 1) (r + 1) : Int) := by
  rw [← Finset.mul_sum]
  congr 1
  exact_mod_cast sum_choose_fixed n r

theorem sum_newton_polynomial_int (coeff : Nat → Int) (degree n : Nat) :
    (Finset.range (n + 1)).sum
      (fun k => (Finset.range (degree + 1)).sum
        (fun r => coeff r * (Nat.choose k r : Int)))
      = (Finset.range (degree + 1)).sum
        (fun r => coeff r * (Nat.choose (n + 1) (r + 1) : Int)) := by
  rw [Finset.sum_comm]
  apply Finset.sum_congr rfl
  intro r hr
  rw [← Finset.mul_sum]
  congr 1
  exact_mod_cast sum_choose_fixed n r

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
          simp [Finset.mul_sum]
    _ = (n + 1) * a + d * (n * (n + 1) / 2) := by
          exact congrArg (fun value : Nat => (n + 1) * a + d * value) (sum_of_naturals n)

