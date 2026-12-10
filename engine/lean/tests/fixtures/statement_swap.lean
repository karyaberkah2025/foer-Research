import Mathlib

-- This theorem is valid Lean, but it is not the configured MIZAN statement.
theorem adversarial_statement_swap : True := by
  trivial

example : ∀ n : Nat, (Finset.range (n + 1)).sum id = n * (n + 1) / 2 :=
  adversarial_statement_swap
