import FoerResearch.Main

/-!
# MIZAN proof-integrity audit

This module is deliberately separate from theorem source. The verifier runs it
inside the pinned Lake environment and parses Lean's transitive axiom report.
-/

#print axioms sum_of_naturals
