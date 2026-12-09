# Rust–Lean 4 PoC 001

## Purpose

Validate the real process boundary between Rust and Lean 4. This is a toolchain integration test, not an automated theorem-discovery system.

## Prerequisites

- Rust stable toolchain with Cargo.
- Elan and the Lean toolchain pinned in `lean-toolchain`.

From this directory:

```bash
cargo run
cargo test
```

The first run may download the pinned Lean toolchain if it is not installed.

## Expected result

The verifier should report `FORMALLY_PROVEN` only if:

- Lean starts and its version matches the pinned toolchain;
- Lean exits successfully;
- every non-empty diagnostic line is valid JSON;
- no compiler error or warning is reported;
- the output confirms the expected theorem name;
- `#print axioms one_add_one` confirms that the theorem has no axiomatic dependencies.

The report always sets `human_action_required` to true. It does not accept or persist knowledge.

## Important boundaries

- The source is fixed and checked into the repository; no user-provided source is interpolated.
- A malformed JSON line, missing expected evidence, warning, version mismatch, or non-zero exit is a rejection/unknown result, never proof success.
- This first PoC has no autonomous proof search and no Mathlib dependency.
- A later induction experiment should prove the finite-sum identity only after this integration test is validated.
