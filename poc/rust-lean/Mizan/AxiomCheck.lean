import Mizan.Main

/-!
# MIZAN proof-integrity audit.

The Rust verifier runs this module in the pinned Lake environment and parses
Lean's transitive axiom report for the configured target theorem.
-/

#print axioms sum_of_naturals
