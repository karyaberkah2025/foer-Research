# MIZAN General Mathematical Discovery & Cross-Domain GBM Campaign v1

## Purpose

This package connects a bounded, user-supplied mathematical conjecture search to the existing GBM virtual-molecule discovery pipeline. It creates one reproducible campaign artifact that binds Lean-checked mathematical results, molecular screening results, Rust dossier integration, and persistent research-ledger verification.

The mathematics engine searches a declared finite tactic portfolio for each conjecture. The benchmark set covers number theory, algebra, and combinatorics. Each successful generated theorem is checked by Lean with \`--trust=0\`; the exact generated source digest is checked before and after execution, transitive Lean source and \`.olean\` import closures are hashed, and all reported axioms must belong to MIZAN's configured allowlist. Generated Lean source files are retained beside the report.

## Mathematical request contract

Input JSON must use schema \`MIZAN-MATHEMATICAL-CONJECTURE-SET-v1\`, version 1, with 1–12 conjecture records. Each record includes a unique safe \`problem_id\`, a supported domain, and a one-line Lean proposition expression. Supported domains are \`number_theory\`, \`algebra\`, and \`combinatorics\`.

Example:

\`\`\`json
{
  "schema_id": "MIZAN-MATHEMATICAL-CONJECTURE-SET-v1",
  "schema_version": 1,
  "problems": [
    {
      "problem_id": "my-difference-of-squares",
      "domain": "algebra",
      "statement": "∀ a b : Int, (a + b) * (a - b) = a ^ 2 - b ^ 2"
    }
  ]
}
\`\`\`

Run from \`engine/\` after the pinned Lean/Mathlib build:

\`\`\`sh
python3 scripts/mizan_general_mathematical_discovery.py \\
  --input path/to/conjectures.json \\
  --output .mizan/general-mathematical-discovery.json
\`\`\`

\`--self-test\` runs the three built-in cross-domain benchmark propositions. Before each domain tactic, generated Lean source runs \\`repeat intro\\` to introduce all remaining quantified variables and implication premises, preventing algebraic automation from receiving an unintroduced function goal. The engine tries only the finite domain-specific tactics in \`TACTIC_PORTFOLIOS\`; it is not complete, does not autonomously synthesize arbitrary conjectures from natural-language text, and does not claim theorem novelty. \`PROOF_SEARCH_EXHAUSTED\` means only that the configured tactics did not prove the supplied statement. It is not a refutation. \`UNKNOWN\` records infrastructure, timeout, or proof-audit uncertainty and is never promoted to \`FORMALLY_PROVEN\`.

The checker uses Bubblewrap with a read-only filesystem, private network/PID/IPC namespaces, and private temporary filesystems whenever available. CI requires Bubblewrap. Proposition input is restricted to a single-line expression; Lean commands, comments, multiline source, tactic blocks, \`sorry\`, and axiom declarations are rejected.

## Medical campaign integration

The campaign verifier consumes the current integrated GBM computational report and its Rust dossier/ledger outputs. It checks that:

- EGFR PDB 1M17 remains explicitly wild-type EGFR, not EGFRvIII;
- all four declared 1M17 alternate-location conformers are included;
- the rank-one candidate has the minimum median EGFR Vina score in the ranked set;
- HER2 PDB 3PP0 remains an exploratory counter-screen rather than a calibrated selectivity measure;
- full ADMET remains UNKNOWN;
- no wet-lab experiment, clinical efficacy, safety, or patient benefit is claimed;
- the Rust dossier refers to the same virtual candidate and retains \`TARGET_CONCEPT\`, \`PENDING_HUMAN_REVIEW\`, and \`NOT_FOR_HUMAN_USE\`;
- the dossier is present in a ledger whose hash chain verifies.

The cross-domain campaign manifest binds SHA-256 digests for the mathematical report and retained Lean proof source, molecular report, dossier integration report, and ledger verification/history. It does not assert that a mathematical theorem proves biological activity. The medical output remains a computational candidate hypothesis, not a validated medicine.

## Reproduction

The CI workflow runs Python unit tests, executes the Lean proof-search benchmarks after the pinned MIZAN Lean library rebuild, and uploads the mathematical report and retained Lean source with the verified ledger snapshot. The dependent molecular job restores that snapshot, runs the existing GBM docking and Rust dossier integration, builds the cross-domain campaign manifest, and uploads the combined evidence.

No human-review or approval state is emitted. The package remains computational research only; candidate use, treatment, and physical experiments are not performed by MIZAN.
