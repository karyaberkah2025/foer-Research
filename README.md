# foer Research

**foer Research** is an offline-first research engineering project for mathematical and scientific discovery, formal verification, and human-governed knowledge development.

## Current milestone: Rust–Lean 4 Proof of Concept

The first milestone validates a narrow, concrete capability:

1. Rust orchestrates the Lean 4 command-line checker.
2. Lean checks a fixed theorem: `1 + 1 = 2`.
3. Lean emits machine-readable diagnostics using `--json`.
4. The Rust verifier fails closed on compiler errors, malformed diagnostics, warnings, missing theorem evidence, or a dependency on `sorryAx`.
5. A structured report is emitted. Human approval remains separate from formal proof status.

This PoC does **not** claim autonomous theorem discovery. It validates the proof-checking toolchain only.

## Repository rules

- All repository work must target **`main` only**.
- Do not create, switch to, or write to another branch.
- Treat generated hypotheses and proofs as untrusted until checked.
- Never equate timeout, unknown, or compilation failure with a counterexample.
- Formal validity is relative to Lean's kernel, definitions, imports, and axioms.
- Human approval governs acceptance, permanent knowledge storage, execution, and policy changes.

## PoC

See [`poc/rust-lean`](poc/rust-lean/README.md) for prerequisites and execution.

## Collaboration handoff

See [`QWEN_HANDOFF.md`](QWEN_HANDOFF.md) for the canonical project name, branch rule, target, and technical audit notes for collaborating coding agents.
